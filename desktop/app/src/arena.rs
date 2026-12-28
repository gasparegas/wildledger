//! What the guide needs to know about the game, and how to start it.
use std::path::PathBuf;
use std::process::Command;

/// Steam only starts its games through Steam; the others are started directly.
pub fn launch(installs: &[PathBuf]) -> Option<(&'static str, String)> {
    let program = if cfg!(windows) { "MTGA.exe" } else { "MTGA.app" };
    let found = installs.iter().map(|d| d.join(program)).find(|p| p.exists())?;
    let steam = found.components().any(|c| c.as_os_str() == "steamapps");
    let target = if steam { "steam://rungameid/2141910".to_string() } else { found.to_string_lossy().into_owned() };
    Some((if cfg!(windows) { "explorer" } else { "/usr/bin/open" }, target))
}

pub fn open() -> Result<(), String> {
    let (command, target) = launch(&wildledger_core::paths::install_dirs()).ok_or("not_found")?;
    Command::new(command).arg(target).spawn().map_err(|_| "open_failed")?;
    Ok(())
}

pub fn running() -> bool {
    if cfg!(windows) {
        Command::new("tasklist").args(["/FI", "IMAGENAME eq MTGA.exe", "/NH"]).output()
            .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("MTGA.exe"))
    } else {
        Command::new("/usr/bin/pgrep").args(["-x", "MTGA"]).output().is_ok_and(|o| o.status.success())
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn steam_games_go_through_steam_and_others_open_directly() {
        let root = std::env::temp_dir().join(format!("wl-arena-{}", std::process::id()));
        let (steam, epic) = (root.join("steamapps/common/MTGA"), root.join("Epic/MTGA"));
        for dir in [&steam, &epic] {
            std::fs::create_dir_all(dir.join("MTGA.app")).unwrap();
        }
        assert_eq!(launch(&[steam]).unwrap().1, "steam://rungameid/2141910");
        assert_eq!(launch(std::slice::from_ref(&epic)).unwrap().1, epic.join("MTGA.app").to_string_lossy());
        assert_eq!(launch(&[Path::new("/nowhere").into()]), None);
    }
}
