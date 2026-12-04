//! Author scene-owned animation settings without replacing sheet sidecars.

use std::{collections::HashSet, num::NonZeroU32};

use common::SheetGrid;
use ecs::SpriteAnimation;

use super::ComponentEdit;
use crate::{EditResult, EditableInspector, InspectorExtras};

/// Edit inline grid dimensions and the autoplay choice through the component registry.
pub fn edit_sprite_animation(
    inspector: &mut EditableInspector<'_>,
    animation: &SpriteAnimation,
    extras: &mut InspectorExtras<'_>,
) -> Option<ComponentEdit<SpriteAnimation>> {
    inspector.header("SpriteAnimation");
    inspector.string(
        "Sheet",
        extras
            .animation_sidecar_display
            .as_deref()
            .or(animation.sheet.as_deref())
            .unwrap_or("Inline"),
    );

    let grid_edit = if animation.sheet.is_some() {
        inspector.u32("Columns", animation.grid.cols);
        inspector.u32("Rows", animation.grid.rows);
        None
    } else {
        edit_inline_grid(inspector, animation, &mut extras.warnings)
    };
    let autoplay_edit = edit_autoplay(
        inspector,
        animation,
        extras.animation_driven_by_state_machine,
    );
    if !animation.clips.is_empty() {
        inspector.advanced(|inspector| {
            for (name, clip) in &animation.clips {
                let playback = if clip.looping { "loop" } else { "once" };
                inspector.string(
                    name,
                    &format!(
                        "{} frames, {} fps, {playback}",
                        clip.frame_indices.len(),
                        clip.fps
                    ),
                );
            }
        });
    }

    let field_hint = if autoplay_edit.is_some() {
        "autoplay"
    } else {
        grid_edit.as_ref()?.1
    };
    let mut new_value = animation.clone();
    if let Some((grid, _)) = grid_edit {
        new_value.grid = grid;
    }
    if let Some(choice) = autoplay_edit {
        match choice {
            Some(clip) => {
                let _ = new_value.play(clip);
            }
            None => new_value.stop(),
        }
    }
    Some(ComponentEdit {
        new_value,
        field_hint,
    })
}

fn edit_inline_grid(
    inspector: &mut EditableInspector<'_>,
    animation: &SpriteAnimation,
    warnings: &mut Vec<String>,
) -> Option<(SheetGrid, &'static str)> {
    let columns = edit_dimension(inspector, "Columns", animation.grid.cols, warnings);
    let rows = edit_dimension(inspector, "Rows", animation.grid.rows, warnings);
    let field_hint = if columns.is_some() {
        "grid.cols"
    } else if rows.is_some() {
        "grid.rows"
    } else {
        return None;
    };
    let grid = SheetGrid::new(
        columns.unwrap_or(animation.grid.cols),
        rows.unwrap_or(animation.grid.rows),
    );
    if grid.cols.checked_mul(grid.rows).is_none() {
        warnings.push("The grid has too many cells.".into());
        return None;
    }
    if let Some((name, frame)) = crate::commands::frame_outside_grid(animation, grid) {
        warnings.push(format!(
            "The grid must include cell {frame} used by clip {name:?}."
        ));
        return None;
    }
    Some((grid, field_hint))
}

fn edit_dimension(
    inspector: &mut EditableInspector<'_>,
    label: &str,
    current: u32,
    warnings: &mut Vec<String>,
) -> Option<u32> {
    let EditResult::Changed(input) = inspector.string_edit(label, &current.to_string()) else {
        return None;
    };
    let maximum = renderer::wgpu::Limits::default().max_texture_dimension_2d;
    match input.trim().parse::<NonZeroU32>() {
        Ok(value) if value.get() > maximum => {
            warnings.push(format!(
                "{label} must be at most {maximum}, the renderer's texture limit."
            ));
            None
        }
        Ok(value) => Some(value.get()).filter(|&value| value != current),
        Err(_) => {
            warnings.push(format!("{label} must be a positive whole number."));
            None
        }
    }
}

fn edit_autoplay<'a>(
    inspector: &mut EditableInspector<'_>,
    animation: &'a SpriteAnimation,
    driven_by_state_machine: bool,
) -> Option<Option<&'a str>> {
    if driven_by_state_machine {
        inspector.string("Autoplay", "State machine");
        return None;
    }
    if animation.clips.is_empty() {
        inspector.string("Autoplay", "Off");
        return None;
    }
    let mut seen_names = HashSet::new();
    let choices: Vec<&str> = animation
        .clips
        .iter()
        .map(|(name, _)| name.as_str())
        .filter(|name| seen_names.insert(*name))
        .collect();
    let current = animation.autoplay_clip();
    let selection = choices.iter().position(|&name| Some(name) == current);
    let display = current.map(|name| format!("Play {name}"));
    match inspector.cycle(
        "Autoplay",
        display.as_deref().unwrap_or("Off"),
        selection.map_or(0, |index| index + 1),
        choices.len() + 1,
    ) {
        EditResult::Changed(index) => Some(
            index
                .checked_sub(1)
                .and_then(|index| choices.get(index).copied()),
        ),
        EditResult::Unchanged => None,
    }
}
