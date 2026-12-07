//! Binary parser for the Aseprite header, frames, layers, cels, tags, and palettes.

use std::io::Read;

use flate2::read::ZlibDecoder;

use super::{
    compute_sheet_layout, AsepriteError, ByteReader, CelContent, ChunkSlice, ColorDepth,
    ParsedCel, ParsedDocument, ParsedFrame, ParsedLayer, ParsedTag, MAX_CANVAS_SIDE,
    MAX_CEL_SIDE, MAX_DECODED_BYTES, MAX_FRAMES, MAX_LAYERS, MAX_TAGS, MAX_TOTAL_CELS,
};

const FILE_HEADER_BYTES: usize = 128;
const FRAME_HEADER_BYTES: usize = 16;
const CHUNK_HEADER_BYTES: usize = 6;
const FILE_MAGIC: u16 = 0xA5E0;
const FRAME_MAGIC: u16 = 0xF1FA;
const HEADER_FLAG_LAYER_OPACITY_VALID: u32 = 1;
const HEADER_FLAG_COMPOSITE_GROUPS: u32 = 1 << 1;

const CHUNK_OLD_PALETTE_256: u16 = 0x0004;
const CHUNK_OLD_PALETTE_64: u16 = 0x0011;
const CHUNK_LAYER: u16 = 0x2004;
const CHUNK_CEL: u16 = 0x2005;
const CHUNK_TAGS: u16 = 0x2018;
const CHUNK_PALETTE: u16 = 0x2019;

const LAYER_FLAG_VISIBLE: u16 = 1 << 0;
const LAYER_FLAG_BACKGROUND: u16 = 1 << 3;
const LAYER_FLAG_REFERENCE: u16 = 1 << 6;

const LAYER_TYPE_NORMAL: u16 = 0;
const LAYER_TYPE_GROUP: u16 = 1;
const LAYER_TYPE_TILEMAP: u16 = 2;

const CEL_TYPE_RAW: u16 = 0;
const CEL_TYPE_LINKED: u16 = 1;
const CEL_TYPE_COMPRESSED_IMAGE: u16 = 2;
const CEL_TYPE_COMPRESSED_TILEMAP: u16 = 3;

const PALETTE_ENTRY_HAS_NAME: u16 = 1 << 0;
const MAX_PALETTE_ENTRIES: usize = 65_536;

struct ParseState {
    color_depth: ColorDepth,
    layer_opacity_valid: bool,
    composite_groups: bool,
    layers: Vec<ParsedLayer>,
    frames: Vec<ParsedFrame>,
    tags: Vec<ParsedTag>,
    new_palette: Option<Vec<[u8; 4]>>,
    old_palette: Option<Vec<[u8; 4]>>,
    total_decoded_bytes: usize,
    total_cels: usize,
}

/// Parse the entire `.aseprite` stream into validated layers, frames, cels, tags, and palette.
pub(crate) fn parse_document(
    label: &str,
    bytes: &[u8],
    max_texture_dimension: u32,
) -> Result<ParsedDocument, AsepriteError> {
    let mut reader = ByteReader::at_offset(label, bytes);
    let _file_size = reader.read_u32()?;
    let magic = reader.read_u16()?;
    if magic != FILE_MAGIC {
        return Err(AsepriteError::invalid(
            label,
            format!("invalid Aseprite header magic 0x{magic:04X} (expected 0x{FILE_MAGIC:04X})"),
        ));
    }

    let frame_count = u32::from(reader.read_u16()?);
    let canvas_width = u32::from(reader.read_u16()?);
    let canvas_height = u32::from(reader.read_u16()?);
    let raw_color_depth = reader.read_u16()?;
    let header_flags = reader.read_u32()?;
    let _speed = reader.read_u16()?;
    reader.skip(8)?;
    let transparent_index = reader.read_u8()?;
    reader.skip(FILE_HEADER_BYTES - 29)?;

    validate_header_limits(label, frame_count, canvas_width, canvas_height)?;
    let layout = compute_sheet_layout(
        label,
        canvas_width,
        canvas_height,
        frame_count,
        max_texture_dimension,
    )?;
    let color_depth = match raw_color_depth {
        32 => ColorDepth::Rgba,
        16 => ColorDepth::Grayscale,
        8 => ColorDepth::Indexed,
        other => {
            return Err(AsepriteError::invalid(
                label,
                format!("unsupported color depth {other} bpp (expected 8, 16, or 32)"),
            ));
        }
    };

    let mut state = ParseState {
        color_depth,
        layer_opacity_valid: (header_flags & HEADER_FLAG_LAYER_OPACITY_VALID) != 0,
        composite_groups: (header_flags & HEADER_FLAG_COMPOSITE_GROUPS) != 0,
        layers: Vec::new(),
        frames: Vec::with_capacity(frame_count as usize),
        tags: Vec::new(),
        new_palette: None,
        old_palette: None,
        total_decoded_bytes: layout.byte_len,
        total_cels: 0,
    };

    for frame_index in 0..frame_count as usize {
        parse_frame(label, &mut reader, frame_index, &mut state)?;
    }

    Ok(ParsedDocument {
        canvas_width,
        canvas_height,
        layout,
        color_depth,
        transparent_index,
        layers: state.layers,
        frames: state.frames,
        tags: state.tags,
        palette: state.new_palette.or(state.old_palette).unwrap_or_default(),
    })
}

fn parse_frame(
    label: &str,
    reader: &mut ByteReader<'_>,
    frame_index: usize,
    state: &mut ParseState,
) -> Result<(), AsepriteError> {
    let frame_start_offset = reader.file_offset();
    let frame_byte_length = usize::try_from(reader.read_u32()?)
        .map_err(|_| AsepriteError::invalid(label, format!("frame {frame_index} length overflows")))?;
    if frame_byte_length < FRAME_HEADER_BYTES {
        return Err(AsepriteError::invalid(
            label,
            format!("frame {frame_index} declares {frame_byte_length} bytes (< {FRAME_HEADER_BYTES})"),
        ));
    }
    let frame_magic = reader.read_u16()?;
    if frame_magic != FRAME_MAGIC {
        return Err(AsepriteError::invalid(
            label,
            format!("frame {frame_index} has invalid magic 0x{frame_magic:04X} (expected 0x{FRAME_MAGIC:04X})"),
        ));
    }
    let old_chunk_count = reader.read_u16()?;
    let duration_ms = reader.read_u16()?;
    reader.skip(2)?;
    let new_chunk_count = reader.read_u32()?;

    let body_length = frame_byte_length - FRAME_HEADER_BYTES;
    let frame_body = reader.take_slice(body_length)?;
    let chunk_count = if new_chunk_count != 0 { new_chunk_count } else { u32::from(old_chunk_count) };
    if u64::from(chunk_count) * CHUNK_HEADER_BYTES as u64 > body_length as u64 {
        return Err(AsepriteError::invalid(
            label,
            format!("frame {frame_index} declares {chunk_count} chunks in {body_length} payload bytes"),
        ));
    }

    let mut frame_reader = ByteReader::new(label, frame_body, frame_start_offset + FRAME_HEADER_BYTES);
    let mut cels = Vec::new();
    for chunk_index in 0..chunk_count {
        let chunk_size = usize::try_from(frame_reader.read_u32()?)
            .map_err(|_| AsepriteError::invalid(label, format!("frame {frame_index} chunk {chunk_index} overflows")))?;
        let chunk_type = frame_reader.read_u16()?;
        if chunk_size < CHUNK_HEADER_BYTES {
            return Err(AsepriteError::invalid(
                label,
                format!("frame {frame_index} chunk {chunk_index} size {chunk_size} is smaller than header"),
            ));
        }
        let payload_length = chunk_size - CHUNK_HEADER_BYTES;
        if payload_length > frame_reader.remaining() {
            return Err(AsepriteError::invalid(
                label,
                format!("frame {frame_index} chunk {chunk_index} (0x{chunk_type:04X}) extends past frame boundary"),
            ));
        }
        let base_offset = frame_reader.file_offset();
        let chunk = ChunkSlice { base_offset, payload: frame_reader.take_slice(payload_length)? };
        dispatch_chunk(label, frame_index, chunk_type, chunk, state, &mut cels)?;
    }

    state.frames.push(ParsedFrame { duration_ms, cels });
    Ok(())
}

fn dispatch_chunk(
    label: &str,
    frame_index: usize,
    chunk_type: u16,
    chunk: ChunkSlice<'_>,
    state: &mut ParseState,
    cels: &mut Vec<ParsedCel>,
) -> Result<(), AsepriteError> {
    match chunk_type {
        CHUNK_LAYER => {
            if state.layers.len() >= MAX_LAYERS {
                return Err(AsepriteError::limit_exceeded(
                    label,
                    format!("layer count exceeds the {MAX_LAYERS}-layer limit"),
                ));
            }
            state.layers.push(parse_layer_chunk(
                label,
                chunk,
                state.layer_opacity_valid,
                state.composite_groups,
                state.color_depth,
            )?);
        }
        CHUNK_CEL => {
            if state.total_cels >= MAX_TOTAL_CELS {
                return Err(AsepriteError::limit_exceeded(
                    label,
                    format!("total cel count exceeds the {MAX_TOTAL_CELS}-cel limit"),
                ));
            }
            state.total_cels += 1;
            cels.push(parse_cel_chunk(label, frame_index, chunk, state)?);
        }
        CHUNK_TAGS => parse_tags_chunk(label, chunk, &mut state.tags)?,
        CHUNK_PALETTE => {
            ensure_frame_zero_palette(label, frame_index)?;
            parse_palette_chunk(label, chunk, state.new_palette.get_or_insert_with(Vec::new))?;
        }
        CHUNK_OLD_PALETTE_256 | CHUNK_OLD_PALETTE_64 => {
            ensure_frame_zero_palette(label, frame_index)?;
            parse_old_palette_chunk(
                label,
                chunk,
                chunk_type == CHUNK_OLD_PALETTE_64,
                state.old_palette.get_or_insert_with(Vec::new),
            )?;
        }
        _ => {}
    }
    Ok(())
}

fn ensure_frame_zero_palette(label: &str, frame_index: usize) -> Result<(), AsepriteError> {
    if frame_index > 0 {
        return Err(AsepriteError::unsupported(
            label,
            format!("palette chunk in frame {frame_index} is unsupported (palette changes after frame 0 are refused)"),
        ));
    }
    Ok(())
}

fn validate_header_limits(
    label: &str,
    frame_count: u32,
    canvas_width: u32,
    canvas_height: u32,
) -> Result<(), AsepriteError> {
    if canvas_width == 0 || canvas_height == 0 {
        return Err(AsepriteError::invalid(label, format!("canvas size must be non-zero, got {canvas_width}x{canvas_height}")));
    }
    if canvas_width > MAX_CANVAS_SIDE || canvas_height > MAX_CANVAS_SIDE {
        return Err(AsepriteError::limit_exceeded(label, format!("canvas size {canvas_width}x{canvas_height} exceeds {MAX_CANVAS_SIDE}px")));
    }
    if frame_count == 0 {
        return Err(AsepriteError::invalid(label, "sprite contains 0 frames"));
    }
    if frame_count > MAX_FRAMES {
        return Err(AsepriteError::limit_exceeded(label, format!("frame count {frame_count} exceeds {MAX_FRAMES}")));
    }
    Ok(())
}

fn parse_layer_chunk(
    label: &str,
    chunk: ChunkSlice<'_>,
    layer_opacity_valid: bool,
    composite_groups: bool,
    color_depth: ColorDepth,
) -> Result<ParsedLayer, AsepriteError> {
    let mut reader = ByteReader::from_chunk(label, chunk);
    let flags = reader.read_u16()?;
    let layer_type = reader.read_u16()?;
    let child_level = reader.read_u16()?;
    let _default_width = reader.read_u16()?;
    let _default_height = reader.read_u16()?;
    let blend_mode = reader.read_u16()?;
    let raw_opacity = reader.read_u8()?;
    reader.skip(3)?;
    let name = reader.read_string("layer name")?;

    if layer_type == LAYER_TYPE_TILEMAP {
        return Err(AsepriteError::unsupported(label, format!("layer `{name}` is a tilemap; export it as a PNG")));
    }
    if layer_type != LAYER_TYPE_NORMAL && layer_type != LAYER_TYPE_GROUP {
        return Err(AsepriteError::unsupported(label, format!("layer `{name}` has unsupported layer type {layer_type}")));
    }
    if blend_mode != 0 {
        return Err(AsepriteError::unsupported(label, format!("layer `{name}` uses blend mode {blend_mode}; only Normal is supported")));
    }

    let opacity = if layer_opacity_valid { raw_opacity } else { 255 };
    let is_group = layer_type == LAYER_TYPE_GROUP;
    if is_group && composite_groups {
        return Err(AsepriteError::unsupported(
            label,
            format!("group layer `{name}` uses separate group compositing (header flag 2), which is not supported"),
        ));
    }
    if is_group && opacity < 255 {
        return Err(AsepriteError::unsupported(label, format!("group layer `{name}` has opacity {opacity}; only 255 is supported")));
    }
    if color_depth == ColorDepth::Indexed && opacity < 255 {
        return Err(AsepriteError::unsupported(label, format!("indexed layer `{name}` has opacity {opacity}; only 255 is supported")));
    }

    Ok(ParsedLayer {
        visible: (flags & LAYER_FLAG_VISIBLE) != 0,
        is_background: (flags & LAYER_FLAG_BACKGROUND) != 0,
        is_reference: (flags & LAYER_FLAG_REFERENCE) != 0,
        is_group,
        child_level,
        opacity,
        name,
    })
}

fn parse_cel_chunk(
    label: &str,
    frame_index: usize,
    chunk: ChunkSlice<'_>,
    state: &mut ParseState,
) -> Result<ParsedCel, AsepriteError> {
    let mut reader = ByteReader::from_chunk(label, chunk);
    let layer_index = usize::from(reader.read_u16()?);
    let layer = state.layers.get(layer_index).ok_or_else(|| {
        AsepriteError::invalid(label, format!("frame {frame_index} cel references unknown layer index {layer_index}"))
    })?;
    let layer_name = &layer.name;
    let position_x = reader.read_i16()?;
    let position_y = reader.read_i16()?;
    let opacity = reader.read_u8()?;
    let cel_type = reader.read_u16()?;
    let z_index = reader.read_i16()?;
    reader.skip(5)?;

    if z_index != 0 {
        return Err(AsepriteError::unsupported(label, format!("layer `{layer_name}` in frame {frame_index} has nonzero cel z-index {z_index}")));
    }
    if state.color_depth == ColorDepth::Indexed && opacity < 255 {
        return Err(AsepriteError::unsupported(label, format!("indexed cel on layer `{layer_name}` in frame {frame_index} has opacity {opacity}; only 255 is supported")));
    }

    let content = match cel_type {
        CEL_TYPE_COMPRESSED_TILEMAP => {
            return Err(AsepriteError::unsupported(label, format!("layer `{layer_name}` in frame {frame_index} contains a tilemap cel; export it as a PNG")));
        }
        CEL_TYPE_LINKED => parse_linked_cel(label, frame_index, layer_index, layer_name, &mut reader, &state.frames)?,
        CEL_TYPE_RAW | CEL_TYPE_COMPRESSED_IMAGE => parse_image_cel(
            label,
            frame_index,
            layer_name,
            cel_type == CEL_TYPE_COMPRESSED_IMAGE,
            state.color_depth,
            &mut reader,
            &mut state.total_decoded_bytes,
        )?,
        other => {
            return Err(AsepriteError::unsupported(label, format!("cel on layer `{layer_name}` in frame {frame_index} uses unsupported type {other}")));
        }
    };

    Ok(ParsedCel { layer_index, x: position_x, y: position_y, opacity, content })
}

fn parse_linked_cel(
    label: &str,
    frame_index: usize,
    layer_index: usize,
    layer_name: &str,
    reader: &mut ByteReader<'_>,
    earlier_frames: &[ParsedFrame],
) -> Result<CelContent, AsepriteError> {
    let target_frame = usize::from(reader.read_u16()?);
    if target_frame >= frame_index {
        return Err(AsepriteError::invalid(
            label,
            format!("linked cel on layer `{layer_name}` in frame {frame_index} targets non-earlier frame {target_frame}"),
        ));
    }
    match earlier_frames[target_frame].cels.iter().find(|candidate| candidate.layer_index == layer_index) {
        Some(ParsedCel { content: CelContent::Image { .. }, .. }) => Ok(CelContent::Linked { target_frame }),
        Some(ParsedCel { content: CelContent::Linked { .. }, .. }) => Err(AsepriteError::invalid(
            label,
            format!("linked cel on layer `{layer_name}` in frame {frame_index} chains to another linked cel in frame {target_frame}"),
        )),
        None => Err(AsepriteError::invalid(
            label,
            format!("linked cel on layer `{layer_name}` in frame {frame_index} references missing cel in frame {target_frame}"),
        )),
    }
}

fn parse_image_cel(
    label: &str,
    frame_index: usize,
    layer_name: &str,
    compressed: bool,
    color_depth: ColorDepth,
    reader: &mut ByteReader<'_>,
    total_decoded_bytes: &mut usize,
) -> Result<CelContent, AsepriteError> {
    let cel_width = reader.read_u16()?;
    let cel_height = reader.read_u16()?;
    if cel_width == 0 || cel_height == 0 {
        return Err(AsepriteError::invalid(
            label,
            format!("cel on layer `{layer_name}` in frame {frame_index} has zero dimension {cel_width}x{cel_height}"),
        ));
    }
    if u32::from(cel_width) > MAX_CEL_SIDE || u32::from(cel_height) > MAX_CEL_SIDE {
        return Err(AsepriteError::limit_exceeded(
            label,
            format!("cel on layer `{layer_name}` in frame {frame_index} is {cel_width}x{cel_height}, exceeding {MAX_CEL_SIDE}px"),
        ));
    }
    let expected_bytes = usize::from(cel_width)
        .checked_mul(usize::from(cel_height))
        .and_then(|pixel_count| pixel_count.checked_mul(color_depth.bytes_per_pixel()))
        .ok_or_else(|| AsepriteError::limit_exceeded(label, format!("cel on layer `{layer_name}` in frame {frame_index} size overflows")))?;
    let new_total = total_decoded_bytes
        .checked_add(expected_bytes)
        .filter(|total| *total <= MAX_DECODED_BYTES)
        .ok_or_else(|| AsepriteError::limit_exceeded(label, format!("decoded cels exceed {MAX_DECODED_BYTES} bytes at `{layer_name}` frame {frame_index}")))?;
    *total_decoded_bytes = new_total;

    let remaining_payload = reader.take_slice(reader.remaining())?;
    let pixels = if !compressed {
        if remaining_payload.len() != expected_bytes {
            return Err(AsepriteError::invalid(
                label,
                format!("raw cel on `{layer_name}` frame {frame_index} has {} bytes, expected {expected_bytes}", remaining_payload.len()),
            ));
        }
        remaining_payload.to_vec()
    } else {
        let mut decoder = ZlibDecoder::new(remaining_payload).take(expected_bytes as u64 + 1);
        let mut inflated = Vec::with_capacity(expected_bytes);
        decoder.read_to_end(&mut inflated).map_err(|error| {
            AsepriteError::invalid(label, format!("compressed cel on `{layer_name}` frame {frame_index} zlib error: {error}"))
        })?;
        if inflated.len() != expected_bytes {
            return Err(AsepriteError::invalid(
                label,
                format!("compressed cel on `{layer_name}` frame {frame_index} inflated to {} bytes, expected {expected_bytes}", inflated.len()),
            ));
        }
        inflated
    };

    Ok(CelContent::Image { width: cel_width, height: cel_height, pixels })
}

fn parse_tags_chunk(label: &str, chunk: ChunkSlice<'_>, tags: &mut Vec<ParsedTag>) -> Result<(), AsepriteError> {
    let mut reader = ByteReader::from_chunk(label, chunk);
    let tag_count = usize::from(reader.read_u16()?);
    let total_tags = tags.len().checked_add(tag_count).filter(|total| *total <= MAX_TAGS);
    if total_tags.is_none() {
        return Err(AsepriteError::limit_exceeded(
            label,
            format!("tag count exceeds the {MAX_TAGS}-tag limit"),
        ));
    }
    reader.skip(8)?;
    for _ in 0..tag_count {
        let from_frame = reader.read_u16()?;
        let to_frame = reader.read_u16()?;
        let direction = reader.read_u8()?;
        let repeat = reader.read_u16()?;
        reader.skip(10)?;
        let name = reader.read_string("tag name")?;
        tags.push(ParsedTag { name, from_frame, to_frame, direction, repeat });
    }
    Ok(())
}

fn parse_palette_chunk(label: &str, chunk: ChunkSlice<'_>, palette: &mut Vec<[u8; 4]>) -> Result<(), AsepriteError> {
    let mut reader = ByteReader::from_chunk(label, chunk);
    let palette_size = reader.read_u32()?;
    let first_index = reader.read_u32()? as usize;
    let last_index = reader.read_u32()? as usize;
    reader.skip(8)?;

    if (palette_size == 0 || first_index > last_index) && reader.remaining() == 0 {
        return Ok(());
    }
    if last_index < first_index {
        return Err(AsepriteError::invalid(label, format!("palette range {first_index}..={last_index} is inverted")));
    }
    if last_index >= MAX_PALETTE_ENTRIES {
        return Err(AsepriteError::limit_exceeded(label, format!("palette last index {last_index} reaches or exceeds {MAX_PALETTE_ENTRIES} entries")));
    }
    let entry_count = last_index - first_index + 1;
    let target_len = last_index + 1;
    if entry_count.saturating_mul(6) > reader.remaining() {
        return Err(AsepriteError::Truncated { label: label.to_string(), offset: reader.file_offset(), needed: entry_count * 6 });
    }
    if palette.len() < target_len {
        palette.resize(target_len, [0, 0, 0, 0]);
    }

    for slot in &mut palette[first_index..=last_index] {
        let entry_flags = reader.read_u16()?;
        let red = reader.read_u8()?;
        let green = reader.read_u8()?;
        let blue = reader.read_u8()?;
        let alpha = reader.read_u8()?;
        if (entry_flags & PALETTE_ENTRY_HAS_NAME) != 0 {
            let _name = reader.read_string("palette entry name")?;
        }
        *slot = [red, green, blue, alpha];
    }
    Ok(())
}

fn parse_old_palette_chunk(
    label: &str,
    chunk: ChunkSlice<'_>,
    six_bit_channels: bool,
    palette: &mut Vec<[u8; 4]>,
) -> Result<(), AsepriteError> {
    let mut reader = ByteReader::from_chunk(label, chunk);
    let packet_count = reader.read_u16()?;
    let mut palette_index: usize = 0;

    for _ in 0..packet_count {
        let skip_count = usize::from(reader.read_u8()?);
        let raw_count = reader.read_u8()?;
        let color_count = if raw_count == 0 { 256 } else { usize::from(raw_count) };
        palette_index = palette_index
            .checked_add(skip_count)
            .ok_or_else(|| AsepriteError::limit_exceeded(label, "old palette skip overflows palette index"))?;
        let target_len = palette_index.saturating_add(color_count);
        if target_len > MAX_PALETTE_ENTRIES {
            return Err(AsepriteError::limit_exceeded(label, format!("old palette size {target_len} exceeds {MAX_PALETTE_ENTRIES} entries")));
        }
        if color_count.saturating_mul(3) > reader.remaining() {
            return Err(AsepriteError::Truncated { label: label.to_string(), offset: reader.file_offset(), needed: color_count * 3 });
        }
        if palette.len() < target_len {
            palette.resize(target_len, [0, 0, 0, 0]);
        }
        for slot in &mut palette[palette_index..target_len] {
            let scale = |channel: u8| if six_bit_channels { let clamped = channel & 0x3F; (clamped << 2) | (clamped >> 4) } else { channel };
            let raw_red = reader.read_u8()?;
            let raw_green = reader.read_u8()?;
            let raw_blue = reader.read_u8()?;
            *slot = [scale(raw_red), scale(raw_green), scale(raw_blue), 255];
        }
        palette_index = target_len;
    }
    Ok(())
}
