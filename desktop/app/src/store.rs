//! The few things the pages remember, kept next to the collection.
use serde_json::Value;
use std::path::{Path, PathBuf};

fn file(data: &Path, name: &str) -> Result<PathBuf, String> {
    ["lists", "plan", "seen"].contains(&name).then(|| data.join(format!("{name}.json"))).ok_or("bad_request".into())
}

pub fn get(data: &Path, name: &str) -> Result<Value, String> {
    let text = std::fs::read_to_string(file(data, name)?).unwrap_or_default();
    Ok(serde_json::from_str(&text).unwrap_or(Value::Null))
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
