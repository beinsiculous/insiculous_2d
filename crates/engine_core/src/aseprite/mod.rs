//! Binary decoder for `.aseprite` / `.ase` sprite-sheet masters.
//!
//! Reads a pure byte slice of an Aseprite master without touching disk or GPU,
//! validates dimensions and chunk bounds before allocating, enforces the
//! engine's shared clip grammar, and composes all frames into a 4-column RGBA
//! sprite sheet matching the layout produced by Aseprite's row-major exporter.

mod chunks;
mod clips;
mod composite;
#[cfg(test)]
mod tests;

use common::SheetGrid;
use ecs::sprite_components::AnimationClip;

/// Maximum accepted encoded `.aseprite` byte length (64 MiB).
pub const MAX_ENCODED_BYTES: usize = 64 * 1024 * 1024;
/// Maximum canvas width or height accepted by the decoder.
pub const MAX_CANVAS_SIDE: u32 = 4096;
/// Maximum frame count accepted by the decoder.
pub const MAX_FRAMES: u32 = 1024;
/// Maximum cel image width or height accepted by the decoder.
pub const MAX_CEL_SIDE: u32 = 4096;
/// Maximum total decoded pixel buffer budget across cels and composed output (64 MiB).
pub const MAX_DECODED_BYTES: usize = 64 * 1024 * 1024;
/// Maximum layer count accepted per master.
pub const MAX_LAYERS: usize = 1024;
/// Maximum tag count accepted per master.
pub const MAX_TAGS: usize = 1024;
/// Maximum total cel chunk count accepted across all frames.
pub const MAX_TOTAL_CELS: usize = 65_536;
/// Maximum total expanded frame index count across all animation tags.
pub const MAX_TOTAL_CLIP_FRAMES: usize = 65_536;
/// Column count of a composed sprite sheet grid, for all but the tallest sheets.
pub const SHEET_COLUMNS: u32 = 4;
/// Height in pixels past which a sheet takes more columns. Fixed, rather than the device's own
/// limit, so that a master is laid out alike everywhere.
pub const SHEET_TALLEST: u32 = 8192;

/// Composed RGBA sprite sheet and animation metadata decoded from an Aseprite master.
#[derive(Debug, Clone, PartialEq)]
pub struct AsepriteSheet {
    /// Total composed sheet width in pixels.
    pub width: u32,
    /// Total composed sheet height in pixels.
    pub height: u32,
    /// Tightly packed row-major RGBA8 pixel bytes (`width * height * 4`).
    pub rgba: Vec<u8>,
    /// Cell grid aligned to the original Aseprite canvas size in 4-column rows.
    pub grid: SheetGrid,
    /// Number of source frames, excluding padding cells in the last row.
    pub frame_count: u32,
    /// Named animation clips parsed from frame tags in declaration order.
    pub clips: Vec<(String, AnimationClip)>,
}

/// Failure returned when decoding or validating an `.aseprite` master.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AsepriteError {
    /// Input ended before the required header, frame, or chunk bytes could be read.
    #[error("{label}: truncated at byte {offset} (needed {needed} bytes)")]
    Truncated {
        /// File path or diagnostic label identifying the source input.
        label: String,
        /// Byte offset in the encoded stream where reading stopped.
        offset: usize,
        /// Additional bytes required at that offset.
        needed: usize,
    },
    /// Structural corruption, invalid chunk length, failed decompression, or bad tag grammar.
    #[error("{label}: {message}")]
    InvalidFormat {
        /// File path or diagnostic label identifying the source input.
        label: String,
        /// Single-sentence description of the malformed data.
        message: String,
    },
    /// A declared dimension, count, or byte budget exceeded safe decoder limits.
    #[error("{label}: {message}")]
    LimitExceeded {
        /// File path or diagnostic label identifying the source input.
        label: String,
        /// Single-sentence description of the limit that was exceeded.
        message: String,
    },
    /// Valid Aseprite feature outside the engine's supported subset.
    #[error("{label}: {message}")]
    Unsupported {
        /// File path or diagnostic label identifying the source input.
        label: String,
        /// Single-sentence description naming the layer, frame, or feature.
        message: String,
    },
}

impl AsepriteError {
    pub(crate) fn invalid(label: &str, message: impl Into<String>) -> Self {
        Self::InvalidFormat {
            label: label.to_string(),
            message: message.into(),
        }
    }

    pub(crate) fn limit_exceeded(label: &str, message: impl Into<String>) -> Self {
        Self::LimitExceeded {
            label: label.to_string(),
            message: message.into(),
        }
    }

    pub(crate) fn unsupported(label: &str, message: impl Into<String>) -> Self {
        Self::Unsupported {
            label: label.to_string(),
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ColorDepth {
    Rgba,
    Grayscale,
    Indexed,
}

impl ColorDepth {
    pub(crate) fn bytes_per_pixel(self) -> usize {
        match self {
            Self::Rgba => 4,
            Self::Grayscale => 2,
            Self::Indexed => 1,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ParsedLayer {
    pub(crate) visible: bool,
    pub(crate) is_background: bool,
    pub(crate) is_reference: bool,
    pub(crate) is_group: bool,
    pub(crate) child_level: u16,
    pub(crate) opacity: u8,
    pub(crate) name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CelContent {
    Image { width: u16, height: u16, pixels: Vec<u8> },
    Linked { target_frame: usize },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ParsedCel {
    pub(crate) layer_index: usize,
    pub(crate) x: i16,
    pub(crate) y: i16,
    pub(crate) opacity: u8,
    pub(crate) content: CelContent,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ParsedFrame {
    pub(crate) duration_ms: u16,
    pub(crate) cels: Vec<ParsedCel>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ParsedTag {
    pub(crate) name: String,
    pub(crate) from_frame: u16,
    pub(crate) to_frame: u16,
    pub(crate) direction: u8,
    pub(crate) repeat: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SheetLayout {
    pub(crate) columns: u32,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) byte_len: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ParsedDocument {
    pub(crate) canvas_width: u32,
    pub(crate) canvas_height: u32,
    pub(crate) layout: SheetLayout,
    pub(crate) color_depth: ColorDepth,
    pub(crate) transparent_index: u8,
    pub(crate) layers: Vec<ParsedLayer>,
    pub(crate) frames: Vec<ParsedFrame>,
    pub(crate) tags: Vec<ParsedTag>,
    pub(crate) palette: Vec<[u8; 4]>,
}

/// Four, unless the sheet would then stand taller than [`SHEET_TALLEST`]. Such a sheet takes enough
/// columns, in fours, to stand at half that. The art pipeline's exporter follows the same rule, and a
/// master is only interchangeable with its exported PNG while the two agree.
pub(crate) fn sheet_columns(frame_count: u32, cell_height: u32) -> u32 {
    let height_at = |columns: u32| u64::from(frame_count.div_ceil(columns)) * u64::from(cell_height);
    let mut columns = SHEET_COLUMNS;
    if height_at(columns) > u64::from(SHEET_TALLEST) {
        while height_at(columns) > u64::from(SHEET_TALLEST / 2) && columns < frame_count {
            columns += SHEET_COLUMNS;
        }
    }
    columns
}

pub(crate) fn compute_sheet_layout(
    label: &str,
    canvas_width: u32,
    canvas_height: u32,
    frame_count: u32,
    max_texture_dimension: u32,
) -> Result<SheetLayout, AsepriteError> {
    let full_row = sheet_columns(frame_count, canvas_height);
    let columns = frame_count.clamp(1, full_row);
    let rows = frame_count.div_ceil(full_row).max(1);
    let width = canvas_width
        .checked_mul(columns)
        .ok_or_else(|| AsepriteError::limit_exceeded(label, "composed sheet width overflows u32"))?;
    let height = canvas_height
        .checked_mul(rows)
        .ok_or_else(|| AsepriteError::limit_exceeded(label, "composed sheet height overflows u32"))?;
    if width > max_texture_dimension || height > max_texture_dimension {
        return Err(AsepriteError::limit_exceeded(
            label,
            format!(
                "composed sheet {width}x{height} exceeds GPU max texture dimension {max_texture_dimension}"
            ),
        ));
    }
    let byte_len = usize::try_from(width)
        .ok()
        .and_then(|sheet_width| sheet_width.checked_mul(usize::try_from(height).ok()?))
        .and_then(|pixels| pixels.checked_mul(4))
        .filter(|bytes| *bytes <= MAX_DECODED_BYTES)
        .ok_or_else(|| {
            AsepriteError::limit_exceeded(
                label,
                format!("composed sheet {width}x{height} exceeds the {MAX_DECODED_BYTES}-byte decoded limit"),
            )
        })?;
    Ok(SheetLayout { columns, width, height, byte_len })
}

#[derive(Clone, Copy)]
pub(crate) struct ChunkSlice<'a> {
    pub(crate) base_offset: usize,
    pub(crate) payload: &'a [u8],
}

pub(crate) struct ByteReader<'a> {
    label: &'a str,
    bytes: &'a [u8],
    base_offset: usize,
    offset: usize,
}

impl<'a> ByteReader<'a> {
    pub(crate) fn new(label: &'a str, bytes: &'a [u8], base_offset: usize) -> Self {
        Self { label, bytes, base_offset, offset: 0 }
    }

    pub(crate) fn from_chunk(label: &'a str, chunk: ChunkSlice<'a>) -> Self {
        Self::new(label, chunk.payload, chunk.base_offset)
    }

    pub(crate) fn at_offset(label: &'a str, bytes: &'a [u8]) -> Self {
        Self::new(label, bytes, 0)
    }

    pub(crate) fn file_offset(&self) -> usize {
        self.base_offset + self.offset
    }

    pub(crate) fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.offset)
    }

    pub(crate) fn take_slice(&mut self, length: usize) -> Result<&'a [u8], AsepriteError> {
        let end = self.offset.checked_add(length).filter(|end| *end <= self.bytes.len());
        let Some(end) = end else {
            return Err(AsepriteError::Truncated {
                label: self.label.to_string(),
                offset: self.file_offset(),
                needed: length,
            });
        };
        let slice = &self.bytes[self.offset..end];
        self.offset = end;
        Ok(slice)
    }

    pub(crate) fn read_u8(&mut self) -> Result<u8, AsepriteError> {
        Ok(self.take_slice(1)?[0])
    }

    pub(crate) fn read_u16(&mut self) -> Result<u16, AsepriteError> {
        let slice = self.take_slice(2)?;
        Ok(u16::from_le_bytes([slice[0], slice[1]]))
    }

    pub(crate) fn read_i16(&mut self) -> Result<i16, AsepriteError> {
        let slice = self.take_slice(2)?;
        Ok(i16::from_le_bytes([slice[0], slice[1]]))
    }

    pub(crate) fn read_u32(&mut self) -> Result<u32, AsepriteError> {
        let slice = self.take_slice(4)?;
        Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
    }

    pub(crate) fn skip(&mut self, length: usize) -> Result<(), AsepriteError> {
        let _ = self.take_slice(length)?;
        Ok(())
    }

    pub(crate) fn read_string(&mut self, context: &str) -> Result<String, AsepriteError> {
        let byte_length = usize::from(self.read_u16()?);
        let raw = self.take_slice(byte_length)?;
        std::str::from_utf8(raw)
            .map(str::to_string)
            .map_err(|_| AsepriteError::invalid(self.label, format!("{context} contains invalid UTF-8")))
    }
}

/// Decode an `.aseprite` byte slice into a 4-column RGBA sprite sheet and clips.
///
/// Validates the encoded length and all header, metadata, and cel limits before
/// allocating, refuses unsupported features such as tilemaps, non-normal blend
/// modes, group opacity, nonzero cel z-index, mid-animation palettes, and
/// indexed opacity, and enforces `max_texture_dimension` on the composed sheet output.
pub fn decode_aseprite(
    label: &str,
    bytes: &[u8],
    max_texture_dimension: u32,
) -> Result<AsepriteSheet, AsepriteError> {
    if bytes.len() > MAX_ENCODED_BYTES {
        return Err(AsepriteError::LimitExceeded {
            label: label.to_string(),
            message: format!(
                "encoded file is {} bytes, which exceeds the {MAX_ENCODED_BYTES}-byte limit",
                bytes.len()
            ),
        });
    }

    let document = chunks::parse_document(label, bytes, max_texture_dimension)?;
    let animation_clips = clips::build_clips(label, &document)?;
    composite::compose_sheet(&document, animation_clips)
}

/// Validate an import before writing it, using the engine's default device limit.
pub fn validate_aseprite_import(label: &str, bytes: &[u8]) -> Result<(), AsepriteError> {
    decode_aseprite(label, bytes, renderer::wgpu::Limits::default().max_texture_dimension_2d).map(drop)
}
