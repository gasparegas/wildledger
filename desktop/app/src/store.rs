//! The few things the pages remember, kept next to the collection.
use serde_json::Value;
use std::path::{Path, PathBuf};

fn file(data: &Path, name: &str) -> Result<PathBuf, String> {
    ["lists", "plan", "seen", "remember", "toured"].contains(&name).then(|| data.join(format!("{name}.json"))).ok_or("bad_request".into())
}

pub fn get(data: &Path, name: &str) -> Result<Value, String> {
    let path = file(data, name)?;
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Value::Null),
        Err(e) => return Err(e.to_string()),
    };
    serde_json::from_str(&text).or_else(|_| {
        let _ = std::fs::rename(&path, data.join(format!("{name}.json.damaged")));
        Err("damaged".into())
    })
}

pub fn set(data: &Path, name: &str, value: &Value) -> Result<(), String> {
    let path = file(data, name)?;
    std::fs::create_dir_all(data).map_err(|e| e.to_string())?;
    let temporary = path.with_extension("tmp");
    std::fs::write(&temporary, value.to_string()).map_err(|e| e.to_string())?;
    std::fs::rename(temporary, path).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_damaged_file_is_set_aside_and_reported() {
        let dir = std::env::temp_dir().join(format!("wl-store-bad-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("lists.json"), "{").unwrap();
        // An error, not "nothing saved": the pages then keep their own copy.
        assert!(get(&dir, "lists").is_err());
        assert!(dir.join("lists.json.damaged").exists());
    }

    #[test]
    fn keeps_only_the_known_names() {
        let dir = std::env::temp_dir().join(format!("wl-store-{}", std::process::id()));
        assert_eq!(get(&dir, "lists").unwrap(), Value::Null);
        set(&dir, "lists", &json!([{"name": "a"}])).unwrap();
        assert_eq!(get(&dir, "lists").unwrap(), json!([{"name": "a"}]));
        for bad in ["../x", "collection", ""] {
            assert!(set(&dir, bad, &json!(1)).is_err());
            assert!(get(&dir, bad).is_err());
        }
    }
}
