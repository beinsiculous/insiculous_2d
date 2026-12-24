//! GPU sprite pipeline: instanced quad rendering into the HDR target.

use std::collections::HashMap;
use wgpu::{Device, Queue, RenderPipeline, BindGroupLayout, Buffer, CommandEncoder};
use wgpu::util::DeviceExt;

use crate::camera_binding::CameraBinding;
use crate::render_targets::{HDR_FORMAT, RenderTargets};
use crate::sprite::SpriteBatch;
use crate::sprite_data::{DynamicBuffer, SpriteInstance, SpriteVertex, TextureResource};
use crate::texture::TextureHandle;

/// Enhanced sprite pipeline with camera support and proper batching
pub struct SpritePipeline {
    /// The render pipeline
    pipeline: RenderPipeline,
    /// Vertex buffer for quad geometry
    vertex_buffer: Buffer,
    /// Instance buffer for sprite data (grows on demand)
    instance_buffer: DynamicBuffer<SpriteInstance>,
    /// Index buffer for quad geometry
    index_buffer: Buffer,
    /// Camera uniform binding
    camera: CameraBinding,
    /// Texture bind group layout
    texture_bind_group_layout: BindGroupLayout,
    /// Cached texture bind groups (keyed by TextureHandle)
    texture_bind_group_cache: HashMap<TextureHandle, wgpu::BindGroup>,
    /// Change detector + staging buffer: skips the instance upload when
    /// nothing on screen changed
    instance_cache: super::InstanceCache,
    /// Device reference for creating bind groups and growing buffers.
    /// A plain clone — wgpu's `Device` is internally reference-counted, so
    /// wrapping it in an `Arc` was a redundant refcount (and `Arc<Device>`
    /// trips clippy's `arc_with_non_send_sync` on wasm, where `Device` is
    /// not `Send`).
    device: Device,
}

fn texture_bind_group_layout(device: &Device) -> BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("Sprite Texture Bind Group Layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    })
}

fn quad_buffers(device: &Device) -> (Buffer, Buffer) {
    let vertices = [
        SpriteVertex::new(glam::Vec3::new(-0.5, 0.5, 0.0), glam::Vec2::new(0.0, 0.0), glam::Vec4::ONE),
        SpriteVertex::new(glam::Vec3::new(0.5, 0.5, 0.0), glam::Vec2::new(1.0, 0.0), glam::Vec4::ONE),
        SpriteVertex::new(glam::Vec3::new(0.5, -0.5, 0.0), glam::Vec2::new(1.0, 1.0), glam::Vec4::ONE),
        SpriteVertex::new(glam::Vec3::new(-0.5, -0.5, 0.0), glam::Vec2::new(0.0, 1.0), glam::Vec4::ONE),
    ];
    let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Sprite Vertex Buffer"),
        contents: bytemuck::cast_slice(&vertices),
        usage: wgpu::BufferUsages::VERTEX,
    });
    let indices: [u16; 6] = [0, 1, 2, 0, 2, 3];
    let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Sprite Index Buffer"),
        contents: bytemuck::cast_slice(&indices),
        usage: wgpu::BufferUsages::INDEX,
    });
    (vertex_buffer, index_buffer)
}

impl SpritePipeline {
    /// Create a new sprite pipeline targeting the HDR offscreen buffer
    /// (game sprites; the bloom composite tonemaps + encodes afterwards).
    ///
    /// `camera` must be [`Renderer::camera_binding`](crate::Renderer::camera_binding), the one the
    /// renderer uploads to each frame: a pipeline built on another draws nothing.
    ///
    /// `initial_sprite_capacity` sizes the instance buffer; it grows
    /// automatically if more sprites are submitted in a frame.
    pub fn new(device: &Device, camera: &CameraBinding, initial_sprite_capacity: usize) -> Self {
        Self::new_with_target(device, camera, initial_sprite_capacity, HDR_FORMAT, "fs_main")
    }

    /// Create a sprite pipeline for the post-tonemap UI pass:
    /// targets the swapchain format directly so authored UI colors display
    /// exactly, choosing the fragment entry point by whether the surface
    /// encodes sRGB in hardware.
    pub fn new_ui(
        device: &Device,
        camera: &CameraBinding,
        initial_sprite_capacity: usize,
        surface_format: wgpu::TextureFormat,
    ) -> Self {
        let entry = if surface_format.has_srgb_suffix() {
            "fs_ui_srgb_target"
        } else {
            "fs_ui_raw_target"
        };
        Self::new_with_target(device, camera, initial_sprite_capacity, surface_format, entry)
    }

    fn new_with_target(
        device: &Device,
        camera: &CameraBinding,
        initial_sprite_capacity: usize,
        target_format: wgpu::TextureFormat,
        fragment_entry: &str,
    ) -> Self {
        let texture_bind_group_layout = texture_bind_group_layout(device);

        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Sprite Pipeline Layout"),
            bind_group_layouts: &[Some(camera.layout()), Some(&texture_bind_group_layout)],
            ..Default::default()
        });

        let (vertex_buffer, index_buffer) = quad_buffers(device);
        let instance_buffer = DynamicBuffer::new(
            device,
            initial_sprite_capacity,
            wgpu::BufferUsages::VERTEX,
        );

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Sprite Shader"),
            source: wgpu::ShaderSource::Wgsl(std::borrow::Cow::Borrowed(include_str!("../shaders/sprite_instanced.wgsl"))),
        });

        let pipeline = crate::pipeline_builder::build_render_pipeline(
            device,
            &crate::pipeline_builder::PipelineSpec {
                label: "Sprite Pipeline",
                layout: &layout,
                shader: &shader,
                vertex_entry: "vs_main",
                fragment_entry,
                buffers: &[
                    Some(SpriteVertex::desc()),
                    Some(SpriteInstance::desc()),
                ],
                topology: wgpu::PrimitiveTopology::TriangleList,
                target: wgpu::ColorTargetState {
                    format: target_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                },
                depth: Some(crate::pipeline_builder::depth_state(true)),
            },
        );

        Self {
            pipeline,
            vertex_buffer,
            instance_buffer,
            index_buffer,
            camera: camera.clone(),
            texture_bind_group_layout,
            texture_bind_group_cache: HashMap::new(),
            instance_cache: super::InstanceCache::new(),
            device: device.clone(),
        }
    }

    /// Update texture bind group cache for new textures
    ///
    /// Call this when new textures are loaded to create and cache their bind groups.
    /// This avoids creating bind groups during the render loop.
    pub fn cache_texture_bind_groups(&mut self, texture_resources: &HashMap<TextureHandle, TextureResource>) {
        for (handle, resource) in texture_resources {
            self.cache_texture_bind_group(*handle, resource);
        }
    }

    /// Forget the bind group for an asset whose view has been replaced.
    pub fn evict_texture(&mut self, handle: TextureHandle) {
        self.texture_bind_group_cache.remove(&handle);
    }

    /// Cache the bind group for a single texture. No-op if already cached.
    ///
    /// Used per-frame for the renderer's built-in white texture
    /// ([`TextureHandle::WHITE`]), which lives outside the asset manager's
    /// texture map.
    pub fn cache_texture_bind_group(&mut self, handle: TextureHandle, resource: &TextureResource) {
        if self.texture_bind_group_cache.contains_key(&handle) {
            return;
        }

        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(&format!("Cached Texture Bind Group {:?}", handle)),
            layout: &self.texture_bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&resource.view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&resource.sampler),
                },
            ],
        });

        self.texture_bind_group_cache.insert(handle, bind_group);
        log::debug!("Cached bind group for texture {:?}", handle);
    }

    /// Draw sprites into the HDR target, over whatever was already drawn
    /// there.
    ///
    /// `targets` provides the HDR color view (Rgba16Float) and matching depth
    /// view; both are loaded, not cleared — the renderer's behind-sprites
    /// pass owns the frame's clear, and this pass reads its result.
    ///
    /// The camera uniform is uploaded separately via
    /// [`CameraBinding::update`] before this call; the caller is
    /// responsible for that.
    ///
    /// Uses cached bind groups for improved performance. Call
    /// [`cache_texture_bind_groups`](Self::cache_texture_bind_groups) before
    /// drawing if new textures have been loaded.
    pub fn draw(
        &mut self,
        encoder: &mut CommandEncoder,
        texture_resources: &HashMap<TextureHandle, TextureResource>,
        batches: &[&SpriteBatch],
        targets: &RenderTargets,
        viewport_scissor: Option<[u32; 4]>,
    ) {
        log::debug!("SPRITE DRAW: batches={}", batches.len());

        // Ensure all textures have cached bind groups
        self.cache_texture_bind_groups(texture_resources);

        // Warn about missing textures. The bind group cache is the source of
        // truth for drawability — it also covers the built-in white texture,
        // which isn't part of the asset manager's texture map.
        for batch in batches {
            if !batch.is_empty() && !self.texture_bind_group_cache.contains_key(&batch.texture_handle) {
                log::warn!(
                    "Missing texture: handle {:?} referenced by {} sprite(s) has no cached bind group. \
                     Sprites will not render. Ensure the texture is loaded via AssetManager.",
                    batch.texture_handle,
                    batch.len()
                );
            }
        }

        // Begin render pass: draw sprites with depth-test over the target the
        // behind-sprites pass cleared.
        let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Sprite Render Pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &targets.hdr_view,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &targets.depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });

        self.record_batches(
            &mut render_pass,
            batches,
            viewport_scissor,
            (targets.width(), targets.height()),
        );
    }

    /// Draw UI batches straight to the swapchain view (post-tonemap UI
    /// pass). The color target is loaded (composite output
    /// underneath survives); the depth buffer is cleared so UI depth
    /// bands order among themselves, ignoring game depth leftovers.
    ///
    /// Only valid on a pipeline built with [`SpritePipeline::new_ui`] —
    /// the target format must match the swapchain.
    pub fn draw_ui(
        &mut self,
        encoder: &mut CommandEncoder,
        texture_resources: &HashMap<TextureHandle, TextureResource>,
        batches: &[&SpriteBatch],
        color_view: &wgpu::TextureView,
        depth_view: &wgpu::TextureView,
        surface_size: (u32, u32),
    ) {
        if batches.iter().all(|b| b.is_empty()) {
            return;
        }
        self.cache_texture_bind_groups(texture_resources);

        let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("UI Render Pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: color_view,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });

        // No pass default: chrome must fill the window; only batches
        // carrying a clip rect get scissored.
        self.record_batches(&mut render_pass, batches, None, surface_size);
    }

    /// Bind buffers + camera and draw every batch — shared by the HDR
    /// sprite pass and the UI pass.
    ///
    /// `default_scissor` bounds batches that carry no clip of their own
    /// (the viewport scissor on the sprite pass; `None` on the UI pass);
    /// a batch's `clip` intersects with it. A batch whose effective scissor
    /// is empty is skipped entirely. Instance offsets still advance for
    /// skipped batches — the instance buffer was flattened over ALL batches.
    fn record_batches<'a>(
        &'a self,
        render_pass: &mut wgpu::RenderPass<'a>,
        batches: &[&SpriteBatch],
        default_scissor: Option<[u32; 4]>,
        surface_size: (u32, u32),
    ) {
        // Set pipeline
        render_pass.set_pipeline(&self.pipeline);

        // Set vertex buffers
        render_pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
        render_pass.set_vertex_buffer(1, self.instance_buffer.slice());

        // Use cached camera bind group (set 0)
        self.camera.bind(render_pass, 0);

        // A fresh render pass starts with a full-attachment scissor; only
        // emit set_scissor_rect when the effective rect changes.
        let mut current_scissor = (0, 0, surface_size.0, surface_size.1);

        // Draw each batch
        let mut instance_offset = 0u32;
        for batch in batches {
            if batch.is_empty() {
                continue;
            }
            let instance_count = batch.len() as u32;

            // Get cached texture bind group or skip the batch
            let texture_bind_group = if let Some(cached) = self.texture_bind_group_cache.get(&batch.texture_handle) {
                cached
            } else {
                // This should not happen since we called cache_texture_bind_groups above
                log::warn!("No cached bind group for texture handle {:?}, sprite may not render correctly", batch.texture_handle);
                instance_offset += instance_count;
                continue;
            };

            // Empty effective scissor (hidden scene panel, clip outside the
            // surface) = nothing of this batch is visible.
            let Some(scissor) = crate::scissor::batch_scissor(batch.clip, default_scissor, surface_size)
            else {
                instance_offset += instance_count;
                continue;
            };
            if scissor != current_scissor {
                render_pass.set_scissor_rect(scissor.0, scissor.1, scissor.2, scissor.3);
                current_scissor = scissor;
            }

            // Set texture bind group (set 1)
            render_pass.set_bind_group(1, texture_bind_group, &[]);

            // Draw indexed triangles with instancing
            // 6 indices per quad (2 triangles), draw instances from instance_offset to instance_offset + instance_count
            render_pass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint16);
            render_pass.draw_indexed(0..6, 0, instance_offset..(instance_offset + instance_count));

            // Update offset for next batch
            instance_offset += instance_count;
        }
    }

    /// Prepare sprite data for rendering by updating the instance buffer.
    ///
    /// The upload happens only when the flattened instances or batch layout
    /// actually changed since the last upload — a static scene
    /// re-renders from the buffer already on the GPU.
    pub fn prepare_sprites(&mut self, queue: &Queue, batches: &[&SpriteBatch]) {
        if self.instance_cache.stage(batches) {
            let staged = self.instance_cache.staged();
            if !staged.is_empty() {
                log::debug!("Uploading {} sprite instances to GPU", staged.len());
                self.instance_buffer.update(&self.device, queue, staged);
            }
        }
    }
}
