// out[r, c] = dot(a[r], b[c]) for rows of length k.
struct Size { rows: u32, cols: u32, k: u32, pad: u32 }
@group(0) @binding(0) var<uniform> size: Size;
@group(0) @binding(1) var<storage, read> a: array<f32>;
@group(0) @binding(2) var<storage, read> b: array<f32>;
@group(0) @binding(3) var<storage, read_write> out: array<f32>;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= size.cols || id.y >= size.rows) { return; }
    var sum = 0.0;
    for (var i = 0u; i < size.k; i++) {
        sum += a[id.y * size.k + i] * b[id.x * size.k + i];
    }
    out[id.y * size.cols + id.x] = sum;
}
