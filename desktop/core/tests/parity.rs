use serde_json::{json, Value};
use std::io::Read;
use std::path::{Path, PathBuf};
use wildledger_core::{clean, name_key, parse_cost, CardDatabase, Engine, Error};

fn golden() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden")
}

/// A private copy of the invented account, so tests may write to it.
fn fixture(name: &str) -> PathBuf {
    let to = std::env::temp_dir().join(format!("wildledger-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&to);
    for folder in ["", "logs", "data"] {
        std::fs::create_dir_all(to.join(folder)).unwrap();
        for entry in std::fs::read_dir(golden().join("fixture").join(folder)).unwrap() {
            let path = entry.unwrap().path();
            if path.is_file() {
                std::fs::copy(&path, to.join(folder).join(path.file_name().unwrap())).unwrap();
            }
        }
    }
    to
}

fn engine(root: &Path) -> Engine {
    let db = CardDatabase::open(&root.join("Raw_CardDatabase_test.mtga")).unwrap();
    Engine::new(db, root.join("logs"), root.join("data"))
}

fn read_json(path: PathBuf) -> Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn answer(engine: &mut Engine, case: &Value) -> Value {
    let path = case["path"].as_str().unwrap();
    let lang = case["lang"].as_str().unwrap();
    if let Some(kind) = path.strip_prefix("/export/") {
        let (name, data) = engine.export(kind, lang).unwrap();
        if kind == "xlsx" {
            let mut archive = zip::ZipArchive::new(std::io::Cursor::new(data)).unwrap();
            let mut parts = serde_json::Map::new();
            for i in 0..archive.len() {
                let mut file = archive.by_index(i).unwrap();
                let mut text = String::new();
                file.read_to_string(&mut text).unwrap();
                parts.insert(file.name().expect("a readable name").into_owned(), text.into());
            }
            return json!({"name": name, "parts": parts});
        }
        return json!({"name": name, "text": String::from_utf8(data).unwrap()});
    }
    let body = Some(&case["body"]).filter(|b| !b.is_null());
    let mut value = engine.call(path, lang, body).unwrap();
    if path == "/api/summary" {
        value.as_object_mut().unwrap().remove("updated");
    }
    value
}

#[test]
fn every_case_matches_python() {
    let root = fixture("parity");
    let mut engine = engine(&root);
    let cases = read_json(golden().join("fixture/cases.json"));
    let mut wrong = Vec::new();
    for case in cases.as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let expected = read_json(golden().join(format!("expected/{name}.json")));
        let got = answer(&mut engine, case);
        if got != expected {
            wrong.push(format!("{name}\n  got      {got}\n  expected {expected}"));
        }
    }
    assert!(wrong.is_empty(), "{} differ:\n{}", wrong.len(), wrong[..wrong.len().min(4)].join("\n"));
}

#[test]
fn small_helpers() {
    assert_eq!(name_key("A-Test Angel // Back"), "test angel");
    assert_eq!(parse_cost("oXoBoW"), ("{X}{B}{W}".to_string(), 2));
    assert_eq!(clean("{oT}: Add {oW}."), "{T}: Add {W}.");
}

#[test]
fn bad_requests_are_errors() {
    let root = fixture("bad");
    let mut engine = engine(&root);
    assert!(matches!(engine.call("/api/nope", "en", None), Err(Error::NotFound)));
    assert!(matches!(engine.call("/api/card/999999", "en", None), Err(Error::NotFound)));
    assert!(matches!(engine.call("/api/plan", "en", Some(&json!({"lists": 3}))), Err(Error::BadRequest)));
    assert!(matches!(engine.call("/api/analyze", "en", None), Err(Error::BadRequest)));
    assert!(matches!(engine.export("exe", "en"), Err(Error::NotFound)));
    assert!(engine.call("/api/summary", "zz", None).is_ok());
}

#[test]
fn damaged_files_are_set_aside() {
    let root = fixture("damaged");
    std::fs::write(root.join("data/collection.json"), "{").unwrap();
    std::fs::write(root.join("data/formats.json"), "[]").unwrap();
    std::fs::write(root.join("logs/Player.log"), "").unwrap();
    let mut engine = engine(&root);
    let summary = engine.call("/api/summary", "en", None).unwrap();
    assert_eq!(summary["total"], 0);
    assert!(root.join("data/collection.json.damaged").exists());
    assert_eq!(engine.call("/api/cards", "en", None).unwrap(), json!([]));
}

#[test]
fn a_scan_is_saved_and_compared_with_the_last_one() {
    let root = fixture("scan");
    let mut engine = engine(&root);
    let before = std::fs::read(root.join("data/collection.json")).unwrap();
    // 101 goes from 2 to 4, the basic land gains too, 109 is a shadow record.
    let found = [(101, 4), (103, 12), (109, 4)].into_iter().collect();
    assert_eq!(engine.save_scan(&found).unwrap(), json!({"cards": 2, "copies": 16, "new": 2}));
    assert_eq!(std::fs::read(root.join("data/collection-previous.json")).unwrap(), before);
    // Reading the same collection again finds nothing, whatever the last change was.
    assert_eq!(engine.save_scan(&found).unwrap()["new"], 0);
}

#[test]
fn news_say_since_when_and_a_first_scan_has_none() {
    let root = fixture("since");
    std::fs::write(root.join("data/collection-previous.json"), r#"{"updated": 1700000000, "cards": {"101": 1}}"#).unwrap();
    assert_eq!(engine(&root).call("/api/summary", "en", None).unwrap()["since"], 1700000000);
    std::fs::remove_file(root.join("data/collection.json")).unwrap();
    let first = engine(&root).save_scan(&[(101, 1)].into_iter().collect()).unwrap();
    assert_eq!(first["new"], Value::Null);
}
