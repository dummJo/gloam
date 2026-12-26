// Copyright (c) 2026 dummJo / DummVinci. MIT licensed, see LICENSE and NOTICE.
//! GPU selection and the matrix product that runs on it.

use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::time::{Duration, Instant};

use bytemuck::{Pod, Zeroable};
use wgpu::{BufferUsages, DeviceType};

use crate::Error;

/// A graphics adapter as the system reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    /// Name.
    pub name: String,
    /// Graphics API used to reach it.
    pub api: String,
    /// Discrete, integrated or something else.
    pub kind: DeviceType,
}

/// Order of preference before measuring; `None` for adapters that are not hardware.
fn class(kind: DeviceType) -> Option<u8> {
    match kind {
        DeviceType::DiscreteGpu => Some(0),
        DeviceType::IntegratedGpu | DeviceType::VirtualGpu => Some(1),
        DeviceType::Other => Some(2),
        DeviceType::Cpu => None,
    }
}

/// Pick a card: the best class first, then the shortest time. Cards that failed the measurement have no time.
#[must_use]
pub fn choose(cards: &[(DeviceType, Option<Duration>)]) -> Option<usize> {
    cards
        .iter()
        .enumerate()
        .filter_map(|(i, (kind, time))| Some(((class(*kind)?, (*time)?), i)))
        .min()
        .map(|(_, i)| i)
}

/// A measured card.
#[derive(Debug, Clone)]
pub struct Measured {
    /// The card.
    pub card: Card,
    /// Time of the test product, or why it could not run.
    pub time: Result<Duration, String>,
}

/// All adapters with a measurement, and the one gloam would use.
#[must_use]
pub fn survey() -> (Vec<Measured>, Option<usize>) {
    let measured: Vec<_> = adapters()
        .into_iter()
        .map(|adapter| Measured {
            card: card(&adapter),
            time: open(&adapter)
                .and_then(|gpu| gpu.measure())
                .map_err(|e| e.to_string()),
        })
        .collect();
    let times: Vec<_> = measured
        .iter()
        .map(|m| (m.card.kind, m.time.as_ref().ok().copied()))
        .collect();
    let best = choose(&times);
    (measured, best)
}

fn adapters() -> Vec<wgpu::Adapter> {
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = wgpu::Backends::VULKAN | wgpu::Backends::DX12;
    let instance = wgpu::Instance::new(desc);
    pollster::block_on(instance.enumerate_adapters(wgpu::Backends::all()))
}

fn card(adapter: &wgpu::Adapter) -> Card {
    let info = adapter.get_info();
    Card {
        name: info.name,
        api: format!("{:?}", info.backend),
        kind: info.device_type,
    }
}

fn open(adapter: &wgpu::Adapter) -> Result<Gpu, Error> {
    let desc = wgpu::DeviceDescriptor {
        required_limits: adapter.limits(),
        ..Default::default()
    };
    let (device, queue) =
        pollster::block_on(adapter.request_device(&desc)).map_err(|e| Error::Gpu(e.to_string()))?;
    // Without this, any error of the card or its driver ends the whole program.
    let problem = Arc::new(Mutex::new(None));
    let seen = Arc::clone(&problem);
    device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
        seen.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_or_insert_with(|| e.to_string());
    }));
    let module = device.create_shader_module(wgpu::include_wgsl!("product.wgsl"));
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("product"),
        layout: None,
        module: &module,
        entry_point: Some("main"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let gpu = Gpu {
        card: card(adapter),
        device,
        queue,
        pipeline,
        problem,
    };
    gpu.check()?;
    Ok(gpu)
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Size {
    rows: u32,
    cols: u32,
    k: u32,
    pad: u32,
}

/// An opened GPU.
#[derive(Debug)]
pub struct Gpu {
    card: Card,
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::ComputePipeline,
    /// First error of the card.
    problem: Arc<Mutex<Option<String>>>,
}

impl Gpu {
    /// Open the best GPU, or adapter number `index` of [`survey`]. Only an explicit `index` can select an adapter that
    /// is not hardware.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NoGpu`] when there is none, and [`Error::Gpu`] when it cannot be opened.
    pub fn open(index: Option<usize>) -> Result<Self, Error> {
        let adapters = adapters();
        let index = match index {
            Some(i) => i,
            None => survey().1.ok_or_else(|| {
                Error::NoGpu("no hardware GPU found; run `gloam gpu` to see what is there".into())
            })?,
        };
        let adapter = adapters.get(index).ok_or_else(|| {
            Error::NoGpu(format!("there is no GPU number {index}; run `gloam gpu`"))
        })?;
        open(adapter)
    }

    /// The card in use.
    #[must_use]
    pub fn card(&self) -> &Card {
        &self.card
    }

    fn check(&self) -> Result<(), Error> {
        let problem = self.problem.lock().unwrap_or_else(PoisonError::into_inner);
        problem.clone().map_or(Ok(()), |e| Err(Error::Gpu(e)))
    }

    fn measure(&self) -> Result<Duration, Error> {
        let (rows, k) = (64, 768);
        let data = vec![0.5_f32; rows * k];
        self.product(&data, &data, k)?;
        let start = Instant::now();
        for _ in 0..5 {
            self.product(&data, &data, k)?;
        }
        Ok(start.elapsed() / 5)
    }

    /// Dot product of every row of `a` with every row of `b`; rows have length `k`. The result has one row per row of
    /// `a`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Data`] for lengths that do not fit, and [`Error::Gpu`] when the GPU fails.
    pub fn product(&self, a: &[f32], b: &[f32], k: usize) -> Result<Vec<f32>, Error> {
        if k == 0 || !a.len().is_multiple_of(k) || !b.len().is_multiple_of(k) {
            return Err(Error::Data(
                "matrix rows do not have the stated length".into(),
            ));
        }
        let (rows, cols) = (a.len() / k, b.len() / k);
        if rows == 0 || cols == 0 {
            return Ok(Vec::new());
        }
        let bytes = (rows * cols * 4) as u64;
        let largest = bytes.max(size_of_val(a) as u64).max(size_of_val(b) as u64);
        let limits = self.device.limits();
        let groups = |n: usize| u32::try_from(n.div_ceil(8)).unwrap_or(u32::MAX);
        if largest > limits.max_storage_buffer_binding_size
            || groups(rows).max(groups(cols)) > limits.max_compute_workgroups_per_dimension
        {
            return Err(Error::Gpu("the data is too large for one step".into()));
        }
        let int = |n: usize| u32::try_from(n).map_err(|e| Error::Data(e.to_string()));
        let size = Size {
            rows: int(rows)?,
            cols: int(cols)?,
            k: int(k)?,
            pad: 0,
        };
        let buffer = |size, usage| {
            self.device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        // Not `create_buffer_init`, which panics when the card is gone.
        let input = |contents: &[u8], usage| {
            let filled = buffer(contents.len() as u64, usage | BufferUsages::COPY_DST);
            self.queue.write_buffer(&filled, 0, contents);
            filled
        };
        let buffers = [
            input(bytemuck::bytes_of(&size), BufferUsages::UNIFORM),
            input(bytemuck::cast_slice(a), BufferUsages::STORAGE),
            input(bytemuck::cast_slice(b), BufferUsages::STORAGE),
            buffer(bytes, BufferUsages::STORAGE | BufferUsages::COPY_SRC),
        ];
        let back = buffer(bytes, BufferUsages::MAP_READ | BufferUsages::COPY_DST);
        let entries: Vec<_> = (0..)
            .zip(&buffers)
            .map(|(binding, buffer)| wgpu::BindGroupEntry {
                binding,
                resource: buffer.as_entire_binding(),
            })
            .collect();
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        let mut commands = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = commands.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(groups(cols), groups(rows), 1);
        }
        commands.copy_buffer_to_buffer(&buffers[3], 0, &back, 0, bytes);
        self.queue.submit([commands.finish()]);
        self.check()?;
        let (send, receive) = mpsc::channel();
        back.map_async(wgpu::MapMode::Read, .., move |done| {
            // The receiver only goes away when this function has already failed.
            let _ = send.send(done);
        });
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| Error::Gpu(e.to_string()))?;
        receive
            .recv()
            .map_err(|e| Error::Gpu(e.to_string()))?
            .map_err(|e| Error::Gpu(e.to_string()))?;
        let view = back
            .get_mapped_range(..)
            .map_err(|e| Error::Gpu(e.to_string()))?;
        Ok(bytemuck::pod_collect_to_vec(&view))
    }
}

/// First adapter of any kind, for tests; `None` on a machine without a graphics driver.
#[cfg(test)]
pub(crate) fn any() -> Option<Gpu> {
    let gpu = adapters().iter().find_map(|a| open(a).ok());
    if gpu.is_none() {
        eprintln!("SKIPPED: this machine has no graphics driver");
    }
    gpu
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discrete_wins_over_faster_integrated_and_software_is_never_chosen() {
        let ms = |n| Some(Duration::from_millis(n));
        let cards = [
            (DeviceType::Cpu, ms(1)),
            (DeviceType::IntegratedGpu, ms(2)),
            (DeviceType::DiscreteGpu, ms(9)),
            (DeviceType::DiscreteGpu, ms(5)),
            (DeviceType::DiscreteGpu, None),
        ];
        assert_eq!(choose(&cards), Some(3));
        assert_eq!(choose(&cards[..2]), Some(1));
        assert_eq!(choose(&cards[..1]), None);
    }

    #[test]
    #[allow(clippy::cast_precision_loss, reason = "small test numbers")]
    fn product_equals_the_same_sum_on_the_cpu() {
        let Some(gpu) = any() else { return };
        let k = 5;
        let a: Vec<f32> = (0..11 * k).map(|i| i as f32 * 0.25 - 3.0).collect();
        let b: Vec<f32> = (0..9 * k).map(|i| 2.0 - i as f32 * 0.5).collect();
        let got = gpu.product(&a, &b, k).unwrap();
        let want: Vec<f32> = a
            .chunks(k)
            .flat_map(|r| {
                b.chunks(k)
                    .map(move |c| r.iter().zip(c).map(|(x, y)| x * y).sum())
            })
            .collect();
        assert_eq!(got.len(), 99);
        assert!(
            got.iter()
                .zip(&want)
                .all(|(g, w): (&f32, &f32)| (g - w).abs() < 1e-2)
        );
        assert!(gpu.product(&a, &b, 7).is_err());
        assert_eq!(gpu.product(&[], &b, k).unwrap(), Vec::<f32>::new());
    }

    #[test]
    fn a_card_that_goes_away_is_an_error_and_not_the_end_of_the_program() {
        let Some(gpu) = any() else { return };
        gpu.device.destroy();
        assert!(gpu.product(&[1.0, 2.0], &[3.0, 4.0], 2).is_err());
        assert!(gpu.product(&[1.0, 2.0], &[3.0, 4.0], 2).is_err());
    }
}
