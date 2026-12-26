//! Pure Rust core for the `ezdgn` package.
//!
//! The semantic reader targets the sequential record stream used by V7/ISFF
//! DGN files. V8 compound files use an independently implemented bounded
//! container, object-page, and semantic reader.

#![forbid(unsafe_code)]

mod common;
mod dimension;
mod entities;
mod error;
mod format;
mod io;
mod linkage;
mod numbers;
mod options;
mod record;
mod settings;
mod v8;
mod writer;

pub use common::{
    decode_common_header, decode_common_header_lenient, element_type_has_common_header,
    CommonElementHeader, ElementProperties, ElementRange, ElementSymbology, MasterElementRange,
};
pub use dimension::{
    decode_v7_dimension, decode_v8_dimension, DimensionData, DimensionOption, DimensionPoint,
    DimensionRotation, DimensionUnits, DIMENSION_ELEMENT_TYPE, DIMENSION_SIZE_COUNT,
};
pub use entities::{
    read_v7_2d, Arc2D, BSplineCurve2D, BSplineKnot2D, BSplinePole2D, BSplineSurface2D,
    BSplineSurfaceBoundary2D, BSplineWeight2D, CellHeader2D, ColorTable, ComplexHeader2D, Curve2D,
    Element2D, ElementData2D, Ellipse2D, Line2D, LineString2D, Point2, Shape2D, Text2D, TextNode2D,
    V7Document2D,
};
pub use error::DgnError;
pub use format::{detect_format, DgnFormat, V7Dimension};
pub use linkage::{decode_attribute_linkages, AttributeLinkage, LinkageData, PrecisionDelta};
pub use numbers::{
    decode_middle_endian_i32, decode_middle_endian_u32, decode_offset_binary_i32, decode_vax_d_f64,
    encode_vax_d_f64,
};
pub use options::{
    ScanOptions, DEFAULT_MAX_FILE_SIZE_BYTES, DEFAULT_MAX_RECORDS, MAX_V7_RECORD_SIZE_BYTES,
};
pub use record::{
    scan_records, RawElementHeader, RawElementRef, RecordScan, RecordStreamEnd, V7RecordIter,
};
pub use settings::{decode_design_settings, DesignSettings, MasterPoint, RawPoint};
pub use v8::{
    decode_v8_auxiliary_entries, decode_v8_item_data, decode_v8_item_instance,
    decode_v8_item_instances, decode_v8_linkages, decode_v8_shared_cell_definitions,
    decode_v8_tag_set, decode_v8_tag_set_data, decode_v8_tag_set_parts, decode_v8_tag_sets,
    inspect_v8_container, read_v8, read_v8_shared_cell_definitions, read_v8_stream,
    read_v8_streams, scan_v8_objects, V8AuxiliaryEntry, V8AuxiliaryPage, V8AuxiliaryRecord,
    V8CfbEntry, V8CfbEntryKind, V8CommonHeader, V8ContainerInfo, V8Dimension, V8Document,
    V8Element, V8ElementData, V8ItemInstance, V8ItemInstances, V8ItemValue, V8Linkage, V8MeshFace,
    V8MeshFaces, V8Model, V8ModelIndexEntry, V8ModelMetadata, V8ObjectFamily, V8ObjectPage,
    V8ObjectRole, V8PageHeader, V8Point, V8Point3, V8PointOrientation, V8Range3, V8Range3I64,
    V8RawDocument, V8RawModel, V8RawObject, V8ReadOptions, V8ScanOptions, V8SharedCellDefinition,
    V8Stream, V8StreamSet, V8TagDefinition, V8TagSet, V8TagValue, V8TextEncoding,
    DEFAULT_MAX_CFB_ENTRIES, DEFAULT_MAX_CFB_STREAM_SIZE_BYTES, DEFAULT_MAX_CFB_TOTAL_STREAM_BYTES,
    DEFAULT_MAX_V8_HIERARCHY_DEPTH, DEFAULT_MAX_V8_INFLATED_STREAM_BYTES, DEFAULT_MAX_V8_MODELS,
    DEFAULT_MAX_V8_OBJECTS, DEFAULT_MAX_V8_OBJECT_SIZE_BYTES, DEFAULT_MAX_V8_PAGES,
    DEFAULT_MAX_V8_STRING_BYTES, DEFAULT_MAX_V8_TOTAL_INFLATED_BYTES, DEFAULT_MAX_V8_VERTICES,
    V8_ITEM_INSTANCE_ENTRY_TYPE, V8_MAX_AUXILIARY_ENTRIES, V8_MAX_ITEM_BYTES, V8_MAX_TAG_SET_BYTES,
    V8_PROPERTY_LINKAGE_KIND, V8_TAG_SET_CODE, V8_TAG_VALUE_INTEGER, V8_TAG_VALUE_TEXT,
};
pub use writer::{write_v7_2d, V7ElementStyle, V7WriteOptions, WritableElement2D};

/// Version of the Rust core bundled with the Python package.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Returns the version of the Rust core.
#[must_use]
pub const fn version() -> &'static str {
    VERSION
}

#[cfg(test)]
mod tests {
    #[test]
    fn version_matches_package_version() {
        assert_eq!(super::version(), env!("CARGO_PKG_VERSION"));
    }
}
