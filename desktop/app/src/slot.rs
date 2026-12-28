//! The engine, opened again whenever Arena replaces its card database.
use std::path::PathBuf;
use std::time::SystemTime;
use wildledger_core::{paths, CardDatabase, Engine};

#[derive(Default)]
pub struct Slot {
    open: Option<(PathBuf, Option<SystemTime>, Engine)>,
}

impl Slot {
    /// `database` is the file Arena is using now.
    pub fn engine(&mut self, database: Option<PathBuf>) -> Result<&mut Engine, &'static str> {
        let path = database.ok_or("no_database")?;
        let changed = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        if !matches!(&self.open, Some((p, at, _)) if *p == path && *at == changed) {
            let cards = CardDatabase::open(&path).map_err(|_| "no_database")?;
            self.open = Some((path, changed, Engine::new(cards, paths::log_dir(), paths::data_dir())));
        }
        Ok(&mut self.open.as_mut().expect("opened above").2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn follows_the_database_arena_is_using() {
        let dir = std::env::temp_dir().join(format!("wl-slot-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/tests/golden/fixture/Raw_CardDatabase_test.mtga");
        let (old, new) = (dir.join("old.mtga"), dir.join("new.mtga"));
        std::fs::copy(&fixture, &old).unwrap();
        let mut slot = Slot::default();
        assert!(slot.engine(Some(old.clone())).is_ok());
        std::fs::rename(&old, &new).unwrap();
        let engine = slot.engine(Some(new)).unwrap();
        assert!(engine.call("/api/terms", "it", None).is_ok());
        assert_eq!(slot.engine(None).err(), Some("no_database"));
    }
}
