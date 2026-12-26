# Renderer Crate — Agent Context

You are working in the rendering crate. WGPU 31 backend with instanced sprite rendering, HDR + bloom post-processing.

## Architecture
```
Renderer (WGPU device, queue, surface, RendererConfig{vsync})
├── RenderTargets (HDR color + depth + bloom ping/pong, rebuilt on resize)
├── SpritePipeline (instanced quads -> HDR target)
│   ├── Vertex/index buffers (quad geometry)
│   ├── Instance buffer (DynamicBuffer — grows on demand, never panics)
│   ├── InstanceCache — skips the instance upload when nothing changed (GPP-15)
│   ├── CameraBinding (buffer + bind-group layout + bind group)
│   └── Texture bind groups (cached per handle; TextureHandle::WHITE = built-in 1x1 white)
├── LinePipeline (line-list geometry -> HDR target, e.g. spring-mass grid)
└── BloomPipeline (extract -> H/V blur ping-pong -> composite to swapchain)
    └── Bind groups cached per target size; per-direction blur uniform buffers
```

## Rendering Flow (one frame)
1. Sprites + lines draw into the HDR target (Rgba16Float) with depth
2. Bloom extracts bright pixels (half-res), blurs H+V × iterations, composites to the sRGB swapchain
3. Camera uniforms uploaded once per pipeline per frame via `CameraBinding`

## File Map
- `renderer.rs` — WGPU lifecycle and frame orchestration; fail-stop on device loss, resize dedup with forced reconfigure on zero-size recovery, and `set_viewport_scissor`.
- `camera_binding.rs` — `CameraBinding`: unified camera uniform buffer, bind group layout, and bind group shared across SpritePipeline and LinePipeline.
- `scissor.rs` — scissor math: `quantize_rect` (outward rounding), `clamp_scissor` (None = empty/skip draw), and `batch_scissor` (clip ∩ pass default).
- `device_status.rs` — `DeviceLossLatch` (one-way fail-stop latch polled before queue/surface work) and pure `resize_action` guard.
- `unfinished_frames.rs` — `UnfinishedFrames`: on the web, leaves out a frame's picture while the GPU has two unfinished; the game, its commands and its saves still run.
- `sprite/batch.rs` — `SpriteBatch` and `SpriteBatcher`: CPU-side grouping keyed by (texture, clip); `set_clip` cursor drives per-batch GPU scissoring.
- `sprite/runs.rs` — `RunBuilder`: the draw order of the game pass and of the UI pass, one builder each. Every instance back to front by depth, each joining the latest run of its texture and clip unless a run drawn after it overlaps it on screen; instances at one depth keep the order the batches were given in. Persistent buffers, so a steady frame allocates nothing.
- `sprite_data.rs` — GPU data structures (`SpriteVertex`, `SpriteInstance` with SDF shape parameters, `DynamicBuffer` with power-of-two growth). `SpriteInstance` also carries a CPU-only snap anchor: tiled patches share their parent origin so snapping translates the whole assembly together, including after rotation and depth sorting; the vertex stride includes this metadata but shader attributes do not read it.
- `texture.rs` — `TextureManager`, `TextureHandle` (with reserved `WHITE`), and `SamplerConfig`. The GPU is optional inside the manager: `TextureManager::headless()` (behind the `test-support` feature, which `engine_core/test-support` turns on) decodes, validates and issues handles as on a device but uploads nothing, so `get_texture` is `None` while `has_texture`, `texture_size`, `same_size_and_filters`, `texture_handles`, `texture_count` and `remove_texture` answer from the issued handles exactly as on a device (`remove_texture` returns whether the handle was live; the resource is dropped, never handed back); its size limit is wgpu's default 8192, not an adapter's.
- `texture_filter.rs` — `TextureFilter`: Linear/Nearest mapping to `SamplerConfig`.
- `bloom.rs` — Bloom passes; composite encodes gamma via `BloomParams.inv_gamma` on non-sRGB swapchains (WebGPU canvases).
- `window.rs` — `insert_canvas_into_dom` (wasm): swaps canvas in place of `#game-canvas` or appends to body (winit does not insert canvas into DOM).

## Pitfalls and their guard tests
| Pitfall | Guard Test |
|---|---|
| Android destroys the window's surface while the application is away; the device and its textures live on, so `release_surface` drops the surface alone, frames are skipped, and `attach_surface` configures the new one whatever its size. Pipelines are built for one surface format, so another format is refused | — none (the emulator run in `docs/MOBILE.md`) |
| Float sorts in `SpriteBatch` must use `total_cmp`, never `partial_cmp().unwrap()` | `src/sprite/batch.rs test_sort_by_depth_orders_ascending_with_nan_last` |
| A texture batch ordered by its lowest depth draws its front instances ahead of farther ones in another texture, and a translucent one then writes depth and hides them; both passes order by instance through `RunBuilder` instead. Fragments with zero alpha or texture alpha below the sprite cutoff discard before writing depth | `src/sprite/runs.rs test_runs_draw_a_translucent_sprite_after_the_other_textures_sprite_behind_it`, `src/sprite/runs.rs test_runs_draw_a_glyph_over_the_panel_it_sits_on_after_the_panel`, `cargo run -p renderer --example alpha_cutoff_readback` (offscreen adapter required) |
| A browser takes every submission however far behind the GPU is, so the web loop must bound its own queue, and must ask before the frame's buffer writes | `src/unfinished_frames.rs test_a_slow_gpu_never_has_more_than_the_limit_queued` |
| `DeviceLossLatch` is one-way: marking loss is idempotent and never resets | `src/device_status.rs test_device_loss_latch_is_one_way_and_shared_by_clones` |
| Instance cache invalidation: identical bytes with different batch boundaries must still re-upload | `src/sprite/instance_cache.rs test_same_bytes_with_different_batch_boundaries_still_upload` |
| Scissor clamping: overhang on resize race trims to live surface to satisfy `scissor ⊆ attachment` | `src/scissor.rs test_clamp_trims_to_the_live_surface_and_empties_to_none` |
| Empty scissor intersection result must skip the draw call | `src/scissor.rs test_batch_scissor_intersects_clip_with_default_and_skips_empty` |
| `TextureHandle::WHITE` is reserved (default is `WHITE` and manager allocates from 1 so no loaded texture collides) | `src/texture.rs test_default_handle_is_the_reserved_white_texture` |
| `SpriteVertex` and `SpriteInstance` attributes must match shader locations | `src/sprite_data.rs test_sprite_attributes_match_shader_locations` |
| `DynamicBuffer` grows to next power of two and never shrinks | `src/sprite_data.rs test_dynamic_buffer_grown_capacity` |
| `queue.write_buffer` flushes at `submit()`, not encode time: rewriting one uniform between passes in a single submit makes every pass read the last write | — none |
| Cross-batch draw order must not follow hash iteration, or two sprites at one depth swap from run to run: `SpriteBatcher` keeps its batches ordered by texture and clip, and runs keep the order given at one depth | `src/sprite/batch.rs test_batches_come_in_one_order_whatever_order_their_sprites_were_added`, `src/sprite/runs.rs test_runs_keep_the_given_order_at_one_depth` |
| A shader that does not validate stops every pipeline built from it, on a device alone | `src/lib.rs test_every_shader_is_valid_wgsl` |
| Winit on wasm never inserts canvas into DOM; `insert_canvas_into_dom` must swap into `#game-canvas` or append to body | — none |
| On the web a `Resized` can carry the size the window was asked for while the page's stylesheet holds the canvas box smaller, and the observer that would correct it never fires because the box never changed; the engine's `Resized` handler settles the size against `window.rs::shown_size` (the client box × device pixel ratio — the embed contract keeps the canvas free of padding and border, so it is the content box winit measures) in `resize_for_shown_box`: the editor's surface follows the box (`GameConfig::surface_follows_web_box`), a game's keeps its configured size and the page scales the canvas, with the pointer scaled from the box to the surface — a fixed 800×600 world shown through a phone's 324×243 box was a centre crop with both paddles outside it; the boot's forcing resize is the one call that must keep the configured size, or the 1×1 pre-layout trap returns, and it settles against the box in a second step | — none; the playground's hit probe, the Tong page at a phone width |
| Winit focuses the canvas on every pointer press with a plain `focus()`, which scrolls a partly visible canvas into view between press and release, so every hit lands above the cursor by the scroll; `focus_before_winit_does` focuses first with `preventScroll` from a capture-phase listener, and any other focus call on the canvas must pass `focus_without_scroll()`; the boot focus does not scroll either, so a page that wants its canvas in view on load anchors it itself | — none; the playground's hit probe |
| A drag that starts on the page and crosses into the canvas fires no `pointerdown` there, so the canvas stays unfocused until some later press scrolls mid-gesture; the same listener's `pointermove` half focuses a canvas a held pointer moves over, and bails while an input, textarea, select, button, summary, dialog or contenteditable holds focus, or while the page has a non-collapsed text selection, so drag-selecting text keeps its selection | — none; the playground's hit probe |

## Key Guidelines
- **Cache bind groups — never create per-frame.** Sprite textures cache per handle; bloom caches per target size.
- **`queue.write_buffer` flushes at submit, not encode.** Never rewrite one uniform buffer between passes in the same submit — every pass sees only the last write. Use one buffer per distinct value (see bloom's H/V blur buffers).
- Batch by texture to minimize bind group switches; cross-batch submission order must be deterministic (callers sort by min depth, then handle)
- `DynamicBuffer` grows (next power of two) and never shrinks; pass `&Device` to `update`
- Float sorts use `total_cmp` — no `partial_cmp().unwrap()`
- All tests run headless (GPU-dependent doc examples are compile-only `no_run`)
- The `test-support` feature is for test builds only; a game never enables it. A shipped build carries the `Option` around the GPU and no way to construct the `None`.

## Known Tech Debt
Every pipeline binds the renderer's one `CameraBinding`, uploaded once a frame.
Deferred **by design** (not debt): no mipmap generation (the old flag
allocated a mip chain and never filled it — re-add only with real mip
generation); `RendererConfig` stays vsync-only until a game needs more
(power preference / MSAA / bloom downsample).

## Testing
- `cargo test -p renderer` — 0 failed, 0 ignored
- `cargo run -p renderer --example alpha_cutoff_readback` — headless pixel readback
  with a native WGPU adapter, including software adapters such as llvmpipe.

## Sprite alpha cutoff

Set `alpha_cutoff: 0.5` on a scene's `Sprite(...)`, or call
`renderer::Sprite::with_alpha_cutoff(0.5)` when submitting a sprite directly.
The game pass discards texture samples below that alpha. The cutoff defaults
to zero, and fragments with zero opacity after the tint and shape mask
always discard. Samples that pass keep their tint opacity and normal blending.

## Godot Oracle — When Stuck
Use `WebFetch` to read from `https://github.com/godotengine/godot/blob/master/`

| Our Concept | Godot Equivalent | File |
|-------------|-----------------|------|
| SpritePipeline batching | Canvas item rendering | `servers/rendering/renderer_canvas_cull.cpp` — `canvas_render_items` |
| Sprite component | Sprite2D | `scene/2d/sprite_2d.cpp` |
| Camera2D | Camera2D | `scene/2d/camera_2d.cpp` |
| sprite_instanced.wgsl | Canvas shader | `servers/rendering/renderer_rd/shaders/canvas.glsl` |
| Texture caching | Texture storage | `servers/rendering/storage/texture_storage.cpp` |
| Bloom | Glow effect | `servers/rendering/renderer_rd/effects/copy_effects.cpp` |

**Remember:** We use WGPU, not Vulkan/OpenGL. Study Godot's *batching design* and *draw order logic*, not its graphics API calls.
