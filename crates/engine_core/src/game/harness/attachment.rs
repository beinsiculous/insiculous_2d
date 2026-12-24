//! Freeze an explicit preview before enabling send. Raw component values, paths and logs
//! are deliberately absent from the structured summary.

use super::{bridge::Attachment, Harness};
use crate::{game::GameRunner, Game};
use renderer::texture::TextureHandle;
use std::{
    fmt::Write,
    sync::mpsc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

#[derive(Default)]
pub(super) struct Preview {
    requested: Option<Kind>,
    pub revision: u64,
    pub font: Option<ui::FontHandle>,
    pub moved: bool,
    origin: Option<super::context::Origin>,
    pub(super) visible: bool,
    pub(super) source_page: usize,
    pub(super) source_pages: usize,
    waiting: Option<mpsc::Receiver<(Attachment, image::RgbaImage)>>,
    pub(super) texture: Option<(TextureHandle, f32)>,
}

#[derive(Clone, Copy)]
pub(super) enum Kind {
    State,
    Screenshot,
}

impl Harness {
    pub(super) fn toggle(&mut self, kind: Kind) {
        if self.chat.claude {
            self.chat.error = Some("Engine previews require Codex.");
            return;
        }
        if self.preview.busy() {
            return;
        }
        self.leave_reader();
        self.preview.visible = false;
        self.chat.error = None;
        if self.chat.editing() || self.chat.pending {
            return;
        }
        if self.chat.has_state() {
            if self.chat.attachment.as_ref().is_some_and(|item| {
                item.selection.is_none()
                    && item.png_hex.is_some() == matches!(kind, Kind::Screenshot)
            }) {
                self.chat.remove_item();
            } else {
                self.chat.error = Some("F1 selects the image or state. Remove it there.");
            }
            return;
        }
        if !self.project_ready() {
            return;
        }
        self.preview.origin = self.chat.origin();
        if self.preview.origin.is_none() {
            self.chat.error = Some("Project unavailable.");
            return;
        }
        self.preview.requested = Some(kind);
    }
}

impl Preview {
    pub(super) fn cancel(&mut self) {
        self.requested = None;
        self.waiting = None;
        self.visible = false;
    }

    pub(super) fn busy(&self) -> bool {
        self.requested.is_some() || self.waiting.is_some()
    }
}

fn stamp(frame: u64) -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    format!(
        "Frame {frame}  |  {:02}:{:02}:{:02} UTC",
        seconds / 3600 % 24,
        seconds / 60 % 60,
        seconds % 60
    )
}

fn measured(value: f32) -> String {
    if value.is_finite() && value.abs() <= 1_000_000_000.0 {
        let text = format!("{value:.3}");
        if text == "-0.000" {
            "0.000".into()
        } else {
            text
        }
    } else {
        "unavailable".into()
    }
}

fn summary(
    stamp: &str,
    world: &ecs::World,
    delta_seconds: f32,
    pixels: Option<(u32, u32)>,
    editor: Option<crate::EditorInspection>,
) -> String {
    let mut text = format!(
        "At capture: {stamp}\n{} entities  |  {} ms simulation delta",
        world.entity_count(),
        measured(delta_seconds * 1000.0)
    );
    match pixels {
        Some((width, height)) if width > 0 && height > 0 => {
            let _ = write!(text, "\nWindow {width} x {height} physical pixels");
        }
        _ => text.push_str("\nWindow size unavailable"),
    }
    if let Some(editor) = editor {
        let state = if editor.playing {
            "Playing"
        } else if editor.paused {
            "Paused"
        } else {
            "Editing"
        };
        let saved = if editor.dirty { "modified" } else { "clean" };
        let _ = write!(
            text,
            "\n{state}  |  Scene {saved}  |  {} selected",
            editor.selected
        );
        if let Some(entity) = editor.primary {
            let _ = write!(
                text,
                "\nPrimary {} (generation {})",
                entity.value(),
                entity.generation()
            );
            if let Some(transform) = world.get::<ecs::sprite_components::Transform2D>(entity) {
                let _ = write!(
                    text,
                    "\nLocal position ({}, {})\nLocal scale ({}, {})  rotation {} radians",
                    measured(transform.position.x),
                    measured(transform.position.y),
                    measured(transform.scale.x),
                    measured(transform.scale.y),
                    measured(transform.rotation)
                );
            } else {
                text.push_str("\nLocal transform unavailable");
            }
        }
    }
    text
}

fn encode(frame: renderer::CapturedFrame, stamp: String) -> Option<(Attachment, image::RgbaImage)> {
    let original = frame.into_image()?;
    let pixels = if original.width() > 1024 || original.height() > 768 {
        image::DynamicImage::ImageRgba8(original)
            .thumbnail(1024, 768)
            .to_rgba8()
    } else {
        original
    };
    let mut bytes = std::io::Cursor::new(Vec::new());
    pixels.write_to(&mut bytes, image::ImageFormat::Png).ok()?;
    let bytes = bytes.into_inner();
    if bytes.len() > 4 * 1024 * 1024 {
        return None;
    }
    let mut encoded = String::with_capacity(2 * bytes.len());
    for byte in bytes {
        write!(encoded, "{byte:02x}").ok()?;
    }
    Some((
        Attachment {
            selection: None,
            summary: format!(
                "{stamp}\nWindow PNG  {} x {}",
                pixels.width(),
                pixels.height()
            ),
            png_hex: Some(encoded.into()),
        },
        pixels,
    ))
}

impl<G: Game> GameRunner<G> {
    pub(in crate::game) fn draw_harness(&mut self) {
        let panel = &mut self.harness;
        if let Some(assets) = &self.asset_manager {
            panel.bind_project(assets.base_path());
        }
        let preview = &mut panel.preview;
        if preview.busy() && preview.origin != panel.chat.origin() {
            preview.cancel();
            panel.chat.error = Some("Project changed. Capture discarded.");
        }
        if !panel.chat.items().any(|item| item.png_hex.is_some()) {
            if let Some((texture, _)) = preview.texture.take() {
                if let Some(assets) = self.asset_manager.as_mut() {
                    self.ui_batcher.forget_preview(texture);
                    self.render_manager.evict_texture(texture);
                    assets.unload_texture(texture);
                }
            }
        }
        if let Some(receiver) = &preview.waiting {
            match receiver.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => {
                    preview.waiting = None;
                    panel.chat.error = Some("Capture failed. Try a smaller window.");
                }
                Ok((attachment, pixels)) => {
                    preview.waiting = None;
                    if panel.open {
                        let texture = self.asset_manager.as_mut().and_then(|assets| {
                            assets
                                .create_texture_from_rgba(pixels.width(), pixels.height(), &pixels)
                                .ok()
                        });
                        if let Some(texture) = texture {
                            preview.texture =
                                Some((texture, pixels.width() as f32 / pixels.height() as f32));
                            if let Err(error) = panel.chat.add_item(attachment) {
                                panel.chat.error = Some(error);
                            }
                        } else {
                            panel.chat.error = Some("Preview unavailable. No image attached.");
                        }
                    }
                }
            }
        }
        if let Some(kind) = preview.requested.take() {
            let timestamp = stamp(self.game_loop_manager.frame_count());
            match kind {
                Kind::State => {
                    let text = summary(
                        &timestamp,
                        &self.scene.world,
                        self.game_loop_manager.delta_time(),
                        self.window_manager.window().map(|window| {
                            let size = window.inner_size();
                            (size.width, size.height)
                        }),
                        self.game.editor_inspection(),
                    );
                    if let Err(error) = panel.chat.add_item(Attachment {
                        selection: None,
                        summary: text,
                        png_hex: None,
                    }) {
                        panel.chat.error = Some(error);
                    }
                }
                Kind::Screenshot => {
                    if let Some(receiver) = self.render_manager.capture_next_frame() {
                        let (sender, waiting) = mpsc::channel();
                        preview.waiting = Some(waiting);
                        let _ = std::thread::Builder::new().spawn(move || {
                            if let Ok(frame) = receiver.recv_timeout(Duration::from_secs(5)) {
                                if let Some(result) = encode(frame, timestamp) {
                                    let _ = sender.send(result);
                                }
                            }
                        });
                        // Only this frame omits the overlay. Never capture a later chat frame.
                        return;
                    }
                    panel.chat.error = Some("Window capture unavailable on this surface.");
                }
            }
        }
        panel.tool_frame(&mut self.game, &mut self.scene.world);
        panel.composer.bottom_inset = self.game.chat_bottom_inset();
        panel.draw(&mut self.ui);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn structured_state_is_bounded_and_omits_arbitrary_entity_data() {
        let mut world = ecs::World::new();
        let entity = world
            .spawn()
            .with(ecs::sprite_components::Transform2D {
                rotation: 0.25,
                ..Default::default()
            })
            .with(ecs::sprite_components::Name("/private/path".into()))
            .id();
        let text = summary(
            "test",
            &world,
            0.016,
            Some((800, 600)),
            Some(crate::EditorInspection {
                playing: false,
                paused: false,
                dirty: true,
                selected: 1,
                primary: Some(entity),
            }),
        );
        assert!(text.contains("Scene modified") && text.contains("1 selected"));
        assert!(
            text.contains("800 x 600 physical pixels") && text.contains("rotation 0.250 radians")
        );
        assert!(text.contains("Local scale (1.000, 1.000)"));
        let missing = summary("test", &world, f32::NAN, None, None);
        assert!(missing.contains("Window size unavailable") && !missing.contains("NaN"));
        assert_eq!(measured(-0.0), "0.000");
        assert_eq!(measured(-0.0001), "0.000");
        assert_eq!(measured(-0.001), "-0.001");
        assert_eq!(measured(f32::MAX), "unavailable");
        assert!(!text.contains("private"));
        assert!(text.is_ascii() && text.len() <= 1024);
    }
}
