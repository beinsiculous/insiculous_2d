//! The closed set of changes a development chat may propose.
use serde::Deserialize;
use serde_json::{json, Value};

/// Each proposal affects one undo entry. Positions and angles are local.
#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SceneEdit {
    /// Set both coordinates.
    Move { position: [f32; 2] },
    /// Set both scale factors.
    Scale { scale: [f32; 2] },
    /// Set the angle in radians.
    Rotate { radians: f32 },
    /// Change the hierarchy name.
    Rename { name: String },
    /// Toggle drawing without removing the sprite.
    Visibility { visible: bool },
    /// Set the sprite's RGBA multiplier.
    Tint { color: [f32; 4] },
    /// Set sprite draw order.
    Depth { depth: f32 },
    /// Spawn a new root sprite with default components.
    CreateSprite { name: String, position: [f32; 2] },
    /// Remove a leaf whose components can be captured by undo.
    Delete {},
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name.trim() == name
        && name
            .bytes()
            .all(|byte| byte.is_ascii_graphic() || byte == b' ')
}

impl SceneEdit {
    /// Validate the requested values and describe the exact change for approval.
    pub fn preview(&self, before: &Value) -> Option<String> {
        let entity = &before["entity"];
        if !entity.is_object() && !matches!(self, Self::CreateSprite { .. }) {
            return None;
        }
        let sprite = &entity["components"]["Sprite"];
        let transform = &entity["components"]["Transform2D"];
        let (field, old, new) = match self {
            Self::Move { position } if position.iter().all(|value| value.is_finite()) => {
                ("Local position", &transform["position"], json!(position))
            }
            Self::Scale { scale }
                if scale.iter().all(|value| {
                    value.is_finite()
                        && f64::from(*value)
                            >= before["minimum_scale"].as_f64().unwrap_or(f64::INFINITY)
                }) =>
            {
                let label = if entity["components"].get("Collider").is_some() {
                    "Local scale and matching collider dimensions and offset"
                } else {
                    "Local scale"
                };
                (label, &transform["scale"], json!(scale))
            }
            Self::Rotate { radians } if radians.is_finite() => (
                "Local rotation (radians)",
                &transform["rotation"],
                json!(radians),
            ),
            Self::Tint { color } if color.iter().all(|channel| (0.0..=1.0).contains(channel)) => {
                ("Sprite tint (RGBA)", &sprite["color"], json!(color))
            }
            Self::Depth { depth } if depth.is_finite() => {
                ("Sprite depth", &sprite["depth"], json!(depth))
            }
            Self::Visibility { visible } => {
                ("Sprite visibility", &sprite["visible"], json!(visible))
            }
            Self::Rename { name } if valid_name(name) => ("Name", &entity["name"], json!(name)),
            Self::CreateSprite { name, position }
                if valid_name(name) && position.iter().all(|value| value.is_finite()) =>
            {
                return Some(format!(
                    "Create and select root sprite {}\nDefault sprite at {}",
                    json!(name),
                    json!(position)
                ))
            }
            Self::Delete {} if before["deletable"] == true => {
                return Some("DELETE selected entity and all its components".into())
            }
            _ => return None,
        };
        if (old.is_null() && !matches!(self, Self::Rename { .. })) || *old == new {
            return None;
        }
        Some(format!(
            "{field}\nFrom {}\nTo {new}",
            old.as_str()
                .map(|text| format!("\"{}\"", text.escape_default()))
                .unwrap_or_else(|| old.to_string())
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sprite_previews_refuse_invalid_channels_depth_and_unchanged_values() {
        let before =
            json!({"entity":{"components":{"Sprite":{"color":[1.0,1.0,1.0,1.0],"depth":0.5}}}});
        for edit in [
            SceneEdit::Tint { color: [1.; 4] },
            SceneEdit::Tint {
                color: [0., 0., 0., 1.1],
            },
            SceneEdit::Tint {
                color: [f32::NAN; 4],
            },
            SceneEdit::Depth {
                depth: f32::INFINITY,
            },
            SceneEdit::Depth { depth: 0.5 },
        ] {
            assert!(edit.preview(&before).is_none());
        }
    }

    #[test]
    fn invalid_or_ambiguous_proposals_never_reach_approval() {
        for input in [
            json!({"kind":"delete","name":"other"}),
            json!({"kind":"save"}),
            json!({"kind":"rotate","radians":"90"}),
        ] {
            assert!(serde_json::from_value::<SceneEdit>(input).is_err());
        }
        let snapshot = json!({"minimum_scale":0.01,"deletable":false,"entity":{"components":{"Transform2D":{"scale":[1,1]}}}});
        for edit in [
            SceneEdit::Delete {},
            SceneEdit::Scale { scale: [0., 1.] },
            SceneEdit::Rename {
                name: "line\nbreak".into(),
            },
            SceneEdit::Visibility { visible: false },
        ] {
            assert!(edit.preview(&snapshot).is_none());
        }
    }
}
