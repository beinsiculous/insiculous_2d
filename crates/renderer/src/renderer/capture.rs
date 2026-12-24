//! Copy only the requested swapchain frame. Never substitute a later frame after a skipped present.

use super::Renderer;
use std::sync::mpsc;
use wgpu::{Buffer, BufferUsages, CommandEncoder, Texture, TextureFormat, TextureUsages};

/// A mapped, padded surface. Consume it on a worker, outside the render loop.
pub struct CapturedFrame {
    buffer: Buffer,
    width: u32,
    height: u32,
    stride: usize,
    blue_first: bool,
}

impl CapturedFrame {
    /// Strip GPU alignment padding, normalize channel order and discard surface alpha.
    pub fn into_image(self) -> Option<image::RgbaImage> {
        let mapped = self.buffer.slice(..).get_mapped_range().ok()?;
        let pixels = unpack(&mapped, self.width as usize, self.stride, self.blue_first);
        image::RgbaImage::from_raw(self.width, self.height, pixels)
    }
}

fn unpack(mapped: &[u8], width: usize, stride: usize, blue_first: bool) -> Vec<u8> {
    let mut output = Vec::with_capacity(mapped.len());
    for row in mapped.chunks_exact(stride) {
        output.extend_from_slice(&row[..width * 4]);
    }
    for pixel in output.as_chunks_mut::<4>().0 {
        if blue_first {
            pixel.swap(0, 2);
        }
        pixel[3] = 255;
    }
    output
}

impl Renderer {
    /// Request a single frame. A dropped sender means the frame was skipped or mapping failed.
    pub fn capture_next_frame(&mut self) -> Option<mpsc::Receiver<CapturedFrame>> {
        let config = &self.config;
        if !config.usage.contains(TextureUsages::COPY_SRC)
            || !matches!(
                config.format,
                TextureFormat::Bgra8UnormSrgb
                    | TextureFormat::Bgra8Unorm
                    | TextureFormat::Rgba8UnormSrgb
                    | TextureFormat::Rgba8Unorm
            )
            || self.capture.is_some()
        {
            return None;
        }
        let (sender, receiver) = mpsc::channel();
        self.capture = Some(sender);
        Some(receiver)
    }

    pub(super) fn copy_frame(
        &self,
        encoder: &mut CommandEncoder,
        texture: &Texture,
        sender: mpsc::Sender<CapturedFrame>,
    ) {
        let size = texture.size();
        let stride = (size.width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let bytes = u64::from(stride) * u64::from(size.height);
        if bytes > (64 << 20) || bytes > self.device.limits().max_buffer_size {
            return;
        }
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Frame capture"),
            size: bytes,
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride),
                    rows_per_image: None,
                },
            },
            size,
        );
        let frame = CapturedFrame {
            buffer: buffer.clone(),
            width: size.width,
            height: size.height,
            stride: stride as usize,
            blue_first: matches!(
                texture.format(),
                TextureFormat::Bgra8UnormSrgb | TextureFormat::Bgra8Unorm
            ),
        };
        encoder.map_buffer_on_submit(&buffer, wgpu::MapMode::Read, .., move |result| {
            if result.is_ok() {
                let _ = sender.send(frame);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retiring_a_preview_drops_every_clip_without_disturbing_other_textures() {
        use crate::{sprite::SpriteBatcher, Sprite, TextureHandle};
        let mut batches = SpriteBatcher::new();
        batches.add_sprite(&Sprite::new(TextureHandle::WHITE));
        for id in 1..100 {
            let texture = TextureHandle { id };
            for clip in [None, Some([1, 2, 3, 4])] {
                batches.set_clip(clip);
                batches.add_sprite(&Sprite::new(texture));
            }
            batches.clear();
            batches.forget_preview(texture);
        }
        assert_eq!(batches.batches().len(), 1);
        assert!(batches.batch_for(TextureHandle::WHITE).is_some());
    }

    #[test]
    fn strips_padding_and_normalizes_both_supported_orders() {
        let rows = [1, 2, 3, 4, 0, 0, 0, 0, 5, 6, 7, 8, 0, 0, 0, 0];
        assert_eq!(unpack(&rows, 1, 8, true), [3, 2, 1, 255, 7, 6, 5, 255]);
        assert_eq!(unpack(&rows, 1, 8, false), [1, 2, 3, 255, 5, 6, 7, 255]);
    }
}
