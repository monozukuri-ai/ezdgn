//! Lossless V7 2D entity, hierarchy, and B-spline decoding.

use std::collections::HashSet;

use crate::dimension::{
    decode_v7_dimension, DimensionData, DimensionUnits, DIMENSION_ELEMENT_TYPE,
};
use crate::numbers::{decode_middle_endian_i32, decode_middle_endian_u32, decode_vax_d_f64};
use crate::{
    decode_attribute_linkages, decode_common_header_lenient, decode_design_settings, scan_records,
    AttributeLinkage, CommonElementHeader, DesignSettings, DgnError, LinkageData, RawElementRef,
    RecordScan, ScanOptions, V7Dimension,
};

const CELL_HEADER: u8 = 2;
const LINE: u8 = 3;
const LINE_STRING: u8 = 4;
const GROUP_DATA: u8 = 5;
const COLOR_TABLE_LEVEL: u8 = 1;
const SHAPE: u8 = 6;
const TEXT_NODE: u8 = 7;
const CURVE: u8 = 11;
const COMPLEX_CHAIN: u8 = 12;
const COMPLEX_SHAPE: u8 = 14;
const ELLIPSE: u8 = 15;
const ARC: u8 = 16;
const TEXT: u8 = 17;
const BSPLINE_POLE: u8 = 21;
const BSPLINE_SURFACE: u8 = 24;
const BSPLINE_SURFACE_BOUNDARY: u8 = 25;
const BSPLINE_KNOT: u8 = 26;
const BSPLINE_CURVE: u8 = 27;
const BSPLINE_WEIGHT: u8 = 28;
const SHARED_CELL_DEFINITION_TYPE: u8 = 34;
const ANGLE_UNITS_PER_DEGREE: f64 = 360_000.0;
const UNIT_I32_MAX: f64 = 2_147_483_647.0;
const SUB_UOR_DIVISOR: f64 = 32_767.0;
const CELL_MATRIX_UNIT: f64 = 10_000.0 / 2_147_483_648.0;

type VertexCoordinates = (Vec<Point2<i32>>, Vec<Point2<f64>>, Option<Vec<Point2<f64>>>);

/// A two-dimensional point in raw, precise UOR, master, or parameter space.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Point2<T> {
    pub x: T,
    pub y: T,
}

/// Type-3 line with integer storage, sub-UOR corrected coordinates, and
/// optional transformed master-unit points.
#[derive(Debug, Clone, PartialEq)]
pub struct Line2D {
    pub start_uor: Point2<i32>,
    pub end_uor: Point2<i32>,
    pub start_uor_precise: Point2<f64>,
    pub end_uor_precise: Point2<f64>,
    pub start_master: Option<Point2<f64>>,
    pub end_master: Option<Point2<f64>>,
}

/// Type-4 open line string.
#[derive(Debug, Clone, PartialEq)]
pub struct LineString2D {
    pub vertices_uor: Vec<Point2<i32>>,
    pub vertices_uor_precise: Vec<Point2<f64>>,
    pub vertices_master: Option<Vec<Point2<f64>>>,
}

/// Type-6 closed shape. Its encoded sequence is not normalized or implicitly
/// closed, so repeated end vertices remain observable.
#[derive(Debug, Clone, PartialEq)]
pub struct Shape2D {
    pub vertices_uor: Vec<Point2<i32>>,
    pub vertices_uor_precise: Vec<Point2<f64>>,
    pub vertices_master: Option<Vec<Point2<f64>>>,
}

/// Type-11 native parametric curve control sequence. It is never replaced by
/// a display polyline while reading.
#[derive(Debug, Clone, PartialEq)]
pub struct Curve2D {
    pub vertices_uor: Vec<Point2<i32>>,
    pub vertices_uor_precise: Vec<Point2<f64>>,
    pub vertices_master: Option<Vec<Point2<f64>>>,
}

/// Type-2 unshared/nested cell header and placement transform.
#[derive(Debug, Clone, PartialEq)]
pub struct CellHeader2D {
    pub total_length_words: u16,
    pub name_words: [u16; 2],
    pub name: String,
    pub class: u16,
    pub levels: [u16; 4],
    pub range_low_uor: Point2<i32>,
    pub range_high_uor: Point2<i32>,
    pub range_low_master: Option<Point2<f64>>,
    pub range_high_master: Option<Point2<f64>>,
    pub transform_raw: [[i32; 2]; 2],
    pub transform: [[f64; 2]; 2],
    pub origin_uor: Point2<i32>,
    pub origin_master: Option<Point2<f64>>,
}

/// Type-34 shared cell definition header. Component records follow inside the
/// span declared by `total_length_words` (the same container convention as
/// cells); instances reference the definition by `name`.
#[derive(Debug, Clone, PartialEq)]
pub struct SharedCellDefinition2D {
    pub total_length_words: u16,
    pub name: String,
    pub range_low_uor: Point2<i32>,
    pub range_high_uor: Point2<i32>,
    pub range_low_master: Option<Point2<f64>>,
    pub range_high_master: Option<Point2<f64>>,
    /// 2x2 placement basis stored as VAX doubles (identity on definitions).
    pub transform: [[f64; 2]; 2],
    /// The definition's local origin (always UOR 0,0) in both spaces, so
    /// consumers can anchor instance placements without design settings.
    pub origin_uor: Point2<i32>,
    pub origin_master: Option<Point2<f64>>,
}

/// Type-35 shared cell instance: places the same-named definition through a
/// 2x2 transform (VAX doubles) at `origin`.
#[derive(Debug, Clone, PartialEq)]
pub struct SharedCellInstance2D {
    pub name: String,
    pub transform: [[f64; 2]; 2],
    pub origin_uor: Point2<i32>,
    pub origin_master: Option<Point2<f64>>,
}

/// Type-7 text-node header. Direct children are text records and are linked
/// through the enclosing [`Element2D`] indices.
#[derive(Debug, Clone, PartialEq)]
pub struct TextNode2D {
    pub total_length_words: u16,
    pub num_text_strings: u16,
    pub node_number: u16,
    pub max_length: u8,
    pub max_used: u8,
    pub font_id: u8,
    pub justification: u8,
    pub line_spacing_raw: i32,
    pub line_spacing_master: Option<f64>,
    pub length_multiplier_raw: i32,
    pub height_multiplier_raw: i32,
    pub length_multiplier_master: Option<f64>,
    pub height_multiplier_master: Option<f64>,
    pub rotation_raw: i32,
    pub rotation_degrees: f64,
    pub origin_uor: Point2<i32>,
    pub origin_master: Option<Point2<f64>>,
}

/// Shared payload for type-12 and type-14 complex headers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ComplexHeader2D {
    pub total_length_words: u16,
    pub num_elements: u16,
}

/// Type-15 ellipse preserved as native parameters rather than a polyline.
#[derive(Debug, Clone, PartialEq)]
pub struct Ellipse2D {
    pub center_uor: Point2<f64>,
    pub center_master: Option<Point2<f64>>,
    pub primary_axis_uor: f64,
    pub secondary_axis_uor: f64,
    pub primary_axis_master: Option<f64>,
    pub secondary_axis_master: Option<f64>,
    pub rotation_raw: i32,
    pub rotation_degrees: f64,
}

/// Type-16 elliptical arc preserved as native parameters.
#[derive(Debug, Clone, PartialEq)]
pub struct Arc2D {
    pub center_uor: Point2<f64>,
    pub center_master: Option<Point2<f64>>,
    pub primary_axis_uor: f64,
    pub secondary_axis_uor: f64,
    pub primary_axis_master: Option<f64>,
    pub secondary_axis_master: Option<f64>,
    pub rotation_raw: i32,
    pub rotation_degrees: f64,
    pub start_angle_raw: i32,
    pub start_angle_degrees: f64,
    /// Signed sweep after decoding the sign-magnitude representation. Stored
    /// zero remains zero here and maps to 360 degrees.
    pub sweep_angle_raw: i32,
    pub sweep_angle_degrees: f64,
}

/// Type-17 text. The source does not declare an encoding, so text bytes are
/// borrowed verbatim and decoding remains a caller decision.
#[derive(Debug, Clone, PartialEq)]
pub struct Text2D<'a> {
    pub font_id: u8,
    pub justification: u8,
    pub length_multiplier_raw: i32,
    pub height_multiplier_raw: i32,
    pub length_multiplier_master: Option<f64>,
    pub height_multiplier_master: Option<f64>,
    pub rotation_raw: i32,
    pub rotation_degrees: f64,
    pub origin_uor: Point2<i32>,
    pub origin_master: Option<Point2<f64>>,
    pub editable_fields: u8,
    pub text_offset: usize,
    pub text_bytes: &'a [u8],
}

/// Type-21 B-spline pole row.
#[derive(Debug, Clone, PartialEq)]
pub struct BSplinePole2D {
    pub vertices_uor: Vec<Point2<i32>>,
    pub vertices_uor_precise: Vec<Point2<f64>>,
    pub vertices_master: Option<Vec<Point2<f64>>>,
}

/// Type-24 B-spline surface header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BSplineSurface2D {
    pub description_words: i32,
    pub curve_type: u8,
    pub u_order: u8,
    pub u_properties: u8,
    pub num_poles_u: u16,
    pub num_knots_u: u16,
    pub rule_lines_u: u16,
    pub v_order: u8,
    pub v_properties: u8,
    pub num_poles_v: u16,
    pub num_knots_v: u16,
    pub rule_lines_v: u16,
    pub num_bounds: u16,
}

impl BSplineSurface2D {
    #[must_use]
    pub const fn is_rational(self) -> bool {
        self.u_properties & 0x40 != 0
    }

    #[must_use]
    pub const fn is_u_closed(self) -> bool {
        self.u_properties & 0x80 != 0
    }

    #[must_use]
    pub const fn is_v_closed(self) -> bool {
        self.v_properties & 0x80 != 0
    }
}

/// Type-25 trimming boundary in normalized U-V parameter space.
#[derive(Debug, Clone, PartialEq)]
pub struct BSplineSurfaceBoundary2D {
    pub number: u16,
    pub vertices_raw: Vec<Point2<i32>>,
    pub vertices_raw_precise: Vec<Point2<f64>>,
    pub vertices_uv: Vec<Point2<f64>>,
}

/// Type-26 non-uniform knot array.
#[derive(Debug, Clone, PartialEq)]
pub struct BSplineKnot2D {
    pub values_raw: Vec<i32>,
    pub values: Vec<f64>,
}

/// Type-27 B-spline curve header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BSplineCurve2D {
    pub description_words: i32,
    pub order: u8,
    pub properties: u8,
    pub curve_type: u8,
    pub num_poles: u16,
    pub num_knots: u16,
}

impl BSplineCurve2D {
    #[must_use]
    pub const fn curve_display(self) -> bool {
        self.properties & 0x10 != 0
    }

    #[must_use]
    pub const fn polygon_display(self) -> bool {
        self.properties & 0x20 != 0
    }

    #[must_use]
    pub const fn is_rational(self) -> bool {
        self.properties & 0x40 != 0
    }

    #[must_use]
    pub const fn is_closed(self) -> bool {
        self.properties & 0x80 != 0
    }
}

/// Type-28 rational pole weights.
#[derive(Debug, Clone, PartialEq)]
pub struct BSplineWeight2D {
    pub values_raw: Vec<i32>,
    pub values: Vec<f64>,
}

/// Type-5, level-1 color table. Components are ordered red, green, blue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColorTable {
    pub screen_flag: u16,
    pub colors: [[u8; 3]; 256],
}

/// Semantic payload for one record in a V7 2D document.
#[derive(Debug, Clone, PartialEq)]
pub enum ElementData2D<'a> {
    Cell(CellHeader2D),
    Line(Line2D),
    LineString(LineString2D),
    Shape(Shape2D),
    TextNode(TextNode2D),
    Curve(Curve2D),
    ComplexChain(ComplexHeader2D),
    ComplexShape(ComplexHeader2D),
    Ellipse(Ellipse2D),
    Arc(Arc2D),
    Text(Text2D<'a>),
    BSplinePole(BSplinePole2D),
    BSplineSurface(BSplineSurface2D),
    BSplineSurfaceBoundary(BSplineSurfaceBoundary2D),
    BSplineKnot(BSplineKnot2D),
    BSplineCurve(BSplineCurve2D),
    BSplineWeight(BSplineWeight2D),
    SharedCellDefinition(SharedCellDefinition2D),
    SharedCellInstance(SharedCellInstance2D),
    /// Type-33 dimension element: the stored definition, not a picture.
    Dimension(Box<DimensionData>),
    ColorTable(Box<ColorTable>),
    /// Control, application, and not-yet-supported element types retain their
    /// complete [`RawElementRef`] on the enclosing element.
    Unsupported,
}

impl ElementData2D<'_> {
    /// Stable public name used by the Python object model and CLI.
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Cell(_) => "CELL",
            Self::Line(_) => "LINE",
            Self::LineString(_) => "LINE_STRING",
            Self::Shape(_) => "SHAPE",
            Self::TextNode(_) => "TEXT_NODE",
            Self::Curve(_) => "CURVE",
            Self::ComplexChain(_) => "COMPLEX_CHAIN",
            Self::ComplexShape(_) => "COMPLEX_SHAPE",
            Self::Ellipse(_) => "ELLIPSE",
            Self::Arc(_) => "ARC",
            Self::Text(_) => "TEXT",
            Self::BSplinePole(_) => "BSPLINE_POLE",
            Self::BSplineSurface(_) => "BSPLINE_SURFACE",
            Self::BSplineSurfaceBoundary(_) => "BSPLINE_SURFACE_BOUNDARY",
            Self::BSplineKnot(_) => "BSPLINE_KNOT",
            Self::BSplineCurve(_) => "BSPLINE_CURVE",
            Self::SharedCellDefinition(_) => "SHARED_CELL_DEFINITION",
            Self::SharedCellInstance(_) => "SHARED_CELL_INSTANCE",
            Self::Dimension(_) => "DIMENSION",
            Self::BSplineWeight(_) => "BSPLINE_WEIGHT",
            Self::ColorTable(_) => "COLOR_TABLE",
            Self::Unsupported => "UNSUPPORTED",
        }
    }

    /// Whether this record represents a drawable CAD entity. B-spline support
    /// records are excluded; their curve/surface header is the entity.
    #[must_use]
    pub const fn is_graphic(&self) -> bool {
        matches!(
            self,
            Self::Cell(_)
                | Self::Line(_)
                | Self::LineString(_)
                | Self::Shape(_)
                | Self::TextNode(_)
                | Self::Curve(_)
                | Self::ComplexChain(_)
                | Self::ComplexShape(_)
                | Self::Ellipse(_)
                | Self::Arc(_)
                | Self::Text(_)
                | Self::BSplineSurface(_)
                | Self::BSplineCurve(_)
                | Self::Dimension(_)
        )
    }
}

/// One ordered record with raw bytes, typed linkages, and parent/child indices.
#[derive(Debug, Clone, PartialEq)]
pub struct Element2D<'a> {
    pub raw: RawElementRef<'a>,
    pub common_header: Option<CommonElementHeader>,
    pub linkages: Vec<AttributeLinkage<'a>>,
    pub parent_index: Option<usize>,
    pub child_indices: Vec<usize>,
    pub data: ElementData2D<'a>,
}

/// Fully scanned V7 2D document. Records are never removed when their semantic
/// type is unsupported or when they are complex components.
#[derive(Debug)]
pub struct V7Document2D<'a> {
    pub scan: RecordScan<'a>,
    pub settings: DesignSettings,
    pub elements: Vec<Element2D<'a>>,
    /// Index into `elements` for the last color table in file order.
    pub active_color_table: Option<usize>,
    /// File-order indices of live complex headers (cells, text nodes,
    /// chains/shapes, B-spline headers) whose declared description length was
    /// ignored: it did not end on a record boundary, enclosed records without
    /// the complex-component bit, or pointed outside the stream. Their extent
    /// is the run of component-flagged records that follows them instead; a
    /// header that encloses nothing this way is demoted to `Unsupported`.
    pub repaired_containers: Vec<usize>,
}

impl V7Document2D<'_> {
    #[must_use]
    pub fn active_colors(&self) -> Option<&ColorTable> {
        let index = self.active_color_table?;
        match &self.elements.get(index)?.data {
            ElementData2D::ColorTable(table) => Some(table),
            _ => None,
        }
    }

    /// File-order indices of records which are not complex components.
    #[must_use]
    pub fn root_indices(&self) -> Vec<usize> {
        self.elements
            .iter()
            .enumerate()
            .filter_map(|(index, element)| element.parent_index.is_none().then_some(index))
            .collect()
    }
}

/// Reads a bounded V7 stream and decodes the Phase-4 native 2D object model.
pub fn read_v7_2d(input: &[u8], options: ScanOptions) -> Result<V7Document2D<'_>, DgnError> {
    let scan = scan_records(input, options)?;
    let settings = decode_design_settings(&scan)?;
    // 3D 設計ファイルも同じ 2D オブジェクトモデルに読む: 座標は Z を落として XY 平面へ
    // 投影し、四元数で向きを持つ要素(文字・楕円・円弧・セル)は XY 平面上の等価な
    // 2D パラメータに直す(本番の V7 3D 図面 4 件が「2D 読み取り専用」で丸ごと落ちていた)。
    // 投影であることは DesignSettings::dimension(=Three) で利用側が判別できる

    let mut elements = Vec::with_capacity(scan.records.len());
    let mut active_color_table = None;
    for record in scan.records.iter().copied() {
        // 属性ポインタが壊れた要素(実ファイルでは型56の1536バイトのベンダ記録)で
        // ファイル全体を落とさない。ジオメトリ語はポインタと無関係なので属性なしで続ける
        // 削除済み要素(ヘッダの削除ビット)は描かれない。MicroStation は複合要素を削除すると
        // 見出しの words-to-follow を部品ごと覆う長さに伸ばすため、中身の形が崩れて見えても
        // ファイル全体は落とさず Unsupported として残す(本番の V7 図面 5 件で確認)
        let deleted = record.header.deleted;
        let common_header = match decode_common_header_lenient(record, settings.dimension) {
            Ok(header) => header,
            Err(_) if deleted => None,
            Err(error) => return Err(error),
        };
        let linkages = decode_attribute_linkages(record, common_header);
        let data = match decode_element_data(record, common_header, &linkages, settings) {
            Ok(data) => data,
            Err(_) if deleted => ElementData2D::Unsupported,
            Err(error) => return Err(error),
        };
        if matches!(data, ElementData2D::ColorTable(_)) {
            active_color_table = Some(elements.len());
        }
        elements.push(Element2D {
            raw: record,
            common_header,
            linkages,
            parent_index: None,
            child_indices: Vec::new(),
            data,
        });
    }
    let repaired_containers = build_hierarchy(&mut elements, scan.termination.offset())?;
    demote_invalid_bspline_groups(&mut elements);

    Ok(V7Document2D {
        scan,
        settings,
        elements,
        active_color_table,
        repaired_containers,
    })
}

fn decode_element_data<'a>(
    record: RawElementRef<'a>,
    common_header: Option<CommonElementHeader>,
    linkages: &[AttributeLinkage<'a>],
    settings: DesignSettings,
) -> Result<ElementData2D<'a>, DgnError> {
    match (record.header.element_type, record.header.level) {
        (CELL_HEADER, _) => decode_cell(record, common_header, settings).map(ElementData2D::Cell),
        // 共有セルはレイアウト不一致の書き手も想定し、読めない場合は
        // Unsupportedへ降格してファイル全体は生かす
        (SHARED_CELL_DEFINITION_TYPE, _) => Ok(decode_shared_cell_definition(record, settings)
            .map_or(
                ElementData2D::Unsupported,
                ElementData2D::SharedCellDefinition,
            )),
        (SHARED_CELL_INSTANCE_TYPE, _) => Ok(decode_shared_cell_instance(record, settings).map_or(
            ElementData2D::Unsupported,
            ElementData2D::SharedCellInstance,
        )),
        // A dimension whose record does not hold the layout read here (and
        // every dimension of a 3D design, whose layout has not been observed)
        // stays Unsupported.
        (DIMENSION_ELEMENT_TYPE, _) => Ok(decode_dimension(record, common_header, settings)
            .map_or(ElementData2D::Unsupported, |data| {
                ElementData2D::Dimension(Box::new(data))
            })),
        (LINE, _) => {
            decode_line(record, common_header, linkages, settings).map(ElementData2D::Line)
        }
        (LINE_STRING, _) => decode_vertices(record, common_header, linkages, settings, 2).map(
            |(vertices_uor, vertices_uor_precise, vertices_master)| {
                ElementData2D::LineString(LineString2D {
                    vertices_uor,
                    vertices_uor_precise,
                    vertices_master,
                })
            },
        ),
        (GROUP_DATA, COLOR_TABLE_LEVEL) => decode_color_table(record, common_header)
            .map(Box::new)
            .map(ElementData2D::ColorTable),
        (SHAPE, _) => decode_vertices(record, common_header, linkages, settings, 2).map(
            |(vertices_uor, vertices_uor_precise, vertices_master)| {
                ElementData2D::Shape(Shape2D {
                    vertices_uor,
                    vertices_uor_precise,
                    vertices_master,
                })
            },
        ),
        (TEXT_NODE, _) => {
            decode_text_node(record, common_header, settings).map(ElementData2D::TextNode)
        }
        (CURVE, _) => decode_vertices(record, common_header, linkages, settings, 2).map(
            |(vertices_uor, vertices_uor_precise, vertices_master)| {
                ElementData2D::Curve(Curve2D {
                    vertices_uor,
                    vertices_uor_precise,
                    vertices_master,
                })
            },
        ),
        (COMPLEX_CHAIN, _) => {
            decode_complex_header(record, common_header).map(ElementData2D::ComplexChain)
        }
        (COMPLEX_SHAPE, _) => {
            decode_complex_header(record, common_header).map(ElementData2D::ComplexShape)
        }
        (ELLIPSE, _) => decode_ellipse(record, common_header, settings).map(ElementData2D::Ellipse),
        (ARC, _) => decode_arc(record, common_header, settings).map(ElementData2D::Arc),
        (TEXT, _) => decode_text(record, common_header, settings).map(ElementData2D::Text),
        (BSPLINE_POLE, _) => decode_vertices(record, common_header, linkages, settings, 2).map(
            |(vertices_uor, vertices_uor_precise, vertices_master)| {
                ElementData2D::BSplinePole(BSplinePole2D {
                    vertices_uor,
                    vertices_uor_precise,
                    vertices_master,
                })
            },
        ),
        (BSPLINE_SURFACE, _) => {
            decode_bspline_surface(record, common_header).map(ElementData2D::BSplineSurface)
        }
        (BSPLINE_SURFACE_BOUNDARY, _) => decode_bspline_boundary(record, common_header, linkages)
            .map(ElementData2D::BSplineSurfaceBoundary),
        (BSPLINE_KNOT, _) => decode_scalar_array(record, common_header, "B-spline knots").map(
            |(values_raw, values)| ElementData2D::BSplineKnot(BSplineKnot2D { values_raw, values }),
        ),
        (BSPLINE_CURVE, _) => {
            decode_bspline_curve(record, common_header).map(ElementData2D::BSplineCurve)
        }
        (BSPLINE_WEIGHT, _) => decode_scalar_array(record, common_header, "B-spline weights").map(
            |(values_raw, values)| {
                ElementData2D::BSplineWeight(BSplineWeight2D { values_raw, values })
            },
        ),
        _ => Ok(ElementData2D::Unsupported),
    }
}

fn decode_cell(
    record: RawElementRef<'_>,
    common_header: Option<CommonElementHeader>,
    settings: DesignSettings,
) -> Result<CellHeader2D, DgnError> {
    // 2D: 範囲 2 点(各 2 長語)・2x2 行列・原点 → 92 バイト。
    // 3D: 範囲 2 点(各 3 長語)・3x3 行列・原点(3 長語) → 124 バイト。XY 平面への投影では
    // 3x3 の左上 2x2 と原点の XY を使う(セル内容の Z 成分による寄与は落ちる)
    let three = settings.dimension == V7Dimension::Three;
    require_data_size(
        record,
        common_header,
        if three { 124 } else { 92 },
        "cell header",
    )?;
    let name_words = [read_u16(record.bytes, 38), read_u16(record.bytes, 40)];
    let stride = point_bytes(settings.dimension);
    let range_low_uor = read_point_i32(record.bytes, 52);
    let range_high_uor = read_point_i32(record.bytes, 52 + stride);
    let matrix = 52 + 2 * stride;
    let (row0, row1) = if three {
        (matrix, matrix + 12)
    } else {
        (matrix, matrix + 8)
    };
    let transform_raw = [
        [
            decode_middle_endian_i32(read_four(record.bytes, row0)),
            decode_middle_endian_i32(read_four(record.bytes, row0 + 4)),
        ],
        [
            decode_middle_endian_i32(read_four(record.bytes, row1)),
            decode_middle_endian_i32(read_four(record.bytes, row1 + 4)),
        ],
    ];
    let origin_uor = read_point_i32(record.bytes, matrix + if three { 36 } else { 16 });
    Ok(CellHeader2D {
        total_length_words: read_u16(record.bytes, 36),
        name_words,
        name: decode_radix50_name(name_words),
        class: read_u16(record.bytes, 42),
        levels: [
            read_u16(record.bytes, 44),
            read_u16(record.bytes, 46),
            read_u16(record.bytes, 48),
            read_u16(record.bytes, 50),
        ],
        range_low_uor,
        range_high_uor,
        range_low_master: transform_integer_point(settings, range_low_uor),
        range_high_master: transform_integer_point(settings, range_high_uor),
        transform_raw,
        transform: transform_raw.map(|row| row.map(|value| f64::from(value) * CELL_MATRIX_UNIT)),
        origin_uor,
        origin_master: transform_integer_point(settings, origin_uor),
    })
}

const SHARED_CELL_INSTANCE_TYPE: u8 = 35;
/// Fixed byte layout observed on 180-byte type-34/35 records (MicroStation
/// V7): 3D range triplets at 52, four VAX-double transform terms at 76,
/// origin at 148, and a NUL-padded name at 164.
const SHARED_CELL_RANGE_OFFSET: usize = 52;
const SHARED_CELL_TRANSFORM_OFFSET: usize = 76;
const SHARED_CELL_ORIGIN_OFFSET: usize = 148;
const SHARED_CELL_NAME_OFFSET: usize = 164;
const SHARED_CELL_NAME_BYTES: usize = 16;

/// Shared-cell records store range and origin as plain little-endian i32
/// (unlike the word-swapped coordinates of the classic element types).
fn read_point_le_i32(bytes: &[u8], offset: usize) -> Point2<i32> {
    let word =
        |at: usize| i32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
    Point2 {
        x: word(offset),
        y: word(offset + 4),
    }
}

fn read_vax_f64(bytes: &[u8], offset: usize) -> Option<f64> {
    let slice = bytes.get(offset..offset + 8)?;
    let mut raw = [0u8; 8];
    raw.copy_from_slice(slice);
    Some(crate::numbers::decode_vax_d_f64(raw))
}

fn shared_cell_name(bytes: &[u8]) -> Option<String> {
    let raw = bytes.get(SHARED_CELL_NAME_OFFSET..)?;
    let raw = &raw[..raw.len().min(SHARED_CELL_NAME_BYTES)];
    let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
    Some(String::from_utf8_lossy(&raw[..end]).into_owned())
}

fn shared_cell_transform(bytes: &[u8]) -> Option<[[f64; 2]; 2]> {
    let t00 = read_vax_f64(bytes, SHARED_CELL_TRANSFORM_OFFSET)?;
    let t01 = read_vax_f64(bytes, SHARED_CELL_TRANSFORM_OFFSET + 8)?;
    let t10 = read_vax_f64(bytes, SHARED_CELL_TRANSFORM_OFFSET + 16)?;
    let t11 = read_vax_f64(bytes, SHARED_CELL_TRANSFORM_OFFSET + 24)?;
    let transform = [[t00, t01], [t10, t11]];
    if transform
        .iter()
        .flatten()
        .any(|value| !value.is_finite() || value.abs() > 1.0e12)
    {
        return None;
    }
    Some(transform)
}

fn decode_shared_cell_definition(
    record: RawElementRef<'_>,
    settings: DesignSettings,
) -> Option<SharedCellDefinition2D> {
    let bytes = record.bytes;
    // 固定レイアウトは 2D ファイルで観測したもの。3D は未確認なので Unsupported に留める
    if settings.dimension != V7Dimension::Two || bytes.len() < SHARED_CELL_NAME_OFFSET {
        return None;
    }
    // 範囲はセル原点まわりの3次元トリプレット(2Dファイルでもz=0が入る)
    let range_low_uor = read_point_le_i32(bytes, SHARED_CELL_RANGE_OFFSET);
    let range_high_uor = read_point_le_i32(bytes, SHARED_CELL_RANGE_OFFSET + 12);
    Some(SharedCellDefinition2D {
        total_length_words: read_u16(bytes, 36),
        name: shared_cell_name(bytes)?,
        range_low_uor,
        range_high_uor,
        range_low_master: transform_integer_point(settings, range_low_uor),
        range_high_master: transform_integer_point(settings, range_high_uor),
        transform: shared_cell_transform(bytes)?,
        origin_uor: Point2 { x: 0, y: 0 },
        origin_master: transform_integer_point(settings, Point2 { x: 0, y: 0 }),
    })
}

fn decode_shared_cell_instance(
    record: RawElementRef<'_>,
    settings: DesignSettings,
) -> Option<SharedCellInstance2D> {
    let bytes = record.bytes;
    if settings.dimension != V7Dimension::Two || bytes.len() < SHARED_CELL_NAME_OFFSET {
        return None;
    }
    let name = shared_cell_name(bytes)?;
    if name.is_empty() {
        return None;
    }
    let origin_uor = read_point_le_i32(bytes, SHARED_CELL_ORIGIN_OFFSET);
    Some(SharedCellInstance2D {
        name,
        transform: shared_cell_transform(bytes)?,
        origin_uor,
        origin_master: transform_integer_point(settings, origin_uor),
    })
}

fn decode_dimension(
    record: RawElementRef<'_>,
    common_header: Option<CommonElementHeader>,
    settings: DesignSettings,
) -> Option<DimensionData> {
    if settings.dimension != V7Dimension::Two {
        return None;
    }
    let header = common_header?;
    let units = DimensionUnits {
        scale: settings.scale(),
        origin_master: settings.global_origin_master().unwrap_or([0.0; 3]),
    };
    decode_v7_dimension(record.bytes, semantic_data_end(record, Some(header)), units)
}

fn decode_line(
    record: RawElementRef<'_>,
    common_header: Option<CommonElementHeader>,
    linkages: &[AttributeLinkage<'_>],
    settings: DesignSettings,
) -> Result<Line2D, DgnError> {
    let stride = point_bytes(settings.dimension);
    require_data_size(record, common_header, 36 + 2 * stride, "line coordinates")?;
    let start_uor = read_point_i32(record.bytes, 36);
    let end_uor = read_point_i32(record.bytes, 36 + stride);
    let precise = precise_points(
        &[start_uor, end_uor],
        precision_linkages(linkages, settings),
    );
    Ok(Line2D {
        start_uor,
        end_uor,
        start_uor_precise: precise[0],
        end_uor_precise: precise[1],
        start_master: transform_fractional_point(settings, precise[0]),
        end_master: transform_fractional_point(settings, precise[1]),
    })
}

fn decode_vertices(
    record: RawElementRef<'_>,
    common_header: Option<CommonElementHeader>,
    linkages: &[AttributeLinkage<'_>],
    settings: DesignSettings,
    minimum: usize,
) -> Result<VertexCoordinates, DgnError> {
    require_data_size(record, common_header, 38, "vertex count")?;
    let count = usize::from(read_u16(record.bytes, 36));
    if count < minimum {
        return Err(DgnError::InvalidVertexCount {
            offset: record.offset,
            element_type: record.header.element_type,
            count,
            minimum,
        });
    }
    let stride = point_bytes(settings.dimension);
    let needed = checked_variable_end(record, 38, count, stride, "vertices")?;
    require_data_size(record, common_header, needed, "vertices")?;
    let vertices_uor = (0..count)
        .map(|index| read_point_i32(record.bytes, 38 + index * stride))
        .collect::<Vec<_>>();
    let vertices_uor_precise =
        precise_points(&vertices_uor, precision_linkages(linkages, settings));
    let vertices_master = vertices_uor_precise
        .iter()
        .copied()
        .map(|point| transform_fractional_point(settings, point))
        .collect::<Option<Vec<_>>>();
    Ok((vertices_uor, vertices_uor_precise, vertices_master))
}

fn decode_text_node(
    record: RawElementRef<'_>,
    common_header: Option<CommonElementHeader>,
    settings: DesignSettings,
) -> Result<TextNode2D, DgnError> {
    let three = settings.dimension == V7Dimension::Three;
    require_data_size(
        record,
        common_header,
        if three { 86 } else { 70 },
        "text node header",
    )?;
    let line_spacing_raw = decode_middle_endian_i32(read_four(record.bytes, 46));
    let length_multiplier_raw = decode_middle_endian_i32(read_four(record.bytes, 50));
    let height_multiplier_raw = decode_middle_endian_i32(read_four(record.bytes, 54));
    // 3D は回転角の代わりに四元数(16 バイト)、原点は 3 長語
    let (rotation_raw, rotation_degrees) = if three {
        projected_rotation(read_orientation(record.bytes, 58))
    } else {
        let raw = decode_middle_endian_i32(read_four(record.bytes, 58));
        (raw, angle_degrees(raw))
    };
    let origin_uor = read_point_i32(record.bytes, if three { 74 } else { 62 });
    let multiplier_scale = settings.scale().map(|scale| scale * 6.0 / 1000.0);
    Ok(TextNode2D {
        total_length_words: read_u16(record.bytes, 36),
        num_text_strings: read_u16(record.bytes, 38),
        node_number: read_u16(record.bytes, 40),
        max_length: record.bytes[42],
        max_used: record.bytes[43],
        font_id: record.bytes[44],
        justification: record.bytes[45],
        line_spacing_raw,
        line_spacing_master: settings.transform_distance(f64::from(line_spacing_raw)),
        length_multiplier_raw,
        height_multiplier_raw,
        length_multiplier_master: multiplier_scale
            .map(|scale| f64::from(length_multiplier_raw) * scale),
        height_multiplier_master: multiplier_scale
            .map(|scale| f64::from(height_multiplier_raw) * scale),
        rotation_raw,
        rotation_degrees,
        origin_uor,
        origin_master: transform_integer_point(settings, origin_uor),
    })
}

fn decode_complex_header(
    record: RawElementRef<'_>,
    common_header: Option<CommonElementHeader>,
) -> Result<ComplexHeader2D, DgnError> {
    require_data_size(record, common_header, 40, "complex header")?;
    Ok(ComplexHeader2D {
        total_length_words: read_u16(record.bytes, 36),
        num_elements: read_u16(record.bytes, 38),
    })
}

fn decode_ellipse(
    record: RawElementRef<'_>,
    common_header: Option<CommonElementHeader>,
    settings: DesignSettings,
) -> Result<Ellipse2D, DgnError> {
    let three = settings.dimension == V7Dimension::Three;
    require_data_size(
        record,
        common_header,
        if three { 92 } else { 72 },
        "ellipse parameters",
    )?;
    let mut primary_axis_uor = decode_vax_d_f64(read_eight(record.bytes, 36));
    let mut secondary_axis_uor = decode_vax_d_f64(read_eight(record.bytes, 44));
    // 3D: 四元数(16 バイト)で平面の向きを持つ。XY へ投影した楕円の主軸に直す
    let (rotation_raw, rotation_degrees, center_offset) = if three {
        let projected = project_ellipse(
            primary_axis_uor,
            secondary_axis_uor,
            read_orientation(record.bytes, 52),
        );
        primary_axis_uor = projected.primary;
        secondary_axis_uor = projected.secondary;
        let (raw, degrees) = synthetic_angle(projected.rotation_degrees);
        (raw, degrees, 68)
    } else {
        let raw = decode_middle_endian_i32(read_four(record.bytes, 52));
        (raw, angle_degrees(raw), 56)
    };
    let center_uor = Point2 {
        x: decode_vax_d_f64(read_eight(record.bytes, center_offset)),
        y: decode_vax_d_f64(read_eight(record.bytes, center_offset + 8)),
    };
    Ok(Ellipse2D {
        center_uor,
        center_master: transform_fractional_point(settings, center_uor),
        primary_axis_uor,
        secondary_axis_uor,
        primary_axis_master: settings.transform_distance(primary_axis_uor),
        secondary_axis_master: settings.transform_distance(secondary_axis_uor),
        rotation_raw,
        rotation_degrees,
    })
}

fn decode_arc(
    record: RawElementRef<'_>,
    common_header: Option<CommonElementHeader>,
    settings: DesignSettings,
) -> Result<Arc2D, DgnError> {
    let three = settings.dimension == V7Dimension::Three;
    require_data_size(
        record,
        common_header,
        if three { 100 } else { 80 },
        "arc parameters",
    )?;
    let mut start_angle_raw = decode_middle_endian_i32(read_four(record.bytes, 36));
    let sweep_encoded = decode_middle_endian_u32(read_four(record.bytes, 40));
    let sweep_magnitude = (sweep_encoded & 0x7fff_ffff) as i32;
    let mut sweep_angle_raw = if sweep_encoded & 0x8000_0000 != 0 {
        -sweep_magnitude
    } else {
        sweep_magnitude
    };
    let mut primary_axis_uor = decode_vax_d_f64(read_eight(record.bytes, 44));
    let mut secondary_axis_uor = decode_vax_d_f64(read_eight(record.bytes, 52));
    let mut start_angle_degrees = angle_degrees(start_angle_raw);
    let mut sweep_angle_degrees = if sweep_angle_raw == 0 {
        360.0
    } else {
        angle_degrees(sweep_angle_raw)
    };
    let (rotation_raw, rotation_degrees, center_offset) = if three {
        // 投影した楕円の主軸に直し、始角と掃引角もその主軸系のパラメータへ写す
        let projected = project_ellipse(
            primary_axis_uor,
            secondary_axis_uor,
            read_orientation(record.bytes, 60),
        );
        let (start, sweep) = projected.map_arc_degrees(start_angle_degrees, sweep_angle_degrees);
        primary_axis_uor = projected.primary;
        secondary_axis_uor = projected.secondary;
        (start_angle_raw, start_angle_degrees) = synthetic_angle(start);
        (sweep_angle_raw, sweep_angle_degrees) = synthetic_angle(sweep);
        let (raw, degrees) = synthetic_angle(projected.rotation_degrees);
        (raw, degrees, 76)
    } else {
        let raw = decode_middle_endian_i32(read_four(record.bytes, 60));
        (raw, angle_degrees(raw), 64)
    };
    let center_uor = Point2 {
        x: decode_vax_d_f64(read_eight(record.bytes, center_offset)),
        y: decode_vax_d_f64(read_eight(record.bytes, center_offset + 8)),
    };
    Ok(Arc2D {
        center_uor,
        center_master: transform_fractional_point(settings, center_uor),
        primary_axis_uor,
        secondary_axis_uor,
        primary_axis_master: settings.transform_distance(primary_axis_uor),
        secondary_axis_master: settings.transform_distance(secondary_axis_uor),
        rotation_raw,
        rotation_degrees,
        start_angle_raw,
        start_angle_degrees,
        sweep_angle_raw,
        sweep_angle_degrees,
    })
}

fn decode_text<'a>(
    record: RawElementRef<'a>,
    common_header: Option<CommonElementHeader>,
    settings: DesignSettings,
) -> Result<Text2D<'a>, DgnError> {
    let three = settings.dimension == V7Dimension::Three;
    require_data_size(
        record,
        common_header,
        if three { 76 } else { 60 },
        "text header",
    )?;
    let length_multiplier_raw = decode_middle_endian_i32(read_four(record.bytes, 38));
    let height_multiplier_raw = decode_middle_endian_i32(read_four(record.bytes, 42));
    // 3D: 四元数(16 バイト)+原点 3 長語+文字数で 76 バイトのヘッダ
    let (rotation_raw, rotation_degrees) = if three {
        projected_rotation(read_orientation(record.bytes, 46))
    } else {
        let raw = decode_middle_endian_i32(read_four(record.bytes, 46));
        (raw, angle_degrees(raw))
    };
    let origin_uor = read_point_i32(record.bytes, if three { 62 } else { 50 });
    let text_offset = if three { 76 } else { 60 };
    let text_length = usize::from(record.bytes[text_offset - 2]);
    let needed = text_offset + text_length;
    require_data_size(record, common_header, needed, "text bytes")?;
    let multiplier_scale = settings.scale().map(|scale| scale * 6.0 / 1000.0);
    Ok(Text2D {
        font_id: record.bytes[36],
        justification: record.bytes[37],
        length_multiplier_raw,
        height_multiplier_raw,
        length_multiplier_master: multiplier_scale
            .map(|scale| f64::from(length_multiplier_raw) * scale),
        height_multiplier_master: multiplier_scale
            .map(|scale| f64::from(height_multiplier_raw) * scale),
        rotation_raw,
        rotation_degrees,
        origin_uor,
        origin_master: transform_integer_point(settings, origin_uor),
        editable_fields: record.bytes[text_offset - 1],
        text_offset,
        text_bytes: &record.bytes[text_offset..needed],
    })
}

fn decode_bspline_surface(
    record: RawElementRef<'_>,
    common_header: Option<CommonElementHeader>,
) -> Result<BSplineSurface2D, DgnError> {
    require_data_size(record, common_header, 58, "B-spline surface header")?;
    Ok(BSplineSurface2D {
        description_words: decode_middle_endian_i32(read_four(record.bytes, 36)),
        curve_type: record.bytes[41],
        u_order: (record.bytes[40] & 0x0f) + 2,
        u_properties: record.bytes[40] & 0xf0,
        num_poles_u: read_u16(record.bytes, 42),
        num_knots_u: read_u16(record.bytes, 44),
        rule_lines_u: read_u16(record.bytes, 46),
        v_order: (record.bytes[48] & 0x0f) + 2,
        v_properties: record.bytes[48] & 0xf0,
        num_poles_v: read_u16(record.bytes, 50),
        num_knots_v: read_u16(record.bytes, 52),
        rule_lines_v: read_u16(record.bytes, 54),
        num_bounds: read_u16(record.bytes, 56),
    })
}

fn decode_bspline_boundary(
    record: RawElementRef<'_>,
    common_header: Option<CommonElementHeader>,
    linkages: &[AttributeLinkage<'_>],
) -> Result<BSplineSurfaceBoundary2D, DgnError> {
    require_data_size(record, common_header, 40, "B-spline boundary header")?;
    let count = usize::from(read_u16(record.bytes, 38));
    if count == 0 {
        return Err(DgnError::InvalidVertexCount {
            offset: record.offset,
            element_type: record.header.element_type,
            count,
            minimum: 1,
        });
    }
    let needed = checked_variable_end(record, 40, count, 8, "B-spline boundary vertices")?;
    require_data_size(record, common_header, needed, "B-spline boundary vertices")?;
    let vertices_raw = (0..count)
        .map(|index| read_point_i32(record.bytes, 40 + index * 8))
        .collect::<Vec<_>>();
    let vertices_raw_precise = precise_points(&vertices_raw, linkages);
    let vertices_uv = vertices_raw_precise
        .iter()
        .map(|point| Point2 {
            x: point.x / UNIT_I32_MAX,
            y: point.y / UNIT_I32_MAX,
        })
        .collect();
    Ok(BSplineSurfaceBoundary2D {
        number: read_u16(record.bytes, 36),
        vertices_raw,
        vertices_raw_precise,
        vertices_uv,
    })
}

fn decode_scalar_array(
    record: RawElementRef<'_>,
    common_header: Option<CommonElementHeader>,
    context: &'static str,
) -> Result<(Vec<i32>, Vec<f64>), DgnError> {
    let end = semantic_data_end(record, common_header);
    let data_bytes = end.saturating_sub(36);
    if end < 40 || data_bytes % 4 != 0 {
        return Err(DgnError::InvalidScalarArrayLength {
            offset: record.offset,
            element_type: record.header.element_type,
            data_bytes,
            context,
        });
    }
    let values_raw = (36..end)
        .step_by(4)
        .map(|offset| decode_middle_endian_i32(read_four(record.bytes, offset)))
        .collect::<Vec<_>>();
    let values = values_raw
        .iter()
        .map(|value| f64::from(*value) / UNIT_I32_MAX)
        .collect();
    Ok((values_raw, values))
}

fn decode_bspline_curve(
    record: RawElementRef<'_>,
    common_header: Option<CommonElementHeader>,
) -> Result<BSplineCurve2D, DgnError> {
    require_data_size(record, common_header, 46, "B-spline curve header")?;
    Ok(BSplineCurve2D {
        description_words: decode_middle_endian_i32(read_four(record.bytes, 36)),
        order: (record.bytes[40] & 0x0f) + 2,
        properties: record.bytes[40] & 0xf0,
        curve_type: record.bytes[41],
        num_poles: read_u16(record.bytes, 42),
        num_knots: read_u16(record.bytes, 44),
    })
}

fn decode_color_table(
    record: RawElementRef<'_>,
    common_header: Option<CommonElementHeader>,
) -> Result<ColorTable, DgnError> {
    require_data_size(record, common_header, 806, "V7 color table")?;
    let mut colors = [[0_u8; 3]; 256];
    colors[255].copy_from_slice(&record.bytes[38..41]);
    for (index, color) in colors.iter_mut().take(255).enumerate() {
        let offset = 41 + index * 3;
        color.copy_from_slice(&record.bytes[offset..offset + 3]);
    }
    Ok(ColorTable {
        screen_flag: read_u16(record.bytes, 36),
        colors,
    })
}

#[derive(Debug, Clone, Copy)]
enum ContainerKind {
    Cell,
    Counted(usize),
    BSplineCurve,
    BSplineSurface,
}

#[derive(Debug, Clone, Copy)]
struct ContainerDescriptor {
    end: usize,
    kind: ContainerKind,
}

fn build_hierarchy(
    elements: &mut [Element2D<'_>],
    stream_end: usize,
) -> Result<Vec<usize>, DgnError> {
    let boundaries = elements
        .iter()
        .map(|element| element.raw.offset)
        .chain(std::iter::once(stream_end))
        .collect::<HashSet<_>>();
    let mut repaired = vec![false; elements.len()];
    let mut descriptors = Vec::with_capacity(elements.len());
    for (index, element) in elements.iter().enumerate() {
        let Some(spec) = container_spec(element) else {
            descriptors.push(None);
            continue;
        };
        let descriptor = match declared_container_end(element, spec, stream_end) {
            Ok(end) => Some(ContainerDescriptor {
                end,
                kind: spec.kind,
            }),
            // 削除済みの見出しの範囲が壊れていても、その要素を入れ物として扱わないだけにする
            Err(_) if element.raw.header.deleted => None,
            // 生きた見出しの宣言した範囲が流れの外(見出し自身より短い・終端より先)。
            // 長さは捨て、下で部品ビットの続く範囲に囲い直す
            Err(_) => {
                repaired[index] = true;
                Some(ContainerDescriptor {
                    end: usize::MAX,
                    kind: spec.kind,
                })
            }
        };
        descriptors.push(descriptor);
    }
    // Shared cell definitions (type 34) enclose their component records the
    // same way cells do (total length in words at byte 36, components from
    // byte 38); the element itself is otherwise not decoded yet. The length is
    // only trusted when it lands exactly on a record boundary.
    for (index, element) in elements.iter().enumerate() {
        if descriptors[index].is_some()
            || element.raw.header.element_type != SHARED_CELL_DEFINITION_TYPE
        {
            continue;
        }
        let record_end = element.raw.offset + element.raw.bytes.len();
        let words = element
            .raw
            .bytes
            .get(36..38)
            .map(|bytes| usize::from(u16::from_le_bytes([bytes[0], bytes[1]])));
        let declared_end = words.and_then(|words| {
            element
                .raw
                .offset
                .checked_add(38)
                .and_then(|base| base.checked_add(words * 2))
        });
        if let Some(end) = declared_end {
            if end >= record_end && end <= stream_end && boundaries.contains(&end) {
                descriptors[index] = Some(ContainerDescriptor {
                    end,
                    kind: ContainerKind::Cell,
                });
            }
        }
    }
    for (element, descriptor) in elements.iter().zip(descriptors.iter_mut()) {
        if element.raw.header.deleted
            && descriptor.is_some_and(|descriptor| !boundaries.contains(&descriptor.end))
        {
            *descriptor = None;
        }
    }

    // The declared description length (words from byte 38 to the end of the
    // last component) is not what delimits a complex group: MicroStation and
    // GDAL take the records that follow the header and carry the
    // complex-component bit. Editors do not always keep the length in step
    // with those records. A real file carried 44 live chain/shape headers
    // whose components had been removed: their declared ends fell inside
    // unrelated records (10796 + 38 + 3257 * 2 = 17348) or enclosed records
    // without the component bit. A live header whose declared end is unusable
    // keeps the run of component-flagged records after it as its extent
    // (often nothing, which demotes it below) and is reported through
    // `V7Document2D::repaired_containers` instead of rejecting the file.
    let mut run_end = vec![stream_end; elements.len()];
    let mut next_clear = stream_end;
    for index in (0..elements.len()).rev() {
        run_end[index] = next_clear;
        if !elements[index].raw.header.complex_component {
            next_clear = elements[index].raw.offset;
        }
    }
    for (index, element) in elements.iter().enumerate() {
        let Some(descriptor) = descriptors[index].as_mut() else {
            continue;
        };
        let record_end = element.raw.offset + element.raw.bytes.len();
        let fallback = run_end[index].max(record_end);
        if repaired[index] || !boundaries.contains(&descriptor.end) {
            descriptor.end = fallback;
            repaired[index] = true;
        } else if descriptor.end > fallback {
            // 宣言した終わりは境界だが、途中に部品ビットの無いレコードがある。囲まれたレコードが
            // この見出しの部品として自然な型だけなら(部品のビットを落とす書き手の B-spline の
            // 極・重みなど)宣言を採り、そうでなければ部品ビットの続く範囲に縮める
            let (end, kind) = (descriptor.end, descriptor.kind);
            let plausible = elements[index + 1..]
                .iter()
                .take_while(|candidate| candidate.raw.offset < end)
                .all(|candidate| {
                    candidate.raw.header.complex_component
                        || plausible_component(kind, candidate.raw.header.element_type)
                });
            if !plausible {
                descriptor.end = fallback;
            }
            repaired[index] = true;
        }
    }

    let mut parents = vec![None; elements.len()];
    let mut children = vec![Vec::new(); elements.len()];
    let mut stack: Vec<(usize, usize)> = Vec::new();
    for (index, element) in elements.iter().enumerate() {
        let offset = element.raw.offset;
        while stack.last().is_some_and(|(_, end)| *end == offset) {
            stack.pop();
        }
        if stack.last().is_some_and(|(_, end)| *end < offset) {
            let (parent, end) = stack.pop().expect("stack checked above");
            return Err(DgnError::InvalidDescriptionBoundary {
                offset: elements[parent].raw.offset,
                element_type: elements[parent].raw.header.element_type,
                declared_end: end,
            });
        }

        if let Some(&(parent, parent_end)) = stack.last() {
            // 囲い直した見出しの中は、部品ビットが無くても部品として扱う(上で型を確かめている)
            if !element.raw.header.complex_component && !repaired[parent] {
                return Err(DgnError::MissingComplexComponentFlag {
                    parent_offset: elements[parent].raw.offset,
                    parent_type: elements[parent].raw.header.element_type,
                    component_offset: offset,
                    component_type: element.raw.header.element_type,
                });
            }
            parents[index] = Some(parent);
            children[parent].push(index);
            if let Some(descriptor) = descriptors[index].as_mut() {
                if descriptor.end > parent_end {
                    // 入れ子の見出しが親の範囲をはみ出す宣言: 親の終わりで切る
                    descriptor.end = parent_end;
                    repaired[index] = true;
                }
            }
        }
        // A component bit without an enclosing description (writer
        // inconsistency, or an unrecognized container type) keeps the record
        // as a standalone element instead of rejecting the file, matching the
        // V8 hierarchy behaviour.

        if let Some(descriptor) = descriptors[index] {
            stack.push((index, descriptor.end));
        }
    }
    while let Some((parent, end)) = stack.pop() {
        if end != stream_end {
            return Err(DgnError::InvalidDescriptionBoundary {
                offset: elements[parent].raw.offset,
                element_type: elements[parent].raw.header.element_type,
                declared_end: end,
            });
        }
    }

    let mut empty_headers = Vec::new();
    for (index, descriptor) in descriptors.iter().enumerate() {
        if let Some(ContainerDescriptor {
            kind: ContainerKind::Counted(declared),
            ..
        }) = descriptor
        {
            let actual = children[index].len();
            if *declared == actual {
                continue;
            }
            // 削除済みの複合要素は部品が見出しのレコード内に入っている(数えない)
            if elements[index].raw.header.deleted {
                continue;
            }
            // 部品を1件も囲んでいない見出し(全長が見出し自身だけ)は描く物が無い。
            // ファイルごと落とさず Unsupported に降格する。部品が一部だけ見つかる
            // 不一致は構造の読み違いの可能性があるので従来どおりエラーにする
            if actual == 0 {
                empty_headers.push(index);
                continue;
            }
            // 宣言した長さを捨てて部品ビットで囲い直した見出しは、部品数の宣言も信用しない
            if repaired[index] {
                continue;
            }
            // 入れ子の記録まで数えた宣言。複合シェイプ/チェーンの中の B-spline 曲線は
            // 見出し(型27)と極・節(型21/26)の複数レコードになり、その全部を「要素」として
            // 数える書き手がある。全長(totlength)は合っている(合わなければ上で境界の
            // 誤りになる)ので、直下の部品数だけでなく入れ子を含めた全記録数とも比べる
            if *declared == descendant_count(&children, index) {
                continue;
            }
            return Err(DgnError::ComplexElementCountMismatch {
                offset: elements[index].raw.offset,
                element_type: elements[index].raw.header.element_type,
                declared: *declared,
                actual,
            });
        }
    }
    for index in empty_headers {
        elements[index].data = ElementData2D::Unsupported;
    }
    for (index, element) in elements.iter_mut().enumerate() {
        element.parent_index = parents[index];
        element.child_indices = std::mem::take(&mut children[index]);
    }
    Ok(repaired
        .iter()
        .enumerate()
        .filter_map(|(index, flag)| flag.then_some(index))
        .collect())
}

#[derive(Debug, Clone, Copy)]
struct ContainerSpec {
    /// Byte offset inside the header record from which `words` is counted.
    base: i64,
    words: i64,
    kind: ContainerKind,
}

fn container_spec(element: &Element2D<'_>) -> Option<ContainerSpec> {
    let (base, words, kind) = match &element.data {
        ElementData2D::Cell(cell) => (
            38_i64,
            i64::from(cell.total_length_words),
            ContainerKind::Cell,
        ),
        ElementData2D::TextNode(node) => (
            38,
            i64::from(node.total_length_words),
            ContainerKind::Counted(usize::from(node.num_text_strings)),
        ),
        ElementData2D::ComplexChain(header) | ElementData2D::ComplexShape(header) => (
            38,
            i64::from(header.total_length_words),
            ContainerKind::Counted(usize::from(header.num_elements)),
        ),
        ElementData2D::BSplineCurve(curve) => (
            40,
            i64::from(curve.description_words),
            ContainerKind::BSplineCurve,
        ),
        ElementData2D::BSplineSurface(surface) => (
            40,
            i64::from(surface.description_words),
            ContainerKind::BSplineSurface,
        ),
        _ => return None,
    };
    Some(ContainerSpec { base, words, kind })
}

/// Record types a container may hold when a writer left the complex-component
/// bit clear on them; anything else means the declared length swallowed
/// unrelated records.
fn plausible_component(kind: ContainerKind, element_type: u8) -> bool {
    match kind {
        // セルは何でも囲めるので、ビット無しの採用はしない(無関係な要素を飲み込みやすい)
        ContainerKind::Cell => false,
        ContainerKind::Counted(_) => {
            matches!(
                element_type,
                LINE | LINE_STRING | SHAPE | CURVE | ARC | TEXT
            )
        }
        ContainerKind::BSplineCurve => {
            matches!(element_type, BSPLINE_POLE | BSPLINE_KNOT | BSPLINE_WEIGHT)
        }
        ContainerKind::BSplineSurface => matches!(
            element_type,
            BSPLINE_POLE | BSPLINE_SURFACE_BOUNDARY | BSPLINE_KNOT | BSPLINE_WEIGHT
        ),
    }
}

/// Number of records nested anywhere beneath `index` (its components, their
/// components, and so on), as some writers count a complex header's elements.
fn descendant_count(children: &[Vec<usize>], index: usize) -> usize {
    let mut pending = children[index].clone();
    let mut count = 0;
    while let Some(child) = pending.pop() {
        count += 1;
        pending.extend_from_slice(&children[child]);
    }
    count
}

/// End offset the header declares for its description, validated against the
/// header's own record and the bounded stream.
fn declared_container_end(
    element: &Element2D<'_>,
    spec: ContainerSpec,
    stream_end: usize,
) -> Result<usize, DgnError> {
    let record_end = element.raw.offset + element.raw.bytes.len();
    let calculated = i64::try_from(element.raw.offset).ok().and_then(|offset| {
        spec.words
            .checked_mul(2)
            .and_then(|length| offset.checked_add(spec.base + length))
    });
    let Some(declared_end) = calculated else {
        return Err(DgnError::InvalidDescriptionRange {
            offset: element.raw.offset,
            element_type: element.raw.header.element_type,
            declared_end: i64::MAX,
            record_end,
            stream_end,
        });
    };
    if spec.words < 0
        || declared_end < i64::try_from(record_end).unwrap_or(i64::MAX)
        || declared_end > i64::try_from(stream_end).unwrap_or(i64::MAX)
    {
        return Err(DgnError::InvalidDescriptionRange {
            offset: element.raw.offset,
            element_type: element.raw.header.element_type,
            declared_end,
            record_end,
            stream_end,
        });
    }
    Ok(declared_end as usize)
}

/// B-spline headers whose components do not match the header are kept as raw
/// (`Unsupported`) records instead of rejecting the whole design. 3D designs
/// carry B-spline surfaces the 2D model cannot validate meaningfully; a real
/// 3D file had one surface with inconsistent knot counts and lost 12,000 lines.
fn demote_invalid_bspline_groups(elements: &mut [Element2D<'_>]) {
    let invalid = elements
        .iter()
        .enumerate()
        .filter_map(|(index, element)| {
            let result = match element.data {
                ElementData2D::BSplineCurve(curve) => {
                    validate_bspline_curve(element, curve, elements)
                }
                ElementData2D::BSplineSurface(surface) => {
                    validate_bspline_surface(element, surface, elements)
                }
                _ => Ok(()),
            };
            result.is_err().then_some(index)
        })
        .collect::<Vec<_>>();
    for index in invalid {
        elements[index].data = ElementData2D::Unsupported;
    }
}

fn validate_bspline_curve(
    element: &Element2D<'_>,
    curve: BSplineCurve2D,
    elements: &[Element2D<'_>],
) -> Result<(), DgnError> {
    let fail = |context| DgnError::InvalidBSplineComponents {
        offset: element.raw.offset,
        element_type: element.raw.header.element_type,
        context,
    };
    if curve.num_poles == 0 || curve.num_poles > 101 {
        return Err(fail("curve pole count must be between 1 and 101"));
    }
    let Some(expected_knots) =
        expected_non_uniform_knots(curve.num_poles, curve.order, curve.is_closed())
    else {
        return Err(fail("curve order exceeds its pole count"));
    };
    if curve.num_knots > 0 && usize::from(curve.num_knots) != expected_knots {
        return Err(fail(
            "non-uniform curve knot count is inconsistent with poles/order/closure",
        ));
    }
    let mut position = 0;
    if curve.num_knots > 0 {
        let Some(child) = child_at(element, elements, position) else {
            return Err(fail("missing knot element"));
        };
        let ElementData2D::BSplineKnot(knots) = &child.data else {
            return Err(fail("knot element must immediately follow the header"));
        };
        if knots.values.len() != usize::from(curve.num_knots) {
            return Err(fail("knot count does not match the curve header"));
        }
        position += 1;
    }
    let Some(child) = child_at(element, elements, position) else {
        return Err(fail("missing pole element"));
    };
    let ElementData2D::BSplinePole(poles) = &child.data else {
        return Err(fail("pole element is out of order"));
    };
    if poles.vertices_uor.len() != usize::from(curve.num_poles) {
        return Err(fail("pole count does not match the curve header"));
    }
    position += 1;
    if curve.is_rational() {
        let Some(child) = child_at(element, elements, position) else {
            return Err(fail("missing rational weight element"));
        };
        let ElementData2D::BSplineWeight(weights) = &child.data else {
            return Err(fail("weight element must immediately follow poles"));
        };
        if weights.values.len() != usize::from(curve.num_poles) {
            return Err(fail("weight count does not match the curve poles"));
        }
        position += 1;
    }
    if position != element.child_indices.len() {
        return Err(fail("unexpected component after the curve definition"));
    }
    Ok(())
}

fn validate_bspline_surface(
    element: &Element2D<'_>,
    surface: BSplineSurface2D,
    elements: &[Element2D<'_>],
) -> Result<(), DgnError> {
    let fail = |context| DgnError::InvalidBSplineComponents {
        offset: element.raw.offset,
        element_type: element.raw.header.element_type,
        context,
    };
    if surface.num_poles_u == 0 || surface.num_poles_u > 101 || surface.num_poles_v == 0 {
        return Err(fail(
            "surface pole counts must be non-zero and U must not exceed 101",
        ));
    }
    let Some(expected_knots_u) =
        expected_non_uniform_knots(surface.num_poles_u, surface.u_order, surface.is_u_closed())
    else {
        return Err(fail("surface U order exceeds its pole count"));
    };
    let Some(expected_knots_v) =
        expected_non_uniform_knots(surface.num_poles_v, surface.v_order, surface.is_v_closed())
    else {
        return Err(fail("surface V order exceeds its pole count"));
    };
    if (surface.num_knots_u > 0 && usize::from(surface.num_knots_u) != expected_knots_u)
        || (surface.num_knots_v > 0 && usize::from(surface.num_knots_v) != expected_knots_v)
    {
        return Err(fail(
            "non-uniform surface knot counts are inconsistent with poles/orders/closure",
        ));
    }
    let mut position = 0;
    let knot_count = usize::from(surface.num_knots_u) + usize::from(surface.num_knots_v);
    if knot_count > 0 {
        let Some(child) = child_at(element, elements, position) else {
            return Err(fail("missing surface knot element"));
        };
        let ElementData2D::BSplineKnot(knots) = &child.data else {
            return Err(fail("surface knot element is out of order"));
        };
        if knots.values.len() != knot_count {
            return Err(fail("surface knot count does not match the header"));
        }
        position += 1;
    }

    let mut boundary_numbers = HashSet::new();
    while let Some(child) = child_at(element, elements, position) {
        let ElementData2D::BSplineSurfaceBoundary(boundary) = &child.data else {
            break;
        };
        boundary_numbers.insert(boundary.number);
        position += 1;
    }
    if boundary_numbers.len() != usize::from(surface.num_bounds) {
        return Err(fail(
            "logical boundary count does not match the surface header",
        ));
    }

    for _ in 0..surface.num_poles_v {
        let Some(child) = child_at(element, elements, position) else {
            return Err(fail("missing surface pole row"));
        };
        let ElementData2D::BSplinePole(poles) = &child.data else {
            return Err(fail("surface pole row is out of order"));
        };
        if poles.vertices_uor.len() != usize::from(surface.num_poles_u) {
            return Err(fail("surface pole-row width does not match the header"));
        }
        position += 1;
        if surface.is_rational() {
            let Some(child) = child_at(element, elements, position) else {
                return Err(fail("missing surface weight row"));
            };
            let ElementData2D::BSplineWeight(weights) = &child.data else {
                return Err(fail("surface weight row must immediately follow its poles"));
            };
            if weights.values.len() != usize::from(surface.num_poles_u) {
                return Err(fail("surface weight-row width does not match its poles"));
            }
            position += 1;
        }
    }
    if position != element.child_indices.len() {
        return Err(fail("unexpected component after the surface definition"));
    }
    Ok(())
}

fn child_at<'a>(
    element: &Element2D<'_>,
    elements: &'a [Element2D<'_>],
    position: usize,
) -> Option<&'a Element2D<'a>> {
    elements.get(*element.child_indices.get(position)?)
}

fn expected_non_uniform_knots(poles: u16, order: u8, closed: bool) -> Option<usize> {
    let poles = usize::from(poles);
    let order = usize::from(order);
    if poles < order {
        return None;
    }
    Some(if closed { poles - 1 } else { poles - order })
}

/// Bytes per stored point: two or three middle-endian longs.
const fn point_bytes(dimension: V7Dimension) -> usize {
    match dimension {
        V7Dimension::Two => 8,
        V7Dimension::Three => 12,
    }
}

/// High-precision deltas are decoded per 2D point; a 3D linkage carries three
/// deltas per vertex, so the projection keeps the integer coordinates instead.
fn precision_linkages<'a, 'b>(
    linkages: &'a [AttributeLinkage<'b>],
    settings: DesignSettings,
) -> &'a [AttributeLinkage<'b>] {
    match settings.dimension {
        V7Dimension::Two => linkages,
        V7Dimension::Three => &[],
    }
}

/// Quaternion components of 3D elements are signed longs scaled by 2^31.
const QUATERNION_UNIT: f64 = 2_147_483_648.0;

/// Local X/Y axes of a 3D element in design space.
///
/// V7 stores the orientation as a quaternion `(w, x, y, z)`; the element's local
/// axes are the *rows* of the standard rotation matrix built from it (checked
/// against the stored ranges of 400 ellipses in a real 3D design: the row
/// convention reproduces every range, the column convention does not).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Orientation {
    x_axis: [f64; 3],
    y_axis: [f64; 3],
}

impl Orientation {
    const IDENTITY: Self = Self {
        x_axis: [1.0, 0.0, 0.0],
        y_axis: [0.0, 1.0, 0.0],
    };

    /// Rotation of the local X axis within the XY plane, in degrees.
    fn plane_rotation_degrees(self) -> f64 {
        self.x_axis[1].atan2(self.x_axis[0]).to_degrees()
    }
}

fn read_orientation(bytes: &[u8], offset: usize) -> Orientation {
    let component = |index: usize| {
        f64::from(decode_middle_endian_i32(read_four(
            bytes,
            offset + 4 * index,
        )))
    };
    let (w, x, y, z) = (component(0), component(1), component(2), component(3));
    let norm = (w * w + x * x + y * y + z * z).sqrt();
    // 零四元数(未設定)や NaN は向き無しとみなす
    if norm.is_nan() || norm <= QUATERNION_UNIT * 1.0e-6 {
        return Orientation::IDENTITY;
    }
    let (w, x, y, z) = (w / norm, x / norm, y / norm, z / norm);
    Orientation {
        x_axis: [
            1.0 - 2.0 * (y * y + z * z),
            2.0 * (x * y - z * w),
            2.0 * (x * z + y * w),
        ],
        y_axis: [
            2.0 * (x * y + z * w),
            1.0 - 2.0 * (x * x + z * z),
            2.0 * (y * z - x * w),
        ],
    }
}

/// An angle that only exists in the projection, in both the raw unit and degrees.
fn synthetic_angle(degrees: f64) -> (i32, f64) {
    let degrees = if degrees.is_finite() { degrees } else { 0.0 };
    let raw = (degrees * ANGLE_UNITS_PER_DEGREE)
        .round()
        .clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32;
    (raw, degrees)
}

fn projected_rotation(orientation: Orientation) -> (i32, f64) {
    synthetic_angle(orientation.plane_rotation_degrees())
}

/// XY projection of an ellipse that lies in a rotated plane.
///
/// With `u`/`v` the projected primary/secondary semi-axes (conjugate
/// semi-diameters), the projected curve is `u cos t + v sin t`; its principal
/// axes come from the eigen-decomposition of `[u v][u v]^T`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct ProjectedEllipse {
    primary: f64,
    secondary: f64,
    rotation_degrees: f64,
    u: [f64; 2],
    v: [f64; 2],
    major_axis: [f64; 2],
}

fn project_ellipse(primary: f64, secondary: f64, orientation: Orientation) -> ProjectedEllipse {
    let u = [
        primary * orientation.x_axis[0],
        primary * orientation.x_axis[1],
    ];
    let v = [
        secondary * orientation.y_axis[0],
        secondary * orientation.y_axis[1],
    ];
    let a = u[0] * u[0] + v[0] * v[0];
    let b = u[0] * u[1] + v[0] * v[1];
    let c = u[1] * u[1] + v[1] * v[1];
    let mean = 0.5 * (a + c);
    let spread = (0.25 * (a - c) * (a - c) + b * b).sqrt();
    let major = (mean + spread).max(0.0).sqrt();
    // 平面が XY に垂直な円(配管を上から見た円など)は線分に潰れる。短軸 0 は下流で
    // 「正の軸長」の検証に落ちるので、見た目は線分のままの極小値にする
    let minor = (mean - spread).max(0.0).sqrt().max(major * 1.0e-9);
    let direction = if b.abs() > 1.0e-12 * (a + c).max(1.0) {
        [major * major - c, b]
    } else if a >= c {
        [1.0, 0.0]
    } else {
        [0.0, 1.0]
    };
    let length = (direction[0] * direction[0] + direction[1] * direction[1]).sqrt();
    let major_axis = if length > 0.0 {
        [direction[0] / length, direction[1] / length]
    } else {
        [1.0, 0.0]
    };
    ProjectedEllipse {
        primary: major,
        secondary: minor,
        rotation_degrees: major_axis[1].atan2(major_axis[0]).to_degrees(),
        u,
        v,
        major_axis,
    }
}

impl ProjectedEllipse {
    /// Parameter angle (degrees) of the projected ellipse, in its principal
    /// frame, for a parameter angle of the source ellipse.
    fn map_parameter_degrees(&self, degrees: f64) -> f64 {
        let t = degrees.to_radians();
        let point = [
            self.u[0] * t.cos() + self.v[0] * t.sin(),
            self.u[1] * t.cos() + self.v[1] * t.sin(),
        ];
        let along = point[0] * self.major_axis[0] + point[1] * self.major_axis[1];
        let across = -point[0] * self.major_axis[1] + point[1] * self.major_axis[0];
        let along_term = if self.primary > 0.0 {
            along / self.primary
        } else {
            0.0
        };
        // 平面が XY に垂直(辺から見た楕円)なら短軸が 0 になる。その場合は長軸上の位置だけ
        let across_term = if self.secondary > self.primary * 1.0e-9 {
            across / self.secondary
        } else {
            0.0
        };
        across_term.atan2(along_term).to_degrees()
    }

    /// Whether the projection preserves the direction of travel around the ellipse.
    fn preserves_orientation(&self) -> bool {
        self.u[0] * self.v[1] - self.u[1] * self.v[0] >= 0.0
    }

    /// Start and signed sweep (degrees) of an arc after projection.
    fn map_arc_degrees(&self, start_degrees: f64, sweep_degrees: f64) -> (f64, f64) {
        let start = self.map_parameter_degrees(start_degrees).rem_euclid(360.0);
        let positive = (sweep_degrees >= 0.0) == self.preserves_orientation();
        if sweep_degrees.abs() >= 360.0 - 1.0e-9 {
            return (start, if positive { 360.0 } else { -360.0 });
        }
        let end = self.map_parameter_degrees(start_degrees + sweep_degrees);
        let delta = (end - start).rem_euclid(360.0);
        let sweep = if positive {
            if delta <= 1.0e-9 && sweep_degrees.abs() > 1.0e-9 {
                360.0
            } else {
                delta
            }
        } else {
            let backwards = (360.0 - delta).rem_euclid(360.0);
            if backwards <= 1.0e-9 && sweep_degrees.abs() > 1.0e-9 {
                -360.0
            } else {
                -backwards
            }
        };
        (start, sweep)
    }
}

fn precise_points(points: &[Point2<i32>], linkages: &[AttributeLinkage<'_>]) -> Vec<Point2<f64>> {
    let deltas = linkages.iter().find_map(|linkage| match &linkage.data {
        LinkageData::HighPrecision {
            deltas,
            complete: true,
            ..
        } => Some(deltas.as_slice()),
        _ => None,
    });
    points
        .iter()
        .enumerate()
        .map(|(index, point)| {
            let delta = deltas.and_then(|items| items.get(index));
            Point2 {
                x: f64::from(point.x)
                    + delta.map_or(0.0, |delta| f64::from(delta.x) / SUB_UOR_DIVISOR),
                y: f64::from(point.y)
                    + delta.map_or(0.0, |delta| f64::from(delta.y) / SUB_UOR_DIVISOR),
            }
        })
        .collect()
}

fn semantic_data_end(record: RawElementRef<'_>, header: Option<CommonElementHeader>) -> usize {
    header
        .and_then(|header| header.attribute_offset)
        .unwrap_or(record.bytes.len())
}

fn require_data_size(
    record: RawElementRef<'_>,
    header: Option<CommonElementHeader>,
    needed: usize,
    context: &'static str,
) -> Result<(), DgnError> {
    let actual = semantic_data_end(record, header);
    if actual < needed {
        return Err(DgnError::ElementTooShort {
            offset: record.offset,
            element_type: record.header.element_type,
            needed,
            actual,
            context,
        });
    }
    Ok(())
}

fn checked_variable_end(
    record: RawElementRef<'_>,
    start: usize,
    count: usize,
    stride: usize,
    context: &'static str,
) -> Result<usize, DgnError> {
    start
        .checked_add(count.checked_mul(stride).ok_or(DgnError::ElementTooShort {
            offset: record.offset,
            element_type: record.header.element_type,
            needed: usize::MAX,
            actual: record.bytes.len(),
            context,
        })?)
        .ok_or(DgnError::ElementTooShort {
            offset: record.offset,
            element_type: record.header.element_type,
            needed: usize::MAX,
            actual: record.bytes.len(),
            context,
        })
}

fn transform_integer_point(settings: DesignSettings, point: Point2<i32>) -> Option<Point2<f64>> {
    transform_fractional_point(
        settings,
        Point2 {
            x: f64::from(point.x),
            y: f64::from(point.y),
        },
    )
}

fn transform_fractional_point(settings: DesignSettings, point: Point2<f64>) -> Option<Point2<f64>> {
    settings
        .transform_xy([point.x, point.y])
        .map(|point| Point2 {
            x: point[0],
            y: point[1],
        })
}

fn angle_degrees(raw: i32) -> f64 {
    f64::from(raw) / ANGLE_UNITS_PER_DEGREE
}

fn decode_radix50_name(words: [u16; 2]) -> String {
    let mut bytes = Vec::with_capacity(6);
    for mut word in words {
        for divisor in [1600_u16, 40, 1] {
            let value = word / divisor;
            bytes.push(match value {
                0 | 29 => b' ',
                1..=26 => b'A' + value as u8 - 1,
                27 => b'$',
                28 => b'.',
                30..=39 => b'0' + value as u8 - 30,
                _ => b' ',
            });
            word -= value * divisor;
        }
    }
    while bytes.last() == Some(&b' ') {
        bytes.pop();
    }
    String::from_utf8(bytes).expect("RADIX-50 maps only to ASCII")
}

fn read_point_i32(bytes: &[u8], offset: usize) -> Point2<i32> {
    Point2 {
        x: decode_middle_endian_i32(read_four(bytes, offset)),
        y: decode_middle_endian_i32(read_four(bytes, offset + 4)),
    }
}

fn read_u16(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}

fn read_four(bytes: &[u8], offset: usize) -> [u8; 4] {
    [
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ]
}

fn read_eight(bytes: &[u8], offset: usize) -> [u8; 8] {
    [
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
        bytes[offset + 4],
        bytes[offset + 5],
        bytes[offset + 6],
        bytes[offset + 7],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RawElementHeader;

    fn settings() -> DesignSettings {
        DesignSettings {
            dimension: V7Dimension::Two,
            subunits_per_master: 10,
            uor_per_subunit: 10,
            master_unit_label: *b"mu",
            sub_unit_label: *b"su",
            global_origin_uor: [0.0; 3],
        }
    }

    fn record(bytes: &[u8], element_type: u8, level: u8) -> RawElementRef<'_> {
        RawElementRef {
            index: 4,
            offset: 512,
            header: RawElementHeader {
                level,
                element_type,
                complex_component: false,
                reserved: false,
                deleted: false,
                words_to_follow: (bytes.len() / 2 - 2) as u16,
            },
            bytes,
        }
    }

    fn put_i32(bytes: &mut [u8], offset: usize, value: i32) {
        let value = value as u32;
        bytes[offset..offset + 4].copy_from_slice(&[
            (value >> 16) as u8,
            (value >> 24) as u8,
            value as u8,
            (value >> 8) as u8,
        ]);
    }

    #[test]
    fn decodes_vertices_without_normalizing_them() {
        let mut bytes = [0_u8; 62];
        bytes[36..38].copy_from_slice(&3_u16.to_le_bytes());
        for (index, (x, y)) in [(100, -200), (300, 400), (100, -200)]
            .into_iter()
            .enumerate()
        {
            put_i32(&mut bytes, 38 + index * 8, x);
            put_i32(&mut bytes, 42 + index * 8, y);
        }
        let data =
            decode_element_data(record(&bytes, LINE_STRING, 2), None, &[], settings()).unwrap();
        let ElementData2D::LineString(line_string) = data else {
            panic!("expected line string");
        };
        assert_eq!(
            line_string.vertices_uor,
            [
                Point2 { x: 100, y: -200 },
                Point2 { x: 300, y: 400 },
                Point2 { x: 100, y: -200 },
            ]
        );
        assert_eq!(
            line_string.vertices_uor_precise[1],
            Point2 { x: 300.0, y: 400.0 }
        );
        assert_eq!(
            line_string.vertices_master.unwrap()[1],
            Point2 { x: 3.0, y: 4.0 }
        );
    }

    #[test]
    fn decodes_high_precision_deltas_without_overwriting_integer_storage() {
        let points = [Point2 { x: 10, y: 20 }, Point2 { x: -30, y: 40 }];
        let raw = [
            7, 0x10, 0xa9, 0x51, 4, 0, 0, 0, 0xff, 0xff, 2, 0, 3, 0, 0xfc, 0xff,
        ];
        let links = [AttributeLinkage {
            offset: 0,
            linkage_type: Some(0x51a9),
            declared_size: Some(16),
            raw: &raw,
            data: LinkageData::HighPrecision {
                delta_words: 4,
                deltas: vec![
                    crate::PrecisionDelta { x: -1, y: 2 },
                    crate::PrecisionDelta { x: 3, y: -4 },
                ],
                complete: true,
            },
        }];
        let precise = precise_points(&points, &links);
        assert_eq!(points[0], Point2 { x: 10, y: 20 });
        assert!((precise[0].x - (10.0 - 1.0 / 32767.0)).abs() < 1e-12);
        assert!((precise[1].y - (40.0 - 4.0 / 32767.0)).abs() < 1e-12);
    }

    #[test]
    fn decodes_arc_sign_magnitude_and_radix50() {
        let mut bytes = [0_u8; 80];
        put_i32(&mut bytes, 36, 45 * 360_000);
        put_i32(
            &mut bytes,
            40,
            (0x8000_0000_u32 | (90 * 360_000_u32)) as i32,
        );
        bytes[44..52].copy_from_slice(&[0x80, 0x40, 0, 0, 0, 0, 0, 0]);
        bytes[52..60].copy_from_slice(&[0x00, 0x41, 0, 0, 0, 0, 0, 0]);
        let ElementData2D::Arc(arc) =
            decode_element_data(record(&bytes, ARC, 2), None, &[], settings()).unwrap()
        else {
            panic!("expected arc");
        };
        assert_eq!(arc.sweep_angle_degrees, -90.0);
        assert_eq!(decode_radix50_name([1683, 50_913]), "ABC123");
    }

    #[test]
    fn rejects_impossible_variable_lengths() {
        let mut vertices = [0_u8; 38];
        vertices[36..38].copy_from_slice(&1_u16.to_le_bytes());
        assert!(matches!(
            decode_element_data(record(&vertices, SHAPE, 2), None, &[], settings()),
            Err(DgnError::InvalidVertexCount {
                count: 1,
                minimum: 2,
                ..
            })
        ));

        let scalar = [0_u8; 42];
        assert!(matches!(
            decode_element_data(record(&scalar, BSPLINE_KNOT, 2), None, &[], settings()),
            Err(DgnError::InvalidScalarArrayLength { data_bytes: 6, .. })
        ));
    }
}

#[cfg(test)]
mod shared_cell_tests {
    use super::*;
    use crate::numbers::encode_vax_d_f64;
    use crate::RawElementHeader;

    fn settings() -> DesignSettings {
        DesignSettings {
            dimension: V7Dimension::Two,
            subunits_per_master: 10,
            uor_per_subunit: 10,
            master_unit_label: *b"mu",
            sub_unit_label: *b"su",
            global_origin_uor: [0.0; 3],
        }
    }

    fn record(bytes: &[u8], element_type: u8) -> RawElementRef<'_> {
        RawElementRef {
            index: 0,
            offset: 0,
            header: RawElementHeader {
                level: 3,
                element_type,
                complex_component: false,
                reserved: false,
                deleted: false,
                words_to_follow: (bytes.len() / 2 - 2) as u16,
            },
            bytes,
        }
    }

    fn shared_cell_bytes(transform: [[f64; 2]; 2], origin: (i32, i32), name: &str) -> Vec<u8> {
        let mut bytes = vec![0_u8; 180];
        bytes[36..38].copy_from_slice(&118_u16.to_le_bytes());
        // 範囲(3次元トリプレット、素のリトルエンディアン)
        for (index, value) in [-400_i32, -79, 0, 0, 79, 0].into_iter().enumerate() {
            bytes[SHARED_CELL_RANGE_OFFSET + index * 4..SHARED_CELL_RANGE_OFFSET + index * 4 + 4]
                .copy_from_slice(&value.to_le_bytes());
        }
        for (index, value) in transform.into_iter().flatten().enumerate() {
            let offset = SHARED_CELL_TRANSFORM_OFFSET + index * 8;
            bytes[offset..offset + 8].copy_from_slice(&encode_vax_d_f64(value));
        }
        bytes[SHARED_CELL_ORIGIN_OFFSET..SHARED_CELL_ORIGIN_OFFSET + 4]
            .copy_from_slice(&origin.0.to_le_bytes());
        bytes[SHARED_CELL_ORIGIN_OFFSET + 4..SHARED_CELL_ORIGIN_OFFSET + 8]
            .copy_from_slice(&origin.1.to_le_bytes());
        bytes[SHARED_CELL_NAME_OFFSET..SHARED_CELL_NAME_OFFSET + name.len()]
            .copy_from_slice(name.as_bytes());
        bytes
    }

    #[test]
    fn decodes_shared_cell_definition_and_instance_layout() {
        let bytes = shared_cell_bytes([[1.0, 0.0], [0.0, 1.0]], (0, 0), "ARR");
        let definition = decode_shared_cell_definition(record(&bytes, 34), settings())
            .expect("definition must decode");
        assert_eq!(definition.total_length_words, 118);
        assert_eq!(definition.name, "ARR");
        assert_eq!(definition.range_low_uor, Point2 { x: -400, y: -79 });
        assert_eq!(definition.range_high_uor, Point2 { x: 0, y: 79 });
        assert_eq!(definition.transform, [[1.0, 0.0], [0.0, 1.0]]);
        assert_eq!(definition.origin_master, Some(Point2 { x: 0.0, y: 0.0 }));

        let bytes = shared_cell_bytes(
            [[0.0, 44.9375], [-44.375, 0.0]],
            (6_410_881, 2_200_346),
            "ARR",
        );
        let instance = decode_shared_cell_instance(record(&bytes, 35), settings())
            .expect("instance must decode");
        assert_eq!(instance.name, "ARR");
        assert_eq!(instance.transform, [[0.0, 44.9375], [-44.375, 0.0]]);
        assert_eq!(
            instance.origin_uor,
            Point2 {
                x: 6_410_881,
                y: 2_200_346
            }
        );
        let origin_master = instance.origin_master.expect("origin master");
        assert!((origin_master.x - 64_108.81).abs() < 1.0e-6);
        assert!((origin_master.y - 22_003.46).abs() < 1.0e-6);
    }

    #[test]
    fn degrades_short_or_implausible_shared_cell_records() {
        let short = vec![0_u8; 96];
        assert!(decode_shared_cell_definition(record(&short, 34), settings()).is_none());
        assert!(decode_shared_cell_instance(record(&short, 35), settings()).is_none());
        // 変換行列が壊れている(非有限/桁あふれ)場合もUnsupported扱いに落とす
        let mut absurd = shared_cell_bytes([[1.0, 0.0], [0.0, 1.0]], (0, 0), "ARR");
        absurd[SHARED_CELL_TRANSFORM_OFFSET..SHARED_CELL_TRANSFORM_OFFSET + 8]
            .copy_from_slice(&encode_vax_d_f64(5.0e13));
        assert!(decode_shared_cell_definition(record(&absurd, 34), settings()).is_none());
        // 名前が空のインスタンスは解決できない
        let unnamed = shared_cell_bytes([[1.0, 0.0], [0.0, 1.0]], (0, 0), "");
        assert!(decode_shared_cell_instance(record(&unnamed, 35), settings()).is_none());
    }
}
