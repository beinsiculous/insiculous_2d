//! Where everything in the Conductor panel goes: a pure function of the panel's bounds, so
//! the render, the hit tests and the tests read one geometry.
//!
//! The transport runs along the top and the sidebar fills the rest. **Full** draws every
//! sidebar section at once. **Compact** shows one section at a time behind tabs and puts
//! the playhead readout on its own line.

use ui::Rect;

/// Below this panel width the Conductor panel is [`ConductorMode::Compact`].
pub const COMPACT_BELOW_WIDTH: f32 = 720.0;
/// The transport row along the panel's top.
pub const TRANSPORT_HEIGHT: f32 = 30.0;
const COMPACT_READOUT_HEIGHT: f32 = 20.0;
/// A row of section tabs.
pub const TAB_STRIP_HEIGHT: f32 = 24.0;

/// See the module docs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConductorMode {
    Full,
    Compact,
}

impl ConductorMode {
    pub fn for_width(width: f32) -> Self {
        if width < COMPACT_BELOW_WIDTH {
            ConductorMode::Compact
        } else {
            ConductorMode::Full
        }
    }
}

/// The panel cut into its areas.
#[derive(Debug, Clone, PartialEq)]
pub struct ConductorLayout {
    pub mode: ConductorMode,
    pub transport: Rect,
    pub sidebar: Rect,
    /// The section tabs over the sidebar below the full width.
    pub section_tabs: Option<Rect>,
}

/// Lay the panel out: the transport, then the sidebar over the rest of the body — under its
/// section tabs in [`ConductorMode::Compact`].
pub fn compute(bounds: Rect) -> ConductorLayout {
    let mode = ConductorMode::for_width(bounds.width);
    let transport_height = match mode {
        ConductorMode::Full => TRANSPORT_HEIGHT,
        ConductorMode::Compact => TRANSPORT_HEIGHT + COMPACT_READOUT_HEIGHT,
    };
    let transport = Rect::new(bounds.x, bounds.y, bounds.width, transport_height.min(bounds.height));
    let body = Rect::new(
        bounds.x,
        transport.bottom(),
        bounds.width,
        (bounds.height - transport.height).max(0.0),
    );
    if mode == ConductorMode::Full {
        return ConductorLayout {
            mode,
            transport,
            sidebar: body,
            section_tabs: None,
        };
    }
    let tabs = Rect::new(body.x, body.y, body.width, TAB_STRIP_HEIGHT.min(body.height));
    ConductorLayout {
        mode,
        transport,
        sidebar: Rect::new(
            body.x,
            tabs.bottom(),
            body.width,
            (body.height - tabs.height).max(0.0),
        ),
        section_tabs: Some(tabs),
    }
}
