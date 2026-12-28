"""Spreadsheet, JSON and deck-builder formats."""
import csv
import io
import json
import zipfile
from xml.sax.saxutils import escape

HEADERS = {"it": ["Quantità", "Nome", "Nome inglese", "Set", "Numero", "Rarità"],
           "en": ["Count", "Name", "English name", "Set", "Number", "Rarity"]}


def rows(cards: dict, counts: dict, localized: dict) -> list:
    out = [[qty, localized.get(i, cards[i].name), cards[i].name,
            cards[i].set, cards[i].number, cards[i].rarity]
           for i, qty in counts.items() if i in cards]
    return sorted(out, key=lambda r: (r[3], r[1]))


def _safe(value):
    # A leading =, +, - or @ would be run as a formula by spreadsheet programs.
    if isinstance(value, str) and value[:1] in "=+-@":
        return "'" + value
    return value


def to_csv(table: list, lang: str) -> bytes:
    buffer = io.StringIO()
    # Excel in these locales expects ';' as the separator.
    writer = csv.writer(buffer, delimiter=";" if lang in ("it", "fr", "de", "es", "pt") else ",")
    writer.writerow(HEADERS.get(lang, HEADERS["en"]))
    writer.writerows([[_safe(v) for v in row] for row in table])
    return buffer.getvalue().encode("utf-8-sig")


def to_json(table: list) -> bytes:
    keys = ["count", "name", "english_name", "set", "number", "rarity"]
    return json.dumps([dict(zip(keys, row)) for row in table],
                      ensure_ascii=False, indent=1).encode("utf-8")


def to_arena_text(table: list) -> bytes:
    """'4 Name (SET) 123', accepted by Arena, Moxfield and most deck builders."""
    return "".join(f"{r[0]} {r[2]} ({r[3]}) {r[4]}\n" for r in table).encode("utf-8")


def to_xlsx(table: list, lang: str) -> bytes:
    def cell(value):
        if isinstance(value, int):
            return f"<c><v>{value}</v></c>"
        return f'<c t="inlineStr"><is><t>{escape(str(value))}</t></is></c>'

    body = "".join(f"<row>{''.join(map(cell, row))}</row>"
                   for row in [HEADERS.get(lang, HEADERS["en"])] + table)
    ns = "http://schemas.openxmlformats.org"
    parts = {
        "[Content_Types].xml":
            f'<Types xmlns="{ns}/package/2006/content-types">'
            '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
            '<Default Extension="xml" ContentType="application/xml"/>'
            '<Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>'
            '<Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>'
            "</Types>",
        "_rels/.rels":
            f'<Relationships xmlns="{ns}/package/2006/relationships"><Relationship Id="rId1" '
            f'Type="{ns}/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>',
        "xl/workbook.xml":
            f'<workbook xmlns="{ns}/spreadsheetml/2006/main" xmlns:r="{ns}/officeDocument/2006/relationships">'
            '<sheets><sheet name="Collection" sheetId="1" r:id="rId1"/></sheets></workbook>',
        "xl/_rels/workbook.xml.rels":
            f'<Relationships xmlns="{ns}/package/2006/relationships"><Relationship Id="rId1" '
            f'Type="{ns}/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>',
        "xl/worksheets/sheet1.xml":
            f'<worksheet xmlns="{ns}/spreadsheetml/2006/main"><sheetData>{body}</sheetData></worksheet>',
    }
    buffer = io.BytesIO()
    with zipfile.ZipFile(buffer, "w", zipfile.ZIP_DEFLATED) as archive:
        for name, xml in parts.items():
            archive.writestr(name, '<?xml version="1.0" encoding="UTF-8"?>' + xml)
    return buffer.getvalue()
