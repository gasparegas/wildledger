//! Spreadsheet, JSON and deck-builder formats.
use crate::cards::Card;
use crate::library::Counts;
use crate::Error;
use indexmap::IndexMap;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::Write;

pub struct Row {
    count: i64,
    name: String,
    english: String,
    set: String,
    number: String,
    rarity: &'static str,
}

fn headers(lang: &str) -> [&'static str; 6] {
    match lang {
        "it" => ["Quantità", "Nome", "Nome inglese", "Set", "Numero", "Rarità"],
        _ => ["Count", "Name", "English name", "Set", "Number", "Rarity"],
    }
}

pub fn rows(cards: &IndexMap<u32, Card>, counts: &Counts, localized: &HashMap<u32, String>) -> Vec<Row> {
    let mut out: Vec<Row> = counts.iter().filter_map(|(id, qty)| {
        let card = cards.get(id)?;
        Some(Row {
            count: *qty,
            name: localized.get(id).unwrap_or(&card.name).clone(),
            english: card.name.clone(),
            set: card.set.clone(),
            number: card.number.clone(),
            rarity: card.rarity,
        })
    }).collect();
    out.sort_by(|a, b| (&a.set, &a.name).cmp(&(&b.set, &b.name)));
    out
}

pub fn to_csv(table: &[Row], lang: &str) -> Vec<u8> {
    // Excel in these locales expects ';' as the separator.
    let separator = if ["it", "fr", "de", "es", "pt"].contains(&lang) { ';' } else { ',' };
    let field = |value: &str| {
        // A leading =, +, - or @ would be run as a formula by spreadsheet programs.
        let safe = if value.starts_with(['=', '+', '-', '@']) { format!("'{value}") } else { value.to_string() };
        if safe.contains([separator, '"', '\r', '\n']) {
            format!("\"{}\"", safe.replace('"', "\"\""))
        } else {
            safe
        }
    };
    let mut out = String::from("\u{feff}");
    let mut line = |fields: [String; 6]| {
        out.push_str(&fields.join(&separator.to_string()));
        out.push_str("\r\n");
    };
    line(headers(lang).map(field));
    for r in table {
        line([r.count.to_string(), field(&r.name), field(&r.english), field(&r.set), field(&r.number), field(r.rarity)]);
    }
    out.into_bytes()
}

pub fn to_json(table: &[Row]) -> Vec<u8> {
    let list: Vec<Value> = table.iter().map(|r| json!({
        "count": r.count, "name": r.name, "english_name": r.english,
        "set": r.set, "number": r.number, "rarity": r.rarity,
    })).collect();
    let mut out = Vec::new();
    let formatter = serde_json::ser::PrettyFormatter::with_indent(b" ");
    let mut writer = serde_json::Serializer::with_formatter(&mut out, formatter);
    list.serialize(&mut writer).expect("writing to memory");
    out
}

/// '4 Name (SET) 123', accepted by Arena, Moxfield and most deck builders.
pub fn to_arena_text(table: &[Row]) -> Vec<u8> {
    table.iter().map(|r| format!("{} {} ({}) {}\n", r.count, r.english, r.set, r.number)).collect::<String>().into_bytes()
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

pub fn to_xlsx(table: &[Row], lang: &str) -> Result<Vec<u8>, Error> {
    let cell = |text: &str| format!("<c t=\"inlineStr\"><is><t>{}</t></is></c>", escape(text));
    let mut body = format!("<row>{}</row>", headers(lang).iter().map(|h| cell(h)).collect::<String>());
    for r in table {
        body.push_str(&format!("<row><c><v>{}</v></c>{}</row>", r.count,
            [&r.name, &r.english, &r.set, &r.number, r.rarity].iter().map(|v| cell(v)).collect::<String>()));
    }
    let ns = "http://schemas.openxmlformats.org";
    let parts = [
        ("[Content_Types].xml", format!("<Types xmlns=\"{ns}/package/2006/content-types\">\
<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
<Default Extension=\"xml\" ContentType=\"application/xml\"/>\
<Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/>\
<Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>\
</Types>")),
        ("_rels/.rels", format!("<Relationships xmlns=\"{ns}/package/2006/relationships\"><Relationship Id=\"rId1\" \
Type=\"{ns}/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>")),
        ("xl/workbook.xml", format!("<workbook xmlns=\"{ns}/spreadsheetml/2006/main\" xmlns:r=\"{ns}/officeDocument/2006/relationships\">\
<sheets><sheet name=\"Collection\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>")),
        ("xl/_rels/workbook.xml.rels", format!("<Relationships xmlns=\"{ns}/package/2006/relationships\"><Relationship Id=\"rId1\" \
Type=\"{ns}/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet1.xml\"/></Relationships>")),
        ("xl/worksheets/sheet1.xml", format!("<worksheet xmlns=\"{ns}/spreadsheetml/2006/main\"><sheetData>{body}</sheetData></worksheet>")),
    ];
    let failed = |e: zip::result::ZipError| Error::Io(std::io::Error::other(e));
    let mut archive = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, xml) in parts {
        archive.start_file(name, options).map_err(failed)?;
        write!(archive, "<?xml version=\"1.0\" encoding=\"UTF-8\"?>{xml}")?;
    }
    Ok(archive.finish().map_err(failed)?.into_inner())
}
