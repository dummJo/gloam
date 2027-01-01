// Copyright (c) 2026 dummJo / DummVinci. MIT licensed, see LICENSE and NOTICE.
//! The window on top of the game, in the `DummVinci` codex style: parchment, iron-gall ink, hairlines and a ruler.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame,
    Margin, Rect, RichText, Sense, Stroke, StrokeKind, TextStyle, Ui, Vec2, ViewportBuilder,
    ViewportCommand, WindowLevel, pos2, vec2,
};
use gloam_core::advise::{Action, Advice, Pick, PickKind, Reason, Strategy, StrategyDecision};
use gloam_core::board::{self, COLUMNS, Cell, ROWS, Spot};
use gloam_core::coach::{Foe, Me, View};
use gloam_core::state::Phase;

use crate::Error;
use crate::engine::Engine;
use crate::icons::Icons;
use crate::screens::{self, Area};
use crate::settings::{Placement, Settings, ZOOM};
use crate::setup;

const SIZE: [f32; 2] = [460.0, 800.0];
/// Name in the title bar and the taskbar.
const TITLE: &str = "gloam";
/// How long the window has to rest before its place is kept, so that a drag does not write the file at every frame.
const REST: Duration = Duration::from_millis(600);
const SMALLEST: [f32; 2] = [380.0, 300.0];
/// How many times the window is moved back onto a screen before gloam gives up and leaves it where it is.
const MOVES: u8 = 5;
const RADIUS: CornerRadius = CornerRadius::same(6);
/// Cards that show their reasons without a click.
const OPEN: usize = 2;

/// Colours of the codex theme.
#[derive(Debug, Clone, Copy)]
struct Inks {
    paper: Color32,
    leaf: Color32,
    ink: Color32,
    muted: Color32,
    good: Color32,
    bad: Color32,
    rule: Color32,
    hair: Color32,
    strand: Color32,
    selection: Color32,
    outline: Color32,
}

const DARK: Inks = Inks {
    paper: Color32::from_rgb(0x16, 0x11, 0x0D),
    leaf: Color32::from_rgb(0x30, 0x23, 0x1A),
    ink: Color32::from_rgb(0xFF, 0xF3, 0xDC),
    muted: Color32::from_rgb(0xE3, 0xCD, 0xA7),
    good: Color32::from_rgb(0x91, 0xD6, 0xF3),
    bad: Color32::from_rgb(0xFF, 0xAD, 0x90),
    rule: Color32::from_rgb(0xB7, 0x93, 0x6D),
    hair: Color32::from_rgb(0x49, 0x39, 0x2A),
    strand: Color32::from_rgb(0xF4, 0xA4, 0x7B),
    selection: Color32::from_rgb(0xF4, 0xA4, 0x7B),
    outline: Color32::from_rgb(0x9A, 0x79, 0x57),
};

const LIGHT: Inks = Inks {
    paper: Color32::from_rgb(0xFF, 0xF4, 0xDC),
    leaf: Color32::from_rgb(0xF1, 0xE2, 0xC3),
    ink: Color32::from_rgb(0x28, 0x1B, 0x13),
    muted: Color32::from_rgb(0x5C, 0x43, 0x2C),
    good: Color32::from_rgb(0x17, 0x4E, 0x74),
    bad: Color32::from_rgb(0x8F, 0x2B, 0x1D),
    rule: Color32::from_rgb(0x76, 0x53, 0x34),
    hair: Color32::from_rgb(0xDB, 0xC6, 0x9F),
    strand: Color32::from_rgb(0x8F, 0x35, 0x1B),
    selection: Color32::from_rgb(0xF0, 0xAE, 0x88),
    outline: Color32::from_rgb(0x8A, 0x68, 0x48),
};

/// Serif italics for titles, and a face for everything else. Fonts of the system, first match wins.
const TITLES: [&str; 5] = [
    r"C:\Windows\Fonts\georgiai.ttf",
    r"C:\Windows\Fonts\palai.ttf",
    "/System/Library/Fonts/Supplemental/Georgia Italic.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSerif-Italic.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSerif-Italic.ttf",
];
const TEXTS: [&str; 5] = [
    r"C:\Windows\Fonts\segoeui.ttf",
    r"C:\Windows\Fonts\arial.ttf",
    "/System/Library/Fonts/Supplemental/Arial.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
];

fn fonts() -> Result<FontDefinitions, Error> {
    let load = |names: &[&str]| {
        names
            .iter()
            .find_map(|n| std::fs::read(Path::new(n)).ok())
            .ok_or_else(|| {
                Error::Window(format!(
                    "none of these fonts is installed: {}",
                    names.join(", ")
                ))
            })
    };
    let mut fonts = FontDefinitions::empty();
    for (name, files, families) in [
        ("title", &TITLES, vec![title_family()]),
        (
            "text",
            &TEXTS,
            vec![FontFamily::Proportional, FontFamily::Monospace],
        ),
    ] {
        let data = FontData::from_owned(load(files)?);
        fonts.font_data.insert(name.into(), Arc::new(data));
        for family in families {
            fonts.families.insert(family, vec![name.into()]);
        }
    }
    Ok(fonts)
}

fn title_family() -> FontFamily {
    FontFamily::Name("title".into())
}

fn style(ctx: &egui::Context, inks: &Inks, dark: bool) {
    ctx.set_theme(if dark {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    });
    ctx.all_styles_mut(|style| {
        let size = |n| FontId::new(n, FontFamily::Proportional);
        style.text_styles = BTreeMap::from([
            (TextStyle::Small, size(13.0)),
            (TextStyle::Body, size(15.5)),
            (TextStyle::Button, size(15.0)),
            (TextStyle::Monospace, size(14.0)),
            (TextStyle::Heading, FontId::new(27.0, title_family())),
        ]);
        style.spacing.item_spacing = vec2(8.0, 6.0);
        style.spacing.button_padding = vec2(9.0, 5.0);
        style.spacing.interact_size = vec2(34.0, 27.0);
        // Next to the cards, not on top of them.
        style.spacing.scroll = egui::style::ScrollStyle::thin();
        style.spacing.scroll.floating_allocated_width = 10.0;
        let visuals = &mut style.visuals;
        visuals.panel_fill = inks.paper;
        visuals.window_fill = inks.paper;
        visuals.extreme_bg_color = inks.leaf;
        visuals.hyperlink_color = inks.good;
        visuals.selection.bg_fill = inks.selection;
        visuals.selection.stroke = Stroke::new(1.0, DARK.paper);
        for widget in [
            &mut visuals.widgets.noninteractive,
            &mut visuals.widgets.inactive,
            &mut visuals.widgets.hovered,
            &mut visuals.widgets.active,
            &mut visuals.widgets.open,
        ] {
            widget.fg_stroke = Stroke::new(1.0, inks.ink);
            widget.bg_stroke = Stroke::new(1.1, inks.rule);
            widget.weak_bg_fill = inks.leaf;
            widget.bg_fill = inks.hair;
            widget.corner_radius = RADIUS;
        }
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, inks.rule);
    });
}

struct Popout {
    engine: Arc<Engine>,
    icons: Icons,
    /// Port the game sends to; none in the demo.
    port: Option<u16>,
    /// Result of connecting the game.
    connected: Option<Result<String, String>>,
    settings: Settings,
    /// Where the settings are kept.
    file: Option<PathBuf>,
    styled: Option<bool>,
    /// Cards the player opened or closed by hand, by title.
    toggled: BTreeMap<String, bool>,
    /// Shop card being looked at: its place and hero.
    picked: Option<(usize, i64)>,
    /// Where the window is now, and since when it has been there.
    placed: Option<(Placement, Instant)>,
    /// The window has been seen to be where the player can reach it. Until then its place is not kept.
    in_sight: bool,
    /// How often the window was moved back onto a screen.
    moves: u8,
    /// Title that the window has now.
    titled: String,
    /// Synthetic demo capture only; the live game path never supplies this.
    capture: Option<(PathBuf, CaptureResult)>,
    capture_at: Instant,
    update: Option<crate::updates::Startup>,
    startup_preview: bool,
    startup_at: Option<Instant>,
    startup_done: bool,
    startup_logo: Option<egui::TextureHandle>,
    companion_child: Option<std::process::Child>,
    review_child: Option<std::process::Child>,
    launch_problem: Option<String>,
}

type CaptureResult = Arc<Mutex<Option<Result<(), String>>>>;

fn write_demo_capture(path: &Path, image: &egui::ColorImage) -> Result<(), String> {
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    write!(
        &mut file,
        "P6\n{} {}\n255\n",
        image.resolution()[0],
        image.resolution()[1]
    )
    .map_err(|e| e.to_string())?;
    let rgb: Vec<_> = image
        .pixels()
        .iter()
        .flat_map(|p| [p.r(), p.g(), p.b()])
        .collect();
    file.write_all(&rgb).map_err(|e| e.to_string())
}

/// Open the window and stay in it until it is closed. Without a `port` it is a demo. `file` keeps the settings of the window; without one nothing is
/// kept. `start` gets a function that asks for a repaint.
///
/// # Errors
///
/// Returns [`Error::Window`] when no window can be opened or no font is found.
pub fn open(
    engine: Arc<Engine>,
    port: Option<u16>,
    file: Option<PathBuf>,
    demo_capture: Option<PathBuf>,
    startup_preview: bool,
    start: impl FnOnce(Arc<dyn Fn() + Send + Sync>) + 'static,
) -> Result<(), Error> {
    if (port.is_some() && demo_capture.is_some()) || (startup_preview && demo_capture.is_none()) {
        return Err(Error::Window(
            "Capture is available only in synthetic demo mode.".into(),
        ));
    }
    let result: CaptureResult = Arc::new(Mutex::new(None));
    let capture = demo_capture.map(|path| (path, Arc::clone(&result)));
    let must_capture = capture.is_some();
    let fonts = fonts()?;
    let icons = Icons::shipped()?;
    let settings = match file.as_deref().map(Settings::load) {
        Some(Ok(settings)) => settings,
        Some(Err(e)) => {
            engine.settings(Some(format!("Cannot read the settings: {e}")));
            Settings::default()
        }
        None => Settings::default(),
    };
    engine.coach().follow(settings.strategy());
    let mut viewport = ViewportBuilder::default()
        .with_title(TITLE)
        .with_inner_size(SIZE)
        .with_min_inner_size(SMALLEST)
        .with_window_level(level(settings.on_top));
    if let Some(icon) = window_icon() {
        viewport = viewport.with_icon(icon);
    }
    if let Some(at) = settings.window.and_then(Placement::plausible) {
        viewport = viewport
            .with_inner_size([at.width, at.height])
            .with_position([at.x, at.y]);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "gloam",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.set_fonts(fonts);
            cc.egui_ctx.set_zoom_factor(settings.zoom);
            let ctx = cc.egui_ctx.clone();
            let update = port.map(|_| {
                let update_ctx = ctx.clone();
                crate::updates::Startup::start(move || update_ctx.request_repaint())
            });
            start(Arc::new(move || ctx.request_repaint()));
            Ok(Box::new(Popout {
                engine,
                icons,
                port,
                connected: None,
                settings,
                file,
                styled: None,
                toggled: BTreeMap::new(),
                picked: None,
                placed: None,
                in_sight: false,
                moves: 0,
                titled: TITLE.into(),
                capture,
                capture_at: Instant::now(),
                update,
                startup_preview,
                startup_at: None,
                startup_done: port.is_none() && !startup_preview,
                startup_logo: None,
                companion_child: None,
                review_child: None,
                launch_problem: None,
            }))
        }),
    )
    .map_err(|e| Error::Window(e.to_string()))?;
    if must_capture {
        let saved = result.lock().unwrap_or_else(PoisonError::into_inner).take();
        return saved
            .ok_or_else(|| Error::Window("Demo closed before capture completed.".into()))?
            .map_err(Error::Window);
    }
    Ok(())
}

/// The icon of the window and the taskbar. The same drawing is in the program file as its icon, see `gloam-cli`.
fn window_icon() -> Option<egui::IconData> {
    eframe::icon_data::from_png_bytes(include_bytes!("../assets/gloam-256.png")).ok()
}

/// Show a message in a small window and wait until it is closed. For what must not pass unseen when there is no
/// console: gloam is a program with a window, and a double click gives it no terminal to print to.
///
/// # Errors
///
/// Returns [`Error::Window`] when no window can be opened or no font is found.
pub fn notice(title: &str, text: &str) -> Result<(), Error> {
    notice_window(title, text, false)
}

/// Show a larger, selectable completed-match report window.
/// No data is read by this window; it displays the supplied text.
/// # Errors
/// Returns an error if the window cannot open.
pub fn review_notice(title: &str, text: &str) -> Result<(), Error> {
    notice_window(title, text, true)
}

fn notice_window(title: &str, text: &str, report: bool) -> Result<(), Error> {
    let mut fonts = fonts()?;
    if report {
        // Keep aligned report columns distinct from the proportional UI face.
        let candidates = [
            r"C:\Windows\Fonts\consola.ttf",
            "/System/Library/Fonts/Menlo.ttc",
            "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
        ];
        if let Some(bytes) = candidates.iter().find_map(|path| std::fs::read(path).ok()) {
            fonts
                .font_data
                .insert("report-mono".into(), Arc::new(FontData::from_owned(bytes)));
            fonts
                .families
                .insert(FontFamily::Monospace, vec!["report-mono".into()]);
        }
    }
    let mut viewport = ViewportBuilder::default()
        .with_title(format!("{TITLE}: {title}"))
        .with_inner_size(if report {
            [780.0, 660.0]
        } else {
            [480.0, 260.0]
        })
        .with_min_inner_size([320.0, 160.0]);
    if let Some(icon) = window_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    let (title, text) = (title.to_owned(), text.to_owned());
    eframe::run_native(
        "gloam",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.set_fonts(fonts);
            style(&cc.egui_ctx, &DARK, true);
            Ok(Box::new(Notice {
                title,
                text,
                report,
            }))
        }),
    )
    .map_err(|e| Error::Window(e.to_string()))
}

/// The window of [`notice`].
struct Notice {
    title: String,
    text: String,
    report: bool,
}

impl eframe::App for Notice {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let page = Frame::new().fill(DARK.paper).inner_margin(Margin::same(16));
        egui::CentralPanel::default().frame(page).show(ui, |ui| {
            let font = FontId::new(20.0, title_family());
            ui.label(RichText::new(&self.title).font(font).color(DARK.ink));
            ui.add_space(8.0);
            let scroll = if self.report {
                egui::ScrollArea::both()
            } else {
                egui::ScrollArea::vertical()
            };
            scroll
                .max_height((ui.available_height() - 52.0).max(40.0))
                .show(ui, |ui| {
                    let text = RichText::new(&self.text).color(DARK.ink);
                    let text = if self.report { text.monospace() } else { text };
                    let label = egui::Label::new(text).selectable(true);
                    if self.report {
                        ui.add(label.wrap_mode(egui::TextWrapMode::Extend));
                    } else {
                        ui.add(label);
                    }
                });
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                if self.report && ui.button("Copy report").clicked() {
                    ui.ctx().copy_text(self.text.clone());
                }
                if ui.button("Close").clicked() {
                    ui.ctx().send_viewport_cmd(ViewportCommand::Close);
                }
            });
        });
    }
}

fn connect(games: &[PathBuf], port: u16) -> Result<String, String> {
    if games.is_empty() {
        return Err(
            "Underlords not found. Open a terminal in the folder of gloam.exe and run: .\\gloam setup --game \"Underlords folder\""
                .into(),
        );
    }
    for game in games {
        setup::install(game, port).map_err(|e| e.to_string())?;
    }
    Ok("Done. Now restart Underlords.".into())
}

fn level(on_top: bool) -> WindowLevel {
    if on_top {
        WindowLevel::AlwaysOnTop
    } else {
        WindowLevel::Normal
    }
}

impl eframe::App for Popout {
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let dark = self.settings.dark;
        let inks = if dark { DARK } else { LIGHT };
        if self.styled != Some(dark) {
            style(ui.ctx(), &inks, dark);
            self.styled = Some(dark);
        }
        let before = self.settings.clone();
        self.keep_in_sight(ui.ctx(), frame);
        self.keep_place(ui.ctx());
        let (view, _strategy) = if self.port.is_some() {
            self.engine.live_snapshot()
        } else {
            let coach = self.engine.coach();
            (coach.view(), coach.strategy())
        };
        let page = Frame::new().fill(inks.paper).inner_margin(Margin::same(14));
        let now = self.startup_at.get_or_insert_with(Instant::now);
        let startup = self.startup_preview
            || (!self.startup_done && now.elapsed() < Duration::from_millis(1100));
        if !startup {
            self.startup_done = true;
        }
        egui::CentralPanel::default().frame(page).show(ui, |ui| {
            if startup {
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| self.draw_startup(ui, &inks));
                return;
            }
            self.header(ui, &inks);
            self.update_status(ui, &inks);
            egui::Panel::bottom("learning")
                .frame(Frame::new().fill(inks.paper))
                .show_separator_line(false)
                .show(ui, |ui| self.footer(ui, &inks));
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| match &*view {
                    View::Quiet {
                        title,
                        text,
                        silent,
                    } => self.waiting(ui, &inks, title, text, *silent),
                    View::Playing {
                        strategy,
                        phase,
                        me,
                        chance,
                        rough,
                        cards,
                        shop,
                        foes,
                    } => {
                        standing(ui, &inks, me);
                        self.strategies(ui, &inks, *strategy);
                        moment(ui, &inks, *phase, *chance, *rough);
                        // While something else has to be picked, that comes first.
                        if *phase != Phase::Choose {
                            self.shop(ui, &inks, shop, *rough);
                        }
                        if cards.is_empty() {
                            ui.label(
                                RichText::new("Nothing to do. Enjoy the game.").color(inks.muted),
                            );
                        }
                        for (i, (title, advice)) in cards.iter().enumerate() {
                            self.card(ui, &inks, i, title, advice);
                        }
                        opponents(ui, &inks, foes);
                    }
                });
        });
        self.name_window(ui.ctx(), &view);
        self.apply(ui.ctx(), &before);
        if self.capture.is_some() {
            if self.capture_at.elapsed() >= Duration::from_millis(700)
                && matches!(*view, View::Playing { .. })
                && let Some((path, result)) = self.capture.take()
            {
                let ctx = ui.ctx().clone();
                ui.ctx().request_screenshot(move |image| {
                    let saved = write_demo_capture(&path, &image);
                    *result.lock().unwrap_or_else(PoisonError::into_inner) = Some(saved);
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                    ctx.request_repaint();
                });
            } else {
                ui.ctx().request_repaint_after(Duration::from_millis(120));
            }
        }
        // Nothing moves by itself; new messages ask for a repaint. This only covers a missed one.
        ui.ctx().request_repaint_after(Duration::from_secs(2));
    }

    fn on_exit(&mut self) {
        // The place of the window at the moment it is closed, even if it has not rested. A place that was never
        // reachable is not kept.
        let Some((now, _)) = self.placed.filter(|_| self.in_sight) else {
            return;
        };
        if now.plausible().is_some() && self.settings.window != Some(now) {
            self.settings.window = Some(now);
            if let Some(file) = &self.file {
                // Nobody is left to tell; the window is gone.
                let _ = self.settings.save(file);
            }
        }
    }
}

fn child_is_running(
    child: &mut Option<std::process::Child>,
    label: &str,
    problem: &mut Option<String>,
) -> bool {
    match child.as_mut().map(std::process::Child::try_wait) {
        Some(Ok(None)) => true,
        Some(Ok(Some(status))) => {
            if !status.success() {
                *problem = Some(format!("{label} exited: {status}"));
            }
            *child = None;
            false
        }
        Some(Err(error)) => {
            *problem = Some(format!("Cannot check {label}: {error}"));
            true
        }
        None => false,
    }
}

fn launch_tool(file: Option<&Path>, review: bool) -> std::io::Result<std::process::Child> {
    let mut command = std::process::Command::new(std::env::current_exe()?);
    if let Some(folder) = file.and_then(Path::parent) {
        command.arg("--data").arg(folder);
    }
    if review {
        command.args(["review", "--window", "--last", "3"]);
    } else {
        command.arg("companion");
    }
    command.spawn()
}

impl Popout {
    fn draw_startup(&mut self, ui: &mut Ui, inks: &Inks) {
        if self.startup_logo.is_none()
            && let Some(icon) = window_icon()
        {
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [icon.width as usize, icon.height as usize],
                &icon.rgba,
            );
            self.startup_logo = Some(ui.ctx().load_texture(
                "gloam-startup",
                image,
                egui::TextureOptions::LINEAR,
            ));
        }
        ui.add_space(((ui.available_height() - 280.0).max(0.0) * 0.45).clamp(6.0, 220.0));
        ui.vertical_centered(|ui| {
            if let Some(logo) = &self.startup_logo {
                let size = if ui.available_height() > 240.0 {
                    76.0
                } else {
                    44.0
                };
                ui.image((logo.id(), vec2(size, size)));
            }
            ui.label(
                RichText::new("gloam")
                    .font(FontId::new(37.0, title_family()))
                    .color(inks.ink),
            );
            ui.label(
                RichText::new("DUMMVINCI  /  FIELD CODEX")
                    .small()
                    .color(inks.rule)
                    .strong(),
            );
            ui.add_space(10.0);
            ruler(ui, inks);
            ui.label(RichText::new("Workspace ready").color(inks.good).strong());
            ui.label(
                RichText::new("Bot practice · Notes & Checklist · Finished-match review")
                    .small()
                    .color(inks.muted),
            );
            if self.startup_preview {
                ui.label(
                    RichText::new("Synthetic startup preview · no connection")
                        .small()
                        .color(inks.muted),
                );
            } else if let Some(check) = &mut self.update {
                use crate::updates::Status;
                let status = check.poll();
                let color = match status {
                    Status::Current => inks.good,
                    Status::Different(_) => inks.strand,
                    _ => inks.muted,
                };
                ui.label(RichText::new(status.message(crate::updates::channel())).color(color));
            }
            ui.add_space(8.0);
            if ui
                .add_enabled(!self.startup_preview, egui::Button::new("Enter workspace"))
                .clicked()
            {
                self.startup_done = true;
            }
        });
        ui.ctx().request_repaint_after(Duration::from_millis(80));
    }

    fn launch_tools(&mut self, ui: &mut Ui, inks: &Inks) {
        ui.add_space(8.0);
        let companion_active = child_is_running(
            &mut self.companion_child,
            "Companion",
            &mut self.launch_problem,
        );
        let review_active =
            child_is_running(&mut self.review_child, "Review", &mut self.launch_problem);
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    !companion_active,
                    egui::Button::new(if companion_active {
                        "Notes open"
                    } else {
                        "Notes & Checklist"
                    }),
                )
                .clicked()
            {
                match launch_tool(self.file.as_deref(), false) {
                    Ok(child) => {
                        self.companion_child = Some(child);
                        self.launch_problem = None;
                    }
                    Err(e) => self.launch_problem = Some(e.to_string()),
                }
            }
            if ui
                .add_enabled(
                    !review_active,
                    egui::Button::new(if review_active {
                        "Review open"
                    } else {
                        "Review finished matches"
                    }),
                )
                .clicked()
            {
                match launch_tool(self.file.as_deref(), true) {
                    Ok(child) => {
                        self.review_child = Some(child);
                        self.launch_problem = None;
                    }
                    Err(e) => self.launch_problem = Some(e.to_string()),
                }
            }
        });
        if let Some(problem) = &self.launch_problem {
            ui.label(RichText::new(problem).small().color(inks.bad));
        }
        ui.label(
            RichText::new("Notes are manual. Review uses completed records only.")
                .small()
                .color(inks.muted),
        );
    }

    /// The place of the last run may be on a screen that is gone, and the system opens a window there all the same.
    /// Once the window exists, look at the screens: if its title bar is on none of them, move it to the nearest one
    /// and drop the old place from the settings, so that it is not written back.
    fn keep_in_sight(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        if self.in_sight {
            return;
        }
        let minimized = ctx.input(|i| i.viewport().minimized) == Some(true);
        let Some(window) = frame.winit_window().filter(|_| !minimized) else {
            // No window to look at (not on a screen at all), or it is minimized: ask again at the next frame.
            self.in_sight = frame.winit_window().is_none();
            return;
        };
        let Ok(at) = window.outer_position() else {
            // A system that does not tell where its windows are (Wayland): nothing can be checked.
            self.in_sight = true;
            return;
        };
        let size = window.outer_size();
        let here = Area::new(at.x, at.y, size.width, size.height);
        let screens: Vec<Area> = window
            .available_monitors()
            .map(|m| {
                let (at, size) = (m.position(), m.size());
                Area::new(at.x, at.y, size.width, size.height)
            })
            .collect();
        if screens.is_empty() || screens::reachable(here, &screens) {
            self.in_sight = true;
            return;
        }
        if self.moves >= MOVES {
            return;
        }
        let Some((x, y)) = screens::rescue(here, &screens) else {
            return;
        };
        self.moves += 1;
        self.settings.window = None;
        self.placed = None;
        // The command is in points, and a point is zoomed.
        let scale = ctx.pixels_per_point();
        #[allow(clippy::cast_precision_loss)]
        let to = pos2(x as f32 / scale, y as f32 / scale);
        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(to));
        ctx.request_repaint();
    }

    /// Note where the window is. After it has rested, the place goes into the settings, which keep it.
    fn keep_place(&mut self, ctx: &egui::Context) {
        if !self.in_sight {
            return;
        }
        let info = ctx.input(|i| i.viewport().clone());
        let gone = [info.minimized, info.maximized, info.fullscreen].contains(&Some(true));
        let (Some(outer), Some(inner), false) = (info.outer_rect, info.inner_rect, gone) else {
            return;
        };
        // What egui calls a point is zoomed; the window is placed in points before the zoom.
        let zoom = ctx.zoom_factor();
        let now = Placement {
            x: (outer.min.x * zoom).round(),
            y: (outer.min.y * zoom).round(),
            width: (inner.width() * zoom).round(),
            height: (inner.height() * zoom).round(),
        };
        let since = match self.placed {
            Some((was, since)) if was == now => since,
            _ => Instant::now(),
        };
        self.placed = Some((now, since));
        let kept = self.settings.window == Some(now);
        if !kept && now.plausible().is_some() {
            if since.elapsed() >= REST {
                self.settings.window = Some(now);
            } else {
                ctx.request_repaint_after(REST);
            }
        }
    }

    /// The title bar and the taskbar say what gloam is doing.
    fn name_window(&mut self, ctx: &egui::Context, view: &View) {
        let title = match view {
            _ if self.port.is_none() => format!("{TITLE} demo"),
            View::Quiet { silent: true, .. } => format!("{TITLE}: waiting for Underlords"),
            _ => TITLE.to_owned(),
        };
        if title != self.titled {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.titled = title;
        }
    }

    /// Nothing to advise on. While the game has sent nothing, say that gloam is listening and what to do.
    fn waiting(&mut self, ui: &mut Ui, inks: &Inks, title: &str, text: &str, silent: bool) {
        if let Some(port) = self.port {
            ui.add_space(12.0);
            let (color, line) = if silent {
                (
                    inks.muted,
                    format!("Listening on 127.0.0.1:{port}. Nothing from the game yet."),
                )
            } else if title == "Live feed paused" {
                (
                    inks.bad,
                    "Feed paused — waiting for a fresh roster.".to_owned(),
                )
            } else if title == "Live advice disabled" {
                (
                    inks.bad,
                    "Live gate closed. Manual mode: gloam companion.".to_owned(),
                )
            } else {
                (inks.good, "Underlords is sending data.".to_owned())
            };
            ui.horizontal(|ui| {
                let (dot, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                ui.painter().circle_filled(dot.center(), 4.5, color);
                ui.label(RichText::new(line).small().color(color));
            });
        }
        quiet(ui, inks, title, text);
        if self.port.is_some() {
            self.launch_tools(ui, inks);
        }
        if silent {
            self.connect(ui, inks);
        }
    }

    /// Put changed settings to work and keep them.
    fn apply(&self, ctx: &egui::Context, before: &Settings) {
        let now = &self.settings;
        if now == before {
            return;
        }
        ctx.set_zoom_factor(now.zoom);
        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(level(now.on_top)));
        self.engine.coach().follow(now.strategy());
        if let Some(saved) = self.file.as_deref().map(|f| now.save(f)) {
            let problem = saved.err();
            self.engine
                .settings(problem.map(|e| format!("Cannot save the settings: {e}")));
        }
        ctx.request_repaint();
    }

    fn header(&mut self, ui: &mut Ui, inks: &Inks) {
        // Wraps instead of pushing the left edge out of the window at large text sizes.
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("gloam").heading().color(inks.ink));
            if self.port.is_none() {
                ui.label(RichText::new("demo").small().color(inks.bad));
            }
            let settings = &mut self.settings;
            let small = |text| egui::Button::new(RichText::new(text).small());
            let color = if settings.on_top {
                DARK.paper
            } else {
                inks.ink
            };
            let pin = RichText::new("Always on top").small().color(color);
            let pin = egui::Button::selectable(settings.on_top, pin).frame_when_inactive(true);
            if ui.add_sized([108.0, 28.0], pin).clicked() {
                settings.on_top = !settings.on_top;
            }
            for (sign, step) in [("A-", -0.1), ("A+", 0.1)] {
                if ui.add_sized([36.0, 28.0], small(sign)).clicked() {
                    settings.zoom = (settings.zoom + step).clamp(ZOOM.0, ZOOM.1);
                }
            }
            let other = if settings.dark { "Light" } else { "Dark" };
            if ui.add_sized([56.0, 28.0], small(other)).clicked() {
                settings.dark = !settings.dark;
            }
        });
        ruler(ui, inks);
    }

    fn update_status(&mut self, ui: &mut Ui, inks: &Inks) {
        use crate::updates::Status;
        let Some(check) = &mut self.update else {
            return;
        };
        ui.horizontal_wrapped(|ui| {
            let status = check.poll();
            let color = match status {
                Status::Current => inks.good,
                Status::Different(_) => inks.strand,
                _ => inks.muted,
            };
            ui.label(
                RichText::new(format!(
                    "Startup: {}",
                    status.message(crate::updates::channel())
                ))
                .small()
                .color(color),
            );
            if matches!(status, Status::Different(_)) {
                ui.hyperlink_to("Review published revision", crate::updates::link());
            }
        });
    }

    /// Button that makes the game send its state here.
    fn connect(&mut self, ui: &mut Ui, inks: &Inks) {
        let Some(port) = self.port else { return };
        ui.add_space(10.0);
        let steps = "First time?\n\
            1. Press Connect Underlords. It adds one cfg file to the Underlords folder.\n\
            2. Restart Underlords and start a match against bots.\n\
            Still waiting? Add the Steam launch option -gamestateintegration.";
        ui.label(RichText::new(steps).small().color(inks.muted));
        ui.add_space(6.0);
        if ui.button("Connect Underlords").clicked() {
            self.connected = Some(connect(&setup::find(), port));
        }
        match &self.connected {
            Some(Ok(text)) => ui.label(RichText::new(text).color(inks.good)),
            Some(Err(text)) => ui.label(RichText::new(text).color(inks.bad)),
            None => return,
        };
    }

    fn footer(&self, ui: &mut Ui, inks: &Inks) {
        ui.add_space(4.0);
        hairline(ui, inks);
        if let Some(problem) = self.engine.problem() {
            ui.label(RichText::new(problem).small().color(inks.bad));
        }
        ui.label(
            RichText::new(self.engine.learning())
                .small()
                .color(inks.muted),
        );
    }

    fn strategies(&mut self, ui: &mut Ui, inks: &Inks, decision: StrategyDecision) {
        ui.add_space(4.0);
        let auto = decision.requested == Strategy::Auto;
        ui.columns(2, |columns| {
            let [left, right] = columns else {
                return;
            };
            let label = if auto {
                format!("Auto: {}", decision.active.name())
            } else {
                "Auto".into()
            };
            let color = if auto { DARK.paper } else { inks.ink };
            if left
                .add_sized(
                    [left.available_width(), 29.0],
                    egui::Button::selectable(auto, RichText::new(label).color(color))
                        .frame_when_inactive(true),
                )
                .clicked()
            {
                self.settings.strategy = Strategy::Auto.name().into();
            }
            let label = if auto {
                "Manual override".into()
            } else {
                format!("Manual: {}", decision.active.name())
            };
            egui::ComboBox::from_id_salt("manual_strategy")
                .selected_text(label)
                .width(right.available_width())
                .show_ui(right, |ui| {
                    for option in Strategy::ALL {
                        if ui
                            .selectable_label(decision.requested == option, option.name())
                            .clicked()
                        {
                            self.settings.strategy = option.name().into();
                        }
                    }
                });
        });
        ui.label(RichText::new(decision.reason).small().color(inks.muted));
    }

    /// The shop as buttons with the win chance of each hero; a click opens the comparison.
    fn shop(&mut self, ui: &mut Ui, inks: &Inks, shop: &[(String, Pick)], rough: Option<usize>) {
        if shop.is_empty() {
            return;
        }
        let instruction = if shop
            .iter()
            .any(|(_, pick)| pick.next.is_some() || pick.all.is_some())
        {
            "Shop: compare board fit and estimated win chance"
        } else {
            "Shop: select a hero to compare board fit"
        };
        ui.label(RichText::new(instruction).small().color(inks.muted));
        self.quick_choices(ui, inks, shop);
        let cols = shop_columns(ui.available_width(), shop.len());
        for row in shop.chunks(cols) {
            ui.columns(cols, |columns| {
                for (ui, (name, pick)) in columns.iter_mut().zip(row) {
                    let key = (pick.place, pick.hero);
                    let on = self.picked == Some(key);
                    if self
                        .tile(ui, inks, name, pick, (on, rough.is_some()))
                        .clicked()
                    {
                        self.picked = (!on).then_some(key);
                    }
                }
            });
        }
        if let Some((name, pick)) = shop
            .iter()
            .find(|(_, p)| self.picked == Some((p.place, p.hero)))
        {
            comparison(ui, inks, name, pick, rough);
        }
    }

    /// Two short paths instead of a long explanation while the shop is open.
    fn quick_choices(&self, ui: &mut Ui, inks: &Inks, shop: &[(String, Pick)]) {
        let score = |p: &Pick| p.reasons.iter().map(|r| r.points).sum::<i32>();
        ui.columns(2, |columns| {
            for (slot, (title, upgrade)) in columns
                .iter_mut()
                .zip([("UPGRADE", true), ("PIVOT", false)])
            {
                let candidate = shop
                    .iter()
                    .filter(|(_, p)| {
                        p.actionable
                            && (p.kind == PickKind::Upgrade) == upgrade
                            && (upgrade || p.used)
                            && score(p) > 0
                    })
                    .max_by_key(|(_, p)| {
                        (
                            score(p),
                            std::cmp::Reverse(p.cost),
                            std::cmp::Reverse(p.place),
                        )
                    });
                Frame::new()
                    .fill(inks.leaf)
                    .stroke(Stroke::new(1.0, inks.outline))
                    .corner_radius(RADIUS)
                    .inner_margin(Margin::same(7))
                    .show(slot, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.label(RichText::new(title).small().strong().color(inks.strand));
                        if let Some((name, pick)) = candidate {
                            let cell = pick.cell.map_or_else(
                                || {
                                    if pick.used {
                                        "No cell".into()
                                    } else {
                                        "Bench".into()
                                    }
                                },
                                board::name,
                            );
                            ui.label(
                                RichText::new(format!("{name} · {}G · {cell}", pick.cost))
                                    .strong()
                                    .color(inks.ink),
                            );
                            if let Some(old) = pick.replaces {
                                ui.label(
                                    RichText::new(format!(
                                        "Swap {}",
                                        self.engine.coach().hero(old)
                                    ))
                                    .small()
                                    .color(inks.muted),
                                );
                            } else if let Some(r) = pick
                                .reasons
                                .iter()
                                .filter(|r| r.points > 0)
                                .max_by_key(|r| r.points)
                            {
                                ui.label(RichText::new(&r.text).small().color(inks.muted));
                            }
                        } else {
                            ui.label(RichText::new("Hold").color(inks.muted));
                        }
                    });
            }
        });
        ui.add_space(4.0);
    }

    /// Icon, name, price and win chance of a hero in the shop.
    fn tile(
        &self,
        ui: &mut Ui,
        inks: &Inks,
        name: &str,
        pick: &Pick,
        (on, rough): (bool, bool),
    ) -> egui::Response {
        let size = vec2(ui.available_width(), 94.0);
        let (area, tile) = ui.allocate_exact_size(size, Sense::click());
        let border = if on || tile.hovered() {
            inks.good
        } else {
            inks.outline
        };
        let paint = ui.painter_at(area);
        paint.rect_filled(area, RADIUS, inks.leaf);
        paint.rect_stroke(area, RADIUS, Stroke::new(1.0, border), StrokeKind::Inside);
        let top = |y: f32| pos2(area.center().x, area.top() + y);
        let radius = (area.width() / 2.0 - 2.0).min(18.0);
        self.icons.paint(&paint, pick.hero, top(24.0), radius);
        let ink = if pick.affordable {
            inks.ink
        } else {
            inks.muted
        };
        let line = |at, text: String, size: f32, color| {
            let font = FontId::new(size, FontFamily::Proportional);
            paint.text(at, Align2::CENTER_CENTER, text, font, color);
        };
        line(top(54.0), lines(name, 11), 13.0, ink);
        let (text, color) = match pick.next.or(pick.all) {
            Some((before, after)) => {
                let about = if rough { "~" } else { "" };
                (format!("{about}{after}%"), inks.change(before, after))
            }
            None => (format!("{} gold", pick.cost), inks.muted),
        };
        line(top(81.0), text, 15.0, color);
        tile.on_hover_cursor(egui::CursorIcon::PointingHand)
    }

    fn card(&mut self, ui: &mut Ui, inks: &Inks, i: usize, title: &str, advice: &Advice) {
        let first = i == 0;
        let open = self
            .toggled
            .get(title)
            .copied()
            .unwrap_or(i < OPEN || matches!(advice.action, Action::Place(_)));
        let border = if first { inks.strand } else { inks.outline };
        let card = Frame::new()
            .fill(inks.leaf)
            .stroke(Stroke::new(1.0, border))
            .corner_radius(RADIUS)
            .inner_margin(Margin::symmetric(12, 9))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let size = if first { 21.0 } else { 18.5 };
                let font = FontId::new(size, title_family());
                ui.horizontal(|ui| {
                    if let Some(id) = subject(&advice.action) {
                        let (at, _) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
                        self.icons.paint(ui.painter(), id, at.center(), 16.0);
                    }
                    ui.add(
                        egui::Label::new(RichText::new(title).font(font).color(inks.ink)).wrap(),
                    );
                });
                if let (true, Action::Place(spots)) = (open, &advice.action) {
                    let named: Vec<_> = {
                        let coach = self.engine.coach();
                        spots.iter().map(|s| (*s, coach.hero(s.hero))).collect()
                    };
                    chess(ui, inks, &self.icons, &named);
                }
                let shown = if open { advice.reasons.len() } else { 1 };
                for reason in &advice.reasons[..shown.min(advice.reasons.len())] {
                    why(ui, inks, reason);
                }
                let more = advice.reasons.len() - shown.min(advice.reasons.len());
                if more > 0 {
                    ui.label(
                        RichText::new(format!("{more} more"))
                            .small()
                            .color(inks.muted),
                    );
                }
            });
        let area = card.response.rect;
        if ui
            .interact(area, ui.scope_id().with(("card", title)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            self.toggled.insert(title.to_owned(), !open);
        }
    }
}

/// The own half of the board, the opponent above. Heroes that move are filled, with a line from where they stand.
fn chess(ui: &mut Ui, inks: &Inks, icons: &Icons, spots: &[(Spot, String)]) {
    let margin = 14.0;
    let wide = (ui.available_width() - margin) / to_f32(COLUMNS);
    let high = wide.min(50.0);
    let size = vec2(ui.available_width(), high * to_f32(ROWS) + margin);
    let (area, _) = ui.allocate_exact_size(size, Sense::hover());
    let paint = ui.painter_at(area.expand(1.0));
    let cell = |(x, y): Cell| {
        let corner = pos2(
            area.left() + margin + wide * to_f32(x),
            area.top() + high * to_f32(ROWS - 1 - y),
        );
        Rect::from_min_size(corner, vec2(wide, high))
    };
    let small = FontId::new(10.5, FontFamily::Proportional);
    let label = |at, text: String, color| {
        paint.text(at, Align2::CENTER_CENTER, text, small.clone(), color);
    };
    for y in 0..ROWS {
        for x in 0..COLUMNS {
            let square = cell((x, y));
            if (x + y) % 2 == 0 {
                paint.rect_filled(square, 0.0, inks.paper);
            }
            paint.rect_stroke(square, 0.0, Stroke::new(1.0, inks.hair), StrokeKind::Middle);
        }
        let row = pos2(area.left() + margin / 2.0, cell((0, y)).center().y);
        label(row, (y + 1).to_string(), inks.muted);
    }
    for (x, name) in (0..COLUMNS).zip('A'..) {
        let column = pos2(cell((x, 0)).center().x, area.bottom() - margin / 2.0);
        label(column, name.to_string(), inks.muted);
    }
    for (spot, _) in spots.iter().filter(|(s, _)| s.moves()) {
        if let Some(from) = spot.from {
            let (a, b) = (cell(from).center(), cell(spot.to).center());
            paint.line_segment([a, b], Stroke::new(1.5, inks.strand));
            paint.circle_stroke(a, 4.0, Stroke::new(1.5, inks.strand));
        }
    }
    for (spot, name) in spots {
        let square = cell(spot.to).shrink(2.0);
        let (fill, ink) = if spot.moves() {
            (inks.selection, DARK.paper)
        } else {
            (inks.hair, inks.ink)
        };
        paint.rect_filled(square, 3.0, fill);
        let at = square.center();
        icons.paint(&paint, spot.hero, pos2(at.x, square.top() + 12.0), 11.0);
        // Long names get smaller letters instead of being cut.
        let long = name
            .split_whitespace()
            .take(2)
            .any(|w| w.chars().count() > 8);
        let font = FontId::new(if long { 8.5 } else { 10.5 }, FontFamily::Proportional);
        let below = pos2(at.x, square.bottom() - 11.0);
        paint.text(below, Align2::CENTER_CENTER, lines(name, 11), font, ink);
    }
}

/// Hero in the title of a card.
fn subject(action: &Action) -> Option<i64> {
    match action {
        Action::Lead(id, _) => Some(1000 + i64::from(*id)),
        Action::Buy(_, id)
        | Action::Field(id)
        | Action::Swap(id, _)
        | Action::Equip(_, id)
        | Action::Sell(_, _, id) => Some(*id),
        _ => None,
    }
}

/// A name on at most two lines of `most` letters.
fn lines(name: &str, most: usize) -> String {
    let words = name.split_whitespace().take(2);
    let short: Vec<String> = words.map(|w| w.chars().take(most).collect()).collect();
    short.join("\n")
}

#[allow(
    clippy::cast_precision_loss,
    reason = "columns and rows of a small board"
)]
fn to_f32(n: i32) -> f32 {
    n as f32
}

/// Everything about one hero in the shop.
fn comparison(ui: &mut Ui, inks: &Inks, name: &str, pick: &Pick, rough: Option<usize>) {
    Frame::new()
        .fill(inks.leaf)
        .stroke(Stroke::new(1.0, inks.good))
        .corner_radius(RADIUS)
        .inner_margin(Margin::symmetric(12, 9))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let font = FontId::new(21.0, title_family());
            let title = format!("If you buy {name}, {} gold", pick.cost);
            ui.label(RichText::new(title).font(font).color(inks.ink));
            for (who, chance) in [
                ("Next opponent", pick.next),
                ("All opponents, average", pick.all),
            ] {
                if let Some((before, after)) = chance {
                    meter(ui, inks, who, before, after);
                }
            }
            if pick.next.is_none() && pick.all.is_none() {
                ui.label(
                    RichText::new("No win chance yet: gloam learns from your first matches.")
                        .color(inks.bad),
                );
            } else if let Some(n) = rough {
                let text = format!("A rough guess: gloam has learned from {n} matches so far.");
                ui.label(RichText::new(text).small().color(inks.muted));
            }
            let place = match (pick.used, pick.cell) {
                (true, Some(cell)) => format!("Best cell: {}", board::name(cell)),
                _ => "Stays on the bench for now".into(),
            };
            ui.label(RichText::new(place).color(inks.ink));
            let alliances: Vec<_> = pick
                .alliances
                .iter()
                .map(|(name, n, step, active)| {
                    let on = if *active { " active" } else { "" };
                    step.map_or_else(
                        || format!("{name} {n}{on}"),
                        |s| format!("{name} {n}/{s}{on}"),
                    )
                })
                .collect();
            let text = format!("Alliances: {}", alliances.join(", "));
            ui.label(RichText::new(text).small().color(inks.muted));
            for reason in &pick.reasons {
                why(ui, inks, reason);
            }
        });
}

impl Inks {
    /// Color of a win chance that goes from `before` to `after`.
    fn change(&self, before: i32, after: i32) -> egui::Color32 {
        match after.cmp(&before) {
            std::cmp::Ordering::Less => self.bad,
            std::cmp::Ordering::Equal => self.muted,
            std::cmp::Ordering::Greater => self.good,
        }
    }
}

/// Win chance without (line) and with the hero (bar).
fn meter(ui: &mut Ui, inks: &Inks, who: &str, before: i32, after: i32) {
    let color = inks.change(before, after);
    ui.horizontal(|ui| {
        ui.label(RichText::new(who).small().color(inks.muted));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let text = format!("{before}% to {after}% ({:+})", after - before);
            ui.label(RichText::new(text).color(color));
        });
    });
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 7.0), Sense::hover());
    let at = |percent: i32| area.left() + area.width() * to_f32(percent) / 100.0;
    let paint = ui.painter();
    paint.rect_filled(area, 3.0, inks.hair);
    let bar = Rect::from_min_max(area.min, pos2(at(after), area.bottom()));
    paint.rect_filled(bar, 3.0, color);
    paint.vline(at(before), area.y_range(), Stroke::new(2.0, inks.ink));
}

/// A ticked or crossed box and the reason; a dash for one that does not count.
fn why(ui: &mut Ui, inks: &Inks, reason: &Reason) {
    let good = reason.points > 0;
    ui.horizontal_top(|ui| {
        let (area, _) = ui.allocate_exact_size(vec2(14.0, 20.0), Sense::hover());
        let square = Rect::from_center_size(area.center(), Vec2::splat(12.0));
        let color = match reason.points {
            0 => inks.muted,
            1.. => inks.good,
            _ => inks.bad,
        };
        let pen = Stroke::new(1.6, color);
        let paint = ui.painter();
        paint.rect_stroke(square, 2.0, Stroke::new(1.0, inks.rule), StrokeKind::Inside);
        let at = |x: f32, y: f32| pos2(square.left() + 12.0 * x, square.top() + 12.0 * y);
        if good {
            paint.line_segment([at(0.22, 0.52), at(0.43, 0.74)], pen);
            paint.line_segment([at(0.43, 0.74), at(0.80, 0.26)], pen);
        } else if reason.points == 0 {
            paint.line_segment([at(0.27, 0.5), at(0.73, 0.5)], pen);
        } else {
            paint.line_segment([at(0.27, 0.27), at(0.73, 0.73)], pen);
            paint.line_segment([at(0.73, 0.27), at(0.27, 0.73)], pen);
        }
        let color = if good { inks.ink } else { inks.muted };
        ui.add(egui::Label::new(RichText::new(&reason.text).color(color)).wrap());
    });
}

fn quiet(ui: &mut Ui, inks: &Inks, title: &str, text: &str) {
    ui.add_space(18.0);
    let font = FontId::new(20.0, title_family());
    ui.label(RichText::new(title).font(font).color(inks.ink));
    ui.label(RichText::new(text).color(inks.muted));
}

fn standing(ui: &mut Ui, inks: &Inks, me: &Me) {
    let values = [
        ("HP", me.health.to_string()),
        ("Gold", me.gold.to_string()),
        ("Level", me.level.to_string()),
        ("Board", format!("{}/{}", me.board.0, me.board.1)),
        ("W-L", format!("{}-{}", me.score.0, me.score.1)),
    ];
    ui.columns(values.len(), |columns| {
        for (ui, (name, value)) in columns.iter_mut().zip(values) {
            ui.spacing_mut().item_spacing.y = 0.0;
            let name = RichText::new(name).small().color(inks.muted);
            let value = RichText::new(value).size(21.0).color(inks.ink);
            for text in [name, value] {
                ui.add(egui::Label::new(text).extend());
            }
        }
    });
}

fn moment(ui: &mut Ui, inks: &Inks, phase: Phase, chance: Option<i32>, rough: Option<usize>) {
    ui.add_space(4.0);
    hairline(ui, inks);
    let text = match phase {
        Phase::Prepare => "Get ready",
        Phase::Choose => "Time to pick",
        Phase::Fight => "Fight, shop is open",
    };
    ui.horizontal(|ui| {
        let font = FontId::new(19.0, title_family());
        ui.label(RichText::new(text).font(font).color(inks.muted));
        if let Some(chance) = chance {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let color = if chance >= 50 { inks.good } else { inks.bad };
                let kind = rough.map_or("", |_| "rough ");
                ui.label(RichText::new(format!("{kind}win chance {chance}%")).color(color));
            });
        }
    });
}

fn shop_columns(width: f32, count: usize) -> usize {
    let fit = (1_u8..=5)
        .rev()
        .find(|n| width >= f32::from(*n) * 78.0)
        .map_or(1, usize::from);
    fit.min(count.max(1))
}

fn opponents(ui: &mut Ui, inks: &Inks, foes: &[Foe]) {
    ui.add_space(6.0);
    hairline(ui, inks);
    let font = FontId::new(19.0, title_family());
    ui.label(RichText::new("Bot lobby").font(font).color(inks.muted));
    let mut shared = BTreeMap::new();
    for foe in foes {
        for (alliance, _) in &foe.alliances {
            *shared.entry(alliance).or_insert(0) += 1;
        }
    }
    let mut common: Vec<_> = shared.into_iter().collect();
    common.sort_by_key(|(name, count)| (std::cmp::Reverse(*count), *name));
    if !common.is_empty() {
        let text = common
            .iter()
            .take(2)
            .map(|(name, count)| format!("{name} {count}/{}", foes.len()))
            .collect::<Vec<_>>()
            .join(" · ");
        ui.label(
            RichText::new(format!("Common: {text}"))
                .small()
                .color(inks.ink),
        );
    }
    for foe in foes {
        let next = if foe.next { ", next" } else { "" };
        let title = format!("{}  HP {}  Lv {}{next}", foe.name, foe.health, foe.level);
        let color = if foe.next { inks.strand } else { inks.ink };
        egui::CollapsingHeader::new(RichText::new(title).color(color))
            .id_salt(&foe.name)
            .default_open(foe.next)
            .show(ui, |ui| foe_details(ui, inks, foe));
    }
}

fn foe_details(ui: &mut Ui, inks: &Inks, foe: &Foe) {
    let heroes = foe.heroes.iter().map(|(name, stars)| {
        if *stars > 1 {
            format!("{name} ({stars}-star)")
        } else {
            name.clone()
        }
    });
    let alliances = foe.alliances.iter().map(|(name, n)| format!("{name} {n}"));
    for (name, text) in [
        ("Board", heroes.collect::<Vec<_>>().join(", ")),
        ("Alliances", alliances.collect::<Vec<_>>().join(", ")),
        ("Items", foe.items.join(", ")),
        ("Wants", foe.wants.join(", ")),
    ] {
        if !text.is_empty() {
            ui.label(
                RichText::new(format!("{name}: {text}"))
                    .small()
                    .color(inks.muted),
            );
        }
    }
}

fn hairline(ui: &mut Ui, inks: &Inks) {
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter()
        .hline(area.x_range(), area.center().y, Stroke::new(1.0, inks.hair));
}

/// The measuring edge under the title.
fn ruler(ui: &mut Ui, inks: &Inks) {
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 9.0), Sense::hover());
    let pen = Stroke::new(1.0, inks.rule);
    let paint = ui.painter();
    paint.hline(area.x_range(), area.top(), pen);
    let mut x = area.left();
    let mut n = 0;
    while x <= area.right() {
        let length = if n % 5 == 0 { 7.0 } else { 3.5 };
        paint.vline(x, area.top()..=area.top() + length, pen);
        x += 7.0;
        n += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(color: Color32) -> f64 {
        let linear = |c: u8| {
            let c = f64::from(c) / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(color.r()) + 0.7152 * linear(color.g()) + 0.0722 * linear(color.b())
    }

    fn contrast(a: Color32, b: Color32) -> f64 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn shop_grid_uses_actual_cards_and_wraps_at_narrow_width() {
        assert_eq!(shop_columns(430.0, 4), 4);
        assert_eq!(shop_columns(430.0, 5), 5);
        assert_eq!(shop_columns(220.0, 5), 2);
        assert_eq!(shop_columns(100.0, 1), 1);
    }

    #[test]
    fn palette_keeps_text_and_controls_readable_in_both_themes() {
        for theme in [DARK, LIGHT] {
            for fg in [theme.ink, theme.muted, theme.good, theme.bad, theme.strand] {
                for bg in [theme.paper, theme.leaf, theme.hair] {
                    assert!(contrast(fg, bg) >= 4.5, "{fg:?} on {bg:?}");
                }
            }
            assert!(contrast(theme.outline, theme.leaf) >= 3.0);
            assert!(contrast(theme.rule, theme.hair) >= 3.0);
            assert!(contrast(DARK.paper, theme.selection) >= 4.5);
        }
    }

    #[test]
    fn demo_capture_writes_rgb_and_never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("demo.ppm");
        let image = egui::ColorImage::filled([1, 1], Color32::from_rgb(23, 42, 77));
        write_demo_capture(&path, &image).unwrap();
        let pixels = std::fs::read(&path).unwrap();
        assert_eq!(pixels, b"P6\n1 1\n255\n\x17\x2a\x4d");
        assert!(write_demo_capture(&path, &image).is_err());
        assert_eq!(std::fs::read(path).unwrap(), pixels);
    }

    #[test]
    fn the_window_icon_is_the_shipped_drawing() {
        let icon = window_icon().unwrap();
        assert_eq!((icon.width, icon.height), (256, 256));
        assert_eq!(icon.rgba.len(), 256 * 256 * 4);
        assert_eq!(icon.rgba[3], 0, "the corner outside the tile is clear");
        let centre = (128 * 256 + 128) * 4;
        assert_eq!(icon.rgba[centre + 3], 255);
    }

    #[test]
    fn connecting_adds_the_file_or_says_why_not() {
        assert!(connect(&[], 3737).is_err());
        let folder = tempfile::tempdir().unwrap();
        let game = folder.path().to_owned();
        assert!(
            connect(std::slice::from_ref(&game), 3737).is_err(),
            "not a game folder"
        );
        std::fs::create_dir_all(game.join("game/dac/cfg")).unwrap();
        assert!(connect(std::slice::from_ref(&game), 3737).is_ok());
        assert_eq!(
            std::fs::read_dir(game.join("game/dac/cfg"))
                .unwrap()
                .count(),
            1
        );
    }
}
