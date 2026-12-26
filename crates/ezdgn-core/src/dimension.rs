//! Dimension elements (type 33) of V7 and V8 designs.
//!
//! A dimension element stores the definition of a dimension, not its
//! picture: the reference points, the sizes of text, terminators and witness
//! lines, the directions of the dimension line and of the witness lines,
//! option blocks and text strings. This reader returns those values as they
//! are stored. It does not lay the dimension out; a consumer draws it.
//!
//! The field names follow the public attribute list of a third-party reader
//! (the "Dimensions" page of the FME readers and writers documentation). The
//! byte layout is not publicly documented. `docs/v8/FORMAT_NOTES.md`
//! ("Dimension elements") states each rule and its evidence.

use crate::numbers::decode_vax_d_f64;

/// Element type of a dimension element in both generations.
pub const DIMENSION_ELEMENT_TYPE: u8 = 33;

/// Number of size values a dimension element stores.
pub const DIMENSION_SIZE_COUNT: usize = 9;

const V7_FIXED_BYTES: usize = 136;
const V7_POINT_BYTES: usize = 20;
const V8_FIXED_BYTES: usize = 0x130;
const V8_POINT_BYTES: usize = 48;
/// Largest option-block kind that is read as a block. A byte above it at
/// the place of a block kind is the start of the text strings.
const MAX_OPTION_KIND: u8 = 0x20;
/// Mark that precedes each text string of a V8 dimension.
const V8_STRING_MARK: [u8; 4] = [0xff, 0xfe, 0x01, 0x00];
/// One V7 matrix term: the stored integer is the value times 2^31.
const V7_MATRIX_UNIT: f64 = 2_147_483_648.0;

/// One reference point of a dimension.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DimensionPoint {
    /// Stored point in units of resolution.
    pub uor: [f64; 3],
    /// The same point in master units, when the design has a usable scale.
    pub master: Option<[f64; 3]>,
    /// For the first point of a linear dimension: the signed distance from
    /// the point to the dimension line, along the witness direction. For a
    /// later point: the distance along the dimension line from the witness
    /// line of the previous point to the start of the text; 0 when the
    /// text is placed by the justification.
    pub offset_uor: f64,
    pub offset_master: Option<f64>,
    /// Stored flag word of the point.
    pub flags: u16,
}

/// One option block: a counted block of words after the points.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DimensionOption {
    /// Block kind (the second byte of the block).
    pub kind: u8,
    /// The whole block, its two header bytes included.
    pub bytes: Vec<u8>,
}

/// Orientation of a dimension.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DimensionRotation {
    /// 2D: `(base cos, witness cos, base sin, witness sin)`. The dimension
    /// line runs along `(values[0], values[2])` and the witness lines along
    /// `(values[1], values[3])`.
    Matrix([f64; 4]),
    /// 3D: the four stored quaternion values, in stored order.
    Quaternion([f64; 4]),
}

/// The stored definition of one dimension element.
#[derive(Debug, Clone, PartialEq)]
pub struct DimensionData {
    /// Version byte of the element.
    pub version: u8,
    /// Dimension type code.
    pub dimension_type: u8,
    /// Factor applied to a measured length before it is written as text.
    pub scale: f64,
    /// Font of the dimension text.
    pub font_id: u32,
    /// Accuracy code of the primary text: 0 for no decimals, `0x81`, `0x82`,
    /// `0x84` and `0x88` for one to four decimals.
    pub primary_accuracy: u8,
    pub secondary_accuracy: u8,
    pub text_width_uor: f64,
    pub text_height_uor: f64,
    pub text_width_master: Option<f64>,
    pub text_height_master: Option<f64>,
    /// The nine stored sizes, in stored order; see the accessors.
    pub sizes_uor: [f64; DIMENSION_SIZE_COUNT],
    pub sizes_master: Option<[f64; DIMENSION_SIZE_COUNT]>,
    pub rotation: DimensionRotation,
    /// The four flag words stored before the orientation.
    pub style_words: [u16; 4],
    pub points: Vec<DimensionPoint>,
    pub options: Vec<DimensionOption>,
    /// Text strings stored after the option blocks, as stored bytes.
    pub strings: Vec<Vec<u8>>,
    /// Bytes after the option blocks that were not read as strings.
    pub trailing_bytes: usize,
}

impl DimensionData {
    /// Direction of the dimension line, for a 2D dimension.
    #[must_use]
    pub const fn base_direction(&self) -> Option<[f64; 2]> {
        match self.rotation {
            DimensionRotation::Matrix(values) => Some([values[0], values[2]]),
            DimensionRotation::Quaternion(_) => None,
        }
    }

    /// Direction of the witness lines, for a 2D dimension.
    #[must_use]
    pub const fn witness_direction(&self) -> Option<[f64; 2]> {
        match self.rotation {
            DimensionRotation::Matrix(values) => Some([values[1], values[3]]),
            DimensionRotation::Quaternion(_) => None,
        }
    }

    /// Gap between a reference point and the start of its witness line.
    #[must_use]
    pub const fn witness_offset_uor(&self) -> f64 {
        self.sizes_uor[0]
    }

    /// Length of a witness line beyond the dimension line.
    #[must_use]
    pub const fn witness_extension_uor(&self) -> f64 {
        self.sizes_uor[1]
    }

    /// Distance from the dimension line to the base of the text.
    #[must_use]
    pub const fn text_lift_uor(&self) -> f64 {
        self.sizes_uor[2]
    }

    /// Length of the dimension line outside a witness line when the
    /// terminators are placed outside.
    #[must_use]
    pub const fn minimum_leader_uor(&self) -> f64 {
        self.sizes_uor[4]
    }

    /// Length of an arrowhead along its line.
    #[must_use]
    pub const fn terminator_width_uor(&self) -> f64 {
        self.sizes_uor[5]
    }

    /// Width of an arrowhead across its line.
    #[must_use]
    pub const fn terminator_height_uor(&self) -> f64 {
        self.sizes_uor[6]
    }

    /// Terminator code at the first point of a linear dimension:
    /// 1 is an arrowhead and 4 a dot.
    #[must_use]
    pub const fn left_terminator(&self) -> u8 {
        ((self.style_words[2] >> 3) & 0x7) as u8
    }

    /// Terminator code at the later points of a linear dimension.
    #[must_use]
    pub const fn right_terminator(&self) -> u8 {
        ((self.style_words[2] >> 6) & 0x7) as u8
    }

    /// Whether the witness line of the first point is drawn.
    #[must_use]
    pub const fn left_witness(&self) -> bool {
        self.style_words[3] & 0x0040 != 0
    }

    /// Whether the witness lines of the later points are drawn.
    #[must_use]
    pub const fn right_witness(&self) -> bool {
        self.style_words[3] & 0x0080 != 0
    }

    /// Whether a measured value keeps the zeros at the end of its decimals.
    #[must_use]
    pub const fn keeps_trailing_zeros(&self) -> bool {
        self.style_words[0] & 0x0010 != 0
    }

    /// Whether every stored number is finite.
    #[must_use]
    pub fn has_finite_numbers(&self) -> bool {
        let rotation = match self.rotation {
            DimensionRotation::Matrix(values) | DimensionRotation::Quaternion(values) => values,
        };
        self.scale.is_finite()
            && self.text_width_uor.is_finite()
            && self.text_height_uor.is_finite()
            && self.sizes_uor.iter().all(|value| value.is_finite())
            && rotation.iter().all(|value| value.is_finite())
            && self.points.iter().all(|point| {
                point.uor.iter().all(|value| value.is_finite()) && point.offset_uor.is_finite()
            })
    }
}

/// Unit conversion a decoder applies to stored values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DimensionUnits {
    /// Master units per unit of resolution, or `None` when the design has
    /// no usable scale.
    pub scale: Option<f64>,
    /// Global origin in master units, subtracted from scaled points.
    pub origin_master: [f64; 3],
}

impl DimensionUnits {
    fn point(&self, uor: [f64; 3]) -> Option<[f64; 3]> {
        let scale = self.scale?;
        Some([
            uor[0] * scale - self.origin_master[0],
            uor[1] * scale - self.origin_master[1],
            uor[2] * scale - self.origin_master[2],
        ])
    }

    fn distance(&self, uor: f64) -> Option<f64> {
        Some(uor * self.scale?)
    }

    fn sizes(&self, uor: [f64; DIMENSION_SIZE_COUNT]) -> Option<[f64; DIMENSION_SIZE_COUNT]> {
        let scale = self.scale?;
        Some(uor.map(|value| value * scale))
    }
}

/// Decodes the dimension data of a V7 2D record.
///
/// `bytes` is the whole record and `end` the offset where its attribute
/// data starts (the record length when it has none). Returns `None` for a
/// record that does not hold the fixed part and all of its points, or that
/// holds a number that is not finite.
#[must_use]
pub fn decode_v7_dimension(
    bytes: &[u8],
    end: usize,
    units: DimensionUnits,
) -> Option<DimensionData> {
    let end = end.min(bytes.len());
    if end < V7_FIXED_BYTES {
        return None;
    }
    let point_count = usize::from(bytes[49]);
    let points_end = V7_FIXED_BYTES.checked_add(point_count.checked_mul(V7_POINT_BYTES)?)?;
    if point_count == 0 || points_end > end {
        return None;
    }
    let mut scale_bytes = [0u8; 8];
    scale_bytes.copy_from_slice(&bytes[36..44]);
    let mut sizes_uor = [0.0; DIMENSION_SIZE_COUNT];
    for (index, size) in sizes_uor.iter_mut().enumerate() {
        *size = f64::from(read_i32(bytes, 72 + index * 4)?);
    }
    let mut matrix = [0.0; 4];
    for (index, value) in matrix.iter_mut().enumerate() {
        *value = matrix_term(read_i32(bytes, 120 + index * 4)?);
    }
    let mut points = Vec::with_capacity(point_count);
    for index in 0..point_count {
        let base = V7_FIXED_BYTES + index * V7_POINT_BYTES;
        let uor = [
            f64::from(read_i32(bytes, base)?),
            f64::from(read_i32(bytes, base + 4)?),
            f64::from(read_i32(bytes, base + 8)?),
        ];
        let offset_uor = f64::from(read_i32(bytes, base + 12)?);
        points.push(DimensionPoint {
            uor,
            master: units.point(uor),
            offset_uor,
            offset_master: units.distance(offset_uor),
            flags: read_u16(bytes, base + 18)?,
        });
    }
    let text_width_uor = f64::from(read_i32(bytes, 56)?);
    let text_height_uor = f64::from(read_i32(bytes, 60)?);
    let (options, strings, trailing_bytes) = read_tail(&bytes[..end], points_end, false);
    let data = DimensionData {
        version: bytes[46],
        dimension_type: bytes[47],
        scale: decode_vax_d_f64(scale_bytes),
        font_id: u32::from(bytes[64]),
        primary_accuracy: bytes[68],
        secondary_accuracy: bytes[69],
        text_width_uor,
        text_height_uor,
        text_width_master: units.distance(text_width_uor),
        text_height_master: units.distance(text_height_uor),
        sizes_uor,
        sizes_master: units.sizes(sizes_uor),
        rotation: DimensionRotation::Matrix(matrix),
        style_words: [
            read_u16(bytes, 108)?,
            read_u16(bytes, 110)?,
            read_u16(bytes, 112)?,
            read_u16(bytes, 114)?,
        ],
        points,
        options,
        strings,
        trailing_bytes,
    };
    data.has_finite_numbers().then_some(data)
}

/// Decodes the dimension data of a V8 object.
///
/// `primary` is the object up to its attribute data. `three_d` is the
/// stored 3D flag of the object: it selects whether the four orientation
/// values are a 2D matrix or a quaternion. Returns `None` for an object
/// that does not hold the fixed part and all of its points, or that holds
/// a number that is not finite.
#[must_use]
pub fn decode_v8_dimension(
    primary: &[u8],
    three_d: bool,
    units: DimensionUnits,
) -> Option<DimensionData> {
    if primary.len() < V8_FIXED_BYTES {
        return None;
    }
    let point_count = usize::from(primary[0x87]);
    let points_end = V8_FIXED_BYTES.checked_add(point_count.checked_mul(V8_POINT_BYTES)?)?;
    if point_count == 0 || points_end > primary.len() {
        return None;
    }
    let mut sizes_uor = [0.0; DIMENSION_SIZE_COUNT];
    for (index, size) in sizes_uor.iter_mut().enumerate() {
        *size = read_f64(primary, 0xc0 + index * 8)?;
    }
    let mut rotation = [0.0; 4];
    for (index, value) in rotation.iter_mut().enumerate() {
        *value = read_f64(primary, 0x110 + index * 8)?;
    }
    let mut points = Vec::with_capacity(point_count);
    for index in 0..point_count {
        let base = V8_FIXED_BYTES + index * V8_POINT_BYTES;
        let uor = [
            read_f64(primary, base)?,
            read_f64(primary, base + 8)?,
            if three_d {
                read_f64(primary, base + 16)?
            } else {
                0.0
            },
        ];
        let offset_uor = read_f64(primary, base + 24)?;
        points.push(DimensionPoint {
            uor,
            master: units.point(uor),
            offset_uor,
            offset_master: units.distance(offset_uor),
            flags: read_u16(primary, base + 42)?,
        });
    }
    let text_width_uor = read_f64(primary, 0x98)?;
    let text_height_uor = read_f64(primary, 0xa0)?;
    let (options, strings, trailing_bytes) = read_tail(primary, points_end, true);
    let data = DimensionData {
        version: primary[0x84],
        dimension_type: primary[0x85],
        scale: read_f64(primary, 0x78)?,
        font_id: read_u32(primary, 0xa8)?,
        primary_accuracy: primary[0xb8],
        secondary_accuracy: primary[0xb9],
        text_width_uor,
        text_height_uor,
        text_width_master: units.distance(text_width_uor),
        text_height_master: units.distance(text_height_uor),
        sizes_uor,
        sizes_master: units.sizes(sizes_uor),
        rotation: if three_d {
            DimensionRotation::Quaternion(rotation)
        } else {
            DimensionRotation::Matrix(rotation)
        },
        style_words: [
            read_u16(primary, 0x108)?,
            read_u16(primary, 0x10a)?,
            read_u16(primary, 0x10c)?,
            read_u16(primary, 0x10e)?,
        ],
        points,
        options,
        strings,
        trailing_bytes,
    };
    data.has_finite_numbers().then_some(data)
}

/// Reads the option blocks and the text strings after the points.
///
/// A block is `[words, kind, ...]` and spans `2 * words` bytes. The blocks
/// end at the first place that is not one: a zero word count, a kind above
/// [`MAX_OPTION_KIND`], a block that would pass the end, or the V8 string
/// mark. What follows is text strings, each closed by a NUL: plain bytes
/// padded to a word in V7, and preceded by the string mark in V8.
fn read_tail(bytes: &[u8], start: usize, v8: bool) -> (Vec<DimensionOption>, Vec<Vec<u8>>, usize) {
    let end = bytes.len();
    let mut position = start;
    let mut options = Vec::new();
    while position + 2 <= end {
        let words = usize::from(bytes[position]);
        let kind = bytes[position + 1];
        let length = words * 2;
        if words == 0 || kind > MAX_OPTION_KIND || position + length > end {
            break;
        }
        if v8 && bytes[position..].starts_with(&V8_STRING_MARK) {
            break;
        }
        options.push(DimensionOption {
            kind,
            bytes: bytes[position..position + length].to_vec(),
        });
        position += length;
    }
    let mut strings = Vec::new();
    while position < end {
        if v8 {
            if !bytes[position..].starts_with(&V8_STRING_MARK) {
                break;
            }
            position += V8_STRING_MARK.len();
        } else if bytes[position] == 0 {
            // Padding to the next word.
            position += 1;
            continue;
        }
        let Some(length) = bytes[position..end].iter().position(|&byte| byte == 0) else {
            if v8 {
                position -= V8_STRING_MARK.len();
            }
            break;
        };
        strings.push(bytes[position..position + length].to_vec());
        position += length + 1;
        if !v8 && position % 2 == 1 && position < end && bytes[position] == 0 {
            position += 1;
        }
    }
    (options, strings, end - position)
}

fn matrix_term(raw: i32) -> f64 {
    // The largest positive integer stands for 1: 2^31 does not fit.
    if raw == i32::MAX {
        1.0
    } else {
        f64::from(raw) / V7_MATRIX_UNIT
    }
}

fn read_u16(bytes: &[u8], offset: usize) -> Option<u16> {
    let slice = bytes.get(offset..offset.checked_add(2)?)?;
    Some(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    let slice = bytes.get(offset..offset.checked_add(4)?)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_i32(bytes: &[u8], offset: usize) -> Option<i32> {
    read_u32(bytes, offset).map(|value| value as i32)
}

fn read_f64(bytes: &[u8], offset: usize) -> Option<f64> {
    let slice = bytes.get(offset..offset.checked_add(8)?)?;
    let mut raw = [0u8; 8];
    raw.copy_from_slice(slice);
    Some(f64::from_le_bytes(raw))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::numbers::encode_vax_d_f64;

    const UNITS: DimensionUnits = DimensionUnits {
        scale: Some(0.01),
        origin_master: [0.0; 3],
    };

    /// Builds a V7 2D dimension record from made-up values: the standard
    /// 36-byte header is left zero, as the decoder does not read it.
    fn v7_record(dimension_type: u8, points: &[([i32; 2], i32, u16)], tail: &[u8]) -> Vec<u8> {
        let mut bytes = vec![0u8; V7_FIXED_BYTES];
        bytes[36..44].copy_from_slice(&encode_vax_d_f64(1.0));
        bytes[46] = 6;
        bytes[47] = dimension_type;
        bytes[49] = points.len() as u8;
        bytes[56..60].copy_from_slice(&200i32.to_le_bytes());
        bytes[60..64].copy_from_slice(&250i32.to_le_bytes());
        bytes[64] = 3;
        bytes[68] = 0x82;
        bytes[69] = 0x81;
        for (index, size) in [125, 130, 135, 140, 500, 250, 120, 0, 110]
            .iter()
            .enumerate()
        {
            bytes[72 + index * 4..76 + index * 4].copy_from_slice(&i32::to_le_bytes(*size));
        }
        bytes[108..110].copy_from_slice(&0x0030u16.to_le_bytes());
        bytes[112..114].copy_from_slice(&0x0048u16.to_le_bytes());
        bytes[114..116].copy_from_slice(&0x00c0u16.to_le_bytes());
        for (index, term) in [i32::MAX, 0, 0, i32::MAX].iter().enumerate() {
            bytes[120 + index * 4..124 + index * 4].copy_from_slice(&term.to_le_bytes());
        }
        for (point, offset, flags) in points {
            bytes.extend_from_slice(&point[0].to_le_bytes());
            bytes.extend_from_slice(&point[1].to_le_bytes());
            bytes.extend_from_slice(&0i32.to_le_bytes());
            bytes.extend_from_slice(&offset.to_le_bytes());
            bytes.extend_from_slice(&0xffffu16.to_le_bytes());
            bytes.extend_from_slice(&flags.to_le_bytes());
        }
        bytes.extend_from_slice(tail);
        bytes
    }

    /// Builds a V8 dimension object from made-up values: the 0x68-byte
    /// common header is left zero, as the decoder does not read it.
    fn v8_object(
        dimension_type: u8,
        rotation: [f64; 4],
        points: &[([f64; 3], f64, u16)],
        tail: &[u8],
    ) -> Vec<u8> {
        let mut bytes = vec![0u8; V8_FIXED_BYTES];
        bytes[0x78..0x80].copy_from_slice(&2.0f64.to_le_bytes());
        bytes[0x84] = 11;
        bytes[0x85] = dimension_type;
        bytes[0x87] = points.len() as u8;
        bytes[0x98..0xa0].copy_from_slice(&20.0f64.to_le_bytes());
        bytes[0xa0..0xa8].copy_from_slice(&25.0f64.to_le_bytes());
        bytes[0xa8..0xac].copy_from_slice(&300u32.to_le_bytes());
        bytes[0xb8] = 0x88;
        bytes[0xb9] = 0x00;
        for (index, size) in [12.5, 13.0, 13.5, 14.0, 50.0, 25.0, 12.0, 0.0, 11.0]
            .iter()
            .enumerate()
        {
            bytes[0xc0 + index * 8..0xc8 + index * 8].copy_from_slice(&f64::to_le_bytes(*size));
        }
        bytes[0x108..0x10a].copy_from_slice(&0x0008u16.to_le_bytes());
        bytes[0x10c..0x10e].copy_from_slice(&0x0120u16.to_le_bytes());
        bytes[0x10e..0x110].copy_from_slice(&0x0040u16.to_le_bytes());
        for (index, value) in rotation.iter().enumerate() {
            bytes[0x110 + index * 8..0x118 + index * 8].copy_from_slice(&value.to_le_bytes());
        }
        for (point, offset, flags) in points {
            for value in point {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
            bytes.extend_from_slice(&offset.to_le_bytes());
            bytes.extend_from_slice(&0f64.to_le_bytes());
            bytes.extend_from_slice(&0xffffu16.to_le_bytes());
            bytes.extend_from_slice(&flags.to_le_bytes());
            bytes.extend_from_slice(&0u32.to_le_bytes());
        }
        bytes.extend_from_slice(tail);
        bytes
    }

    #[test]
    fn a_v7_dimension_gives_its_stored_values() {
        let record = v7_record(
            1,
            &[([1000, 2000], 750, 0x00a0), ([4000, 2000], 900, 0x01a0)],
            &[],
        );
        let data = decode_v7_dimension(&record, record.len(), UNITS).unwrap();
        assert_eq!((data.version, data.dimension_type), (6, 1));
        assert_eq!(data.scale, 1.0);
        assert_eq!(data.font_id, 3);
        assert_eq!(
            (data.primary_accuracy, data.secondary_accuracy),
            (0x82, 0x81)
        );
        assert_eq!((data.text_width_uor, data.text_height_uor), (200.0, 250.0));
        assert_eq!(data.text_height_master, Some(2.5));
        assert_eq!(
            data.sizes_uor,
            [125.0, 130.0, 135.0, 140.0, 500.0, 250.0, 120.0, 0.0, 110.0]
        );
        assert_eq!(data.witness_offset_uor(), 125.0);
        assert_eq!(data.witness_extension_uor(), 130.0);
        assert_eq!(data.text_lift_uor(), 135.0);
        assert_eq!(data.minimum_leader_uor(), 500.0);
        assert_eq!(data.terminator_width_uor(), 250.0);
        assert_eq!(data.terminator_height_uor(), 120.0);
        assert_eq!(
            data.rotation,
            DimensionRotation::Matrix([1.0, 0.0, 0.0, 1.0])
        );
        assert_eq!(data.base_direction(), Some([1.0, 0.0]));
        assert_eq!(data.witness_direction(), Some([0.0, 1.0]));
        assert_eq!((data.left_terminator(), data.right_terminator()), (1, 1));
        assert!(data.left_witness() && data.right_witness());
        assert!(data.keeps_trailing_zeros());
        assert_eq!(data.points.len(), 2);
        assert_eq!(data.points[0].uor, [1000.0, 2000.0, 0.0]);
        assert_eq!(data.points[0].master, Some([10.0, 20.0, 0.0]));
        assert_eq!(data.points[0].offset_uor, 750.0);
        assert_eq!(data.points[1].offset_master, Some(9.0));
        assert_eq!(
            (data.points[0].flags, data.points[1].flags),
            (0x00a0, 0x01a0)
        );
        assert!(data.options.is_empty() && data.strings.is_empty());
        assert_eq!(data.trailing_bytes, 0);
    }

    #[test]
    fn the_axes_of_a_turned_v7_dimension_are_the_columns_of_the_stored_terms() {
        let mut record = v7_record(1, &[([0, 0], 100, 0), ([0, 300], 0, 0)], &[]);
        // (base cos, witness cos, base sin, witness sin) of a dimension
        // turned a quarter turn: base (0, 1), witness (-1, 0).
        for (index, term) in [0, i32::MIN, i32::MAX, 0].iter().enumerate() {
            record[120 + index * 4..124 + index * 4].copy_from_slice(&term.to_le_bytes());
        }
        let data = decode_v7_dimension(&record, record.len(), UNITS).unwrap();
        assert_eq!(data.base_direction(), Some([0.0, 1.0]));
        assert_eq!(data.witness_direction(), Some([-1.0, 0.0]));
    }

    #[test]
    fn option_blocks_and_strings_of_a_v7_dimension_are_told_apart() {
        // Two blocks (kinds 11 and 9), then two strings, each closed by a
        // NUL and padded to a word.
        let mut tail = vec![0x04, 0x0b, 1, 2, 3, 4, 5, 6];
        tail.extend_from_slice(&[0x02, 0x09, 7, 8]);
        tail.extend_from_slice(b"12 TYP\0\0");
        tail.extend_from_slice(b"AB\0\0");
        let record = v7_record(2, &[([0, 0], 10, 0x00a0), ([500, 0], 0, 0x01a0)], &tail);
        let data = decode_v7_dimension(&record, record.len(), UNITS).unwrap();
        assert_eq!(
            data.options,
            vec![
                DimensionOption {
                    kind: 11,
                    bytes: vec![0x04, 0x0b, 1, 2, 3, 4, 5, 6],
                },
                DimensionOption {
                    kind: 9,
                    bytes: vec![0x02, 0x09, 7, 8],
                },
            ]
        );
        assert_eq!(data.strings, vec![b"12 TYP".to_vec(), b"AB".to_vec()]);
        assert_eq!(data.trailing_bytes, 0);
    }

    #[test]
    fn attribute_data_of_a_v7_dimension_is_not_read_as_its_tail() {
        let mut record = v7_record(53, &[([0, 0], 0, 0x0080), ([500, 100], 0, 0x0680)], &[]);
        let end = record.len();
        record.extend_from_slice(b"XY\0\0");
        let data = decode_v7_dimension(&record, end, UNITS).unwrap();
        assert!(data.strings.is_empty());
        assert_eq!(data.dimension_type, 53);
    }

    #[test]
    fn a_v7_record_too_short_for_its_points_is_not_a_dimension() {
        let record = v7_record(1, &[([0, 0], 0, 0), ([1, 1], 0, 0)], &[]);
        assert!(
            decode_v7_dimension(&record[..record.len() - 2], record.len() - 2, UNITS).is_none()
        );
        assert!(decode_v7_dimension(&record[..100], 100, UNITS).is_none());
        let mut no_points = record.clone();
        no_points[49] = 0;
        assert!(decode_v7_dimension(&no_points, no_points.len(), UNITS).is_none());
    }

    #[test]
    fn a_design_without_a_scale_gives_no_master_values() {
        let record = v7_record(1, &[([10, 20], 5, 0), ([30, 20], 0, 0)], &[]);
        let units = DimensionUnits {
            scale: None,
            origin_master: [0.0; 3],
        };
        let data = decode_v7_dimension(&record, record.len(), units).unwrap();
        assert_eq!(data.points[0].master, None);
        assert_eq!(data.points[0].offset_master, None);
        assert_eq!(data.text_height_master, None);
        assert_eq!(data.sizes_master, None);
    }

    #[test]
    fn a_v8_dimension_gives_its_stored_values() {
        let object = v8_object(
            1,
            [0.0, -1.0, 1.0, 0.0],
            &[
                ([10.0, 20.0, 99.0], 42.5, 0x0081),
                ([10.0, 320.0, 99.0], 0.0, 0x0881),
            ],
            &[],
        );
        let data = decode_v8_dimension(&object, false, UNITS).unwrap();
        assert_eq!((data.version, data.dimension_type), (11, 1));
        assert_eq!(data.scale, 2.0);
        assert_eq!(data.font_id, 300);
        assert_eq!(
            (data.primary_accuracy, data.secondary_accuracy),
            (0x88, 0x00)
        );
        assert_eq!((data.text_width_uor, data.text_height_uor), (20.0, 25.0));
        assert_eq!(
            data.sizes_uor,
            [12.5, 13.0, 13.5, 14.0, 50.0, 25.0, 12.0, 0.0, 11.0]
        );
        assert_eq!(data.sizes_master.unwrap()[4], 0.5);
        assert_eq!(data.base_direction(), Some([0.0, 1.0]));
        assert_eq!(data.witness_direction(), Some([-1.0, 0.0]));
        assert_eq!((data.left_terminator(), data.right_terminator()), (4, 4));
        assert!(data.left_witness() && !data.right_witness());
        assert!(!data.keeps_trailing_zeros());
        // A 2D object does not use the third stored coordinate.
        assert_eq!(data.points[0].uor, [10.0, 20.0, 0.0]);
        assert_eq!(data.points[0].offset_uor, 42.5);
        assert_eq!(data.points[1].flags, 0x0881);
    }

    #[test]
    fn a_3d_v8_dimension_keeps_the_quaternion_and_the_third_coordinate() {
        let object = v8_object(
            53,
            [0.5, 0.0, 0.0, 0.75],
            &[
                ([1.0, 2.0, 3.0], 0.0, 0x00b0),
                ([4.0, 5.0, 3.0], 0.0, 0x00b1),
            ],
            &[],
        );
        let data = decode_v8_dimension(&object, true, UNITS).unwrap();
        assert_eq!(
            data.rotation,
            DimensionRotation::Quaternion([0.5, 0.0, 0.0, 0.75])
        );
        assert_eq!(data.base_direction(), None);
        assert_eq!(data.points[1].uor, [4.0, 5.0, 3.0]);
    }

    #[test]
    fn option_blocks_and_marked_strings_of_a_v8_dimension_are_told_apart() {
        let mut tail = vec![0x03, 0x0e, 0, 0, 0x14, 0x08];
        tail.extend_from_slice(&[0xff, 0xfe, 0x01, 0x00]);
        tail.extend_from_slice(b"*X\0");
        tail.extend_from_slice(&[0xff, 0xfe, 0x01, 0x00]);
        tail.extend_from_slice(b" \0");
        let object = v8_object(
            1,
            [1.0, 0.0, 0.0, 1.0],
            &[
                ([0.0, 0.0, 0.0], 30.0, 0x00a8),
                ([90.0, 0.0, 0.0], 0.0, 0x09a8),
            ],
            &tail,
        );
        let data = decode_v8_dimension(&object, false, UNITS).unwrap();
        assert_eq!(
            data.options,
            vec![DimensionOption {
                kind: 14,
                bytes: vec![0x03, 0x0e, 0, 0, 0x14, 0x08],
            }]
        );
        assert_eq!(data.strings, vec![b"*X".to_vec(), b" ".to_vec()]);
        assert_eq!(data.trailing_bytes, 0);
    }

    #[test]
    fn bytes_after_the_blocks_that_are_not_marked_strings_stay_unread_in_v8() {
        let tail = [0x40, 0x41, 0x42, 0x43];
        let object = v8_object(
            53,
            [1.0, 0.0, 0.0, 1.0],
            &[([0.0, 0.0, 0.0], 0.0, 0), ([9.0, 0.0, 0.0], 0.0, 0)],
            &tail,
        );
        let data = decode_v8_dimension(&object, false, UNITS).unwrap();
        assert!(data.options.is_empty() && data.strings.is_empty());
        assert_eq!(data.trailing_bytes, 4);
    }

    #[test]
    fn a_v8_dimension_with_a_number_that_is_not_finite_is_not_read() {
        let object = v8_object(
            1,
            [1.0, 0.0, 0.0, 1.0],
            &[([0.0, f64::NAN, 0.0], 0.0, 0), ([9.0, 0.0, 0.0], 0.0, 0)],
            &[],
        );
        assert!(decode_v8_dimension(&object, false, UNITS).is_none());
        let mut infinite = v8_object(
            1,
            [1.0, 0.0, 0.0, 1.0],
            &[([0.0, 0.0, 0.0], 0.0, 0), ([9.0, 0.0, 0.0], 0.0, 0)],
            &[],
        );
        infinite[0xa0..0xa8].copy_from_slice(&f64::INFINITY.to_le_bytes());
        assert!(decode_v8_dimension(&infinite, false, UNITS).is_none());
        assert!(decode_v8_dimension(&infinite[..0x12f], false, UNITS).is_none());
    }
}
