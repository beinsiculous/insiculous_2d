// Bright-pass: samples the HDR target, keeps pixels whose peak RGB channel
// exceeds a threshold, and downsamples to the half-resolution bloom buffer in
// one go.

struct BloomParams {
    // Peak-channel threshold (`max(r, g, b)`). Pixels at or below this are
    // zeroed out.
    threshold: f32,
    // Soft knee spanning [threshold, threshold + 2 * knee] so non-emissive
    // [0, 1]^3 palette art contributes zero bloom at threshold = 1.0 while
    // saturated emissives above threshold ramp in smoothly regardless of hue.
    knee: f32,
    // Unused composite-side knobs; padded so the struct matches the layout
    // used by every pass.
    intensity: f32,
    _padding: f32,
}

@group(0) @binding(0)
var<uniform> params: BloomParams;
@group(0) @binding(1)
var source_texture: texture_2d<f32>;
@group(0) @binding(2)
var source_sampler: sampler;

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

// Full-screen triangle covering NDC — no vertex buffer needed.
@vertex
fn vs_main(@builtin(vertex_index) vertex_index: u32) -> VertexOutput {
    var out: VertexOutput;
    let x = f32((vertex_index << 1u) & 2u);
    let y = f32(vertex_index & 2u);
    out.clip_position = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    out.uv = vec2<f32>(x, y);
    return out;
}

fn peak_channel(color: vec3<f32>) -> f32 {
    return max(color.r, max(color.g, color.b));
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let color = max(textureSample(source_texture, source_sampler, in.uv).rgb, vec3<f32>(0.0));
    let brightness = peak_channel(color);

    // Soft knee spanning [threshold, threshold + 2 * knee] so non-emissive
    // [0, 1]^3 palette art contributes zero bloom at threshold = 1.0 while
    // emissives above threshold ramp in with C1 continuity regardless of hue.
    let knee = max(params.knee, 0.0001);
    let soft = clamp(brightness - params.threshold, 0.0, 2.0 * knee);
    let soft_curve = soft * soft / (4.0 * knee);
    let excess = max(brightness - params.threshold - knee, soft_curve);
    let contribution = excess / max(brightness, 0.0001);

    return vec4<f32>(color * contribution, 1.0);
}
