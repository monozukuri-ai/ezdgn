# ezdgn

`ezdgn` is a native, read-only V8 and read/write V7 DGN toolkit for Python,
implemented with an independently written Rust core and PyO3 bindings. It has
no ODA SDK, binary, or runtime dependency.

## Installation

`ezdgn` requires Python 3.10 or newer.

```bash
python -m pip install ezdgn
```

Install the optional Matplotlib renderer when preview images are needed:

```bash
python -m pip install "ezdgn[plot]"
```

Building from source requires Rust 1.83 or newer. The extension uses Python's
stable ABI (`abi3`) with a Python 3.10 minimum.

## Supported scope

| Format and operation | Support |
| --- | --- |
| V7/ISFF 2D read | Native entities, hierarchy, metadata, linkages, and raw records |
| V7/ISFF 2D write | Standalone or custom-seed creation of common primitives |
| V7/ISFF 3D | Signature, raw record, and common-header inspection only |
| V8 DGN read | Native 2D/3D models, common geometry, hierarchy, linkages, auxiliary data, item instances, tags, and lossless raw objects |
| V8 DGN write/edit | Not supported |

The V7 reader decodes line, line string, shape, curve, ellipse, arc, text,
cell, text node, complex chain/shape, B-spline, and dimension records as
native entities.
It restores parent/child relationships without flattening component records,
decodes typed attribute linkages while retaining their exact bytes, applies
high-precision sub-UOR coordinate corrections alongside the stored integers,
and resolves outline/fill colors through the active color table. Every record,
including unsupported control and application elements, retains its original
bytes.

The writer creates standalone V7 2D files from a bundled empty seed. A custom
seed can be supplied to preserve its units, origin, and design plane. It writes
line, line string, shape, curve, ellipse, arc, circle-as-ellipse, and raw-byte
text entities with basic symbology and shape fill linkage. Coordinates outside
the selected seed's design plane are rejected instead of silently clipped.

The native V8 reader decodes model metadata, line, line string, shape, curve,
point string, text, ellipse, arc, text node, complex chain/shape, cell,
shared-cell instance, B-spline curve/poles, indexed face-loop meshes (style 1,
XYZ/point-index matrix pairs), the stored definition of dimension elements,
and a bounded anchor for type-36 objects. Mesh previews
draw visible edges in the XY plane; unsupported matrix layouts remain raw.
Unknown graphical, control, name-table, linkage, and auxiliary records remain
addressable with exact bytes. Product-specific custom-object semantics, the
layout of a dimension, V8 writing/editing, and 3D screen projection for
plotting remain outside the supported scope.

A dimension element (type 33) is read as its stored definition in V7 2D and
in V8: reference points, text and terminator sizes, the directions of the
dimension line and of the witness lines, option blocks, and text strings. The
file holds no picture of a dimension and the reader draws none:

```python
import ezdgn

drawing = ezdgn.readfile("drawing-v7.dgn")
for entity in drawing.entities:
    if isinstance(entity, ezdgn.Dimension):
        definition = entity.definition
        print(definition.dimension_type, [point.master for point in definition.points])

document = ezdgn.read_v8("drawing-v8.dgn")
for element in document.models[0].elements:
    if isinstance(element.data, ezdgn.V8DimensionData):
        print(element.data.definition.base_direction)
```

A V8 element of type 36 keeps the kind `DIMENSION` with an anchor only; it is
a plain `V8ElementData` without a `definition`. A dimension that does not
hold the layout read here stays an unknown or unsupported element with its
exact bytes, as does every dimension of a V7 3D design.
`docs/v8/FORMAT_NOTES.md` ("Dimension elements") gives the layout and its
evidence.

Real-world files are read tolerantly where the damage is local. Deleted V7
records (the header's deleted bit) never reject a file: MicroStation extends a
deleted complex header's words-to-follow over its components, so deleted
headers are not counted against their declared component number. A live
complex header that encloses no components is demoted to an unsupported
element. A live header whose declared description length is unusable (it does
not end on a record boundary, encloses records without the complex-component
bit, or points outside the stream, as left behind when an editor removes the
components) is bounded by the run of component-flagged records that follow it
instead, which is how MicroStation and GDAL group components. When the declared
end is a record boundary and only encloses records of the kinds that container
holds (a writer that left the bit clear on B-spline poles and weights), those
records are kept as its components. Such headers are listed in
`Drawing.repaired_containers`. A complex chain or shape header whose declared
element count matches the records nested anywhere beneath it rather than its
direct components (some writers count the header, pole and knot records of a
contained B-spline curve individually) is accepted as written. In V8, a single element with malformed geometry (for example a line
string with one vertex) becomes an unknown element instead of rejecting its
model, and an attribute boundary past the end of its object is read as "no
attributes". The per-object size limit defaults to 16 MiB; objects are slices
of pages that are already bounded by the 64 MiB per-page and 1 GiB total
inflation limits, which remain the decompression guards.

V7 3D geometry is not supported. The V7 writer does not yet create cells,
complex elements, B-splines, arbitrary linkages, or perform in-place editing.
The raw V7 record framing is shared by 2D and 3D files, so `scan_records()` can
inspect a 3D stream safely without implying V7 3D entity support.

## 2D entity API

```python
import ezdgn

drawing = ezdgn.readfile("drawing.dgn")

# All records remain ordered and lossless. entities contains only top-level
# graphics; all_entities also includes drawable component records.
print(len(drawing.elements), len(drawing.entities), len(drawing.all_entities))

for entity in drawing:
    print(entity.dxftype(), entity.level, entity.style)

for line in drawing.query("LINE"):
    print(line.start_uor, line.end_uor)
    print(line.start_master, line.end_master)

for text in drawing.query("TEXT"):
    print(text.text_bytes)
    print(text.decode_text())  # ASCII with strict errors by default
    print(text.decode_text("cp932", errors="replace"))

for cell in drawing.query("CELL"):
    print(cell.name, cell.origin_master, cell.transform)
    for component in drawing.children(cell):
        print("  ", component.dxftype())

for element in drawing.elements:
    for linkage in element.linkages:
        print(linkage.kind, linkage.linkage_type_name, linkage.raw_bytes)
```

`drawing.entities` contains supported top-level drawable entities only.
`drawing.all_entities` is a flat tuple in original `drawing.elements` order:
it includes both `Cell`/`ComplexChain`/`ComplexShape` container headers and
their supported drawable descendants at every depth. It excludes control
records, `UnsupportedElement` instances, and non-drawable B-spline support
records; those remain available through the lossless `drawing.elements`
sequence. `drawing.unsupported_elements` provides a filtered diagnostic view
for unknown kinds. Use `parent()`, `children()`, or `descendants()` when a tree
view is needed.

Ellipse, arc, curve, and B-spline entities retain their native parameters or
control records; they are not flattened to polylines. `parent_index` and
`child_indices` refer to the lossless `drawing.elements` sequence, while
`drawing.parent()`, `children()`, and `descendants()` resolve the objects.
Stored integer UOR, sub-UOR-corrected floating UOR, and optional master-unit
coordinates coexist. `drawing.color_table` is the last type-5, level-1 color
table in file order. `drawing.resolve_color()`, `entity.style.rgb`, and
`fill_rgb` use that table when present and otherwise fall back to the standard
MicroStation V7 256-color palette.

V7 DGN does not record a text code page. `Text.decode_text()` therefore uses
`encoding="ascii", errors="strict"` as a deterministic default; pass the
project encoding explicitly for non-ASCII text.

Known DMRS/database, association ID, shape fill, and high-precision linkages
have typed fields. Unknown user linkages and malformed trailing attribute bytes
remain accessible through read-only raw views. Shared-cell definition/instance
types 34/35 remain raw because the public ISFF chapter does not specify their
layout. A display header whose attribute pointer does not land inside the record
(seen in vendor element type 56 blocks from real designs) no longer fails the
whole file: the element keeps its geometry and simply carries no linkages. Text
nodes whose writer stored the text strings inside the node record (the node's
words-to-follow spans the whole complex group) are split by the record scanner
into the node header followed by ordinary text records. B-spline headers whose
components do not match the header are kept as raw records instead of rejecting
the design.

3D V7 designs are read into the same 2D model by projecting onto the XY plane:
coordinates drop Z, and elements that carry an orientation quaternion (text,
text nodes, ellipses, arcs, cells) are rewritten as the equivalent 2D element
seen from above — a tilted circle becomes an ellipse with the correct principal
axes, and arc start/sweep angles are remapped into that ellipse's parameter
space. `DesignSettings.dimension` still reports 3, so consumers can flag the
projection. Shared cells and high-precision linkages are not decoded for 3D
designs yet.

The high-level `read()`/`readfile()` API deliberately rejects V7 3D files.
`scan_records()` and `inspect_headers()` still support bounded inspection of
their shared record framing and metadata.

## Native V8 API

Use `open_document()` when a caller may receive either format. The existing
`read()` and `readfile()` names remain V7-specific for compatibility.

```python
import ezdgn

document = ezdgn.open_document("drawing.dgn")
if isinstance(document, ezdgn.V8Document):
    for model in document.models:
        print(
            model.metadata.name,
            model.metadata.dimension,
            model.metadata.master_unit,
        )
        for entity in model.entities:
            print(entity.dxftype(), entity.level, entity.common.color_index)

        for text in model.query("TEXT"):
            print(text.data.text, text.data.text_bytes)

        for cell in model.query("CELL"):
            for component in model.children(cell):
                print("  ", component.dxftype())
```

`V8Model.elements` is the complete graphical-object sequence.
`V8Model.entities` is the feature-oriented view: complex/cell headers remain
native aggregate entities, while TextNode headers yield their text children.
`parent()`, `children()`, and `descendants()` navigate the original hierarchy.
2D and 3D coordinates coexist as `(x, y, z)` tuples; no Z coordinate is dropped.
For complex headers, `common.stored_dimension` retains the header bit and
`common.dimension` reports the effective dimension inherited from children.
V8 text exposes its stored `width_multiplier_raw` and `height_multiplier_raw`
alongside corrected `width_uor`, `height_uor`, `width_master`, and
`height_master` distances.

Geometry read from a file is held packed, so a mesh with millions of points
costs its coordinate bytes instead of several Python objects per point.
`element.data.vertices` is a `V8PointArray`, the `faces` of a mesh are a
`V8MeshFaceArray`, and matrix `values` and point-string `orientations` are a
`V8ValueArray`. Each behaves as the tuple it stands for: it has a length, can
be indexed, sliced and iterated, and compares and hashes equal to a tuple of
the same `V8Point`, `V8MeshFace` or number items, which are built when they
are read. It is not a `tuple` instance, so convert it with `tuple()` or
`list()` where one is required, for example before `json.dumps`. A
`V8ElementData` built by hand can still use plain tuples. For bulk work, read
the little-endian buffers directly:

```python
import numpy

mesh = document.models[0].query("MESH")[0].data
xyz = numpy.frombuffer(mesh.vertices.master_bytes, "<f8").reshape(-1, 3)
indices = numpy.frombuffer(mesh.faces.point_indices_bytes, "<u4")
offsets = numpy.frombuffer(mesh.faces.offsets_bytes, "<u4")  # face i: offsets[i]:offsets[i + 1]
visible = numpy.frombuffer(mesh.faces.visible_edges_bytes, "u1")
```

`vertices.uor_bytes` holds the same points in UOR, and `V8ValueArray` exposes
`data_bytes` with its `format` (`"d"` for `float64`, `"i"` for `int32`) and
`width`. `ezdgn` itself does not depend on NumPy.

The raw scanner is available independently of semantic decoding:

```python
raw = ezdgn.scan_v8_objects("drawing.dgn")
for model in raw.models:
    for obj in model.graphical_objects:
        print(
            obj.stream_path,
            obj.inflated_offset,
            obj.element_type,
            obj.role,
            obj.raw_bytes,
        )
```

Every extraction and decode stage is bounded. Override the defaults as one
immutable policy object when processing untrusted files:

```python
limits = ezdgn.V8ScanLimits(
    max_file_size=256 * 1024 * 1024,
    max_objects=250_000,
    max_total_inflated_bytes=512 * 1024 * 1024,
)
document = ezdgn.read_v8("drawing-v8.dgn", limits=limits)
```

The level table of a V8 file is available as `document.levels` (one `V8Level`
per defined level: `level_id` as graphical headers store it, the user-visible
`number`, `name`, and the level's own line style, weight and color index) and
`document.level(level_id)`. An element header that holds the ByLevel sentinel
`0xffffffff` in its weight, color or style takes the value of its level.

Level IDs are unique within one level table only. When a file holds more than
one, `document.levels` lists the entries of all of them in file order and
`document.level(level_id)` returns the first entry with that ID.
`document.level_tables` keeps the tables apart: each `V8LevelTable` has the
`header` object that opens it (`None` for entries that follow no level table
header), its `levels`, and `level(level_id)` for a lookup in that table alone.
`document.level_candidates(level_id)` returns the entry of every table that
defines the ID. `document.level_table_candidates(level_id)` returns the matching
tables and their headers. A single match identifies a definition, but model or
reference ownership still requires independent context. `ezdgn.v8.level_tables(raw)` does the same
grouping on a raw scan. The reader does not decide which table is the file's own.

### V8 traversal and color

`model.elements` retains the stored graphical records. The existing
`entities`, `all_entities` and `query()` select by kind and hierarchy. For
export, `model.iter_active_elements()` skips deleted elements and their entire
branches. Pass `visible_only=True` to also skip invisible branches. Both
walks include non-drawable components. `element.is_deleted` and
`element.is_invisible` report the element's own flags.
`model.is_effectively_invisible(element)` also checks its ancestors.
Use `ezdgn.v8.level_tables(document.raw, active_only=True)` for live level
entries. Saved level display masks and lock settings remain unknown.

```python
colors = document.colors
for model in document.models:
    for element in model.iter_active_elements(visible_only=True):
        if element.is_drawable:
            color = colors.for_element(model, element)
            print(element.common.element_id, color.word, color.mode, color.rgb, color.diagnostics)
```

Supply `level_table=table` to `for_element()` when the owning table is known.
It follows ByCell through parent elements, including a parent with ByLevel
color. `colors.resolve(level.color_index)` also accepts an individual stored
word. For an unavailable extended entry it uses the low-byte palette color
and records a diagnostic. Missing inheritance context and ambiguous stored
palettes can leave `rgb` as `None`. The XY preview uses these color resources
and continues to traverse the stored graphical elements.

Shared-cell definitions are read on request, because a file can hold many
more definition components than drawn elements:

```python
definitions = ezdgn.read_v8_shared_cell_definitions("drawing-v8.dgn")
for element in document.models[0].elements:
    if element.kind == "SHARED_CELL_INSTANCE":
        definition = next((d for d in definitions if d.matches(element)), None)
```

A `V8SharedCellDefinition` has its `name` and its `elements`: the header, then
the components with their hierarchy, in the definition's own coordinates. An
instance places a definition point `p` at `origin + M * p`, where `M` is the
3x3 matrix by rows in the last nine values of `element.data.transform`;
`element.data.place_definition_point(p)` returns that point in UOR. The
reader does not copy the components into the model.

Item data that a file attaches to an element (Item Types, and block attributes
of drawings converted from DWG) is available as `element.item_instances`:

```python
for element in document.models[0].elements:
    for item in element.item_instances:
        print(element.common.element_id, item.class_name, item.as_dict())
```

Each `V8ItemInstance` has the item class name, the stored root attributes
(`item.schema_reference` is the schema name and version) and the property
names with their text values in stored order. Values are text as stored; no
type conversion is applied. The underlying auxiliary record is split into
`record.entries` (`V8AuxiliaryEntry`: type word, entry ID and exact data). An
entry whose bytes do not match the one recorded layout is not decoded and
keeps its raw bytes; this is never an error. In Python both are decoded when
they are read, not when the document is loaded, so keep the result when you
need it more than once. A string that an instance uses many times is one
`str` object, so the memory of the result is at most a fixed multiple of the
stored bytes. One read of `element.item_instances` returns at most
`ezdgn.v8.V8_MAX_ITEM_BYTES` stored bytes of item data as instances;
`ezdgn.v8.decode_item_instances(element.auxiliary_records)` returns the same
instances and the number of item entries that this limit left raw.
`ezdgn inspect --entities --json` writes each string of an instance once, in
`strings`, and gives the class name and each name and value as a position in
that list.

A tag is a `TAG` element. It is not part of `entities`; find tags in
`model.elements`:

```python
tag_sets = document.tag_sets_by_id()
for element in document.models[0].elements:
    if element.kind == "TAG":
        data = element.data
        tag_set = tag_sets.get(data.tag_set_element_id)
        definition = tag_set.definition(data.tag_id) if tag_set else None
        print(definition.name if definition else data.tag_id, data.value)
```

The `data` of a `TAG` element is a `V8TagData`, a `V8ElementData` with the
tag fields. `data.value` is a `str` or an `int`, or `None` for a value type
the reader does not decode; `data.value_bytes` always holds the stored bytes.
`data.host_element_id` is the element ID of the element the tag is attached
to, or `None`. `data.origin` is given only when the stored point lies inside
the stored range of the tag. `document.tag_sets` decodes the tag sets when it
is read (`V8TagSet`: `name`, `element_id` and the `definitions` with their
`name`, `tag_id`, `prompt`, `value_type` and `default`); a tag set that does
not match the recorded layout is not listed and stays among
`ezdgn.v8.tag_set_objects(document.raw)`. Each read of `document.tag_sets`
and each call of `document.tag_sets_by_id()` decodes every tag set again, so
keep the result. `document.tag_set(element_id)` decodes one tag set on each
call; use the mapping for the tags of a whole model. Only tags stored as 2D
are decoded.

Malformed structure raises `InvalidDgnError`; configured resource ceilings
raise `DgnLimitError`. The complete clean-room boundary, evidence ledger, and
known limitations are recorded in [docs/v8/SCOPE.md](docs/v8/SCOPE.md),
[docs/v8/FORMAT_NOTES.md](docs/v8/FORMAT_NOTES.md), and
[docs/v8/PROVENANCE.md](docs/v8/PROVENANCE.md).

## Plotting parsed drawings

The optional renderer can display a parsed V7 2D drawing or a V8 document and
save it as an image without changing the native entity model:

```python
import ezdgn

drawing = ezdgn.readfile("drawing.dgn")

figure, axes = ezdgn.plot(
    drawing,
    text_encoding="cp932",
    background="#111111",
)
figure.savefig("preview.png", dpi=150, bbox_inches="tight")

# Or render and save in one call.
ezdgn.save_plot(drawing, "preview.png", text_encoding="cp932")

# V8 uses already decoded native text and preserves Z in the object model;
# the preview is an explicit XY projection.
ezdgn.save_plot(ezdgn.read_v8("drawing-v8.dgn"), "preview-v8.png")
```

The equivalent CLI command is:

```bash
ezdgn plot drawing.dgn -o preview.png --encoding cp932
```

Omit `-o` to open an interactive Matplotlib window. Use `--monochrome` for a
high-contrast preview, `--hide-text` to suppress text, or
`--coordinate-space uor` when master-unit coordinates are unavailable. Run
`ezdgn plot --help` for the complete option list.

Lines, line strings, shapes, ellipses, arcs, text, and drawable components of
cells and complex elements are rendered. Ellipses and arcs are sampled only
for display. Native type-11 curves and B-spline curves are previewed from their
parsed control sequences; the source records and entity parameters are never
flattened or modified. V8 3D geometry uses an XY preview projection, and
orientation matrices are retained but not applied by the 2D renderer. V7 text
does not store its code page, so the caller must select the correct encoding
for non-ASCII text. Geometry and text with compatible display styles are
batched to keep large previews practical. The visible edges of V8 meshes are
drawn as compound paths, one or a few per display style, so a mesh costs two
path vertices per edge instead of a path object per edge.
`ezdgn.plotting.mesh_edge_path(element.data)` returns the edge path of a
single mesh for use in your own figures.

## V7 writer and optional custom seeds

```python
import ezdgn

doc = ezdgn.new()  # uses the bundled empty V7 2D seed
msp = doc.modelspace()

msp.add_line(
    (0, 0),
    (10, 5),
    dgnattribs={"level": 2, "color": 3, "line_weight": 2},
)
msp.add_line_string([(0, 10), (5, 15), (10, 10)])
msp.add_shape(
    [(20, 0), (30, 0), (30, 10), (20, 10)],
    fill_color=6,
)
msp.add_ellipse((25, 25), primary_axis=5, secondary_axis=3, rotation=30)
msp.add_arc(
    (40, 5),
    primary_axis=5,
    secondary_axis=3,
    start_angle=30,
    sweep_angle=120,
)
msp.add_text("日本語", (0, 30), height=2, encoding="cp932")

doc.saveas("drawing.dgn")
roundtrip = doc.readback()
```

Pass a custom seed as `ezdgn.new("project_seed.dgn")` to use its units, origin,
design plane, and active color table. `new()` copies the mandatory TCB,
digitizer setup, level symbology, and last active color table from the selected
seed. Set `copy_seed_elements=True` to retain every seed record, including any
graphics. Text encoding is not recorded by V7 DGN, so `add_text()` accepts
bytes directly or uses its `encoding="ascii", errors="strict"` defaults for
`str` input.

## Raw record API

```python
import ezdgn

info = ezdgn.detect_format("drawing.dgn")
print(info.kind, info.dimension)

scan = ezdgn.scan_records("drawing.dgn")
print(len(scan.records), scan.termination)

for record in scan.records:
    print(record.offset, record.element_type, record.level, record.raw_bytes)
```

The `V8_CFB` result means that the input has the generic CFB signature used by
V8 DGN files. It is intentionally described as a candidate because the outer
signature alone does not prove that DGN-specific streams are present.

The bounded container inspector is the structural-only entry point. It verifies
the known DGN root markers without decoding DGN stream contents:

```python
container = ezdgn.inspect_v8_container("drawing-v8.dgn")
print(container.has_dgn_v8_markers)
print(container.model_storage_paths)
for entry in container.entries:
    print(entry.path, entry.kind, entry.size_bytes)
```

`inspect_v8_container()` alone is structural identification, not an entity or
fidelity claim. Use `scan_v8_objects()` for bounded, exact raw objects and
`read_v8()` or `open_document()` for native semantic decoding. The legacy
`read()`, `readfile()`, and `scan_records()` contracts remain V7-specific and
therefore reject V8 input. No V8 path silently converts to V7 or flattens native
objects.

## Design settings and common headers

```python
import ezdgn

headers = ezdgn.inspect_headers("drawing.dgn")
settings = headers.design_settings

print(settings.master_unit_name, settings.uor_per_master)
print(settings.global_origin_master)

for element in headers.elements:
    common = element.common_header
    if common is not None:
        print(
            element.record.element_type,
            common.range.low_master,
            common.range.high_master,
            common.symbology.color,
        )
```

`read_design_settings()` decodes only the leading TCB. `inspect_headers()`
pairs every raw record with its standard common header when that element type
has one. Attribute bytes remain available as a read-only zero-copy
`ElementMetadata.attribute_view`.

The same inspection is available from the CLI:

```bash
ezdgn inspect drawing.dgn
ezdgn inspect drawing.dgn --records --json
ezdgn inspect drawing.dgn --headers --json
ezdgn inspect drawing.dgn --entities --json
ezdgn inspect drawing-v8.dgn --json
```

## Development

```bash
python -m venv .venv
. .venv/bin/activate
python -m pip install "maturin>=1.13,<2" "pytest>=8" "matplotlib>=3.8"
maturin develop
cargo fmt --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
python -m pytest
sha256sum -c tests/data/dgn/SHA256SUMS
uv lock --check
```

Run the bounded V8 fuzz target and parser microbenchmark separately:

```bash
cargo +nightly fuzz run v8_read -- -max_len=16777216
EZDGN_BENCH_ITERATIONS=100 cargo bench -p ezdgn-core --bench v8_read
```

Build a distributable wheel with:

```bash
maturin build --release --out dist
```

## License

`ezdgn` is released under the [MIT License](LICENSE). The bundled empty seed
and test fixtures retain the separate upstream terms documented in
[`src/ezdgn/_data/README.md`](src/ezdgn/_data/README.md) and
[`tests/data/dgn/README.md`](tests/data/dgn/README.md).
