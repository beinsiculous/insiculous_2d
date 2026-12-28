//! Inspector texture field: shows the sprite's texture by name and accepts
//! drag-and-drop assignment from the asset browser.

use ui::UIContext;

use crate::drag_drop::{DragDropState, DragPayload};
use crate::editable_inspector::draw_field_label;
use crate::field_widgets::draw_slot_text;
use crate::field_style::{EditResult, EditableFieldStyle};
use crate::row_layout::RowLayout;

/// Context the integration layer threads into the editable inspector for
/// fields that reach beyond one component's data: the drag-drop coordinator
/// and pre-resolved display strings (the editor crate cannot see the
/// engine's `AssetManager`, so path lookups happen upstream).
#[derive(Debug)]
pub struct InspectorExtras<'a> {
    /// Cross-panel drag-and-drop state (drop target queries).
    pub drag_drop: &'a mut DragDropState,
    /// Display path for the selected entity's sprite texture, if resolvable
    /// (e.g. `"player.png"` or `"#white"`).
    pub texture_display: Option<String>,
    /// Sidecar path resolved by the host for an animation linked to a sheet.
    pub animation_sidecar_display: Option<String>,
    /// Whether a clip state machine owns the selected entity's playback.
    pub animation_driven_by_state_machine: bool,
    /// Field warnings raised this frame (a typed value outside its soft
    /// range) — the host surfaces them on the status bar, which the
    /// editor crate's widgets cannot see.
    pub warnings: Vec<String>,
    /// Component header name requested to be scrolled into view.
    pub scroll_target: Option<&'static str>,
    /// Top Y position of the target component header, recorded during rendering.
    pub scroll_target_y: Option<f32>,
    /// Whether opening script source files in an external tool is supported.
    pub can_open_source: bool,
    /// Script source file requested to be opened in its external tool.
    pub open_source: Option<crate::external_tools::OpenRequest>,
    /// The sound emitter's binding button's label: the music tool's name, "Edit in MIDI Evil".
    pub edit_binding_label: String,
    /// The songs the emitter's Song row cycles (see `EditBindingState::song_choices`).
    pub song_choices: Vec<String>,
    /// The Song row's choice, by path, written back to the context by the host.
    pub chosen_song: Option<String>,
    /// The binding action whose part the button asked to open.
    pub edit_binding: Option<String>,
    /// Available scripts from registry and scanned assets.
    pub script_catalog: &'a [crate::script_editor::ScriptCatalogEntry],
    /// Whether the script picker popup is currently open.
    pub script_picker_open: bool,
    /// Open-scene entities keyed by `Name` for resolving entity script defaults on pick.
    pub named_entities: std::collections::BTreeMap<String, crate::script_editor::NamedEntityLookup>,
    /// The inspector's own view state: which sections are collapsed, which
    /// Advanced disclosures are open, and where the colour editor is.
    pub inspector_state: &'a mut crate::InspectorState,
}

/// Render a texture slot: label + a boxed value showing the texture's path
/// (falling back to the raw handle), acting as a drop target for
/// [`DragPayload::Texture`]. Returns the texture and default region on a change.
pub fn edit_texture_field(
    ui: &mut UIContext,
    label: &str,
    sprite: &ecs::Sprite,
    drag_drop: &mut DragDropState,
    display: Option<&str>,
    layout: RowLayout,
    style: &EditableFieldStyle,
) -> EditResult<crate::SpriteTexture> {
    let handle = sprite.texture_handle;
    draw_field_label(ui, label, &layout, style);

    let slot_bounds = ui::Rect::new(
        layout.control_x,
        layout.pos.y + 2.0,
        layout.clamp_width(style.input_width + 40.0),
        style.field_height(),
    );

    // Slot box; highlight while a texture drag hovers it
    let dragging_texture = matches!(drag_drop.dragging_payload(), Some(DragPayload::Texture { .. }));
    let hovered = ui.is_pointer_over(slot_bounds);
    ui.rect_rounded(slot_bounds, style.slot_bg, 2.0);
    ui.rect_border(slot_bounds, style.slot_border, 1.0, 2.0);
    if dragging_texture && hovered {
        ui.rect_border(slot_bounds, style.drop_highlight, 2.0, 2.0);
    }

    let fallback = if handle == 0 { "#white".to_string() } else { format!("handle {handle}") };
    let text = display.unwrap_or(&fallback);
    draw_slot_text(ui, text, slot_bounds, style);

    let drop_bounds = common::Rect::new(
        slot_bounds.x,
        slot_bounds.y,
        slot_bounds.width,
        slot_bounds.height,
    );
    if let Some((DragPayload::Texture { texture, .. }, _)) =
        drag_drop.take_drop_in(drop_bounds)
    {
        let mut assigned = sprite.clone();
        texture.assign_to(&mut assigned, display);
        if texture.handle != handle || assigned.tex_region != sprite.tex_region
            || assigned.master_first_cell != sprite.master_first_cell
        {
            return EditResult::Changed(texture);
        }
    }
    EditResult::Unchanged
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::row_layout::field_row;
    use crate::test_support::frame;
    use glam::Vec2;

    /// Arm a texture drag, move past the threshold, release at `pos`.
    fn drop_texture_at(drag_drop: &mut DragDropState, texture: crate::SpriteTexture, pos: Vec2) {
        drag_drop.arm(DragPayload::Texture { texture, path: "tex.png".into() }, Vec2::ZERO);
        drag_drop.begin_frame(Vec2::new(50.0, 50.0), true, false);
        drag_drop.begin_frame(pos, false, true);
    }

    #[test]
    fn test_texture_drop_assigns_the_handle_only_inside_the_slot_and_only_when_it_changes() {
        let style = EditableFieldStyle::default();
        // The slot spans x: 10+label_width .. +input_width+40, y: 12 .. 12+row_height-4.
        let slot_center = Vec2::new(10.0 + style.label_width + 20.0, 12.0 + 8.0);
        let image = crate::SpriteTexture { handle: 7, first_cell: None, is_master: false };
        let master = crate::SpriteTexture { handle: 1, first_cell: Some([0.0, 0.0, 0.25, 0.5]), is_master: true };
        let cases = [
            (image, slot_center, EditResult::Changed(image)),
            (image, Vec2::new(700.0, 500.0), EditResult::Unchanged),
            (crate::SpriteTexture { handle: 1, first_cell: None, is_master: false }, slot_center, EditResult::Unchanged),
            (master, slot_center, EditResult::Changed(master)),
        ];
        for (dropped, at, expected) in cases {
            let mut ui = UIContext::new();
            let input = input::InputHandler::new();
            let mut drag_drop = DragDropState::new();
            drop_texture_at(&mut drag_drop, dropped, at);

            let result = frame(&mut ui, &input, |ui| {
                let layout = field_row(Vec2::new(10.0, 10.0), 10.0, 400.0, &style);
                edit_texture_field(
                    ui, "Texture", &ecs::Sprite::new(1), &mut drag_drop, Some("old.png"), layout, &style,
                )
            });

            assert_eq!(result, expected, "dropping {dropped:?} at {at}");
        }
    }
}
