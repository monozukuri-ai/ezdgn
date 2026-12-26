//! PyO3 bindings for `ezdgn-core`.

use ezdgn_core::{
    decode_common_header, decode_design_settings, decode_v8_auxiliary_entries, decode_v8_item_data,
    decode_v8_item_instances, decode_v8_tag_set_data as core_decode_v8_tag_set_data,
    decode_v8_tag_set_parts, detect_format, inspect_v8_container, read_v7_2d, read_v8,
    read_v8_shared_cell_definitions as core_read_v8_shared_cell_definitions, scan_records,
    scan_v8_objects as core_scan_v8_objects, write_v7_2d, CommonElementHeader, DesignSettings,
    DgnError as CoreDgnError, DimensionData, DimensionRotation, ElementData2D, LinkageData,
    MasterPoint, Point2, RawPoint, RecordScan, ScanOptions, V7Document2D, V7ElementStyle,
    V7WriteOptions, V8AuxiliaryEntry, V8AuxiliaryPage, V8AuxiliaryRecord, V8CommonHeader,
    V8Document, V8Element, V8ElementData, V8ItemInstance, V8ItemValue, V8Linkage, V8MeshFaces,
    V8ModelMetadata, V8ObjectPage, V8ObjectRole, V8Point, V8Range3, V8Range3I64, V8RawDocument,
    V8RawObject, V8ReadOptions, V8ScanOptions, V8TagSet, V8TagValue, WritableElement2D,
};
use std::collections::HashMap;
use std::sync::Arc;

use pyo3::create_exception;
use pyo3::exceptions::{PyException, PyValueError};
use pyo3::intern;
use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyDict, PyList, PyString, PyTuple};

create_exception!(
    _core,
    DgnError,
    PyException,
    "Base exception raised by ezdgn."
);
create_exception!(
    _core,
    InvalidDgnError,
    DgnError,
    "The input is not a structurally valid supported DGN stream."
);
create_exception!(
    _core,
    UnsupportedDgnError,
    DgnError,
    "The DGN family was recognized but is not supported by this reader."
);
create_exception!(
    _core,
    DgnLimitError,
    DgnError,
    "A configured parser resource limit was exceeded."
);

type FormatRow = (String, Option<u8>);
type RecordRow = (usize, usize, u8, u8, bool, bool, bool, u16, usize);
type ScanRow = (FormatRow, Vec<RecordRow>, String, usize, usize, usize);
type RawPointRow = (i32, i32, Option<i32>);
type MasterPointRow = (f64, f64, Option<f64>);
type SettingsRow = (
    u8,
    u32,
    u32,
    (u8, u8),
    (u8, u8),
    (f64, f64, f64),
    u64,
    Option<f64>,
    Option<(f64, f64, f64)>,
);
type PropertiesRow = (u16, u8, u8, bool, bool, bool, bool, bool, bool, bool, bool);
type SymbologyRow = (u16, u8, u8, u8);
type CommonHeaderRow = (
    RawPointRow,
    RawPointRow,
    Option<MasterPointRow>,
    Option<MasterPointRow>,
    u16,
    u16,
    PropertiesRow,
    SymbologyRow,
    Option<usize>,
    usize,
);
type HeaderScanRow = (ScanRow, SettingsRow, Vec<Option<CommonHeaderRow>>);
type PointI32Row = (i32, i32);
type PointF64Row = (f64, f64);
type LineRow = (
    usize,
    PointI32Row,
    PointI32Row,
    (PointF64Row, PointF64Row),
    Option<(PointF64Row, PointF64Row)>,
);
type MultiPointRow = (
    usize,
    Vec<PointI32Row>,
    Vec<PointF64Row>,
    Option<Vec<PointF64Row>>,
);
type EllipseRow = (
    usize,
    PointF64Row,
    Option<PointF64Row>,
    (f64, f64),
    Option<(f64, f64)>,
    (i32, f64),
);
type ArcRow = (
    usize,
    PointF64Row,
    Option<PointF64Row>,
    (f64, f64),
    Option<(f64, f64)>,
    (i32, f64),
    (i32, f64),
    (i32, f64),
);
type TextRow = (
    usize,
    (u8, u8),
    (i32, i32),
    Option<(f64, f64)>,
    (i32, f64),
    PointI32Row,
    Option<PointF64Row>,
    (usize, usize, u8),
);
type ColorTableRow = (usize, u16, Vec<(u8, u8, u8)>);
type CellRow = (
    usize,
    (u16, (u16, u16), String),
    (u16, (u16, u16, u16, u16)),
    (PointI32Row, PointI32Row),
    Option<(PointF64Row, PointF64Row)>,
    ((i32, i32), (i32, i32)),
    ((f64, f64), (f64, f64)),
    PointI32Row,
    Option<PointF64Row>,
);
type TextNodeRow = (
    usize,
    (u16, u16, u16),
    (u8, u8, u8, u8),
    (i32, Option<f64>),
    (i32, i32),
    Option<(f64, f64)>,
    (i32, f64),
    PointI32Row,
    Option<PointF64Row>,
);
type ComplexRow = (usize, u16, u16);
type BSplineSurfaceRow = (
    usize,
    (i32, u8),
    (u8, u8, u16, u16, u16),
    (u8, u8, u16, u16, u16),
    u16,
);
type BSplineBoundaryRow = (
    usize,
    u16,
    Vec<PointI32Row>,
    Vec<PointF64Row>,
    Vec<PointF64Row>,
);
type BSplineScalarRow = (usize, Vec<i32>, Vec<f64>);
type BSplineCurveRow = (usize, i32, u8, u8, u8, u16, u16);
type BSplineRows = (
    Vec<MultiPointRow>,
    Vec<BSplineSurfaceRow>,
    Vec<BSplineBoundaryRow>,
    Vec<BSplineScalarRow>,
    Vec<BSplineCurveRow>,
    Vec<BSplineScalarRow>,
);
type HierarchyRow = (Option<usize>, Vec<usize>);
type HighPrecisionRow = (u16, Vec<(i16, i16)>, bool);
type LinkageRow = (
    usize,
    usize,
    Option<usize>,
    Option<u16>,
    String,
    Option<u16>,
    Option<u32>,
    Option<u8>,
    Option<u32>,
    Option<HighPrecisionRow>,
);
type SharedCellDefinitionRow = (
    usize,
    (u16, String),
    (PointI32Row, PointI32Row),
    Option<(PointF64Row, PointF64Row)>,
    ((f64, f64), (f64, f64)),
    PointI32Row,
    Option<PointF64Row>,
);
type SharedCellInstanceRow = (
    usize,
    String,
    ((f64, f64), (f64, f64)),
    PointI32Row,
    Option<PointF64Row>,
);
type SharedCellRows = (Vec<SharedCellDefinitionRow>, Vec<SharedCellInstanceRow>);
type DimensionPointRow = (
    (f64, f64, f64),
    Option<(f64, f64, f64)>,
    f64,
    Option<f64>,
    u16,
);
/// One dimension definition: identity and accuracy, text size, sizes,
/// orientation (quaternion flag and four values), style words, points,
/// option blocks, text strings and the count of unread trailing bytes.
type DimensionDataRow = (
    (u8, u8, f64, u32, u8, u8),
    (f64, f64, Option<f64>, Option<f64>),
    (Vec<f64>, Option<Vec<f64>>),
    (bool, Vec<f64>),
    Vec<u16>,
    Vec<DimensionPointRow>,
    Vec<(u8, Vec<u8>)>,
    Vec<Vec<u8>>,
    usize,
);
type DimensionRow = (usize, DimensionDataRow);
type Phase4Row = (
    Vec<MultiPointRow>,
    Vec<CellRow>,
    Vec<TextNodeRow>,
    Vec<ComplexRow>,
    Vec<ComplexRow>,
    BSplineRows,
    Vec<HierarchyRow>,
    Vec<Vec<LinkageRow>>,
    SharedCellRows,
    Vec<DimensionRow>,
);
type PrimitiveScanRow = (
    HeaderScanRow,
    Vec<LineRow>,
    Vec<MultiPointRow>,
    Vec<MultiPointRow>,
    Vec<EllipseRow>,
    Vec<ArcRow>,
    Vec<TextRow>,
    Vec<ColorTableRow>,
    Option<usize>,
    Phase4Row,
    Vec<usize>,
);
type WriteStyleRow = (u8, u8, u8, u8, u16, u16);
type WriteEntityRow = (
    String,
    Vec<PointF64Row>,
    Vec<f64>,
    Vec<u8>,
    (u8, u8),
    WriteStyleRow,
    Option<u8>,
);
type V8CfbEntryRow = (String, String, Option<u64>);
type V8ContainerRow = (u16, bool, Vec<String>, Vec<String>, Vec<V8CfbEntryRow>);
type V8LimitsRow = Vec<usize>;

#[pyfunction]
fn core_version() -> String {
    ezdgn_core::version().to_owned()
}

#[pyfunction]
fn detect_format_bytes(data: &[u8]) -> PyResult<FormatRow> {
    detect_format(data)
        .map(format_row)
        .map_err(core_error_to_python)
}

#[pyfunction]
fn inspect_v8_cfb(data: &[u8], max_entries: usize) -> PyResult<V8ContainerRow> {
    let info = inspect_v8_container(data, max_entries).map_err(core_error_to_python)?;
    let entries = info
        .entries
        .into_iter()
        .map(|entry| (entry.path, entry.kind.as_str().to_owned(), entry.size_bytes))
        .collect();
    Ok((
        info.cfb_version,
        info.has_dgn_v8_markers,
        info.missing_markers,
        info.model_storage_paths,
        entries,
    ))
}

/// Return the lossless bounded V8 page/object scan as a Python-native mapping.
#[pyfunction]
fn scan_v8_object_records(
    py: Python<'_>,
    data: &[u8],
    limits: V8LimitsRow,
) -> PyResult<Py<PyDict>> {
    let document =
        core_scan_v8_objects(data, v8_scan_options(&limits)?).map_err(core_error_to_python)?;
    Ok(v8_raw_document_dict(py, &document)?.unbind())
}

/// Return the native semantic V8 model while retaining the complete raw scan.
#[pyfunction]
fn read_v8_document(py: Python<'_>, data: &[u8], limits: V8LimitsRow) -> PyResult<Py<PyDict>> {
    let document = read_v8(data, v8_scan_options(&limits)?).map_err(core_error_to_python)?;
    Ok(v8_document_dict(py, &document)?.unbind())
}

/// Return the shared-cell definitions of a V8 file: each one a name and its
/// elements (the header first), with every raw object and auxiliary record
/// inline.
#[pyfunction]
fn read_v8_shared_cells(
    py: Python<'_>,
    data: &[u8],
    limits: V8LimitsRow,
    model_index: usize,
) -> PyResult<Py<PyList>> {
    let definitions =
        core_read_v8_shared_cell_definitions(data, v8_scan_options(&limits)?, model_index)
            .map_err(core_error_to_python)?;
    let result = PyList::empty(py);
    let mut paths = HashMap::new();
    for definition in &definitions {
        let value = PyDict::new(py);
        value.set_item(intern!(py, "name"), &definition.name)?;
        let elements = PyList::empty(py);
        for element in &definition.elements {
            let row = v8_element_dict(py, element)?;
            let path = paths
                .entry(element.raw.stream_path.as_str())
                .or_insert_with(|| V8SharedPath::new(py, &element.raw.stream_path));
            row.set_item(
                intern!(py, "raw"),
                v8_raw_object_dict(py, &element.raw, path)?,
            )?;
            let auxiliary = PyList::empty(py);
            for record in &element.auxiliary_records {
                let path = paths
                    .entry(record.stream_path.as_str())
                    .or_insert_with(|| V8SharedPath::new(py, &record.stream_path));
                auxiliary.append(v8_auxiliary_record_dict(py, record, path)?)?;
            }
            row.set_item(intern!(py, "auxiliary_records"), auxiliary)?;
            elements.append(row)?;
        }
        value.set_item(intern!(py, "elements"), elements)?;
        result.append(value)?;
    }
    Ok(result.unbind())
}

/// Split one auxiliary payload into its entries, or return `None` when the
/// payload does not follow the entry layout exactly.
#[pyfunction]
fn decode_v8_auxiliary_payload(
    py: Python<'_>,
    payload: &[u8],
    entry_count: u32,
) -> PyResult<Option<Py<PyList>>> {
    decode_v8_auxiliary_entries(payload, entry_count)
        .map(|entries| Ok(v8_auxiliary_entries_list(py, &entries)?.unbind()))
        .transpose()
}

/// Decode the data block of one item-instance entry, or return `None` when
/// the data does not match the observed layout exactly.
#[pyfunction]
fn decode_v8_item_instance_data(
    py: Python<'_>,
    entry_id: u32,
    data: &[u8],
) -> PyResult<Option<Py<PyDict>>> {
    let mut strings = ItemStrings::new(py);
    decode_v8_item_data(entry_id, data)
        .map(|item| Ok(strings.instance_dict(&item)?.unbind()))
        .transpose()
}

/// Decode the item instances of the auxiliary payloads of one element. Each
/// payload comes with its declared entry count. Returns the instances and
/// the number of item entries that the size limit of one call left raw.
/// Every use of one table string is the same Python `str` object.
#[pyfunction]
fn decode_v8_item_instances_data(
    py: Python<'_>,
    payloads: Vec<(Bound<'_, PyBytes>, u32)>,
) -> PyResult<(Py<PyList>, usize)> {
    let decoded = decode_v8_item_instances(
        payloads
            .iter()
            .filter_map(|(payload, count)| decode_v8_auxiliary_entries(payload.as_bytes(), *count))
            .flatten(),
    );
    let mut strings = ItemStrings::new(py);
    let result = PyList::empty(py);
    for item in &decoded.instances {
        result.append(strings.instance_dict(item)?)?;
    }
    Ok((result.unbind(), decoded.over_limit))
}

/// Decode a tag set from the primary and attribute bytes of its named
/// object, or return `None` when they do not match the observed layout.
#[pyfunction]
fn decode_v8_tag_set_data(
    py: Python<'_>,
    element_id: u64,
    primary: &[u8],
    attributes: &[u8],
) -> PyResult<Option<Py<PyDict>>> {
    core_decode_v8_tag_set_data(element_id, primary, attributes)
        .map(|set| Ok(v8_tag_set_dict(py, &set)?.unbind()))
        .transpose()
}

/// Decode the tag sets among the given named objects, each as its element
/// ID, full raw bytes and attribute offset, under the byte limit of one call.
#[pyfunction]
fn decode_v8_tag_sets_data(
    py: Python<'_>,
    objects: Vec<(u64, Bound<'_, PyBytes>, usize)>,
) -> PyResult<Py<PyList>> {
    let sets = decode_v8_tag_set_parts(objects.iter().filter_map(|(id, raw, offset)| {
        let (primary, attributes) = raw.as_bytes().split_at_checked(*offset)?;
        Some((*id, primary, attributes))
    }));
    let result = PyList::empty(py);
    for set in &sets {
        result.append(v8_tag_set_dict(py, set)?)?;
    }
    Ok(result.unbind())
}

fn v8_tag_set_dict<'py>(py: Python<'py>, set: &V8TagSet) -> PyResult<Bound<'py, PyDict>> {
    let result = PyDict::new(py);
    result.set_item(intern!(py, "element_id"), set.element_id)?;
    result.set_item(intern!(py, "name"), &set.name)?;
    let definitions = PyList::empty(py);
    for definition in &set.definitions {
        let value = PyDict::new(py);
        value.set_item(intern!(py, "name"), &definition.name)?;
        value.set_item(intern!(py, "tag_id"), definition.tag_id)?;
        value.set_item(intern!(py, "prompt"), &definition.prompt)?;
        value.set_item(intern!(py, "value_type"), definition.value_type)?;
        set_v8_tag_value(&value, intern!(py, "default"), Some(&definition.default))?;
        definitions.append(value)?;
    }
    result.set_item(intern!(py, "definitions"), definitions)?;
    Ok(result)
}

#[pyfunction]
fn scan_v7_records(
    data: &[u8],
    max_file_size: usize,
    max_records: usize,
    max_record_size: usize,
) -> PyResult<ScanRow> {
    let scan = scan_with_options(data, max_file_size, max_records, max_record_size)?;
    Ok(scan_row(&scan))
}

#[pyfunction]
fn read_v7_design_settings(
    data: &[u8],
    max_file_size: usize,
    max_records: usize,
    max_record_size: usize,
) -> PyResult<SettingsRow> {
    let scan = scan_with_options(data, max_file_size, max_records, max_record_size)?;
    decode_design_settings(&scan)
        .map(settings_row)
        .map_err(core_error_to_python)
}

#[pyfunction]
fn inspect_v7_headers(
    data: &[u8],
    max_file_size: usize,
    max_records: usize,
    max_record_size: usize,
) -> PyResult<HeaderScanRow> {
    let scan = scan_with_options(data, max_file_size, max_records, max_record_size)?;
    let settings = decode_design_settings(&scan).map_err(core_error_to_python)?;
    let common_headers = scan
        .records
        .iter()
        .copied()
        .map(|record| {
            decode_common_header(record, settings.dimension)
                .map(|header| header.map(|header| common_header_row(header, settings)))
        })
        .collect::<Result<Vec<_>, _>>()
        .map_err(core_error_to_python)?;

    Ok((scan_row(&scan), settings_row(settings), common_headers))
}

#[pyfunction]
fn read_v7_2d_primitives(
    data: &[u8],
    max_file_size: usize,
    max_records: usize,
    max_record_size: usize,
) -> PyResult<PrimitiveScanRow> {
    let document = read_v7_2d(
        data,
        ScanOptions {
            max_file_size,
            max_records,
            max_record_size,
        },
    )
    .map_err(core_error_to_python)?;
    Ok(primitive_scan_row(&document))
}

#[pyfunction]
fn write_v7_2d_bytes(
    py: Python<'_>,
    seed: &[u8],
    entities: Vec<WriteEntityRow>,
    copy_color_table: bool,
    copy_seed_elements: bool,
) -> PyResult<Py<PyBytes>> {
    let elements = entities
        .into_iter()
        .map(write_element_from_row)
        .collect::<PyResult<Vec<_>>>()?;
    let output = write_v7_2d(
        seed,
        &elements,
        V7WriteOptions {
            copy_color_table,
            copy_seed_elements,
        },
    )
    .map_err(core_error_to_python)?;
    Ok(PyBytes::new(py, &output).unbind())
}

fn write_element_from_row(row: WriteEntityRow) -> PyResult<WritableElement2D> {
    let (kind, points, parameters, text, text_style, style, fill_color) = row;
    let normalized = kind.trim().to_ascii_uppercase().replace(['-', ' '], "_");
    let style = V7ElementStyle {
        level: style.0,
        color: style.1,
        line_style: style.2,
        line_weight: style.3,
        graphic_group: style.4,
        properties: style.5,
    };
    let points = points
        .into_iter()
        .map(|(x, y)| Point2 { x, y })
        .collect::<Vec<_>>();

    match normalized.as_str() {
        "LINE" => {
            require_writer_row(
                &normalized,
                points.len() == 2,
                "expected exactly two points",
            )?;
            require_writer_row(&normalized, parameters.is_empty(), "unexpected parameters")?;
            Ok(WritableElement2D::Line {
                start: points[0],
                end: points[1],
                style,
            })
        }
        "LINE_STRING" => {
            require_writer_row(&normalized, parameters.is_empty(), "unexpected parameters")?;
            Ok(WritableElement2D::LineString {
                vertices: points,
                style,
            })
        }
        "SHAPE" => {
            require_writer_row(&normalized, parameters.is_empty(), "unexpected parameters")?;
            Ok(WritableElement2D::Shape {
                vertices: points,
                fill_color,
                style,
            })
        }
        "CURVE" => {
            require_writer_row(&normalized, parameters.is_empty(), "unexpected parameters")?;
            Ok(WritableElement2D::Curve {
                vertices: points,
                style,
            })
        }
        "ELLIPSE" => {
            require_writer_row(&normalized, points.len() == 1, "expected one center point")?;
            require_writer_row(
                &normalized,
                parameters.len() == 3,
                "expected primary axis, secondary axis, and rotation",
            )?;
            Ok(WritableElement2D::Ellipse {
                center: points[0],
                primary_axis: parameters[0],
                secondary_axis: parameters[1],
                rotation_degrees: parameters[2],
                style,
            })
        }
        "ARC" => {
            require_writer_row(&normalized, points.len() == 1, "expected one center point")?;
            require_writer_row(
                &normalized,
                parameters.len() == 5,
                "expected primary axis, secondary axis, rotation, start, and sweep",
            )?;
            Ok(WritableElement2D::Arc {
                center: points[0],
                primary_axis: parameters[0],
                secondary_axis: parameters[1],
                rotation_degrees: parameters[2],
                start_angle_degrees: parameters[3],
                sweep_angle_degrees: parameters[4],
                style,
            })
        }
        "TEXT" => {
            require_writer_row(
                &normalized,
                points.len() == 1,
                "expected one insertion point",
            )?;
            require_writer_row(
                &normalized,
                parameters.len() == 3,
                "expected length multiplier, height multiplier, and rotation",
            )?;
            Ok(WritableElement2D::Text {
                origin: points[0],
                text,
                font_id: text_style.0,
                justification: text_style.1,
                length_multiplier: parameters[0],
                height_multiplier: parameters[1],
                rotation_degrees: parameters[2],
                style,
            })
        }
        _ => Err(InvalidDgnError::new_err(format!(
            "unsupported V7 writer entity kind: {kind}"
        ))),
    }
}

fn require_writer_row(kind: &str, condition: bool, context: &str) -> PyResult<()> {
    if condition {
        Ok(())
    } else {
        Err(InvalidDgnError::new_err(format!(
            "invalid {kind} writer row: {context}"
        )))
    }
}

fn v8_scan_options(limits: &[usize]) -> PyResult<V8ScanOptions> {
    let [max_file_size, max_cfb_entries, max_stream_size, max_total_stream_bytes, max_pages, max_objects, max_object_size, max_inflated_stream_size, max_total_inflated_bytes, max_models, max_string_bytes, max_vertices, max_hierarchy_depth] =
        limits
    else {
        return Err(InvalidDgnError::new_err(format!(
            "V8 limits row requires 13 values, got {}",
            limits.len()
        )));
    };
    Ok(V8ScanOptions {
        read: V8ReadOptions {
            max_file_size: *max_file_size,
            max_cfb_entries: *max_cfb_entries,
            max_stream_size: *max_stream_size,
            max_total_stream_bytes: *max_total_stream_bytes,
        },
        max_pages: *max_pages,
        max_objects: *max_objects,
        max_object_size: *max_object_size,
        max_inflated_stream_size: *max_inflated_stream_size,
        max_total_inflated_bytes: *max_total_inflated_bytes,
        max_models: *max_models,
        max_string_bytes: *max_string_bytes,
        max_vertices: *max_vertices,
        max_hierarchy_depth: *max_hierarchy_depth,
    })
}

fn v8_document_dict<'py>(py: Python<'py>, document: &V8Document) -> PyResult<Bound<'py, PyDict>> {
    let result = PyDict::new(py);
    result.set_item(intern!(py, "raw"), v8_raw_document_dict(py, &document.raw)?)?;
    let models = PyList::empty(py);
    for model in &document.models {
        let value = PyDict::new(py);
        value.set_item(
            intern!(py, "metadata"),
            v8_model_metadata_dict(py, &model.metadata)?,
        )?;
        let elements = PyList::empty(py);
        for element in &model.elements {
            elements.append(v8_element_dict(py, element)?)?;
        }
        value.set_item(intern!(py, "elements"), elements)?;
        models.append(value)?;
    }
    result.set_item(intern!(py, "models"), models)?;
    Ok(result)
}

fn v8_raw_document_dict<'py>(
    py: Python<'py>,
    document: &V8RawDocument,
) -> PyResult<Bound<'py, PyDict>> {
    let result = PyDict::new(py);
    result.set_item(
        intern!(py, "container"),
        v8_container_dict(py, &document.container)?,
    )?;
    result.set_item(
        intern!(py, "total_inflated_bytes"),
        document.total_inflated_bytes,
    )?;
    result.set_item(
        intern!(py, "graphical_object_count"),
        document.graphical_object_count(),
    )?;
    result.set_item(
        intern!(py, "total_object_count"),
        document.total_object_count(),
    )?;
    result.set_item(
        intern!(py, "skipped_models"),
        document.skipped_models.clone(),
    )?;

    let models = PyList::empty(py);
    for model in &document.models {
        let value = PyDict::new(py);
        value.set_item(intern!(py, "index"), v8_model_index_dict(py, &model.index)?)?;
        value.set_item(intern!(py, "storage_path"), &model.storage_path)?;
        value.set_item(
            intern!(py, "model_header_stream_path"),
            &model.model_header_stream.path,
        )?;
        value.set_item(
            intern!(py, "model_header_stream_bytes"),
            PyBytes::new(py, model.model_header_stream.as_bytes()),
        )?;
        value.set_item(
            intern!(py, "model_header_bytes"),
            PyBytes::new(py, model.model_header_bytes.as_ref()),
        )?;
        value.set_item(
            intern!(py, "graphical_pages"),
            v8_object_pages_list(py, &model.graphical_pages)?,
        )?;
        value.set_item(
            intern!(py, "graphical_auxiliary_pages"),
            v8_auxiliary_pages_list(py, &model.graphical_auxiliary_pages)?,
        )?;
        value.set_item(
            intern!(py, "control_pages"),
            v8_object_pages_list(py, &model.control_pages)?,
        )?;
        value.set_item(
            intern!(py, "control_auxiliary_pages"),
            v8_auxiliary_pages_list(py, &model.control_auxiliary_pages)?,
        )?;
        models.append(value)?;
    }
    result.set_item(intern!(py, "models"), models)?;
    result.set_item(
        intern!(py, "named_pages"),
        v8_object_pages_list(py, &document.named_pages)?,
    )?;
    result.set_item(
        intern!(py, "named_auxiliary_pages"),
        v8_auxiliary_pages_list(py, &document.named_auxiliary_pages)?,
    )?;
    Ok(result)
}

fn v8_container_dict<'py>(
    py: Python<'py>,
    container: &ezdgn_core::V8ContainerInfo,
) -> PyResult<Bound<'py, PyDict>> {
    let result = PyDict::new(py);
    result.set_item(intern!(py, "cfb_version"), container.cfb_version)?;
    result.set_item(
        intern!(py, "has_dgn_v8_markers"),
        container.has_dgn_v8_markers,
    )?;
    result.set_item(intern!(py, "missing_markers"), &container.missing_markers)?;
    result.set_item(
        intern!(py, "model_storage_paths"),
        &container.model_storage_paths,
    )?;
    let entries = PyList::empty(py);
    for entry in &container.entries {
        entries.append((&entry.path, entry.kind.as_str(), entry.size_bytes))?;
    }
    result.set_item(intern!(py, "entries"), entries)?;
    Ok(result)
}

fn v8_model_index_dict<'py>(
    py: Python<'py>,
    entry: &ezdgn_core::V8ModelIndexEntry,
) -> PyResult<Bound<'py, PyDict>> {
    let result = PyDict::new(py);
    result.set_item(intern!(py, "index"), entry.index)?;
    result.set_item(intern!(py, "raw_number"), entry.raw_number)?;
    result.set_item(intern!(py, "storage_index"), entry.storage_index)?;
    result.set_item(intern!(py, "model_number"), entry.model_number)?;
    result.set_item(intern!(py, "flags"), entry.flags)?;
    result.set_item(intern!(py, "model_id"), entry.model_id)?;
    result.set_item(intern!(py, "name"), &entry.name)?;
    result.set_item(intern!(py, "description"), &entry.description)?;
    result.set_item(
        intern!(py, "raw_bytes"),
        PyBytes::new(py, entry.raw_bytes.as_ref()),
    )?;
    Ok(result)
}

fn v8_page_header_dict<'py>(
    py: Python<'py>,
    header: ezdgn_core::V8PageHeader,
) -> PyResult<Bound<'py, PyDict>> {
    let result = PyDict::new(py);
    result.set_item(intern!(py, "record_count"), header.record_count)?;
    result.set_item(intern!(py, "format_version"), header.format_version)?;
    result.set_item(intern!(py, "page_number"), header.page_number)?;
    result.set_item(intern!(py, "population"), header.population)?;
    Ok(result)
}

fn v8_object_pages_list<'py>(
    py: Python<'py>,
    pages: &[V8ObjectPage],
) -> PyResult<Bound<'py, PyList>> {
    let result = PyList::empty(py);
    for page in pages {
        let value = PyDict::new(py);
        let stream_path = V8SharedPath::new(py, &page.stream_path);
        value.set_item(intern!(py, "stream_path"), &stream_path.shared)?;
        value.set_item(
            intern!(py, "family"),
            PyString::intern(py, page.family.as_str()),
        )?;
        value.set_item(intern!(py, "header"), v8_page_header_dict(py, page.header)?)?;
        value.set_item(intern!(py, "inflated_size"), page.inflated_size)?;
        let objects = PyList::empty(py);
        for object in &page.objects {
            objects.append(v8_raw_object_dict(py, object, &stream_path)?)?;
        }
        value.set_item(intern!(py, "objects"), objects)?;
        result.append(value)?;
    }
    Ok(result)
}

/// The Python string of a page's stream path, shared by the rows of the
/// page instead of being copied into each of them.
struct V8SharedPath<'a, 'py> {
    text: &'a str,
    shared: Bound<'py, PyString>,
}

impl<'a, 'py> V8SharedPath<'a, 'py> {
    fn new(py: Python<'py>, text: &'a str) -> Self {
        Self {
            text,
            shared: PyString::new(py, text),
        }
    }

    /// The shared string when `text` is the page's path, else its own string.
    fn get(&self, text: &str) -> Bound<'py, PyString> {
        if text == self.text {
            self.shared.clone()
        } else {
            PyString::new(self.shared.py(), text)
        }
    }
}

fn v8_raw_object_dict<'py>(
    py: Python<'py>,
    object: &V8RawObject,
    page_path: &V8SharedPath<'_, 'py>,
) -> PyResult<Bound<'py, PyDict>> {
    let result = PyDict::new(py);
    result.set_item(intern!(py, "index"), object.index)?;
    result.set_item(intern!(py, "page_index"), object.page_index)?;
    result.set_item(
        intern!(py, "family"),
        PyString::intern(py, object.family.as_str()),
    )?;
    result.set_item(
        intern!(py, "stream_path"),
        page_path.get(&object.stream_path),
    )?;
    result.set_item(intern!(py, "inflated_offset"), object.inflated_offset)?;
    result.set_item(intern!(py, "framing_prefix"), object.framing_prefix)?;
    result.set_item(intern!(py, "type_and_flags"), object.type_and_flags)?;
    result.set_item(intern!(py, "element_type"), object.element_type)?;
    result.set_item(
        intern!(py, "role"),
        PyString::intern(py, v8_role_name(object.role)),
    )?;
    result.set_item(intern!(py, "words"), object.words)?;
    result.set_item(intern!(py, "attribute_words"), object.attribute_words)?;
    result.set_item(intern!(py, "level"), object.level)?;
    result.set_item(intern!(py, "element_id"), object.element_id)?;
    result.set_item(intern!(py, "model_id"), object.model_id)?;
    result.set_item(
        intern!(py, "raw_bytes"),
        PyBytes::new(py, object.as_bytes()),
    )?;
    Ok(result)
}

const fn v8_role_name(role: V8ObjectRole) -> &'static str {
    match role {
        V8ObjectRole::Standalone => "standalone",
        V8ObjectRole::Header => "header",
        V8ObjectRole::Component => "component",
        V8ObjectRole::HeaderComponent => "header_component",
    }
}

fn v8_auxiliary_pages_list<'py>(
    py: Python<'py>,
    pages: &[V8AuxiliaryPage],
) -> PyResult<Bound<'py, PyList>> {
    let result = PyList::empty(py);
    for page in pages {
        let value = PyDict::new(py);
        let stream_path = V8SharedPath::new(py, &page.stream_path);
        value.set_item(intern!(py, "stream_path"), &stream_path.shared)?;
        value.set_item(intern!(py, "header"), v8_page_header_dict(py, page.header)?)?;
        value.set_item(intern!(py, "inflated_size"), page.inflated_size)?;
        let records = PyList::empty(py);
        for record in &page.records {
            records.append(v8_auxiliary_record_dict(py, record, &stream_path)?)?;
        }
        value.set_item(intern!(py, "records"), records)?;
        result.append(value)?;
    }
    Ok(result)
}

fn v8_auxiliary_record_dict<'py>(
    py: Python<'py>,
    record: &V8AuxiliaryRecord,
    page_path: &V8SharedPath<'_, 'py>,
) -> PyResult<Bound<'py, PyDict>> {
    let result = PyDict::new(py);
    result.set_item(intern!(py, "index"), record.index)?;
    result.set_item(
        intern!(py, "stream_path"),
        page_path.get(&record.stream_path),
    )?;
    result.set_item(intern!(py, "inflated_offset"), record.inflated_offset)?;
    result.set_item(intern!(py, "magic"), record.magic)?;
    result.set_item(intern!(py, "kind"), record.kind)?;
    result.set_item(intern!(py, "reserved"), record.reserved)?;
    result.set_item(intern!(py, "element_id"), record.element_id)?;
    result.set_item(intern!(py, "flags"), record.flags)?;
    result.set_item(
        intern!(py, "raw_bytes"),
        PyBytes::new(py, record.as_bytes()),
    )?;
    result.set_item(intern!(py, "payload"), PyBytes::new(py, record.payload()))?;
    Ok(result)
}

fn v8_auxiliary_entries_list<'py>(
    py: Python<'py>,
    entries: &[V8AuxiliaryEntry],
) -> PyResult<Bound<'py, PyList>> {
    let result = PyList::empty(py);
    for entry in entries {
        let value = PyDict::new(py);
        value.set_item(intern!(py, "index"), entry.index)?;
        value.set_item(intern!(py, "offset"), entry.offset)?;
        value.set_item(intern!(py, "type_id"), entry.type_id)?;
        value.set_item(intern!(py, "entry_id"), entry.entry_id)?;
        value.set_item(intern!(py, "size_word"), entry.size_word)?;
        value.set_item(intern!(py, "reserved"), entry.reserved)?;
        value.set_item(intern!(py, "data"), PyBytes::new(py, entry.data()))?;
        result.append(value)?;
    }
    Ok(result)
}

/// The Python strings of the item instances of one call.
///
/// An instance holds one shared handle for each string of its string table,
/// and its class name, names and values are clones of those handles. The
/// address of a handle therefore tells the table strings apart, and each
/// one becomes one Python `str` that every use points at. No text is copied
/// for a second use.
struct ItemStrings<'py> {
    py: Python<'py>,
    seen: HashMap<*const u8, Bound<'py, PyString>>,
}

impl<'py> ItemStrings<'py> {
    fn new(py: Python<'py>) -> Self {
        Self {
            py,
            seen: HashMap::new(),
        }
    }

    fn text(&mut self, text: &Arc<str>) -> Bound<'py, PyString> {
        let py = self.py;
        self.seen
            .entry(Arc::as_ptr(text).cast())
            .or_insert_with(|| PyString::new(py, text))
            .clone()
    }

    fn pairs(&mut self, values: &[V8ItemValue]) -> PyResult<Bound<'py, PyTuple>> {
        let py = self.py;
        PyTuple::new(
            py,
            values
                .iter()
                .map(|item| (self.text(&item.name), self.text(&item.value))),
        )
    }

    fn instance_dict(&mut self, item: &V8ItemInstance) -> PyResult<Bound<'py, PyDict>> {
        let py = self.py;
        let result = PyDict::new(py);
        result.set_item(intern!(py, "entry_id"), item.entry_id)?;
        result.set_item(intern!(py, "schema_element_id"), item.schema_element_id)?;
        result.set_item(intern!(py, "class_name"), self.text(&item.class_name))?;
        result.set_item(intern!(py, "attributes"), self.pairs(&item.attributes)?)?;
        result.set_item(intern!(py, "properties"), self.pairs(&item.properties)?)?;
        Ok(result)
    }
}

fn set_v8_tag_value(
    target: &Bound<'_, PyDict>,
    key: &Bound<'_, PyString>,
    value: Option<&V8TagValue>,
) -> PyResult<()> {
    match value {
        Some(V8TagValue::Text(text)) => target.set_item(key, text),
        Some(V8TagValue::Integer(number)) => target.set_item(key, *number),
        // no value, or a value type that this binding does not know yet
        _ => target.set_item(key, target.py().None()),
    }
}

fn v8_model_metadata_dict<'py>(
    py: Python<'py>,
    metadata: &V8ModelMetadata,
) -> PyResult<Bound<'py, PyDict>> {
    let result = PyDict::new(py);
    result.set_item(intern!(py, "index"), metadata.index)?;
    result.set_item(intern!(py, "storage_path"), &metadata.storage_path)?;
    result.set_item(intern!(py, "storage_index"), metadata.storage_index)?;
    result.set_item(intern!(py, "model_number"), metadata.model_number)?;
    result.set_item(intern!(py, "model_id"), metadata.model_id)?;
    result.set_item(intern!(py, "index_model_id"), metadata.index_model_id)?;
    result.set_item(intern!(py, "name"), &metadata.name)?;
    result.set_item(intern!(py, "description"), &metadata.description)?;
    result.set_item(intern!(py, "dimension"), metadata.dimension.value())?;
    result.set_item(intern!(py, "type_and_flags"), metadata.type_and_flags)?;
    result.set_item(intern!(py, "model_flags"), metadata.model_flags)?;
    result.set_item(intern!(py, "uor_per_master"), metadata.uor_per_master)?;
    result.set_item(intern!(py, "scale"), metadata.scale)?;
    result.set_item(
        intern!(py, "global_origin_uor"),
        v8_point3_row(metadata.global_origin_uor),
    )?;
    result.set_item(
        intern!(py, "extents_uor"),
        v8_range_i64_row(metadata.extents_uor),
    )?;
    result.set_item(
        intern!(py, "extents_master"),
        v8_range_row(metadata.extents_master),
    )?;
    result.set_item(intern!(py, "master_unit"), &metadata.master_unit)?;
    result.set_item(intern!(py, "sub_unit"), &metadata.sub_unit)?;
    result.set_item(
        intern!(py, "linkages"),
        v8_linkages_list(py, &metadata.linkages)?,
    )?;
    result.set_item(
        intern!(py, "raw_header"),
        PyBytes::new(py, metadata.raw_header.as_ref()),
    )?;
    Ok(result)
}

fn v8_element_dict<'py>(py: Python<'py>, element: &V8Element) -> PyResult<Bound<'py, PyDict>> {
    let result = PyDict::new(py);
    result.set_item(intern!(py, "index"), element.index)?;
    result.set_item(intern!(py, "raw_object_index"), element.raw.index)?;
    result.set_item(
        intern!(py, "common"),
        v8_common_header_dict(py, &element.common)?,
    )?;
    result.set_item(
        intern!(py, "data"),
        v8_element_data_dict(py, &element.data)?,
    )?;
    result.set_item(intern!(py, "parent_index"), element.parent_index)?;
    result.set_item(intern!(py, "child_indices"), &element.child_indices)?;
    result.set_item(
        intern!(py, "linkages"),
        v8_linkages_list(py, &element.linkages)?,
    )?;
    result.set_item(
        intern!(py, "auxiliary_indices"),
        element
            .auxiliary_records
            .iter()
            .map(|record| record.index)
            .collect::<Vec<_>>(),
    )?;
    Ok(result)
}

fn v8_common_header_dict<'py>(
    py: Python<'py>,
    common: &V8CommonHeader,
) -> PyResult<Bound<'py, PyDict>> {
    let result = PyDict::new(py);
    result.set_item(intern!(py, "level"), common.level)?;
    result.set_item(intern!(py, "element_id"), common.element_id)?;
    result.set_item(intern!(py, "model_id"), common.model_id)?;
    result.set_item(intern!(py, "graphic_group"), common.graphic_group)?;
    result.set_item(intern!(py, "properties"), common.properties)?;
    result.set_item(intern!(py, "geometry_flags"), common.geometry_flags)?;
    result.set_item(intern!(py, "line_style"), common.line_style)?;
    result.set_item(intern!(py, "line_weight"), common.line_weight)?;
    result.set_item(intern!(py, "color_index"), common.color_index)?;
    result.set_item(
        intern!(py, "stored_dimension"),
        common.stored_dimension.value(),
    )?;
    result.set_item(intern!(py, "dimension"), common.dimension.value())?;
    result.set_item(intern!(py, "range_uor"), v8_range_i64_row(common.range_uor))?;
    result.set_item(
        intern!(py, "range_master"),
        v8_range_row(common.range_master),
    )?;
    result.set_item(intern!(py, "attribute_offset"), common.attribute_offset)?;
    result.set_item(intern!(py, "attribute_length"), common.attribute_length)?;
    Ok(result)
}

fn v8_element_data_dict<'py>(
    py: Python<'py>,
    data: &V8ElementData,
) -> PyResult<Bound<'py, PyDict>> {
    let result = PyDict::new(py);
    result.set_item(intern!(py, "kind"), PyString::intern(py, data.kind_name()))?;
    match data {
        V8ElementData::Line { start, end } => {
            result.set_item(
                intern!(py, "vertices"),
                v8_packed_points(py, &[*start, *end])?,
            )?;
        }
        V8ElementData::LineString { vertices }
        | V8ElementData::Shape { vertices }
        | V8ElementData::Curve { vertices }
        | V8ElementData::BSplinePole { vertices } => {
            result.set_item(intern!(py, "vertices"), v8_packed_points(py, vertices)?)?;
        }
        V8ElementData::PointString {
            vertices,
            orientations,
        } => {
            result.set_item(intern!(py, "vertices"), v8_packed_points(py, vertices)?)?;
            result.set_item(
                intern!(py, "orientations"),
                packed_f64(
                    py,
                    orientations.len() * ORIENTATION_VALUES,
                    orientations
                        .iter()
                        .flat_map(|orientation| orientation.values),
                )?,
            )?;
        }
        V8ElementData::Text {
            font_id,
            justification,
            width_multiplier_raw,
            height_multiplier_raw,
            width_uor,
            height_uor,
            width_master,
            height_master,
            rotation_radians,
            orientation,
            origin,
            editable_fields,
            encoding,
            text_bytes,
            text,
        } => {
            result.set_item(intern!(py, "font_id"), *font_id)?;
            result.set_item(intern!(py, "justification"), *justification)?;
            result.set_item(intern!(py, "width_multiplier_raw"), *width_multiplier_raw)?;
            result.set_item(intern!(py, "height_multiplier_raw"), *height_multiplier_raw)?;
            result.set_item(intern!(py, "width_uor"), *width_uor)?;
            result.set_item(intern!(py, "height_uor"), *height_uor)?;
            result.set_item(intern!(py, "width_master"), *width_master)?;
            result.set_item(intern!(py, "height_master"), *height_master)?;
            result.set_item(intern!(py, "rotation_radians"), *rotation_radians)?;
            result.set_item(intern!(py, "orientation"), orientation)?;
            result.set_item(intern!(py, "origin"), v8_point_row(*origin))?;
            result.set_item(intern!(py, "editable_fields"), *editable_fields)?;
            result.set_item(
                intern!(py, "encoding"),
                PyString::intern(py, encoding.as_str()),
            )?;
            result.set_item(
                intern!(py, "text_bytes"),
                PyBytes::new(py, text_bytes.as_ref()),
            )?;
            result.set_item(intern!(py, "text"), text)?;
        }
        V8ElementData::Ellipse {
            primary_axis_uor,
            secondary_axis_uor,
            primary_axis_master,
            secondary_axis_master,
            rotation_radians,
            orientation,
            center,
        } => {
            result.set_item(intern!(py, "primary_axis_uor"), *primary_axis_uor)?;
            result.set_item(intern!(py, "secondary_axis_uor"), *secondary_axis_uor)?;
            result.set_item(intern!(py, "primary_axis_master"), *primary_axis_master)?;
            result.set_item(intern!(py, "secondary_axis_master"), *secondary_axis_master)?;
            result.set_item(intern!(py, "rotation_radians"), *rotation_radians)?;
            result.set_item(intern!(py, "orientation"), orientation)?;
            result.set_item(intern!(py, "center"), v8_point_row(*center))?;
        }
        V8ElementData::Arc {
            start_angle_radians,
            sweep_angle_radians,
            primary_axis_uor,
            secondary_axis_uor,
            primary_axis_master,
            secondary_axis_master,
            rotation_radians,
            orientation,
            center,
        } => {
            result.set_item(intern!(py, "start_angle_radians"), *start_angle_radians)?;
            result.set_item(intern!(py, "sweep_angle_radians"), *sweep_angle_radians)?;
            result.set_item(intern!(py, "primary_axis_uor"), *primary_axis_uor)?;
            result.set_item(intern!(py, "secondary_axis_uor"), *secondary_axis_uor)?;
            result.set_item(intern!(py, "primary_axis_master"), *primary_axis_master)?;
            result.set_item(intern!(py, "secondary_axis_master"), *secondary_axis_master)?;
            result.set_item(intern!(py, "rotation_radians"), *rotation_radians)?;
            result.set_item(intern!(py, "orientation"), orientation)?;
            result.set_item(intern!(py, "center"), v8_point_row(*center))?;
        }
        V8ElementData::TextNode {
            child_count,
            node_number,
            origin,
        } => {
            result.set_item(intern!(py, "child_count"), *child_count)?;
            result.set_item(intern!(py, "node_number"), *node_number)?;
            result.set_item(intern!(py, "origin"), v8_point_row(*origin))?;
        }
        V8ElementData::ComplexChain { child_count }
        | V8ElementData::ComplexShape { child_count }
        | V8ElementData::UnknownComplex { child_count } => {
            result.set_item(intern!(py, "child_count"), *child_count)?;
        }
        V8ElementData::Cell {
            child_count,
            boundary_count,
            origin,
            transform,
        } => {
            result.set_item(intern!(py, "child_count"), *child_count)?;
            result.set_item(intern!(py, "boundary_count"), *boundary_count)?;
            result.set_item(intern!(py, "origin"), v8_point_row(*origin))?;
            result.set_item(intern!(py, "transform"), transform)?;
        }
        V8ElementData::SharedCellInstance {
            name,
            origin,
            transform,
        } => {
            result.set_item(intern!(py, "name"), name)?;
            result.set_item(intern!(py, "origin"), v8_point_row(*origin))?;
            result.set_item(intern!(py, "transform"), transform)?;
        }
        V8ElementData::SharedCellDefinition {
            child_count,
            name,
            transform,
        } => {
            result.set_item(intern!(py, "child_count"), *child_count)?;
            result.set_item(intern!(py, "name"), name)?;
            result.set_item(intern!(py, "transform"), transform)?;
        }
        V8ElementData::BSplineCurve {
            child_count,
            properties_raw,
            declared_poles,
        } => {
            result.set_item(intern!(py, "child_count"), *child_count)?;
            result.set_item(intern!(py, "properties_raw"), *properties_raw)?;
            result.set_item(intern!(py, "declared_poles"), *declared_poles)?;
        }
        V8ElementData::Dimension { anchor } => match anchor {
            Some(point) => result.set_item(intern!(py, "anchor"), v8_point_row(*point))?,
            None => result.set_item(intern!(py, "anchor"), py.None())?,
        },
        V8ElementData::DimensionElement { anchor, definition } => {
            match anchor {
                Some(point) => result.set_item(intern!(py, "anchor"), v8_point_row(*point))?,
                None => result.set_item(intern!(py, "anchor"), py.None())?,
            }
            result.set_item(intern!(py, "definition"), dimension_data_row(definition))?;
        }
        V8ElementData::Tag {
            tag_id,
            value_type,
            value_bytes,
            value,
            tag_set_element_id,
            host_element_id,
            origin,
        } => {
            result.set_item(intern!(py, "tag_id"), *tag_id)?;
            result.set_item(intern!(py, "value_type"), *value_type)?;
            result.set_item(
                intern!(py, "value_bytes"),
                PyBytes::new(py, value_bytes.as_ref()),
            )?;
            set_v8_tag_value(&result, intern!(py, "value"), value.as_ref())?;
            result.set_item(intern!(py, "tag_set_element_id"), *tag_set_element_id)?;
            result.set_item(intern!(py, "host_element_id"), *host_element_id)?;
            match origin {
                Some(point) => result.set_item(intern!(py, "origin"), v8_point_row(*point))?,
                None => result.set_item(intern!(py, "origin"), py.None())?,
            }
        }
        V8ElementData::Mesh {
            child_count,
            style,
            points,
            faces,
        } => {
            result.set_item(intern!(py, "child_count"), *child_count)?;
            result.set_item(intern!(py, "style"), *style)?;
            result.set_item(intern!(py, "vertices"), v8_packed_points(py, points)?)?;
            result.set_item(intern!(py, "faces"), v8_packed_mesh_faces(py, faces)?)?;
        }
        V8ElementData::MatrixHeader {
            child_count,
            columns,
        } => {
            result.set_item(intern!(py, "child_count"), *child_count)?;
            result.set_item(intern!(py, "columns"), *columns)?;
        }
        V8ElementData::MatrixIntegerData { values } => {
            result.set_item(
                intern!(py, "values"),
                (PACKED_I32_FORMAT, packed_i32(py, values)?),
            )?;
        }
        V8ElementData::MatrixDoubleData { values } => {
            let data = packed_f64(py, values.len(), values.iter().copied())?;
            result.set_item(intern!(py, "values"), (PACKED_F64_FORMAT, data))?;
        }
        V8ElementData::Unknown => {}
    }
    Ok(result)
}

fn v8_linkages_list<'py>(py: Python<'py>, linkages: &[V8Linkage]) -> PyResult<Bound<'py, PyList>> {
    let result = PyList::empty(py);
    for linkage in linkages {
        let value = PyDict::new(py);
        value.set_item(intern!(py, "offset"), linkage.offset)?;
        value.set_item(intern!(py, "words_to_follow"), linkage.words_to_follow)?;
        value.set_item(intern!(py, "kind_code"), linkage.kind_code)?;
        value.set_item(intern!(py, "property_id"), linkage.property_id)?;
        match &linkage.property_bytes {
            Some(bytes) => value.set_item(
                intern!(py, "property_bytes"),
                PyBytes::new(py, bytes.as_ref()),
            )?,
            None => value.set_item(intern!(py, "property_bytes"), py.None())?,
        }
        value.set_item(intern!(py, "property_text"), &linkage.property_text)?;
        value.set_item(intern!(py, "complete"), linkage.complete)?;
        value.set_item(
            intern!(py, "raw_bytes"),
            PyBytes::new(py, linkage.raw_bytes.as_ref()),
        )?;
        result.append(value)?;
    }
    Ok(result)
}

type V8Point3Row = (f64, f64, f64);
type V8PointRow = (V8Point3Row, V8Point3Row);

fn v8_point3_row(point: ezdgn_core::V8Point3) -> V8Point3Row {
    (point.x, point.y, point.z)
}

fn v8_point_row(point: V8Point) -> V8PointRow {
    (v8_point3_row(point.uor), v8_point3_row(point.master))
}

const F64_BYTES: usize = 8;
const I32_BYTES: usize = 4;
const U32_BYTES: usize = 4;
const POINT_COMPONENTS: usize = 3;
const ORIENTATION_VALUES: usize = 4;
/// `struct` format characters that tell Python how a packed value buffer is typed.
const PACKED_F64_FORMAT: &str = "d";
const PACKED_I32_FORMAT: &str = "i";

/// Coordinates of a point list as packed little-endian `f64` XYZ triples: one
/// buffer in UOR and one in master units.
type V8PackedPoints<'py> = (Bound<'py, PyBytes>, Bound<'py, PyBytes>);
/// Face loops of a mesh as packed arrays: `u32` offsets (one per face plus a
/// final one) into the `u32` zero-based point indices, and one visibility byte
/// per index.
type V8PackedMeshFaces<'py> = (
    Bound<'py, PyBytes>,
    Bound<'py, PyBytes>,
    Bound<'py, PyBytes>,
);

fn v8_packed_points<'py>(py: Python<'py>, points: &[V8Point]) -> PyResult<V8PackedPoints<'py>> {
    let value_count = points.len() * POINT_COMPONENTS;
    Ok((
        packed_f64(
            py,
            value_count,
            points.iter().flat_map(|point| point.uor.as_array()),
        )?,
        packed_f64(
            py,
            value_count,
            points.iter().flat_map(|point| point.master.as_array()),
        )?,
    ))
}

fn v8_packed_mesh_faces<'py>(
    py: Python<'py>,
    faces: &V8MeshFaces,
) -> PyResult<V8PackedMeshFaces<'py>> {
    let visible_edges = faces.visible_edges();
    Ok((
        packed_u32(py, faces.offsets())?,
        packed_u32(py, faces.point_indices())?,
        PyBytes::new_with(py, visible_edges.len(), |buffer| {
            write_flags(buffer, visible_edges);
            Ok(())
        })?,
    ))
}

fn packed_u32<'py>(py: Python<'py>, values: &[u32]) -> PyResult<Bound<'py, PyBytes>> {
    PyBytes::new_with(py, values.len() * U32_BYTES, |buffer| {
        write_u32s(buffer, values);
        Ok(())
    })
}

fn packed_f64<'py>(
    py: Python<'py>,
    count: usize,
    values: impl Iterator<Item = f64>,
) -> PyResult<Bound<'py, PyBytes>> {
    PyBytes::new_with(py, count * F64_BYTES, |buffer| {
        write_f64s(buffer, values);
        Ok(())
    })
}

fn packed_i32<'py>(py: Python<'py>, values: &[i32]) -> PyResult<Bound<'py, PyBytes>> {
    PyBytes::new_with(py, values.len() * I32_BYTES, |buffer| {
        write_i32s(buffer, values.iter().copied());
        Ok(())
    })
}

fn write_f64s(buffer: &mut [u8], values: impl Iterator<Item = f64>) {
    for (chunk, value) in buffer.chunks_exact_mut(F64_BYTES).zip(values) {
        chunk.copy_from_slice(&value.to_le_bytes());
    }
}

fn write_i32s(buffer: &mut [u8], values: impl Iterator<Item = i32>) {
    for (chunk, value) in buffer.chunks_exact_mut(I32_BYTES).zip(values) {
        chunk.copy_from_slice(&value.to_le_bytes());
    }
}

fn write_u32s(buffer: &mut [u8], values: &[u32]) {
    for (chunk, value) in buffer.chunks_exact_mut(U32_BYTES).zip(values) {
        chunk.copy_from_slice(&value.to_le_bytes());
    }
}

fn write_flags(buffer: &mut [u8], flags: &[bool]) {
    for (byte, flag) in buffer.iter_mut().zip(flags) {
        *byte = u8::from(*flag);
    }
}

fn v8_range_i64_row(range: V8Range3I64) -> ([i64; 3], [i64; 3]) {
    (range.low, range.high)
}

fn v8_range_row(range: V8Range3) -> (V8Point3Row, V8Point3Row) {
    (v8_point3_row(range.low), v8_point3_row(range.high))
}

fn scan_with_options(
    data: &[u8],
    max_file_size: usize,
    max_records: usize,
    max_record_size: usize,
) -> PyResult<RecordScan<'_>> {
    scan_records(
        data,
        ScanOptions {
            max_file_size,
            max_records,
            max_record_size,
        },
    )
    .map_err(core_error_to_python)
}

fn scan_row(scan: &RecordScan<'_>) -> ScanRow {
    let records = scan
        .records
        .iter()
        .map(|record| {
            (
                record.index,
                record.offset,
                record.header.level,
                record.header.element_type,
                record.header.complex_component,
                record.header.reserved,
                record.header.deleted,
                record.header.words_to_follow,
                record.bytes.len(),
            )
        })
        .collect();
    (
        format_row(scan.format),
        records,
        scan.termination.kind().to_owned(),
        scan.termination.offset(),
        scan.termination.trailing_bytes(),
        scan.source_size,
    )
}

fn settings_row(settings: DesignSettings) -> SettingsRow {
    let origin = settings.global_origin_uor;
    (
        settings.dimension.as_u8(),
        settings.subunits_per_master,
        settings.uor_per_subunit,
        (settings.master_unit_label[0], settings.master_unit_label[1]),
        (settings.sub_unit_label[0], settings.sub_unit_label[1]),
        (origin[0], origin[1], origin[2]),
        settings.uor_per_master(),
        settings.scale(),
        settings
            .global_origin_master()
            .map(|origin| (origin[0], origin[1], origin[2])),
    )
}

fn common_header_row(header: CommonElementHeader, settings: DesignSettings) -> CommonHeaderRow {
    let master = header.range.to_master(settings);
    let properties = header.properties;
    let symbology = header.symbology;
    (
        raw_point_row(header.range.low),
        raw_point_row(header.range.high),
        master.map(|range| master_point_row(range.low)),
        master.map(|range| master_point_row(range.high)),
        header.graphic_group,
        header.attribute_index,
        (
            properties.raw,
            properties.class,
            properties.reserved,
            properties.locked,
            properties.new,
            properties.modified,
            properties.has_attributes,
            properties.screen_relative,
            properties.non_planar,
            properties.not_snappable,
            properties.h_bit,
        ),
        (
            symbology.raw,
            symbology.style,
            symbology.weight,
            symbology.color,
        ),
        header.attribute_offset,
        header.attribute_length,
    )
}

fn primitive_scan_row(document: &V7Document2D<'_>) -> PrimitiveScanRow {
    let mut lines = Vec::new();
    let mut line_strings = Vec::new();
    let mut shapes = Vec::new();
    let mut curves = Vec::new();
    let mut cells = Vec::new();
    let mut text_nodes = Vec::new();
    let mut complex_chains = Vec::new();
    let mut complex_shapes = Vec::new();
    let mut ellipses = Vec::new();
    let mut arcs = Vec::new();
    let mut texts = Vec::new();
    let mut bspline_poles = Vec::new();
    let mut bspline_surfaces = Vec::new();
    let mut bspline_boundaries = Vec::new();
    let mut bspline_knots = Vec::new();
    let mut bspline_curves = Vec::new();
    let mut bspline_weights = Vec::new();
    let mut color_tables = Vec::new();
    let mut shared_cell_definitions = Vec::new();
    let mut shared_cell_instances = Vec::new();
    let mut dimensions = Vec::new();

    for element in &document.elements {
        let index = element.raw.index;
        match &element.data {
            ElementData2D::Cell(cell) => cells.push((
                index,
                (
                    cell.total_length_words,
                    (cell.name_words[0], cell.name_words[1]),
                    cell.name.clone(),
                ),
                (
                    cell.class,
                    (
                        cell.levels[0],
                        cell.levels[1],
                        cell.levels[2],
                        cell.levels[3],
                    ),
                ),
                (
                    point_i32_row(cell.range_low_uor),
                    point_i32_row(cell.range_high_uor),
                ),
                pair_points(cell.range_low_master, cell.range_high_master),
                (
                    (cell.transform_raw[0][0], cell.transform_raw[0][1]),
                    (cell.transform_raw[1][0], cell.transform_raw[1][1]),
                ),
                (
                    (cell.transform[0][0], cell.transform[0][1]),
                    (cell.transform[1][0], cell.transform[1][1]),
                ),
                point_i32_row(cell.origin_uor),
                cell.origin_master.map(point_f64_row),
            )),
            ElementData2D::Line(line) => lines.push((
                index,
                point_i32_row(line.start_uor),
                point_i32_row(line.end_uor),
                (
                    point_f64_row(line.start_uor_precise),
                    point_f64_row(line.end_uor_precise),
                ),
                pair_points(line.start_master, line.end_master),
            )),
            ElementData2D::LineString(line_string) => line_strings.push(multipoint_row(
                index,
                &line_string.vertices_uor,
                &line_string.vertices_uor_precise,
                line_string.vertices_master.as_deref(),
            )),
            ElementData2D::Shape(shape) => shapes.push(multipoint_row(
                index,
                &shape.vertices_uor,
                &shape.vertices_uor_precise,
                shape.vertices_master.as_deref(),
            )),
            ElementData2D::TextNode(node) => text_nodes.push((
                index,
                (
                    node.total_length_words,
                    node.num_text_strings,
                    node.node_number,
                ),
                (
                    node.max_length,
                    node.max_used,
                    node.font_id,
                    node.justification,
                ),
                (node.line_spacing_raw, node.line_spacing_master),
                (node.length_multiplier_raw, node.height_multiplier_raw),
                pair_values(node.length_multiplier_master, node.height_multiplier_master),
                (node.rotation_raw, node.rotation_degrees),
                point_i32_row(node.origin_uor),
                node.origin_master.map(point_f64_row),
            )),
            ElementData2D::Curve(curve) => curves.push(multipoint_row(
                index,
                &curve.vertices_uor,
                &curve.vertices_uor_precise,
                curve.vertices_master.as_deref(),
            )),
            ElementData2D::ComplexChain(header) => {
                complex_chains.push((index, header.total_length_words, header.num_elements))
            }
            ElementData2D::ComplexShape(header) => {
                complex_shapes.push((index, header.total_length_words, header.num_elements))
            }
            ElementData2D::Ellipse(ellipse) => ellipses.push((
                index,
                point_f64_row(ellipse.center_uor),
                ellipse.center_master.map(point_f64_row),
                (ellipse.primary_axis_uor, ellipse.secondary_axis_uor),
                pair_values(ellipse.primary_axis_master, ellipse.secondary_axis_master),
                (ellipse.rotation_raw, ellipse.rotation_degrees),
            )),
            ElementData2D::Arc(arc) => arcs.push((
                index,
                point_f64_row(arc.center_uor),
                arc.center_master.map(point_f64_row),
                (arc.primary_axis_uor, arc.secondary_axis_uor),
                pair_values(arc.primary_axis_master, arc.secondary_axis_master),
                (arc.rotation_raw, arc.rotation_degrees),
                (arc.start_angle_raw, arc.start_angle_degrees),
                (arc.sweep_angle_raw, arc.sweep_angle_degrees),
            )),
            ElementData2D::Text(text) => texts.push((
                index,
                (text.font_id, text.justification),
                (text.length_multiplier_raw, text.height_multiplier_raw),
                pair_values(text.length_multiplier_master, text.height_multiplier_master),
                (text.rotation_raw, text.rotation_degrees),
                point_i32_row(text.origin_uor),
                text.origin_master.map(point_f64_row),
                (
                    text.text_offset,
                    text.text_bytes.len(),
                    text.editable_fields,
                ),
            )),
            ElementData2D::BSplinePole(poles) => bspline_poles.push(multipoint_row(
                index,
                &poles.vertices_uor,
                &poles.vertices_uor_precise,
                poles.vertices_master.as_deref(),
            )),
            ElementData2D::BSplineSurface(surface) => bspline_surfaces.push((
                index,
                (surface.description_words, surface.curve_type),
                (
                    surface.u_order,
                    surface.u_properties,
                    surface.num_poles_u,
                    surface.num_knots_u,
                    surface.rule_lines_u,
                ),
                (
                    surface.v_order,
                    surface.v_properties,
                    surface.num_poles_v,
                    surface.num_knots_v,
                    surface.rule_lines_v,
                ),
                surface.num_bounds,
            )),
            ElementData2D::BSplineSurfaceBoundary(boundary) => {
                bspline_boundaries.push((
                    index,
                    boundary.number,
                    boundary
                        .vertices_raw
                        .iter()
                        .copied()
                        .map(point_i32_row)
                        .collect(),
                    boundary
                        .vertices_raw_precise
                        .iter()
                        .copied()
                        .map(point_f64_row)
                        .collect(),
                    boundary
                        .vertices_uv
                        .iter()
                        .copied()
                        .map(point_f64_row)
                        .collect(),
                ));
            }
            ElementData2D::BSplineKnot(knots) => {
                bspline_knots.push((index, knots.values_raw.clone(), knots.values.clone()))
            }
            ElementData2D::BSplineCurve(curve) => bspline_curves.push((
                index,
                curve.description_words,
                curve.order,
                curve.properties,
                curve.curve_type,
                curve.num_poles,
                curve.num_knots,
            )),
            ElementData2D::BSplineWeight(weights) => {
                bspline_weights.push((index, weights.values_raw.clone(), weights.values.clone()))
            }
            ElementData2D::ColorTable(table) => color_tables.push((
                index,
                table.screen_flag,
                table
                    .colors
                    .iter()
                    .map(|color| (color[0], color[1], color[2]))
                    .collect(),
            )),
            ElementData2D::SharedCellDefinition(definition) => shared_cell_definitions.push((
                index,
                (definition.total_length_words, definition.name.clone()),
                (
                    point_i32_row(definition.range_low_uor),
                    point_i32_row(definition.range_high_uor),
                ),
                pair_points(definition.range_low_master, definition.range_high_master),
                (
                    (definition.transform[0][0], definition.transform[0][1]),
                    (definition.transform[1][0], definition.transform[1][1]),
                ),
                point_i32_row(definition.origin_uor),
                definition.origin_master.map(point_f64_row),
            )),
            ElementData2D::SharedCellInstance(instance) => shared_cell_instances.push((
                index,
                instance.name.clone(),
                (
                    (instance.transform[0][0], instance.transform[0][1]),
                    (instance.transform[1][0], instance.transform[1][1]),
                ),
                point_i32_row(instance.origin_uor),
                instance.origin_master.map(point_f64_row),
            )),
            ElementData2D::Dimension(data) => dimensions.push((index, dimension_data_row(data))),
            ElementData2D::Unsupported => {}
        }
    }

    let headers = document
        .elements
        .iter()
        .map(|element| {
            element
                .common_header
                .map(|header| common_header_row(header, document.settings))
        })
        .collect();
    (
        (
            scan_row(&document.scan),
            settings_row(document.settings),
            headers,
        ),
        lines,
        line_strings,
        shapes,
        ellipses,
        arcs,
        texts,
        color_tables,
        document.active_color_table,
        (
            curves,
            cells,
            text_nodes,
            complex_chains,
            complex_shapes,
            (
                bspline_poles,
                bspline_surfaces,
                bspline_boundaries,
                bspline_knots,
                bspline_curves,
                bspline_weights,
            ),
            document
                .elements
                .iter()
                .map(|element| (element.parent_index, element.child_indices.clone()))
                .collect(),
            document
                .elements
                .iter()
                .map(|element| element.linkages.iter().map(linkage_row).collect())
                .collect(),
            (shared_cell_definitions, shared_cell_instances),
            dimensions,
        ),
        document.repaired_containers.clone(),
    )
}

fn dimension_data_row(data: &DimensionData) -> DimensionDataRow {
    let (is_quaternion, rotation) = match data.rotation {
        DimensionRotation::Matrix(values) => (false, values),
        DimensionRotation::Quaternion(values) => (true, values),
    };
    (
        (
            data.version,
            data.dimension_type,
            data.scale,
            data.font_id,
            data.primary_accuracy,
            data.secondary_accuracy,
        ),
        (
            data.text_width_uor,
            data.text_height_uor,
            data.text_width_master,
            data.text_height_master,
        ),
        (
            data.sizes_uor.to_vec(),
            data.sizes_master.map(|sizes| sizes.to_vec()),
        ),
        (is_quaternion, rotation.to_vec()),
        data.style_words.to_vec(),
        data.points
            .iter()
            .map(|point| {
                (
                    (point.uor[0], point.uor[1], point.uor[2]),
                    point.master.map(|master| (master[0], master[1], master[2])),
                    point.offset_uor,
                    point.offset_master,
                    point.flags,
                )
            })
            .collect(),
        data.options
            .iter()
            .map(|option| (option.kind, option.bytes.clone()))
            .collect(),
        data.strings.clone(),
        data.trailing_bytes,
    )
}

fn multipoint_row(
    index: usize,
    raw: &[Point2<i32>],
    precise: &[Point2<f64>],
    master: Option<&[Point2<f64>]>,
) -> MultiPointRow {
    (
        index,
        raw.iter().copied().map(point_i32_row).collect(),
        precise.iter().copied().map(point_f64_row).collect(),
        master.map(|points| points.iter().copied().map(point_f64_row).collect()),
    )
}

fn linkage_row(linkage: &ezdgn_core::AttributeLinkage<'_>) -> LinkageRow {
    let mut entity_number = None;
    let mut mslink = None;
    let mut color_index = None;
    let mut association_id = None;
    let mut high_precision = None;
    match &linkage.data {
        LinkageData::Dmrs {
            entity_number: entity,
            mslink: link,
        }
        | LinkageData::Database {
            entity_number: entity,
            mslink: link,
        } => {
            entity_number = Some(*entity);
            mslink = Some(*link);
        }
        LinkageData::ShapeFill { color_index: color } => color_index = Some(*color),
        LinkageData::AssociationId { association_id: id } => association_id = Some(*id),
        LinkageData::HighPrecision {
            delta_words,
            deltas,
            complete,
        } => {
            high_precision = Some((
                *delta_words,
                deltas.iter().map(|delta| (delta.x, delta.y)).collect(),
                *complete,
            ));
        }
        LinkageData::User | LinkageData::Unparsed => {}
    }
    (
        linkage.offset,
        linkage.raw.len(),
        linkage.declared_size,
        linkage.linkage_type,
        linkage.data.kind().to_owned(),
        entity_number,
        mslink,
        color_index,
        association_id,
        high_precision,
    )
}

fn point_i32_row(point: Point2<i32>) -> PointI32Row {
    (point.x, point.y)
}

fn point_f64_row(point: Point2<f64>) -> PointF64Row {
    (point.x, point.y)
}

fn pair_points(
    first: Option<Point2<f64>>,
    second: Option<Point2<f64>>,
) -> Option<(PointF64Row, PointF64Row)> {
    Some((point_f64_row(first?), point_f64_row(second?)))
}

fn pair_values(first: Option<f64>, second: Option<f64>) -> Option<(f64, f64)> {
    Some((first?, second?))
}

fn raw_point_row(point: RawPoint) -> RawPointRow {
    (point.x, point.y, point.z)
}

fn master_point_row(point: MasterPoint) -> MasterPointRow {
    (point.x, point.y, point.z)
}

fn format_row(format: ezdgn_core::DgnFormat) -> FormatRow {
    (
        format.kind().to_owned(),
        format.dimension().map(ezdgn_core::V7Dimension::as_u8),
    )
}

fn core_error_to_python(error: CoreDgnError) -> PyErr {
    let message = error.to_string();
    if error.is_argument_error() {
        PyValueError::new_err(message)
    } else if error.is_unsupported_error() {
        UnsupportedDgnError::new_err(message)
    } else if error.is_limit_error() {
        DgnLimitError::new_err(message)
    } else {
        InvalidDgnError::new_err(message)
    }
}

#[pymodule]
fn _core(module: &Bound<'_, PyModule>) -> PyResult<()> {
    let py = module.py();
    module.add(
        "DEFAULT_MAX_FILE_SIZE_BYTES",
        ezdgn_core::DEFAULT_MAX_FILE_SIZE_BYTES,
    )?;
    module.add("DEFAULT_MAX_RECORDS", ezdgn_core::DEFAULT_MAX_RECORDS)?;
    module.add(
        "MAX_V7_RECORD_SIZE_BYTES",
        ezdgn_core::MAX_V7_RECORD_SIZE_BYTES,
    )?;
    module.add(
        "DEFAULT_MAX_CFB_ENTRIES",
        ezdgn_core::DEFAULT_MAX_CFB_ENTRIES,
    )?;
    module.add(
        "DEFAULT_MAX_CFB_STREAM_SIZE_BYTES",
        ezdgn_core::DEFAULT_MAX_CFB_STREAM_SIZE_BYTES,
    )?;
    module.add(
        "DEFAULT_MAX_CFB_TOTAL_STREAM_BYTES",
        ezdgn_core::DEFAULT_MAX_CFB_TOTAL_STREAM_BYTES,
    )?;
    module.add("DEFAULT_MAX_V8_PAGES", ezdgn_core::DEFAULT_MAX_V8_PAGES)?;
    module.add("DEFAULT_MAX_V8_OBJECTS", ezdgn_core::DEFAULT_MAX_V8_OBJECTS)?;
    module.add(
        "DEFAULT_MAX_V8_OBJECT_SIZE_BYTES",
        ezdgn_core::DEFAULT_MAX_V8_OBJECT_SIZE_BYTES,
    )?;
    module.add(
        "DEFAULT_MAX_V8_INFLATED_STREAM_BYTES",
        ezdgn_core::DEFAULT_MAX_V8_INFLATED_STREAM_BYTES,
    )?;
    module.add(
        "DEFAULT_MAX_V8_TOTAL_INFLATED_BYTES",
        ezdgn_core::DEFAULT_MAX_V8_TOTAL_INFLATED_BYTES,
    )?;
    module.add("DEFAULT_MAX_V8_MODELS", ezdgn_core::DEFAULT_MAX_V8_MODELS)?;
    module.add(
        "DEFAULT_MAX_V8_STRING_BYTES",
        ezdgn_core::DEFAULT_MAX_V8_STRING_BYTES,
    )?;
    module.add(
        "DEFAULT_MAX_V8_VERTICES",
        ezdgn_core::DEFAULT_MAX_V8_VERTICES,
    )?;
    module.add(
        "DEFAULT_MAX_V8_HIERARCHY_DEPTH",
        ezdgn_core::DEFAULT_MAX_V8_HIERARCHY_DEPTH,
    )?;
    module.add("DgnError", py.get_type::<DgnError>())?;
    module.add("InvalidDgnError", py.get_type::<InvalidDgnError>())?;
    module.add("UnsupportedDgnError", py.get_type::<UnsupportedDgnError>())?;
    module.add("DgnLimitError", py.get_type::<DgnLimitError>())?;
    module.add_function(wrap_pyfunction!(core_version, module)?)?;
    module.add_function(wrap_pyfunction!(detect_format_bytes, module)?)?;
    module.add_function(wrap_pyfunction!(inspect_v8_cfb, module)?)?;
    module.add_function(wrap_pyfunction!(scan_v8_object_records, module)?)?;
    module.add_function(wrap_pyfunction!(read_v8_document, module)?)?;
    module.add_function(wrap_pyfunction!(read_v8_shared_cells, module)?)?;
    module.add_function(wrap_pyfunction!(decode_v8_auxiliary_payload, module)?)?;
    module.add_function(wrap_pyfunction!(decode_v8_item_instance_data, module)?)?;
    module.add_function(wrap_pyfunction!(decode_v8_item_instances_data, module)?)?;
    module.add_function(wrap_pyfunction!(decode_v8_tag_set_data, module)?)?;
    module.add_function(wrap_pyfunction!(decode_v8_tag_sets_data, module)?)?;
    module.add(
        "V8_ITEM_INSTANCE_ENTRY_TYPE",
        ezdgn_core::V8_ITEM_INSTANCE_ENTRY_TYPE,
    )?;
    module.add(
        "V8_TAG_SET_CODE",
        PyBytes::new(py, &ezdgn_core::V8_TAG_SET_CODE),
    )?;
    module.add(
        "V8_MAX_AUXILIARY_ENTRIES",
        ezdgn_core::V8_MAX_AUXILIARY_ENTRIES,
    )?;
    module.add("V8_MAX_ITEM_BYTES", ezdgn_core::V8_MAX_ITEM_BYTES)?;
    module.add("V8_MAX_TAG_SET_BYTES", ezdgn_core::V8_MAX_TAG_SET_BYTES)?;
    module.add("V8_TAG_VALUE_TEXT", ezdgn_core::V8_TAG_VALUE_TEXT)?;
    module.add("V8_TAG_VALUE_INTEGER", ezdgn_core::V8_TAG_VALUE_INTEGER)?;
    module.add_function(wrap_pyfunction!(scan_v7_records, module)?)?;
    module.add_function(wrap_pyfunction!(read_v7_design_settings, module)?)?;
    module.add_function(wrap_pyfunction!(inspect_v7_headers, module)?)?;
    module.add_function(wrap_pyfunction!(read_v7_2d_primitives, module)?)?;
    module.add_function(wrap_pyfunction!(write_v7_2d_bytes, module)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packs_values_as_little_endian_rows() {
        let mut doubles = [0_u8; 2 * F64_BYTES];
        write_f64s(&mut doubles, [1.5, -2.0].into_iter());
        assert_eq!(doubles[..F64_BYTES], 1.5_f64.to_le_bytes());
        assert_eq!(doubles[F64_BYTES..], (-2.0_f64).to_le_bytes());

        let mut integers = [0_u8; 2 * I32_BYTES];
        write_i32s(&mut integers, [-3, 7].into_iter());
        assert_eq!(integers, [0xfd, 0xff, 0xff, 0xff, 7, 0, 0, 0]);
    }

    #[test]
    fn packs_face_arrays_as_little_endian_words_and_flag_bytes() {
        let mut offsets = [0_u8; 3 * U32_BYTES];
        write_u32s(&mut offsets, &[0, 3, 0x0102_0304]);
        assert_eq!(offsets, [0, 0, 0, 0, 3, 0, 0, 0, 4, 3, 2, 1]);

        let mut flags = [0xff_u8; 3];
        write_flags(&mut flags, &[true, false, true]);
        assert_eq!(flags, [1, 0, 1]);
    }
}
