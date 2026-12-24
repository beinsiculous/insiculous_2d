//! Draws crossing texture batches without a window and checks the HDR pixels.

use std::{error::Error, sync::Arc, time::Duration};

use glam::{Vec2, Vec4};
use renderer::{
    line_pipeline::LinePipeline,
    render_targets::{RenderTargets, HDR_FORMAT},
    sprite::RunBuilder, wgpu, Camera, CameraBinding, Sprite, SpriteBatch, SpritePipeline, TextureFilter, TextureLoadConfig,
    TextureManager,
};

const WIDTH: u32 = 3;
const HEIGHT: u32 = 3;
const ROW_BYTES: u32 = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
const PIXEL_BYTES: usize = 8;
const GREEN: [u16; 3] = [0, 0x3c00, 0];
const RED: [u16; 3] = [0x3c00, 0, 0];
const HALF_RED_OVER_GREEN: [u16; 3] = [0x3800, 0x3800, 0];

fn main() -> Result<(), Box<dyn Error>> {
    pollster::block_on(check_pixels())
}

async fn check_pixels() -> Result<(), Box<dyn Error>> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions::default())
        .await?;
    let (device, queue) = adapter
        .request_device(&wgpu::DeviceDescriptor::default())
        .await?;
    let mut textures = TextureManager::new(Arc::new(device.clone()), Arc::new(queue.clone()));
    let sheet = textures.load_texture_from_rgba(
        WIDTH,
        1,
        &[255, 0, 0, 0, 255, 0, 0, 64, 255, 0, 0, 255],
        TextureLoadConfig {
            sampler_config: TextureFilter::Nearest.into(),
            ..Default::default()
        },
    )?;
    let green = textures.create_solid_color(1, 1, [0, 255, 0, 255])?;
    let viewport = Vec2::new(WIDTH as f32, HEIGHT as f32);
    let strip = Sprite::new(sheet).with_scale(Vec2::new(viewport.x, 1.0));

    // The sheet's lowest strip is behind the green quad and its others are in
    // front of it, so a pass that drew a texture at a time would get one wrong.
    let mut sheet_batch = SpriteBatch::new(sheet);
    sheet_batch.add_instance(
        strip
            .clone()
            .with_color(Vec4::new(0.0, 0.0, 0.0, 1.0))
            .to_instance(),
    );
    sheet_batch.add_instance(
        strip
            .clone()
            .with_position(Vec2::Y)
            .with_depth(2.0)
            .to_instance(),
    );
    sheet_batch.add_instance(
        strip
            .clone()
            .with_depth(2.0)
            .with_alpha_cutoff(1.0)
            .with_color(Vec4::new(1.0, 1.0, 1.0, 0.5))
            .to_instance(),
    );
    sheet_batch.add_instance(
        strip
            .with_position(-Vec2::Y)
            .with_depth(2.0)
            .with_color(Vec4::new(1.0, 1.0, 1.0, 0.0))
            .to_instance(),
    );
    let mut green_batch = SpriteBatch::new(green);
    green_batch.add_instance(
        Sprite::new(green)
            .with_scale(viewport)
            .with_depth(1.0)
            .to_instance(),
    );
    let mut runs = RunBuilder::new();
    let batches: Vec<&SpriteBatch> = runs.build(&[&sheet_batch, &green_batch]).iter().collect();

    let targets = readback_targets(&device);
    let camera = CameraBinding::new(&device);
    let mut pipeline = SpritePipeline::new(&device, &camera, 4);
    camera.update(&queue, &Camera::new(Vec2::ZERO, viewport));
    pipeline.prepare_sprites(&queue, &batches);
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    LinePipeline::new(&device, &camera, 1).draw_behind(&mut encoder, &targets, 0, None, wgpu::Color::BLACK);
    pipeline.draw(&mut encoder, textures.textures(), &batches, &targets, None);

    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Sprite pixel readback"),
        size: u64::from(ROW_BYTES * HEIGHT),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        targets.hdr_color.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(ROW_BYTES),
                rows_per_image: Some(HEIGHT),
            },
        },
        targets.hdr_color.size(),
    );

    let submission = queue.submit([encoder.finish()]);
    let (completed, mapped) = std::sync::mpsc::channel();
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            let _ = completed.send(result);
        });
    let timeout = Duration::from_secs(10);
    device.poll(wgpu::PollType::Wait {
        submission_index: submission,
        timeout: Some(timeout),
    })?;
    mapped.recv_timeout(timeout)??;
    let readback = buffer.slice(..).get_mapped_range().expect("the readback buffer is mapped");
    let pixel = |column, row| {
        let offset = row * ROW_BYTES as usize + column * PIXEL_BYTES;
        std::array::from_fn(|channel| {
            let index = offset + channel * 2;
            u16::from_le_bytes([readback[index], readback[index + 1]])
        })
    };

    assert_eq!(
        pixel(0, 0),
        GREEN,
        "a clear texel must not hide the green quad"
    );
    assert_eq!(
        pixel(2, 0),
        RED,
        "an opaque texel must still occlude the green quad"
    );
    let [red, green, blue] = pixel(1, 0);
    assert!(
        red > 0 && red < RED[0] && green > 0 && green < GREEN[1] && blue == 0,
        "a translucent texel must blend over the farther quad, which is another texture's"
    );
    assert_eq!(
        pixel(1, 1),
        GREEN,
        "a positive texel below the cutoff must leave depth alone"
    );
    assert_eq!(
        pixel(2, 1),
        HALF_RED_OVER_GREEN,
        "a texel at the cutoff still fades with tint, and the farther quad shows through"
    );
    assert_eq!(
        pixel(2, 2),
        GREEN,
        "zero tint opacity must not hide the green quad"
    );
    println!("sprite depth readback: clean ({})", adapter.get_info().name);
    Ok(())
}

fn readback_targets(device: &wgpu::Device) -> RenderTargets {
    let mut targets = RenderTargets::new(device, WIDTH, HEIGHT);
    // Only this fixture copies the HDR attachment to the CPU.
    targets.hdr_color = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Readable HDR color"),
        size: targets.hdr_color.size(),
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: HDR_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    targets.hdr_view = targets
        .hdr_color
        .create_view(&wgpu::TextureViewDescriptor::default());
    targets
}
