"""On-demand color tables and contextual symbology for DGN V8."""

from __future__ import annotations

import re
import zlib
from dataclasses import dataclass, replace
from typing import Literal
from xml.etree import ElementTree

from .entities import _DEFAULT_V7_COLORS, RgbColor
from .v8 import (
    SYMBOLOGY_BY_CELL,
    SYMBOLOGY_BY_LEVEL,
    V8Element,
    V8LevelTable,
    V8Model,
    V8RawDocument,
)

_EXTENDED_TYPE = 0x57090000
_MAX_XML_BYTES = 4 * 1024 * 1024
_RGB = re.compile(r"\(\s*([0-9]{1,3})\s*,\s*([0-9]{1,3})\s*,\s*([0-9]{1,3})\s*\)")
ColorMode = Literal["indexed", "extended", "by_level", "by_cell"]
PaletteSource = Literal["default", "stored", "ambiguous", "unsupported"]
ExtendedSource = Literal["missing", "stored", "ambiguous", "unsupported"]


def _extended_colors(data: bytes) -> tuple[RgbColor, ...] | None:
    if len(data) < 8 or int.from_bytes(data[:4], "little") != 3:
        return None
    size = int.from_bytes(data[4:8], "little")
    if not 0 < size <= _MAX_XML_BYTES or size % 2:
        return None
    inflater = zlib.decompressobj()
    try:
        payload = inflater.decompress(memoryview(data)[8:], size + 1)
        if len(payload) != size or not inflater.eof or inflater.unused_data:
            return None
        xml = payload.decode("utf-16-le").removesuffix("\x00")
        if "<!DOCTYPE" in xml or "<!ENTITY" in xml or "\x00" in xml:
            return None
        root = ElementTree.fromstring(xml)
    except (zlib.error, UnicodeError, ElementTree.ParseError, ValueError, LookupError):
        return None
    if root.tag != "ExtendedColors" or root.attrib or (root.text or "").strip():
        return None
    colors = []
    for entry in root:
        if (
            entry.tag != "Entry"
            or set(entry.attrib) != {"Color"}
            or len(entry)
            or (entry.text or "").strip()
            or (entry.tail or "").strip()
        ):
            return None
        match = _RGB.fullmatch(entry.attrib["Color"])
        if match is None:
            return None
        r, g, b = map(int, match.groups())
        if max(r, g, b) > 255:
            return None
        colors.append((r, g, b))
    return tuple(colors)


@dataclass(frozen=True, slots=True)
class V8Color:
    """Stored color word and mode, with the resolved display color when known."""

    word: int
    mode: ColorMode
    rgb: RgbColor | None
    diagnostics: tuple[str, ...] = ()


@dataclass(frozen=True, slots=True)
class V8Colors:
    """Drawing color resources. Ambiguous tables have no implicit owner."""

    palette: tuple[RgbColor, ...] | None
    palette_source: PaletteSource
    extended: tuple[RgbColor, ...]
    extended_source: ExtendedSource

    @classmethod
    def from_raw(cls, raw: V8RawDocument) -> V8Colors:
        palette: tuple[RgbColor, ...] | None = _DEFAULT_V7_COLORS
        palette_source: PaletteSource = "default"
        deleted_ids = set()
        for page in raw.named_pages:
            for obj in page.objects:
                if obj.is_deleted:
                    if obj.element_id is not None:
                        deleted_ids.add(obj.element_id)
                    continue
                if obj.element_type != 5:
                    continue
                if palette_source != "default":
                    palette, palette_source = None, "ambiguous"
                elif min(obj.attribute_words * 2, len(obj.raw_bytes)) < 802:
                    palette, palette_source = None, "unsupported"
                else:
                    data = obj.raw_bytes
                    offsets = (*range(37, 802, 3), 34)
                    palette = tuple(
                        (data[i], data[i + 1], data[i + 2]) for i in offsets
                    )
                    palette_source = "stored"

        extended: tuple[RgbColor, ...] = ()
        extended_source: ExtendedSource = "missing"
        for aux in raw.named_auxiliary_pages:
            for record in aux.records:
                if record.element_id in deleted_ids:
                    continue
                for entry in record.entries or ():
                    if entry.type_id != _EXTENDED_TYPE:
                        continue
                    if extended_source != "missing":
                        return cls(palette, palette_source, (), "ambiguous")
                    table = _extended_colors(entry.data)
                    extended = table or ()
                    extended_source = "unsupported" if table is None else "stored"
        return cls(palette, palette_source, extended, extended_source)

    def resolve(self, word: int) -> V8Color:
        """Resolve an element or level color word without inheritance context."""
        if not 0 <= word <= 0xFFFFFFFF:
            raise ValueError("color word must be an unsigned 32-bit integer")
        if word == SYMBOLOGY_BY_LEVEL:
            return V8Color(word, "by_level", None, ("level context required",))
        if word == SYMBOLOGY_BY_CELL:
            return V8Color(word, "by_cell", None, ("cell context required",))
        extended_index = word >> 8
        diagnostics: tuple[str, ...] = ()
        if extended_index:
            if extended_index <= len(self.extended):
                return V8Color(word, "extended", self.extended[extended_index - 1])
            reason = (
                "index out of range"
                if self.extended_source == "stored"
                else self.extended_source
            )
            diagnostics = (f"extended color {reason}",)
        mode: ColorMode = "extended" if extended_index else "indexed"
        if self.palette is None:
            return V8Color(
                word, mode, None, (*diagnostics, f"palette {self.palette_source}")
            )
        return V8Color(word, mode, self.palette[word & 0xFF], diagnostics)

    def for_element(
        self,
        model: V8Model,
        element: V8Element,
        *,
        level_table: V8LevelTable | None = None,
    ) -> V8Color:
        """Resolve ByCell through parents and ByLevel in a caller-selected table."""
        stored = self.resolve(element.common.color_index)
        color = stored
        while color.mode in ("by_level", "by_cell"):
            if color.mode == "by_level":
                if level_table is None:
                    break
                level = level_table.level(element.level, active_only=True)
                if level is None:
                    color = V8Color(
                        color.word,
                        color.mode,
                        None,
                        ("level missing from selected table",),
                    )
                    break
                color = self.resolve(level.color_index)
                if color.mode == "by_level":
                    color = V8Color(
                        color.word, color.mode, None, ("level inherits its own color",)
                    )
                    break
            if color.mode == "by_cell":
                parent = model.parent(element)
                if parent is None:
                    break
                element = parent
                color = self.resolve(parent.common.color_index)
        return (
            replace(stored, rgb=color.rgb, diagnostics=color.diagnostics)
            if color is not stored
            else stored
        )
