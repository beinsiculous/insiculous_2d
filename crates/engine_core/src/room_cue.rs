//! Outbound room cues emitted from a host game to connected remote controllers.
//!
//! On the web, [`emit_room_cue`] dispatches a [`ROOM_CUE_EVENT`] `CustomEvent`
//! on `window` whose `detail` is a versioned JSON payload (`{ "v": 1, "t": "cue", ... }`)
//! that the hosting page forwards over the room channel to the target seat.
//! Natively it is a silent no-op so game code stays target-agnostic.

use input::PlayerId;

/// Name of the `CustomEvent` dispatched on `window` for every outbound room cue.
pub const ROOM_CUE_EVENT: &str = "insiculous-room-cue";

/// Current wire protocol version for room messages.
pub const ROOM_PROTOCOL_VERSION: u8 = 1;

/// Specific cue payload delivered to a remote controller seat.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "cue", rename_all = "kebab-case")]
pub enum RoomCueKind {
    /// Request a short haptic pulse on controllers that support vibration.
    Haptic {
        /// Named vibration cue such as `"hit"`, `"score"`, or `"eliminate"`.
        pattern: String,
    },
    /// Inform a controller of its player label and accent color on the host screen.
    Identity {
        /// Human-readable seat label such as `"Player 2 — Right Paddle"`.
        label: String,
        /// CSS hex accent color matching the player's sprite on screen (`"#RRGGBB"`).
        color_hex: String,
    },
}

/// An outbound room cue addressed to a single remote player seat.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RoomCue {
    /// Zero-based player seat index (`PlayerId.0`).
    pub seat: u8,
    /// Cue payload.
    #[serde(flatten)]
    pub kind: RoomCueKind,
}

impl RoomCue {
    /// Build a haptic vibration cue for `player`.
    pub fn haptic(player: PlayerId, pattern: impl Into<String>) -> Self {
        Self {
            seat: player.0,
            kind: RoomCueKind::Haptic {
                pattern: pattern.into(),
            },
        }
    }

    /// Build a seat identity/color cue for `player`.
    pub fn identity(
        player: PlayerId,
        label: impl Into<String>,
        color_hex: impl Into<String>,
    ) -> Self {
        Self {
            seat: player.0,
            kind: RoomCueKind::Identity {
                label: label.into(),
                color_hex: color_hex.into(),
            },
        }
    }
}

#[derive(serde::Serialize)]
struct RoomCueEnvelope<'a> {
    v: u8,
    t: &'static str,
    #[serde(flatten)]
    cue: &'a RoomCue,
}

/// Serialize `cue` into the versioned JSON envelope dispatched to the host page.
pub fn serialize_room_cue(cue: &RoomCue) -> Result<String, serde_json::Error> {
    serde_json::to_string(&RoomCueEnvelope {
        v: ROOM_PROTOCOL_VERSION,
        t: "cue",
        cue,
    })
}

/// Emit `cue` to the hosting page on `wasm32` via a [`ROOM_CUE_EVENT`] `CustomEvent`.
///
/// Best-effort: a missing window or serialization/dispatch failure is a silent
/// no-op, and on native builds this is a no-op.
pub fn emit_room_cue(cue: &RoomCue) {
    #[cfg(target_arch = "wasm32")]
    {
        let Ok(payload) = serialize_room_cue(cue) else {
            return;
        };
        let Some(window) = web_sys::window() else {
            return;
        };
        let init = web_sys::CustomEventInit::new();
        init.set_detail(&wasm_bindgen::JsValue::from_str(&payload));
        if let Ok(event) =
            web_sys::CustomEvent::new_with_event_init_dict(ROOM_CUE_EVENT, &init)
        {
            let _ = window.dispatch_event(&event);
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = cue;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_serialize_room_cue_produces_versioned_haptic_and_identity_envelopes() {
        let haptic = RoomCue::haptic(PlayerId::P2, "hit");
        let haptic_json = serialize_room_cue(&haptic).expect("haptic cue serializes");
        let haptic_value: serde_json::Value =
            serde_json::from_str(&haptic_json).expect("valid json");
        assert_eq!(haptic_value["v"], ROOM_PROTOCOL_VERSION);
        assert_eq!(haptic_value["t"], "cue");
        assert_eq!(haptic_value["seat"], 1);
        assert_eq!(haptic_value["cue"], "haptic");
        assert_eq!(haptic_value["pattern"], "hit");

        let identity = RoomCue::identity(PlayerId(2), "Player 3 — Bratdog", "#F5C451");
        let identity_json = serialize_room_cue(&identity).expect("identity cue serializes");
        let identity_value: serde_json::Value =
            serde_json::from_str(&identity_json).expect("valid json");
        assert_eq!(identity_value["v"], ROOM_PROTOCOL_VERSION);
        assert_eq!(identity_value["t"], "cue");
        assert_eq!(identity_value["seat"], 2);
        assert_eq!(identity_value["cue"], "identity");
        assert_eq!(identity_value["label"], "Player 3 — Bratdog");
        assert_eq!(identity_value["color_hex"], "#F5C451");
    }
}
