"""The stored definition of a dimension element (type 33), V7 and V8.

A dimension element holds what a dimension is made from, not its picture:
reference points, sizes, the directions of the dimension line and of the
witness lines, option blocks and text strings. The classes here give those
values as they are stored. Nothing here lays a dimension out.

The field names follow the public attribute list of a third-party reader
(the "Dimensions" page of the FME readers and writers documentation). See
``docs/v8/FORMAT_NOTES.md`` ("Dimension elements") for each rule and its
evidence.
"""

from __future__ import annotations

from dataclasses import dataclass
from typing import Any, TypeAlias

__all__ = [
    "DimensionDefinition",
    "DimensionOption",
    "DimensionPoint",
]

Point3: TypeAlias = tuple[float, float, float]

DimensionPointRow: TypeAlias = tuple[
    Point3,
    Point3 | None,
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
    list[tuple[int, Any]],
    list[Any],
    int,
]

# Accuracy codes that stand for a number of decimals: no decimals, and one
# bit for each of one to four decimals beside the bit 0x80. Other codes
# (fractions, more decimals) have no rule here.
_DECIMALS = {
    0x00: 0,
    0x81: 1,
    0x82: 2,
    0x84: 3,
    0x88: 4,
}
# Point flag bits that each attach one text string to the point.
_TEXT_BITS = (0x0800, 0x0100)


@dataclass(frozen=True, slots=True)
class DimensionPoint:
    """One reference point of a dimension.

    ``offset_uor`` of the first point of a linear dimension is the signed
    distance from the point to the dimension line, along the witness
    direction. ``offset_uor`` of a later point is the distance along the
    dimension line from the witness line of the previous point to the start
    of the text; it is 0 when the text is placed by its justification.
    """

    uor: Point3
    master: Point3 | None
    offset_uor: float
    offset_master: float | None
    flags: int

    @property
    def text_count(self) -> int:
        """How many text strings the flags attach to this point."""

        return sum(1 for bit in _TEXT_BITS if self.flags & bit)


@dataclass(frozen=True, slots=True)
class DimensionOption:
    """One option block: ``data`` is the whole block with its two header bytes."""

    kind: int
    data: bytes


@dataclass(frozen=True, slots=True)
class DimensionDefinition:
    """The stored definition of one dimension element.

    ``rotation`` holds the four stored orientation values. For a 2D
    dimension they are ``(base cos, witness cos, base sin, witness sin)``;
    for a 3D dimension (``is_quaternion``) they are the stored quaternion,
    and the two direction properties are ``None``.

    ``sizes_uor`` holds the nine stored sizes in stored order; the first
    seven have named properties. ``strings`` are the text strings stored
    after the option blocks, as stored bytes; ``point_texts`` gives them by
    point for a dimension whose point flags account for all of them.
    """

    version: int
    dimension_type: int
    scale: float
    font_id: int
    primary_accuracy: int
    secondary_accuracy: int
    text_width_uor: float
    text_height_uor: float
    text_width_master: float | None
    text_height_master: float | None
    sizes_uor: tuple[float, ...]
    sizes_master: tuple[float, ...] | None
    rotation: tuple[float, float, float, float]
    is_quaternion: bool
    style_words: tuple[int, int, int, int]
    points: tuple[DimensionPoint, ...]
    options: tuple[DimensionOption, ...]
    strings: tuple[bytes, ...]
    trailing_bytes: int

    @property
    def base_direction(self) -> tuple[float, float] | None:
        """Direction of the dimension line of a 2D dimension."""

        if self.is_quaternion:
            return None
        return (self.rotation[0], self.rotation[2])

    @property
    def witness_direction(self) -> tuple[float, float] | None:
        """Direction of the witness lines of a 2D dimension."""

        if self.is_quaternion:
            return None
        return (self.rotation[1], self.rotation[3])

    @property
    def witness_offset_uor(self) -> float:
        """Gap between a reference point and the start of its witness line."""

        return self.sizes_uor[0]

    @property
    def witness_extension_uor(self) -> float:
        """Length of a witness line beyond the dimension line."""

        return self.sizes_uor[1]

    @property
    def text_lift_uor(self) -> float:
        """Distance from the dimension line to the base of the text."""

        return self.sizes_uor[2]

    @property
    def minimum_leader_uor(self) -> float:
        """Length of the dimension line outside a witness line when the
        terminators are placed outside."""

        return self.sizes_uor[4]

    @property
    def terminator_width_uor(self) -> float:
        """Length of an arrowhead along its line."""

        return self.sizes_uor[5]

    @property
    def terminator_height_uor(self) -> float:
        """Width of an arrowhead across its line."""

        return self.sizes_uor[6]

    @property
    def left_terminator(self) -> int:
        """Terminator code at the first point of a linear dimension.

        1 is an arrowhead and 4 a dot.
        """

        return (self.style_words[2] >> 3) & 0x7

    @property
    def right_terminator(self) -> int:
        """Terminator code at the later points of a linear dimension."""

        return (self.style_words[2] >> 6) & 0x7

    @property
    def left_witness(self) -> bool:
        """Whether the witness line of the first point is drawn."""

        return bool(self.style_words[3] & 0x0040)

    @property
    def right_witness(self) -> bool:
        """Whether the witness lines of the later points are drawn."""

        return bool(self.style_words[3] & 0x0080)

    @property
    def keeps_trailing_zeros(self) -> bool:
        """Whether a measured value keeps the zeros at the end of its decimals."""

        return bool(self.style_words[0] & 0x0010)

    @property
    def primary_decimals(self) -> int | None:
        """Decimals of the primary text, or ``None`` for another accuracy code."""

        return _DECIMALS.get(self.primary_accuracy)

    @property
    def leader_terminator(self) -> int | None:
        """Terminator code that the kind-14 option block gives the first point.

        ``None`` when the dimension has no such block (seen on V8 leaders
        only; a leader without it has an arrowhead).
        """

        for option in self.options:
            if option.kind == 14 and len(option.data) >= 6:
                return option.data[4] & 0x0F
        return None

    @property
    def point_texts(self) -> tuple[tuple[bytes, ...], ...] | None:
        """The text strings of each point, in point order.

        ``None`` when the point flags do not account for every stored
        string; the strings then stay available through ``strings`` only.
        """

        counts = [point.text_count for point in self.points]
        if sum(counts) != len(self.strings):
            return None
        result = []
        position = 0
        for count in counts:
            result.append(self.strings[position : position + count])
            position += count
        return tuple(result)


def definition_from_core(row: DimensionDataRow) -> DimensionDefinition:
    """Build a definition from the row the native reader returns."""

    identity, text, sizes, rotation, style_words, points, options, strings, trailing = row
    version, dimension_type, scale, font_id, primary, secondary = identity
    text_width_uor, text_height_uor, text_width_master, text_height_master = text
    sizes_uor, sizes_master = sizes
    is_quaternion, rotation_values = rotation
    return DimensionDefinition(
        version=version,
        dimension_type=dimension_type,
        scale=scale,
        font_id=font_id,
        primary_accuracy=primary,
        secondary_accuracy=secondary,
        text_width_uor=text_width_uor,
        text_height_uor=text_height_uor,
        text_width_master=text_width_master,
        text_height_master=text_height_master,
        sizes_uor=tuple(sizes_uor),
        sizes_master=tuple(sizes_master) if sizes_master is not None else None,
        rotation=(
            rotation_values[0],
            rotation_values[1],
            rotation_values[2],
            rotation_values[3],
        ),
        is_quaternion=bool(is_quaternion),
        style_words=(style_words[0], style_words[1], style_words[2], style_words[3]),
        points=tuple(
            DimensionPoint(
                uor=tuple(uor),
                master=tuple(master) if master is not None else None,
                offset_uor=offset_uor,
                offset_master=offset_master,
                flags=flags,
            )
            for uor, master, offset_uor, offset_master, flags in points
        ),
        options=tuple(
            DimensionOption(kind=kind, data=bytes(data)) for kind, data in options
        ),
        strings=tuple(bytes(value) for value in strings),
        trailing_bytes=trailing,
    )
