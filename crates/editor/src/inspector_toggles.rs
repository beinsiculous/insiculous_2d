//! What one component's block of the inspector reports beside its edits: the disclosures
//! its rows asked to turn, and the colour row its editor belongs to.

use glam::{Vec2, Vec4};
use ui::Rect;

/// One colour row as it drew this frame: which field of its component it
/// is, where its swatch landed, and the colour it showed. The colour editor
/// is drawn by a pass of its own, before the panels, so this is how it
/// learns where to hang and what to show.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorRowFrame {
    pub field_index: usize,
    pub anchor: Rect,
    pub value: Vec4,
}

/// What this component's header, disclosure and swatch asked for this
/// frame. The registry block drains it into the inspector's view state,
/// which the editor functions themselves know nothing about.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct InspectorToggles {
    /// The header row was clicked: collapse an open section, open a
    /// collapsed one.
    pub header: bool,
    /// The header's remove [X] button was clicked.
    pub remove_clicked: bool,
    /// The header's reset [↺] button was clicked.
    pub reset_clicked: bool,
    /// The header's actions menu […] button or right-click asked to open at this anchor.
    pub menu_request: Option<Vec2>,
    /// The Advanced disclosure row was clicked.
    pub advanced: bool,
    /// A colour row's swatch was clicked: open the editor on it.
    pub open_color_editor: Option<ColorRowFrame>,
    /// The colour row the editor is already open on drew this frame.
    pub color_row_seen: Option<ColorRowFrame>,
}
