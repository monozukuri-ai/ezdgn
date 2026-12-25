import struct
import zlib
from dataclasses import replace
from pathlib import Path

import pytest

import ezdgn
from ezdgn.v8 import SYMBOLOGY_BY_CELL, SYMBOLOGY_BY_LEVEL

V8 = Path(__file__).parents[1] / "data" / "dgn" / "v8" / "test_dgnv8.dgn"


@pytest.fixture
def document():
    return ezdgn.read_v8(V8)


def test_active_and_visible_traversal_prune_only_the_relevant_branches(document):
    template = document.models[0].elements[0]

    def element(index, parent, children=(), *, deleted=False, invisible=False):
        return replace(
            template,
            index=index,
            parent_index=parent,
            child_indices=children,
            raw=replace(template.raw, type_and_flags=0x8003 if deleted else 3),
            common=replace(
                template.common,
                properties=0x1F4,
                geometry_flags=0xA80 if invisible else 0xA00,
            ),
        )

    elements = (
        element(0, None),
        element(1, None, (2, 4), invisible=True),
        element(2, 1, (3,)),
        element(3, 2),
        element(4, 1, deleted=True),
        element(5, None, (6,), deleted=True),
        element(6, 5),
        element(7, None, deleted=True),
        element(8, None),
    )
    model = replace(document.models[0], elements=elements)
    assert [e.index for e in model.iter_active_elements()] == [0, 1, 2, 3, 8]
    assert [e.index for e in model.iter_active_elements(visible_only=True)] == [0, 8]
    assert model.all_entities == elements
    assert elements[5].is_deleted and not elements[6].is_deleted
    assert not elements[3].is_invisible and model.is_effectively_invisible(elements[3])
    assert not model.is_effectively_invisible(elements[8])


def test_checked_in_extended_colors_and_inheritance(document):
    colors = document.colors
    assert colors.extended == ((255, 200, 150), (200, 255, 150))
    assert colors.palette_source == "default"
    assert colors.resolve(0x101) == ezdgn.V8Color(0x101, "extended", (255, 200, 150))
    assert colors.resolve(0x201).rgb == (200, 255, 150)
    assert colors.resolve(0x301).rgb == colors.resolve(1).rgb
    assert colors.resolve(0x301).diagnostics
    for word in (SYMBOLOGY_BY_CELL, SYMBOLOGY_BY_LEVEL):
        assert colors.resolve(word).rgb is None

    model = document.models[0]
    parent, child = model.elements[:2]
    parent = replace(
        parent,
        child_indices=(1,),
        common=replace(parent.common, level=64, color_index=SYMBOLOGY_BY_LEVEL),
    )
    child = replace(
        child,
        parent_index=0,
        common=replace(child.common, level=99, color_index=SYMBOLOGY_BY_CELL),
    )
    model = replace(model, elements=(parent, child))
    (table,) = document.level_tables
    level = replace(table.levels[0], level_id=64, color_index=0x201)
    table = replace(table, levels=(level,))
    assert colors.for_element(model, child).rgb is None
    assert colors.for_element(model, child, level_table=table) == ezdgn.V8Color(
        SYMBOLOGY_BY_CELL, "by_cell", (200, 255, 150)
    )
    assert colors.for_element(model, parent, level_table=table).mode == "by_level"
    assert (
        colors.for_element(model, child, level_table=replace(table, levels=())).rgb
        is None
    )


def test_stored_palette_background_deleted_and_multiple_tables(document):
    page = document.raw.named_pages[0]
    data = bytearray(802)
    data[34:40] = bytes([91, 92, 93, 11, 12, 13])
    data[799:802] = bytes([71, 72, 73])
    obj = replace(
        page.objects[0],
        type_and_flags=5,
        element_type=5,
        raw_bytes=bytes(data),
        attribute_words=401,
    )
    deleted = replace(obj, type_and_flags=0x8005, element_type=0x8005)

    def colors(*objects):
        raw = replace(document.raw, named_pages=(replace(page, objects=objects),))
        return ezdgn.V8Colors.from_raw(raw)

    palette = colors(deleted, obj)
    assert palette.palette_source == "stored"
    assert palette.resolve(0).rgb == (11, 12, 13)
    assert palette.resolve(254).rgb == (71, 72, 73)
    assert palette.resolve(255).rgb == (91, 92, 93)
    assert palette.resolve(0x3FF).rgb == (91, 92, 93)
    assert colors(deleted).palette_source == "default"
    assert colors(obj, obj).resolve(1).rgb is None
    assert colors(obj, obj).resolve(1).diagnostics
    assert colors(replace(obj, attribute_words=64)).palette_source == "unsupported"


def color_table(document, *payloads):
    (page,) = document.raw.named_auxiliary_pages
    (template,) = page.records
    records = []
    for data in payloads:
        payload = (
            struct.pack("<4I", 0x57090000, 1, len(data), 0)
            + data
            + struct.pack("<I", 1)
        )
        records.append(replace(template, flags=1, payload=payload))
    return ezdgn.V8Colors.from_raw(
        replace(
            document.raw, named_auxiliary_pages=(replace(page, records=tuple(records)),)
        )
    )


def encoded(xml):
    data = xml.encode("utf-16-le")
    return struct.pack("<II", 3, len(data)) + zlib.compress(data)


def test_invalid_or_ambiguous_extended_table_keeps_the_palette_fallback(document):
    good = encoded('<ExtendedColors><Entry Color="(1,2,3)"/></ExtendedColors>')
    malformed = (
        b"",
        struct.pack("<I", 4) + good[4:],
        good[:-1],
        good + b"x",
        struct.pack("<II", 3, 4 * 1024 * 1024 + 2) + good[8:],
        struct.pack("<II", 3, 2) + good[8:],
        encoded(
            '<ExtendedColors><Entry Color="(1,2,3)"/><Entry Color="(7,256,9)"/></ExtendedColors>'
        ),
        encoded("<!DOCTYPE ExtendedColors><ExtendedColors/>"),
        encoded("<ExtendedColors><Other/></ExtendedColors>"),
    )
    for data in malformed:
        colors = color_table(document, data)
        assert colors.extended_source == "unsupported"
        assert colors.resolve(0x101).rgb == colors.resolve(1).rgb
        assert colors.resolve(0x101).diagnostics
    assert color_table(document, good, good).extended_source == "ambiguous"
