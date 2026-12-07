//! Frame compositor and 4-column sprite-sheet layout builder.

use common::SheetGrid;
use ecs::sprite_components::AnimationClip;

use super::{
    AsepriteError, AsepriteSheet, CelContent, ColorDepth, ParsedCel, ParsedDocument, ParsedLayer,
};

/// Compose all parsed frames into a row-major 4-column RGBA sprite sheet.
pub(crate) fn compose_sheet(
    document: &ParsedDocument,
    clips: Vec<(String, AnimationClip)>,
) -> Result<AsepriteSheet, AsepriteError> {
    let layout = document.layout;
    let mut rgba = vec![0u8; layout.byte_len];
    let layer_visibility = compute_layer_visibility(document);

    for frame_index in 0..document.frames.len() {
        let cell_column = (frame_index as u32) % layout.columns;
        let cell_row = (frame_index as u32) / layout.columns;
        let cell_origin_x = cell_column * document.canvas_width;
        let cell_origin_y = cell_row * document.canvas_height;

        for (layer_index, layer) in document.layers.iter().enumerate() {
            if !layer_visibility[layer_index] {
                continue;
            }
            let Some(cel) = document.frames[frame_index]
                .cels
                .iter()
                .find(|candidate| candidate.layer_index == layer_index)
            else {
                continue;
            };
            let Some((cel_width, cel_height, cel_pixels)) = resolve_cel_image(document, cel) else {
                continue;
            };
            blit_cel_onto_cell(
                document,
                layer,
                cel,
                &CelImage {
                    width: cel_width,
                    height: cel_height,
                    pixels: cel_pixels,
                },
                &mut SheetTarget {
                    origin_x: cell_origin_x,
                    origin_y: cell_origin_y,
                    sheet_width: layout.width,
                    rgba: &mut rgba,
                },
            );
        }
    }

    let grid = SheetGrid::from_cell_size(
        layout.width,
        layout.height,
        document.canvas_width,
        document.canvas_height,
    );

    Ok(AsepriteSheet {
        width: layout.width,
        height: layout.height,
        rgba,
        grid,
        frame_count: document.frames.len() as u32,
        clips,
    })
}

fn compute_layer_visibility(document: &ParsedDocument) -> Vec<bool> {
    let mut visible = Vec::with_capacity(document.layers.len());
    let mut excluded_group_level: Option<u16> = None;

    for layer in &document.layers {
        if let Some(group_level) = excluded_group_level {
            if layer.child_level <= group_level {
                excluded_group_level = None;
            }
        }
        let inherited_excluded = excluded_group_level.is_some();
        if layer.is_group && (!layer.visible || layer.is_reference) && excluded_group_level.is_none() {
            excluded_group_level = Some(layer.child_level);
        }
        let drawable = !layer.is_group && !layer.is_reference && !inherited_excluded && layer.visible;
        visible.push(drawable);
    }
    visible
}

fn resolve_cel_image<'a>(
    document: &'a ParsedDocument,
    cel: &'a ParsedCel,
) -> Option<(u16, u16, &'a [u8])> {
    match &cel.content {
        CelContent::Image {
            width,
            height,
            pixels,
        } => Some((*width, *height, pixels.as_slice())),
        CelContent::Linked { target_frame } => {
            let target_cel = document.frames[*target_frame]
                .cels
                .iter()
                .find(|candidate| candidate.layer_index == cel.layer_index)?;
            match &target_cel.content {
                CelContent::Image {
                    width,
                    height,
                    pixels,
                } => Some((*width, *height, pixels.as_slice())),
                CelContent::Linked { .. } => None,
            }
        }
    }
}

struct CelImage<'a> {
    width: u16,
    height: u16,
    pixels: &'a [u8],
}

struct SheetTarget<'a> {
    origin_x: u32,
    origin_y: u32,
    sheet_width: u32,
    rgba: &'a mut [u8],
}

fn blit_cel_onto_cell(
    document: &ParsedDocument,
    layer: &ParsedLayer,
    cel: &ParsedCel,
    image: &CelImage<'_>,
    target: &mut SheetTarget<'_>,
) {
    let cel_left = i32::from(cel.x);
    let cel_top = i32::from(cel.y);
    let cel_right = cel_left + i32::from(image.width);
    let cel_bottom = cel_top + i32::from(image.height);

    let canvas_width = document.canvas_width as i32;
    let canvas_height = document.canvas_height as i32;

    let clip_left = cel_left.max(0);
    let clip_top = cel_top.max(0);
    let clip_right = cel_right.min(canvas_width);
    let clip_bottom = cel_bottom.min(canvas_height);

    if clip_left >= clip_right || clip_top >= clip_bottom {
        return;
    }

    let bytes_per_pixel = document.color_depth.bytes_per_pixel();
    let effective_opacity = multiply_unorm8(layer.opacity, cel.opacity);

    for canvas_y in clip_top..clip_bottom {
        let cel_y = (canvas_y - cel_top) as usize;
        let sheet_y = target.origin_y as usize + canvas_y as usize;
        for canvas_x in clip_left..clip_right {
            let cel_x = (canvas_x - cel_left) as usize;
            let source_offset = (cel_y * usize::from(image.width) + cel_x) * bytes_per_pixel;
            let sheet_x = target.origin_x as usize + canvas_x as usize;
            let destination_offset = (sheet_y * target.sheet_width as usize + sheet_x) * 4;
            let destination_pixel = &mut target.rgba[destination_offset..destination_offset + 4];
            let source_bytes = &image.pixels[source_offset..source_offset + bytes_per_pixel];

            if document.color_depth == ColorDepth::Indexed {
                blit_indexed_pixel(document, layer.is_background, source_bytes[0], destination_pixel);
            } else {
                let source_pixel = decode_color_pixel(document.color_depth, source_bytes);
                blend_normal_pixel(destination_pixel, source_pixel, effective_opacity);
            }
        }
    }
}

fn blit_indexed_pixel(
    document: &ParsedDocument,
    is_background: bool,
    palette_index: u8,
    destination: &mut [u8],
) {
    if !is_background && palette_index == document.transparent_index {
        return;
    }
    let entry = document
        .palette
        .get(usize::from(palette_index))
        .copied()
        .unwrap_or([0, 0, 0, 0]);
    if entry[3] == 0 {
        destination.copy_from_slice(&[0, 0, 0, 0]);
    } else {
        destination.copy_from_slice(&entry);
    }
}

fn decode_color_pixel(color_depth: ColorDepth, pixel_bytes: &[u8]) -> [u8; 4] {
    match color_depth {
        ColorDepth::Rgba => [
            pixel_bytes[0],
            pixel_bytes[1],
            pixel_bytes[2],
            pixel_bytes[3],
        ],
        ColorDepth::Grayscale => [
            pixel_bytes[0],
            pixel_bytes[0],
            pixel_bytes[0],
            pixel_bytes[1],
        ],
        ColorDepth::Indexed => [0, 0, 0, 0],
    }
}

fn blend_normal_pixel(destination: &mut [u8], source: [u8; 4], effective_opacity: u8) {
    let source_alpha = multiply_unorm8(source[3], effective_opacity);
    if source_alpha == 0 {
        return;
    }

    let destination_alpha = destination[3];
    if destination_alpha == 0 {
        destination[0] = source[0];
        destination[1] = source[1];
        destination[2] = source[2];
        destination[3] = source_alpha;
        return;
    }

    if source_alpha == 255 {
        destination[0] = source[0];
        destination[1] = source[1];
        destination[2] = source[2];
        destination[3] = 255;
        return;
    }

    // Match Aseprite's signed integer division (`backdrop + (source - backdrop) * alpha / result_alpha`)
    // rather than symmetric rounding, so translucent overlaps stay pixel-identical to Aseprite's export.
    let result_alpha = i32::from(source_alpha) + i32::from(destination_alpha)
        - i32::from(multiply_unorm8(destination_alpha, source_alpha));
    let blend_channel = |destination_channel: u8, source_channel: u8| -> u8 {
        let backdrop = i32::from(destination_channel);
        let source_value = i32::from(source_channel);
        (backdrop + (source_value - backdrop) * i32::from(source_alpha) / result_alpha) as u8
    };

    destination[0] = blend_channel(destination[0], source[0]);
    destination[1] = blend_channel(destination[1], source[1]);
    destination[2] = blend_channel(destination[2], source[2]);
    destination[3] = result_alpha as u8;
}

#[inline]
fn multiply_unorm8(left: u8, right: u8) -> u8 {
    let product = u32::from(left) * u32::from(right) + 0x80;
    (((product >> 8) + product) >> 8) as u8
}
