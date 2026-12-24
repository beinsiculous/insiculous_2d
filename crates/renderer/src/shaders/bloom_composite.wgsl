// Final composite: HDR + blurred bloom -> swapchain.
//
// On an sRGB swapchain (native) the GPU performs the linear -> sRGB
// encoding automatically and inv_gamma is 1.0. WebGPU canvases expose no
// sRGB formats, so there inv_gamma is 1/2.2 and the encoding happens here —
// otherwise the web build renders visibly darker than native.

struct CompositeParams {
    threshold: f32,    // unused here, kept for layout parity
    knee: f32,         // unused
    // Bloom contribution multiplier. 0 disables bloom entirely.
    intensity: f32,
    // 1.0 for an sRGB target; 1.0/2.2 to gamma-encode for non-sRGB targets.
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

// Reinhard tonemap — simple and stable. Doesn't crush highlights as hard
// as ACES, which is what we want for a neon Geometry-Wars look.
fn tonemap(color: vec3<f32>) -> vec3<f32> {
    return color / (vec3<f32>(1.0) + color);
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let scene = textureSample(hdr_texture, linear_sampler, in.uv).rgb;
    let bloom = textureSample(bloom_texture, linear_sampler, in.uv).rgb;
    let combined = scene + bloom * params.intensity;
    let mapped = tonemap(combined);
    let encoded = pow(mapped, vec3<f32>(params.inv_gamma));
    return vec4<f32>(encoded, 1.0);
}
