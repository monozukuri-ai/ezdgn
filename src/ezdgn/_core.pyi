from typing import Final, TypeAlias

DEFAULT_MAX_FILE_SIZE_BYTES: Final[int]
DEFAULT_MAX_RECORDS: Final[int]
MAX_V7_RECORD_SIZE_BYTES: Final[int]
DEFAULT_MAX_CFB_ENTRIES: Final[int]
DEFAULT_MAX_CFB_STREAM_SIZE_BYTES: Final[int]
DEFAULT_MAX_CFB_TOTAL_STREAM_BYTES: Final[int]
DEFAULT_MAX_V8_PAGES: Final[int]
DEFAULT_MAX_V8_OBJECTS: Final[int]
DEFAULT_MAX_V8_OBJECT_SIZE_BYTES: Final[int]
DEFAULT_MAX_V8_INFLATED_STREAM_BYTES: Final[int]
DEFAULT_MAX_V8_TOTAL_INFLATED_BYTES: Final[int]
DEFAULT_MAX_V8_MODELS: Final[int]
DEFAULT_MAX_V8_STRING_BYTES: Final[int]
DEFAULT_MAX_V8_VERTICES: Final[int]
DEFAULT_MAX_V8_HIERARCHY_DEPTH: Final[int]
V8_ITEM_INSTANCE_ENTRY_TYPE: Final[int]
V8_TAG_SET_CODE: Final[bytes]
V8_MAX_AUXILIARY_ENTRIES: Final[int]
V8_MAX_ITEM_BYTES: Final[int]
V8_MAX_TAG_SET_BYTES: Final[int]
V8_TAG_VALUE_TEXT: Final[int]
V8_TAG_VALUE_INTEGER: Final[int]

class DgnError(Exception): ...
class InvalidDgnError(DgnError): ...
class UnsupportedDgnError(DgnError): ...
class DgnLimitError(DgnError): ...

FormatRow: TypeAlias = tuple[str, int | None]
RecordRow: TypeAlias = tuple[int, int, int, int, bool, bool, bool, int, int]
ScanRow: TypeAlias = tuple[FormatRow, list[RecordRow], str, int, int, int]
RawPointRow: TypeAlias = tuple[int, int, int | None]
MasterPointRow: TypeAlias = tuple[float, float, float | None]
SettingsRow: TypeAlias = tuple[
    int,
    int,
    int,
    tuple[int, int],
    tuple[int, int],
    tuple[float, float, float],
    int,
    float | None,
    tuple[float, float, float] | None,
]
PropertiesRow: TypeAlias = tuple[
    int,
    int,
    int,
    bool,
    bool,
    bool,
    bool,
    bool,
    bool,
    bool,
    bool,
]
SymbologyRow: TypeAlias = tuple[int, int, int, int]
CommonHeaderRow: TypeAlias = tuple[
    RawPointRow,
    RawPointRow,
    MasterPointRow | None,
    MasterPointRow | None,
    int,
    int,
    PropertiesRow,
    SymbologyRow,
    int | None,
    int,
]
HeaderScanRow: TypeAlias = tuple[
    ScanRow,
    SettingsRow,
    list[CommonHeaderRow | None],
]
PointI32Row: TypeAlias = tuple[int, int]
PointF64Row: TypeAlias = tuple[float, float]
LineRow: TypeAlias = tuple[
    int,
    PointI32Row,
    PointI32Row,
    tuple[PointF64Row, PointF64Row],
    tuple[PointF64Row, PointF64Row] | None,
]
MultiPointRow: TypeAlias = tuple[
    int,
    list[PointI32Row],
    list[PointF64Row],
    list[PointF64Row] | None,
]
EllipseRow: TypeAlias = tuple[
    int,
    PointF64Row,
    PointF64Row | None,
    tuple[float, float],
    tuple[float, float] | None,
    tuple[int, float],
]
ArcRow: TypeAlias = tuple[
    int,
    PointF64Row,
    PointF64Row | None,
    tuple[float, float],
    tuple[float, float] | None,
    tuple[int, float],
    tuple[int, float],
    tuple[int, float],
]
TextRow: TypeAlias = tuple[
    int,
    tuple[int, int],
    tuple[int, int],
    tuple[float, float] | None,
    tuple[int, float],
    PointI32Row,
    PointF64Row | None,
    tuple[int, int, int],
]
ColorTableRow: TypeAlias = tuple[int, int, list[tuple[int, int, int]]]
CellRow: TypeAlias = tuple[
    int,
    tuple[int, tuple[int, int], str],
    tuple[int, tuple[int, int, int, int]],
    tuple[PointI32Row, PointI32Row],
    tuple[PointF64Row, PointF64Row] | None,
    tuple[tuple[int, int], tuple[int, int]],
    tuple[tuple[float, float], tuple[float, float]],
    PointI32Row,
    PointF64Row | None,
]
TextNodeRow: TypeAlias = tuple[
    int,
    tuple[int, int, int],
    tuple[int, int, int, int],
    tuple[int, float | None],
    tuple[int, int],
    tuple[float, float] | None,
    tuple[int, float],
    PointI32Row,
    PointF64Row | None,
]
ComplexRow: TypeAlias = tuple[int, int, int]
BSplineSurfaceRow: TypeAlias = tuple[
    int,
    tuple[int, int],
    tuple[int, int, int, int, int],
    tuple[int, int, int, int, int],
    int,
]
BSplineBoundaryRow: TypeAlias = tuple[
    int,
    int,
    list[PointI32Row],
    list[PointF64Row],
    list[PointF64Row],
]
BSplineScalarRow: TypeAlias = tuple[int, list[int], list[float]]
BSplineCurveRow: TypeAlias = tuple[int, int, int, int, int, int, int]
BSplineRows: TypeAlias = tuple[
    list[MultiPointRow],
    list[BSplineSurfaceRow],
    list[BSplineBoundaryRow],
    list[BSplineScalarRow],
    list[BSplineCurveRow],
    list[BSplineScalarRow],
]
HierarchyRow: TypeAlias = tuple[int | None, list[int]]
HighPrecisionRow: TypeAlias = tuple[int, list[tuple[int, int]], bool]
LinkageRow: TypeAlias = tuple[
    int,
    int,
    int | None,
    int | None,
    str,
    int | None,
    int | None,
    int | None,
    int | None,
    HighPrecisionRow | None,
]
SharedCellDefinitionRow: TypeAlias = tuple[
    int,
    tuple[int, str],
    tuple[tuple[int, int], tuple[int, int]],
    tuple[tuple[float, float], tuple[float, float]] | None,
    tuple[tuple[float, float], tuple[float, float]],
    tuple[int, int],
    tuple[float, float] | None,
]
SharedCellInstanceRow: TypeAlias = tuple[
    int,
    str,
    tuple[tuple[float, float], tuple[float, float]],
    tuple[int, int],
    tuple[float, float] | None,
]
SharedCellRows: TypeAlias = tuple[
    list[SharedCellDefinitionRow], list[SharedCellInstanceRow]
]
DimensionPointRow: TypeAlias = tuple[
    tuple[float, float, float],
    tuple[float, float, float] | None,
    float,
    float | None,
    int,
]
DimensionDataRow: TypeAlias = tuple[
    tuple[int, int, float, int, int, int],
    tuple[float, float, float | None, float | None],
    tuple[list[float], list[float] | None],
    tuple[bool, list[float]],
    list[int],
    list[DimensionPointRow],
    list[tuple[int, bytes]],
    list[bytes],
    int,
]
DimensionRow: TypeAlias = tuple[int, DimensionDataRow]
Phase4Row: TypeAlias = tuple[
    list[MultiPointRow],
    list[CellRow],
    list[TextNodeRow],
    list[ComplexRow],
    list[ComplexRow],
    BSplineRows,
    list[HierarchyRow],
    list[list[LinkageRow]],
    SharedCellRows,
    list[DimensionRow],
]
PrimitiveScanRow: TypeAlias = tuple[
    HeaderScanRow,
    list[LineRow],
    list[MultiPointRow],
    list[MultiPointRow],
    list[EllipseRow],
    list[ArcRow],
    list[TextRow],
    list[ColorTableRow],
    int | None,
    Phase4Row,
    list[int],
]
WriteStyleRow: TypeAlias = tuple[int, int, int, int, int, int]
WriteEntityRow: TypeAlias = tuple[
    str,
    list[PointF64Row],
    list[float],
    bytes,
    tuple[int, int],
    WriteStyleRow,
    int | None,
]
V8CfbEntryRow: TypeAlias = tuple[str, str, int | None]
V8ContainerRow: TypeAlias = tuple[
    int,
    bool,
    list[str],
    list[str],
    list[V8CfbEntryRow],
]
V8LimitsRow: TypeAlias = list[int]

def core_version() -> str: ...
def detect_format_bytes(data: bytes) -> FormatRow: ...
def inspect_v8_cfb(data: bytes, max_entries: int) -> V8ContainerRow: ...
def scan_v8_object_records(
    data: bytes, limits: V8LimitsRow
) -> dict[str, object]: ...
def read_v8_document(data: bytes, limits: V8LimitsRow) -> dict[str, object]: ...
def read_v8_shared_cells(
    data: bytes, limits: V8LimitsRow, model_index: int
) -> list[dict[str, object]]: ...
def decode_v8_auxiliary_payload(
    payload: bytes, entry_count: int
) -> list[dict[str, object]] | None: ...
def decode_v8_item_instance_data(
    entry_id: int, data: bytes
) -> dict[str, object] | None: ...
def decode_v8_item_instances_data(
    payloads: list[tuple[bytes, int]]
) -> tuple[list[dict[str, object]], int]: ...
def decode_v8_tag_set_data(
    element_id: int, primary: bytes, attributes: bytes
) -> dict[str, object] | None: ...
def decode_v8_tag_sets_data(
    objects: list[tuple[int, bytes, int]]
) -> list[dict[str, object]]: ...
def scan_v7_records(
    data: bytes,
    max_file_size: int,
    max_records: int,
    max_record_size: int,
) -> ScanRow: ...
def read_v7_design_settings(
    data: bytes,
    max_file_size: int,
    max_records: int,
    max_record_size: int,
) -> SettingsRow: ...
def inspect_v7_headers(
    data: bytes,
    max_file_size: int,
    max_records: int,
    max_record_size: int,
) -> HeaderScanRow: ...
def read_v7_2d_primitives(
    data: bytes,
    max_file_size: int,
    max_records: int,
    max_record_size: int,
) -> PrimitiveScanRow: ...
def write_v7_2d_bytes(
    seed: bytes,
    entities: list[WriteEntityRow],
    copy_color_table: bool,
    copy_seed_elements: bool,
) -> bytes: ...
