//! Where Arena keeps its files and where Wildledger keeps yours.
use regex::Regex;
use std::env::var_os;
use std::path::{Path, PathBuf};

pub fn user_home() -> PathBuf {
    var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).unwrap_or_default()
}

pub fn data_dir() -> PathBuf {
    if let Some(custom) = var_os("WILDLEDGER_HOME").filter(|v| !v.is_empty()) {
        return custom.into();
    }
    if cfg!(windows) {
        var_os("APPDATA").map(PathBuf::from).unwrap_or_else(user_home).join("Wildledger")
    } else if cfg!(target_os = "macos") {
        user_home().join("Library/Application Support/Wildledger")
    } else {
        user_home().join(".local/share/wildledger")
    }
}

pub fn log_dir() -> PathBuf {
    if cfg!(windows) {
        user_home().join("AppData/LocalLow/Wizards Of The Coast/MTGA")
    } else {
        user_home().join("Library/Logs/Wizards Of The Coast/MTGA")
    }
}

/// Every folder Steam installs games into, including other drives.
fn steam_libraries(steam: &Path) -> Vec<PathBuf> {
    let text = std::fs::read(steam.join("steamapps/libraryfolders.vdf")).unwrap_or_default();
    Regex::new(r#""path"\s+"([^"]+)""#).expect("fixed pattern")
        .captures_iter(&String::from_utf8_lossy(&text))
        .map(|m| PathBuf::from(m[1].replace("\\\\", "\\")).join("steamapps/common/MTGA"))
        .collect()
}

pub fn install_dirs() -> Vec<PathBuf> {
    if let Some(custom) = var_os("ARENA_DIR").filter(|v| !v.is_empty()) {
        return vec![custom.into()];
    }
    if cfg!(windows) {
        let bases = [("ProgramFiles", r"C:\Program Files"), ("ProgramFiles(x86)", r"C:\Program Files (x86)")]
            .map(|(name, usual)| var_os(name).map(PathBuf::from).unwrap_or_else(|| usual.into()));
        let tails = ["Wizards of the Coast/MTGA", "Steam/steamapps/common/MTGA", "Epic Games/MagicTheGathering"];
        let mut out: Vec<PathBuf> = bases.iter().flat_map(|b| tails.map(|t| b.join(t))).collect();
        out.extend(bases.iter().flat_map(|b| steam_libraries(&b.join("Steam"))));
        return out;
    }
    let support = user_home().join("Library/Application Support");
    let mut out = vec![
        support.join("Steam/steamapps/common/MTGA"),
        support.join("com.wizards.mtga"),
        PathBuf::from("/Users/Shared/Epic Games/MagicTheGathering"),
    ];
    out.extend(steam_libraries(&support.join("Steam")));
    out
}

pub fn card_database() -> Option<PathBuf> {
    for root in install_dirs() {
        for sub in ["MTGA_Data/Downloads/Raw", "Downloads/Raw"] {
            let newest = std::fs::read_dir(root.join(sub)).into_iter().flatten().flatten()
                .filter(|e| {
                    let name = e.file_name().to_string_lossy().into_owned();
                    name.starts_with("Raw_CardDatabase_") && name.ends_with(".mtga")
                })
                .max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok());
            if let Some(found) = newest {
                return Some(found.path());
            }
        }
    }
    None
}
