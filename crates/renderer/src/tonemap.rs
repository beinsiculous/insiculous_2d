//! CPU reference twin for `shaders/bloom_composite.wgsl`'s shoulder tonemap
//! and IEC 61966-2-1 sRGB encoding.
//!
//! Authored `[0, 1]` linear palette colors pass through untouched (0% dimming),
//! while HDR emissives above `1.0` roll smoothly toward white so neon bloom
//! keeps its incandescent core. Parity with the WGSL shader is checked in the
//! unit tests below.

use glam::Vec3;

/// Roll-off constant above the `1.0` knee. Matches `TONEMAP_SHOULDER_ROLLOFF`
/// in `shaders/bloom_composite.wgsl` and `glow_factor = 1.0 + 4.0 * emissive`
/// in `shaders/sprite_instanced.wgsl`.
pub const TONEMAP_SHOULDER_ROLLOFF: f32 = 4.0;

/// Shoulder tonemap: identity inside `[0.0, 1.0]^3`, channel-monotonic
/// excess-energy spill toward white for HDR values above `1.0`.
///
/// Preserving SDR white `(1.0, 1.0, 1.0)` 1:1 while remaining monotonic
/// intentionally saturates achromatic HDR whites (all channels `>= 1.0`) to
/// `(1.0, 1.0, 1.0)`; interior highlight differentiation on pure-white
/// emissives relies on bloom halos or tinted hue rather than dimming SDR white.
pub fn tonemap(color: Vec3) -> Vec3 {
    let clamped = color.max(Vec3::ZERO);
    let base = clamped.min(Vec3::ONE);
    let excess = (clamped - Vec3::ONE).max(Vec3::ZERO);
    let energy = excess.x + excess.y + excess.z;
    let spill = energy / (TONEMAP_SHOULDER_ROLLOFF + energy);
    base.lerp(Vec3::ONE, spill)
}

/// Exact IEC 61966-2-1 sRGB-to-linear decode (matches GPU `Rgba8UnormSrgb`
/// texture sampling and `srgb_to_linear` in `shaders/sprite_instanced.wgsl`).
pub fn srgb_to_linear(color: Vec3) -> Vec3 {
    Vec3::new(
        srgb_channel_to_linear(color.x),
        srgb_channel_to_linear(color.y),
        srgb_channel_to_linear(color.z),
    )
}

/// Exact IEC 61966-2-1 linear-to-sRGB encode (matches `linear_to_srgb` in
/// `shaders/bloom_composite.wgsl` and `shaders/sprite_instanced.wgsl`).
pub fn linear_to_srgb(color: Vec3) -> Vec3 {
    Vec3::new(
        linear_channel_to_srgb(color.x),
        linear_channel_to_srgb(color.y),
        linear_channel_to_srgb(color.z),
    )
}

fn srgb_channel_to_linear(channel: f32) -> f32 {
    let clamped = channel.clamp(0.0, 1.0);
    if clamped <= 0.04045 {
        clamped / 12.92
    } else {
        ((clamped + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_channel_to_srgb(channel: f32) -> f32 {
    let clamped = channel.clamp(0.0, 1.0);
    if clamped <= 0.0031308 {
        clamped * 12.92
    } else {
        1.055 * clamped.powf(1.0 / 2.4) - 0.055
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u8_rgb_to_vec3(rgb: [u8; 3]) -> Vec3 {
        Vec3::new(rgb[0] as f32 / 255.0, rgb[1] as f32 / 255.0, rgb[2] as f32 / 255.0)
    }

    fn vec3_to_u8_rgb(color: Vec3) -> [u8; 3] {
        [
            (color.x.clamp(0.0, 1.0) * 255.0).round() as u8,
            (color.y.clamp(0.0, 1.0) * 255.0).round() as u8,
            (color.z.clamp(0.0, 1.0) * 255.0).round() as u8,
        ]
    }

    #[test]
    fn wgsl_composite_shader_matches_rolloff_constant() {
        let shader = include_str!("shaders/bloom_composite.wgsl");
        let expected = format!("const TONEMAP_SHOULDER_ROLLOFF: f32 = {:.1};", TONEMAP_SHOULDER_ROLLOFF);
        assert!(
            shader.contains(&expected),
            "bloom_composite.wgsl must declare `{expected}` to match tonemap.rs"
        );
    }

    #[test]
    fn every_authored_eight_bit_srgb_color_round_trips_identically() {
        for byte in 0u8..=255 {
            let input = u8_rgb_to_vec3([byte, byte, byte]);
            let linear = srgb_to_linear(input);
            let mapped = tonemap(linear);
            let encoded = linear_to_srgb(mapped);
            assert_eq!(
                vec3_to_u8_rgb(encoded),
                [byte, byte, byte],
                "authored sRGB byte {byte} must not dim through the tonemap"
            );
        }

        // Exact Deion palette samples measured in the original dimming bug:
        // Bratdog kitchen floor, Frank's sausage, Food Pyramid counter, branding dark.
        for sample in [
            [0xF5, 0xF2, 0xFA],
            [0xD3, 0x3F, 0x4C],
            [0x8C, 0x86, 0xA0],
            [0x14, 0x10, 0x1F],
        ] {
            let linear = srgb_to_linear(u8_rgb_to_vec3(sample));
            let output = vec3_to_u8_rgb(linear_to_srgb(tonemap(linear)));
            assert_eq!(output, sample, "palette swatch {sample:#04X?} must round-trip exact");
        }
    }

    #[test]
    fn hdr_emissives_compress_smoothly_and_monotonically_above_one() {
        let base = Vec3::new(0.0, 0.6, 1.0);
        let at_knee = tonemap(base);
        let just_above = tonemap(base * 1.0001);
        assert!(
            at_knee.distance(just_above) < 1e-3,
            "tonemap must be continuous across the 1.0 knee: {at_knee:?} vs {just_above:?}"
        );

        let mut previous = at_knee;
        for multiplier in [1.5_f32, 3.0, 5.0, 9.0, 25.0, 200.0] {
            let mapped = tonemap(base * multiplier);
            assert!(mapped.x.is_finite() && mapped.y.is_finite() && mapped.z.is_finite());
            assert!(mapped.min_element() >= 0.0 && mapped.max_element() <= 1.0);
            assert!(
                mapped.x >= previous.x && mapped.y >= previous.y && mapped.z >= previous.z,
                "channels must rise monotonically with HDR intensity at {multiplier}x"
            );
            assert!(
                mapped.z >= mapped.y && mapped.y >= mapped.x,
                "hue ordering must be preserved at {multiplier}x: {mapped:?}"
            );
            previous = mapped;
        }
        assert!(previous.x > 0.95 && previous.y > 0.98 && previous.z == 1.0);
    }

    #[test]
    fn additive_colored_bloom_never_darkens_underlying_channels_or_luminance() {
        let luminance = |color: Vec3| 0.2126 * color.x + 0.7152 * color.y + 0.0722 * color.z;

        let background = Vec3::new(1.0, 0.8, 0.0);
        let red_bloom = Vec3::new(1.0, 0.0, 0.0);
        let unbloomed = tonemap(background);
        let bloomed = tonemap(background + red_bloom);
        assert!(bloomed.y >= unbloomed.y, "green must not drop: {unbloomed:?} -> {bloomed:?}");
        assert!(
            luminance(bloomed) >= luminance(unbloomed),
            "luminance must not drop: {unbloomed:?} -> {bloomed:?}"
        );

        let backgrounds = [
            Vec3::new(1.0, 0.8, 0.0),
            Vec3::new(0.2, 0.9, 0.7),
            Vec3::new(0.95, 0.95, 0.95),
        ];
        let blooms = [
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 2.5, 0.0),
            Vec3::new(0.5, 0.0, 3.0),
            Vec3::new(4.0, 2.0, 1.0),
        ];
        for scene in backgrounds {
            let before = tonemap(scene);
            for delta in blooms {
                let after = tonemap(scene + delta);
                assert!(after.x >= before.x - 1e-6, "red dropped: {scene:?} + {delta:?}");
                assert!(after.y >= before.y - 1e-6, "green dropped: {scene:?} + {delta:?}");
                assert!(after.z >= before.z - 1e-6, "blue dropped: {scene:?} + {delta:?}");
                assert!(
                    luminance(after) >= luminance(before) - 1e-6,
                    "luminance dropped: {scene:?} + {delta:?}"
                );
            }
        }
    }

    #[test]
    fn negative_channels_clamp_cleanly_to_zero() {
        assert_eq!(tonemap(Vec3::new(-0.5, 0.25, -2.0)), Vec3::new(0.0, 0.25, 0.0));
        let mapped = tonemap(Vec3::new(-1.0, 2.0, 0.0));
        assert!(mapped.x.is_finite() && mapped.y.is_finite() && mapped.z.is_finite());
        assert_eq!(mapped.y, 1.0);
    }

    #[test]
    fn achromatic_hdr_white_saturates_to_preserve_exact_sdr_white() {
        // Because exact 1:1 SDR white preservation is fixed at (1, 1, 1),
        // channel-monotonic compression cannot map achromatic HDR whites to
        // distinct values above 1.0 without dimming SDR white.
        for intensity in [1.0_f32, 2.0, 5.0, 20.0] {
            assert_eq!(tonemap(Vec3::splat(intensity)), Vec3::ONE);
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn bloom_composite_gpu_pass_round_trips_authored_colors_and_compresses_hdr() {
        use crate::bloom::{BloomConfig, BloomPipeline, SwapchainTarget};
        use crate::render_targets::RenderTargets;

        let instance = wgpu::Instance::default();
        let Ok(adapter) = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: None,
            force_fallback_adapter: false,
            ..Default::default()
        }))
        .or_else(|_| {
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: None,
                force_fallback_adapter: true,
                ..Default::default()
            }))
        }) else {
            return;
        };
        let Ok((device, queue)) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
        else {
            return;
        };

        let run_case = |format: wgpu::TextureFormat, is_srgb: bool, hdr: Vec3, config: BloomConfig| -> [u8; 3] {
            let targets = RenderTargets::new(&device, 4, 4);
            let mut pipeline = BloomPipeline::new(&device, format);
            let output = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("tonemap test output"),
                size: wgpu::Extent3d { width: 4, height: 4, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            let output_view = output.create_view(&wgpu::TextureViewDescriptor::default());
            let staging = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("tonemap test readback"),
                size: 256,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });

            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            {
                let _seed = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("seed hdr"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &targets.hdr_view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color {
                                r: f64::from(hdr.x),
                                g: f64::from(hdr.y),
                                b: f64::from(hdr.z),
                                a: 1.0,
                            }),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    occlusion_query_set: None,
                    timestamp_writes: None,
                    multiview_mask: None,
                });
            }
            pipeline.run(
                &device,
                &queue,
                &mut encoder,
                &targets,
                SwapchainTarget { view: &output_view, is_srgb, composite_scissor: None },
                &config,
            );
            encoder.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo {
                    texture: &output,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::TexelCopyBufferInfo {
                    buffer: &staging,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(256),
                        rows_per_image: Some(1),
                    },
                },
                wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            );
            queue.submit(Some(encoder.finish()));

            let slice = staging.slice(..4);
            let (tx, rx) = std::sync::mpsc::channel();
            slice.map_async(wgpu::MapMode::Read, move |result| {
                let _ = tx.send(result);
            });
            let _ = device.poll(wgpu::PollType::wait_indefinitely());
            rx.recv().expect("map callback").expect("map succeeded");
            let data = slice.get_mapped_range().expect("mapped range");
            let pixel = [data[0], data[1], data[2]];
            drop(data);
            staging.unmap();
            pixel
        };

        let default_config = BloomConfig::default();
        let disabled_config = BloomConfig { enabled: false, ..BloomConfig::default() };

        for (format, is_srgb) in [
            (wgpu::TextureFormat::Rgba8UnormSrgb, true),
            (wgpu::TextureFormat::Rgba8Unorm, false),
        ] {
            for sample in [
                [0xF5, 0xF2, 0xFA],
                [0xD3, 0x3F, 0x4C],
                [0x8C, 0x86, 0xA0],
                [0x14, 0x10, 0x1F],
                [0xFF, 0xFF, 0xFF],
            ] {
                let linear = srgb_to_linear(u8_rgb_to_vec3(sample));
                let actual = run_case(format, is_srgb, linear, default_config);
                for channel in 0..3 {
                    assert!(
                        actual[channel].abs_diff(sample[channel]) <= 1,
                        "{format:?} default bloom swatch {sample:#04X?} drifted to {actual:#04X?}"
                    );
                }
            }

            let hdr = Vec3::new(0.0, 4.2, 7.0);
            let actual_hdr_disabled = run_case(format, is_srgb, hdr, disabled_config);
            let expected_hdr = vec3_to_u8_rgb(linear_to_srgb(tonemap(hdr)));
            for channel in 0..3 {
                assert!(
                    actual_hdr_disabled[channel].abs_diff(expected_hdr[channel]) <= 1,
                    "{format:?} HDR (bloom off) {hdr:?}: expected {expected_hdr:?}, got {actual_hdr_disabled:?}"
                );
            }

            let actual_hdr_default = run_case(format, is_srgb, hdr, default_config);
            for channel in 0..3 {
                assert!(
                    actual_hdr_default[channel] >= actual_hdr_disabled[channel],
                    "{format:?} HDR (default bloom) channel {channel} darkened: {actual_hdr_disabled:?} -> {actual_hdr_default:?}"
                );
            }
            assert!(
                actual_hdr_default.iter().zip(actual_hdr_disabled).any(|(&with_bloom, without)| with_bloom > without),
                "{format:?} HDR emissive must still brighten under default bloom: {actual_hdr_disabled:?} -> {actual_hdr_default:?}"
            );

            // Low-luminance saturated emissive (luminance 0.8504 < 1.0, peak 4.0)
            // must still extract bloom under default peak-channel thresholding.
            let pure_red_emissive = Vec3::new(4.0, 0.0, 0.0);
            let actual_red_disabled = run_case(format, is_srgb, pure_red_emissive, disabled_config);
            let actual_red_default = run_case(format, is_srgb, pure_red_emissive, default_config);
            assert!(
                actual_red_default[1] > actual_red_disabled[1] + 10
                    && actual_red_default[2] > actual_red_disabled[2] + 10,
                "{format:?} pure-red emissive must bloom under peak-channel extract: {actual_red_disabled:?} -> {actual_red_default:?}"
            );
        }
    }
}
