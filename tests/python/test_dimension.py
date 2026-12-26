"""Dimension elements (type 33): the stored definition of a dimension.

Every dimension record here is made up. The control records come from the
GDAL sample the other entity tests use, and the last test reads a public file
that the repository does not redistribute.
"""

from __future__ import annotations

import hashlib
import os
import struct
from pathlib import Path

import pytest

import ezdgn
from ezdgn.dimension import definition_from_core

DATA = Path(__file__).parents[1] / "data" / "dgn"
SMALLTEST = DATA / "v7" / "smalltest.dgn"
SEED_3D = DATA / "v7" / "seed_3d.dgn"
V8_FIXTURE = DATA / "v8" / "test_dgnv8.dgn"

ONE = 2**31 - 1  # the stored integer that stands for 1 in an orientation term


def _with_records(*records: bytes) -> bytes:
    controls = SMALLTEST.read_bytes()[:10_136]
    return controls + b"".join(records) + b"\xff\xff"


def _record(element_type: int, body: bytes, *, attributes: bytes = b"") -> bytes:
    semantic_size = 36 + len(body)
    size = semantic_size + len(attributes)
    assert size % 2 == 0 and semantic_size % 2 == 0
    result = bytearray(36)
    result[0] = 2  # level
    result[1] = element_type
    result[2:4] = (size // 2 - 2).to_bytes(2, "little")
    for offset in (4, 8, 12, 16, 20, 24):
        result[offset : offset + 4] = bytes((0x00, 0x80, 0x00, 0x00))  # range value 0
    result[30:32] = ((semantic_size - 32) // 2).to_bytes(2, "little")
    if attributes:
        result[32:34] = (0x0800).to_bytes(2, "little")
    return bytes(result) + body + attributes


def _dimension_body(
    dimension_type: int,
    points: list[tuple[tuple[int, int], int, int]],
    *,
    terms: tuple[int, int, int, int] = (ONE, 0, 0, ONE),
    tail: bytes = b"",
) -> bytes:
    """Bytes 36 onward of a V7 2D dimension record, from made-up values."""

    body = bytearray(100)
    body[0:8] = bytes.fromhex("8040000000000000")  # scale 1.0 as VAX D
    body[10] = 6  # version
    body[11] = dimension_type
    body[13] = len(points)
    body[20:24] = struct.pack("<i", 200)  # text width
    body[24:28] = struct.pack("<i", 250)  # text height
    body[28] = 3  # font
    body[32] = 0x82  # primary accuracy: two decimals
    body[33] = 0x81
    body[36:72] = struct.pack("<9i", 125, 130, 135, 140, 500, 250, 120, 0, 110)
    body[72:74] = (0x0010).to_bytes(2, "little")  # keeps trailing zeros
    body[76:78] = ((4 << 6) | (1 << 3)).to_bytes(2, "little")  # arrow, then dot
    body[78:80] = (0x0040).to_bytes(2, "little")  # left witness line only
    body[84:100] = struct.pack("<4i", *terms)
    for (x, y), offset, flags in points:
        body += struct.pack("<4i", x, y, 0, offset)
        body += (0xFFFF).to_bytes(2, "little") + flags.to_bytes(2, "little")
    return bytes(body) + tail


def test_a_v7_dimension_record_is_a_dimension_with_its_stored_definition() -> None:
    record = _record(
        33,
        _dimension_body(1, [((1000, 2000), 750, 0x00A0), ((4000, 2000), 0, 0x00A0)]),
    )
    line = _record(3, bytes(16))
    drawing = ezdgn.read(_with_records(line, record))

    assert [entity.kind for entity in drawing.entities] == ["LINE", "DIMENSION"]
    dimension = drawing.entities[1]
    assert isinstance(dimension, ezdgn.Dimension)
    assert dimension.record.element_type == 33
    # the record stays lossless beside its decoded definition
    assert bytes(dimension.record.raw_view) == record

    definition = dimension.definition
    assert isinstance(definition, ezdgn.DimensionDefinition)
    assert (definition.version, definition.dimension_type) == (6, 1)
    assert definition.scale == 1.0
    assert definition.font_id == 3
    assert (definition.primary_accuracy, definition.secondary_accuracy) == (0x82, 0x81)
    assert definition.primary_decimals == 2
    assert definition.keeps_trailing_zeros is True
    assert (definition.text_width_uor, definition.text_height_uor) == (200.0, 250.0)
    assert definition.sizes_uor == (125.0, 130.0, 135.0, 140.0, 500.0, 250.0, 120.0, 0.0, 110.0)
    assert definition.witness_offset_uor == 125.0
    assert definition.witness_extension_uor == 130.0
    assert definition.text_lift_uor == 135.0
    assert definition.minimum_leader_uor == 500.0
    assert definition.terminator_width_uor == 250.0
    assert definition.terminator_height_uor == 120.0
    assert definition.is_quaternion is False
    assert definition.rotation == (1.0, 0.0, 0.0, 1.0)
    assert definition.base_direction == (1.0, 0.0)
    assert definition.witness_direction == (0.0, 1.0)
    assert (definition.left_terminator, definition.right_terminator) == (1, 4)
    assert (definition.left_witness, definition.right_witness) == (True, False)
    assert definition.leader_terminator is None
    assert definition.options == () and definition.strings == ()
    assert definition.trailing_bytes == 0
    assert definition.point_texts == ((), ())

    first, second = definition.points
    assert isinstance(first, ezdgn.DimensionPoint)
    assert (first.uor, first.offset_uor, first.flags) == ((1000.0, 2000.0, 0.0), 750.0, 0x00A0)
    assert (second.uor, second.offset_uor) == ((4000.0, 2000.0, 0.0), 0.0)
    # master values use the unit scale and the global origin of the design
    settings = drawing.design_settings
    assert settings.scale is not None and settings.global_origin_master is not None
    assert first.master == pytest.approx(
        tuple(
            value * settings.scale - origin
            for value, origin in zip(first.uor, settings.global_origin_master)
        )
    )
    assert first.offset_master == pytest.approx(750.0 * settings.scale)
    assert definition.text_height_master == pytest.approx(250.0 * settings.scale)
    assert definition.sizes_master is not None
    assert definition.sizes_master[4] == pytest.approx(500.0 * settings.scale)


def test_the_directions_of_a_turned_dimension_are_the_columns_of_the_stored_terms() -> None:
    # (base cos, witness cos, base sin, witness sin) of a quarter turn
    body = _dimension_body(
        2,
        [((0, 0), 100, 0), ((0, 300), 0, 0)],
        terms=(0, -(2**31), ONE, 0),
    )
    (dimension,) = ezdgn.read(_with_records(_record(33, body))).entities
    assert dimension.definition.base_direction == (0.0, 1.0)
    assert dimension.definition.witness_direction == (-1.0, 0.0)


def test_option_blocks_and_strings_follow_the_points() -> None:
    # two option blocks (kinds 11 and 9), then two strings closed by a NUL
    tail = bytes((0x04, 0x0B, 1, 2, 3, 4, 5, 6)) + bytes((0x02, 0x09, 7, 8))
    tail += b"12 TYP\x00\x00" + b"AB\x00\x00"
    body = _dimension_body(
        1,
        [((0, 0), 10, 0x00A0), ((500, 0), 0, 0x08A0), ((900, 0), 0, 0x01A0)],
        tail=tail,
    )
    (dimension,) = ezdgn.read(_with_records(_record(33, body))).entities
    definition = dimension.definition

    assert [(option.kind, option.data) for option in definition.options] == [
        (11, bytes((0x04, 0x0B, 1, 2, 3, 4, 5, 6))),
        (9, bytes((0x02, 0x09, 7, 8))),
    ]
    assert all(isinstance(option, ezdgn.DimensionOption) for option in definition.options)
    assert definition.strings == (b"12 TYP", b"AB")
    assert definition.trailing_bytes == 0
    # each of the two flag bits attaches one string to its point, in order
    assert [point.text_count for point in definition.points] == [0, 1, 1]
    assert definition.point_texts == ((), (b"12 TYP",), (b"AB",))


def test_strings_the_point_flags_do_not_account_for_are_not_given_by_point() -> None:
    body = _dimension_body(
        1,
        [((0, 0), 10, 0x00A0), ((500, 0), 0, 0x00A0)],
        tail=b"ONLY\x00\x00",
    )
    (dimension,) = ezdgn.read(_with_records(_record(33, body))).entities
    assert dimension.definition.strings == (b"ONLY",)
    assert dimension.definition.point_texts is None


def test_attribute_data_of_a_dimension_is_not_read_as_its_strings() -> None:
    body = _dimension_body(53, [((0, 0), 0, 0x0080), ((500, 100), 0, 0x0080)])
    record = _record(33, body, attributes=b"XY\x00\x00")
    (dimension,) = ezdgn.read(_with_records(record)).entities
    assert dimension.definition.dimension_type == 53
    assert dimension.definition.strings == ()
    assert dimension.definition.trailing_bytes == 0


def test_a_dimension_record_that_does_not_hold_its_points_stays_unsupported() -> None:
    whole = _dimension_body(1, [((0, 0), 0, 0), ((1, 1), 0, 0)])
    short = _record(33, whole[:-2])
    no_points = bytearray(whole)
    no_points[13] = 0
    line = _record(3, bytes(16))

    for record in (short, _record(33, bytes(no_points)), _record(33, bytes(40))):
        drawing = ezdgn.read(_with_records(record, line))
        # the damaged dimension never stops the file from being read
        assert [entity.kind for entity in drawing.entities] == ["LINE"]
        (unsupported,) = [
            element
            for element in drawing.unsupported_elements
            if element.record.element_type == 33
        ]
        assert isinstance(unsupported, ezdgn.UnsupportedElement)
        assert bytes(unsupported.record.raw_view) == record


def test_dimensions_of_a_3d_design_stay_unsupported() -> None:
    # The layout of a dimension in a 3D V7 design has not been observed.
    body = _dimension_body(1, [((0, 0), 10, 0), ((500, 0), 0, 0)])
    drawing = ezdgn.read(SEED_3D.read_bytes() + _record(33, body) + b"\xff\xff")
    assert drawing.design_settings.dimension == 3
    assert list(drawing.entities) == []
    assert [e.record.element_type for e in drawing.unsupported_elements][-1] == 33


def _core_row(*, quaternion: bool, options: list[tuple[int, bytes]]) -> tuple:
    return (
        (11, 53, 1.0, 300, 0x88, 0x00),
        (20.0, 25.0, 0.2, 0.25),
        ([0.0] * 9, [0.0] * 9),
        (quaternion, [0.5, 0.0, 0.0, 0.75]),
        [0, 0, 1 << 6, 0],
        [((1.0, 2.0, 3.0), (0.1, 0.2, 0.3), 0.0, 0.0, 0x00B0)],
        options,
        [],
        0,
    )


def test_a_3d_definition_keeps_the_quaternion_and_gives_no_directions() -> None:
    definition = definition_from_core(_core_row(quaternion=True, options=[]))
    assert definition.is_quaternion is True
    assert definition.rotation == (0.5, 0.0, 0.0, 0.75)
    assert definition.base_direction is None
    assert definition.witness_direction is None
    assert definition.points[0].uor == (1.0, 2.0, 3.0)
    assert definition.primary_decimals == 4


def test_the_leader_terminator_comes_from_the_kind_14_option_block() -> None:
    without = definition_from_core(_core_row(quaternion=False, options=[]))
    assert without.leader_terminator is None
    assert without.right_terminator == 1
    block = bytes((0x03, 0x0E, 0, 0, 0x14, 0x08))
    with_block = definition_from_core(
        _core_row(quaternion=False, options=[(12, bytes(40)), (14, block)])
    )
    assert with_block.leader_terminator == 4
    # a block too short to hold the code gives none
    short = definition_from_core(_core_row(quaternion=False, options=[(14, block[:4])]))
    assert short.leader_terminator is None


def test_an_accuracy_code_without_a_rule_gives_no_decimals() -> None:
    row = list(_core_row(quaternion=False, options=[]))
    row[0] = (11, 1, 1.0, 300, 0x07, 0x00)
    assert definition_from_core(tuple(row)).primary_decimals is None


def test_a_type_36_element_keeps_its_anchor_and_has_no_definition() -> None:
    # The GDAL fixture holds one element of type 36. It reports the kind
    # DIMENSION with an anchor only, as it did before type 33 was read.
    (model,) = ezdgn.read_v8(V8_FIXTURE).models[:1]
    (element,) = [e for e in model.elements if e.raw.element_type == 36]
    assert element.kind == "DIMENSION"
    assert type(element.data) is ezdgn.V8ElementData
    assert element.data.anchor is not None
    assert getattr(element.data, "definition", None) is None
    assert not [e for e in model.elements if e.raw.element_type == 33]


# The check below reads a public file that the repository does not
# redistribute: the "Dimensions" support example recorded in
# docs/v8/PROVENANCE.md. Set EZDGN_PUBLIC_V8_DIR to the folder that holds it.
PUBLIC_DIR = os.environ.get("EZDGN_PUBLIC_V8_DIR")
DIMENSIONS = "dgndimensions.dgn"
DIMENSIONS_SHA256 = "c5b3eea567bc0f2b17d03f4c4275304f4779c7ba2d36a57e0b549c602cbe630a"


@pytest.mark.skipif(
    not PUBLIC_DIR or not (Path(PUBLIC_DIR or ".") / DIMENSIONS).is_file(),
    reason="set EZDGN_PUBLIC_V8_DIR to a folder with the public dimensions file",
)
def test_public_dimensions() -> None:
    path = Path(PUBLIC_DIR or ".") / DIMENSIONS
    assert hashlib.sha256(path.read_bytes()).hexdigest() == DIMENSIONS_SHA256
    document = ezdgn.read_v8(path)
    (model,) = document.models
    dimensions = [e for e in model.elements if e.raw.element_type == 33]
    assert len(dimensions) == 6
    assert all(e.kind == "DIMENSION" for e in dimensions)
    assert all(isinstance(e.data, ezdgn.V8DimensionData) for e in dimensions)
    definitions = [e.data.definition for e in dimensions]
    assert sorted(d.dimension_type for d in definitions) == [1, 1, 1, 1, 1, 5]
    assert {d.version for d in definitions} == {11}
    scale = model.metadata.scale
    for element, definition in zip(dimensions, definitions):
        assert definition.is_quaternion is False
        assert definition.trailing_bytes == 0
        assert [option.kind for option in definition.options] == [12]
        assert element.data.anchor is not None
        assert tuple(element.data.anchor.uor) == definition.points[0].uor
        low, high = element.common.range_uor
        for point in definition.points:
            # every reference point lies inside the range the element stores
            assert low[0] - 1 <= point.uor[0] <= high[0] + 1
            assert low[1] - 1 <= point.uor[1] <= high[1] + 1
    linear = [d for d in definitions if d.dimension_type == 1]
    assert all(len(d.points) == 2 for d in linear)
    assert all(d.primary_decimals == 4 and not d.keeps_trailing_zeros for d in linear)
    assert all((d.left_terminator, d.right_terminator) == (1, 1) for d in linear)
    assert all(d.left_witness and d.right_witness for d in linear)
    # The measured lengths, along the dimension line and in master units, are
    # the values the dimensions show in the screenshot of the support article
    # (48 and 10 are legible there).
    lengths = sorted(
        round(
            abs(
                (d.points[1].uor[0] - d.points[0].uor[0]) * d.base_direction[0]
                + (d.points[1].uor[1] - d.points[0].uor[1]) * d.base_direction[1]
            )
            * d.scale
            * scale,
            4,
        )
        for d in linear
    )
    assert lengths == [10.0, 10.0096, 32.5, 43.0, 48.0]
