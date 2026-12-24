//! Tag grammar validator converting Aseprite tags into engine [`AnimationClip`]s.
//!
//! A clip is a list of cells at one rate, so a tag that runs another way or holds its frames for
//! different times is written out as one. `deion_assets/scripts/export_sheet.py` writes the same
//! clips into a sheet's sidecar; `scripts/check-aseprite-parity.sh` in the working set holds the
//! two together.

use ecs::sprite_components::AnimationClip;

use super::{AsepriteError, ParsedDocument, ParsedTag, MAX_TOTAL_CLIP_FRAMES};

/// The most cells one tag may become when its frames are held for different times. Two durations
/// with no common step, 100 ms and 33 ms, would otherwise become a cell for every millisecond.
const MAX_MIXED_DURATION_FRAMES: usize = 128;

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

        let order = play_order(tag, looping).ok_or_else(|| AsepriteError::Unsupported {
            label: label.to_string(),
            message: format!("tag '{}' has unknown direction {}", tag.name, tag.direction),
        })?;
        let (frame_indices, step_ms) = at_one_rate(label, &tag.name, &order, document)?;
        total_clip_frames = total_clip_frames
            .checked_add(frame_indices.len())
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

        let mut clip = AnimationClip::new(frame_indices, 1000.0 / f32::from(step_ms));
        clip.looping = looping;
        clips.push((tag.name.clone(), clip));
    }

    Ok(clips)
}

/// The tag's frames in the order they play, or `None` for a direction Aseprite does not define.
///
/// A ping-pong tag that loops turns without showing either end twice: `a b c b`. One that plays
/// once goes one way only, which is what Aseprite does with a repeat of 1.
fn play_order(tag: &ParsedTag, looping: bool) -> Option<Vec<u16>> {
    let mut order: Vec<u16> = (tag.from_frame..=tag.to_frame).collect();
    let (reversed, ping_pong) = match tag.direction {
        0 => (false, false),
        1 => (true, false),
        2 => (false, true),
        3 => (true, true),
        _ => return None,
    };
    if reversed {
        order.reverse();
    }
    if ping_pong && looping && order.len() > 2 {
        let way_back: Vec<u16> = order[1..order.len() - 1].iter().rev().copied().collect();
        order.extend(way_back);
    }
    Some(order)
}

/// `order` as cells of one duration, and that duration: the longest step every frame's own is a
/// whole number of, with a frame repeated to fill its time.
fn at_one_rate(
    label: &str,
    tag_name: &str,
    order: &[u16],
    document: &ParsedDocument,
) -> Result<(Vec<u32>, u16), AsepriteError> {
    let duration = |frame: u16| document.frames[usize::from(frame)].duration_ms;
    if let Some(frame) = order.iter().find(|&&frame| duration(frame) == 0) {
        return Err(AsepriteError::InvalidFormat {
            label: label.to_string(),
            message: format!(
                "tag '{tag_name}' frame {frame} has duration 0 ms, which must be finite and greater than zero"
            ),
        });
    }
    let step = order.iter().fold(0, |step, &frame| greatest_common_divisor(step, duration(frame)));
    let cells: usize = order.iter().map(|&frame| usize::from(duration(frame) / step)).sum();
    if cells > order.len() && cells > MAX_MIXED_DURATION_FRAMES {
        return Err(AsepriteError::limit_exceeded(
            label,
            format!(
                "tag '{tag_name}' has frame durations that share only a {step} ms step, which takes {cells} cells \
                 (at most {MAX_MIXED_DURATION_FRAMES}); use durations with a longer common step"
            ),
        ));
    }
    let repeated = order.iter().flat_map(|&frame| {
        std::iter::repeat_n(u32::from(frame), usize::from(duration(frame) / step))
    });
    Ok((repeated.collect(), step))
}

fn greatest_common_divisor(left: u16, right: u16) -> u16 {
    if right == 0 { left } else { greatest_common_divisor(right, left % right) }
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
