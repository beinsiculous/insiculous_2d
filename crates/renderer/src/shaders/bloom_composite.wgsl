// Final composite: HDR + blurred bloom -> swapchain.
//
// Preserves authored [0, 1] linear palette colors 1:1 while smoothly
// compressing HDR highlights above 1.0 toward white so emissive glow
// survives without dimming 1x palette art.
// CPU reference twin: `crates/renderer/src/tonemap.rs`.
//
// On an sRGB swapchain (native) the GPU performs the linear -> sRGB
// encoding automatically and inv_gamma is 1.0. WebGPU canvases expose no
// sRGB formats, so there inv_gamma is < 1.0 and exact IEC linear -> sRGB
// encoding runs here — matching the post-tonemap UI pass.

struct CompositeParams {
    threshold: f32,    // unused here, kept for layout parity
    knee: f32,         // unused
    // Bloom contribution multiplier. 0 disables bloom entirely.
    intensity: f32,
    // 1.0 for an sRGB target; < 1.0 triggers exact IEC linear -> sRGB encoding.
    inv_gamma: f32,
}

@group(0) @binding(0)
var<uniform> params: CompositeParams;
@group(0) @binding(1)
var hdr_texture: texture_2d<f32>;
@group(0) @binding(2)
var bloom_texture: texture_2d<f32>;
@group(0) @binding(3)
var linear_sampler: sampler;

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) vertex_index: u32) -> VertexOutput {
    var out: VertexOutput;
    let x = f32((vertex_index << 1u) & 2u);
    let y = f32(vertex_index & 2u);
    out.clip_position = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    out.uv = vec2<f32>(x, y);
    return out;
}

// Roll-off constant above the 1.0 knee (matches `TONEMAP_SHOULDER_ROLLOFF` in
// `crates/renderer/src/tonemap.rs` and `glow_factor = 1 + 4 * emissive`).
const TONEMAP_SHOULDER_ROLLOFF: f32 = 4.0;

// Identity inside [0, 1] so authored palette colors round-trip without dimming;
// above 1.0, excess energy spills monotonically toward white across all channels.
fn tonemap(color: vec3<f32>) -> vec3<f32> {
    let clamped = max(color, vec3<f32>(0.0));
    let base = min(clamped, vec3<f32>(1.0));
    let excess = max(clamped - vec3<f32>(1.0), vec3<f32>(0.0));
    let energy = excess.r + excess.g + excess.b;
    let spill = energy / (TONEMAP_SHOULDER_ROLLOFF + energy);
    return mix(base, vec3<f32>(1.0), spill);
}

fn linear_to_srgb(color: vec3<f32>) -> vec3<f32> {
    let clamped = clamp(color, vec3<f32>(0.0), vec3<f32>(1.0));
    let near_black = clamped * 12.92;
    let curve = 1.055 * pow(clamped, vec3<f32>(1.0 / 2.4)) - vec3<f32>(0.055);
    return select(curve, near_black, clamped <= vec3<f32>(0.0031308));
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let scene = textureSample(hdr_texture, linear_sampler, in.uv).rgb;
    let bloom = textureSample(bloom_texture, linear_sampler, in.uv).rgb;
    let combined = scene + bloom * params.intensity;
    let mapped = tonemap(combined);
    let encoded = select(mapped, linear_to_srgb(mapped), params.inv_gamma < 0.999);
    return vec4<f32>(encoded, 1.0);
}
