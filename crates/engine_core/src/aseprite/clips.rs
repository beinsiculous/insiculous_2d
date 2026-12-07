//! Tag grammar validator converting Aseprite tags into engine [`AnimationClip`]s.

use ecs::sprite_components::AnimationClip;

use super::{AsepriteError, ParsedDocument, MAX_TOTAL_CLIP_FRAMES};

const DIRECTION_FORWARD: u8 = 0;

/// Validate every Aseprite tag against the exporter's clip grammar and convert to clips.
pub(crate) fn build_clips(
    label: &str,
    document: &ParsedDocument,
) -> Result<Vec<(String, AnimationClip)>, AsepriteError> {
    let frame_count = document.frames.len();
    let mut clips = Vec::with_capacity(document.tags.len());
    let mut total_clip_frames: usize = 0;

    for tag in &document.tags {
        if !is_lowercase_snake_case(&tag.name) {
            return Err(AsepriteError::InvalidFormat {
                label: label.to_string(),
                message: format!("tag '{}' is not lowercase snake_case", tag.name),
            });
        }
        if tag.direction != DIRECTION_FORWARD {
            return Err(AsepriteError::Unsupported {
                label: label.to_string(),
                message: format!(
                    "tag '{}' has unsupported direction {} (only forward is supported)",
                    tag.name, tag.direction
                ),
            });
        }

        let from_frame = usize::from(tag.from_frame);
        let to_frame = usize::from(tag.to_frame);
        if from_frame > to_frame || to_frame >= frame_count {
            return Err(AsepriteError::InvalidFormat {
                label: label.to_string(),
                message: format!(
                    "tag '{}' has invalid frame range [{}..={}] for a {frame_count}-frame sprite",
                    tag.name, tag.from_frame, tag.to_frame
                ),
            });
        }

        let tag_frame_count = to_frame - from_frame + 1;
        total_clip_frames = total_clip_frames
            .checked_add(tag_frame_count)
            .filter(|total| *total <= MAX_TOTAL_CLIP_FRAMES)
            .ok_or_else(|| {
                AsepriteError::limit_exceeded(
                    label,
                    format!(
                        "tag '{}' pushes total clip frames past the {MAX_TOTAL_CLIP_FRAMES}-frame limit",
                        tag.name
                    ),
                )
            })?;

        let first_duration = document.frames[from_frame].duration_ms;
        if first_duration == 0 {
            return Err(AsepriteError::InvalidFormat {
                label: label.to_string(),
                message: format!(
                    "tag '{}' frame {from_frame} has duration 0 ms, which must be finite and greater than zero",
                    tag.name
                ),
            });
        }

        for frame_index in (from_frame + 1)..=to_frame {
            let duration = document.frames[frame_index].duration_ms;
            if duration != first_duration {
                return Err(AsepriteError::Unsupported {
                    label: label.to_string(),
                    message: format!(
                        "tag '{}' has non-uniform frame durations ({first_duration} ms vs {duration} ms)",
                        tag.name
                    ),
                });
            }
        }

        let looping = match tag.repeat {
            0 => true,
            1 => false,
            other => {
                return Err(AsepriteError::Unsupported {
                    label: label.to_string(),
                    message: format!(
                        "tag '{}' has unsupported repeat value {other} (only 0 or 1 supported)",
                        tag.name
                    ),
                });
            }
        };

        let frame_indices: Vec<u32> = (from_frame..=to_frame).map(|index| index as u32).collect();
        let fps = 1000.0 / f32::from(first_duration);
        let mut clip = AnimationClip::new(frame_indices, fps);
        clip.looping = looping;
        clips.push((tag.name.clone(), clip));
    }

    Ok(clips)
}

/// Match `^[a-z][a-z0-9]*(_[a-z0-9]+)*$`.
fn is_lowercase_snake_case(name: &str) -> bool {
    let bytes = name.as_bytes();
    let Some(&first) = bytes.first() else {
        return false;
    };
    if !first.is_ascii_lowercase() {
        return false;
    }

    let mut index = 1;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte == b'_' {
            let Some(&next) = bytes.get(index + 1) else {
                return false;
            };
            if !next.is_ascii_lowercase() && !next.is_ascii_digit() {
                return false;
            }
            index += 2;
        } else if byte.is_ascii_lowercase() || byte.is_ascii_digit() {
            index += 1;
        } else {
            return false;
        }
    }
    true
}
