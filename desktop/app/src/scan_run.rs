//! Start the scan program with the rights it needs, and only that program.
use serde_json::Value;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use wildledger_core::Counts as CardCounts;

/// The program and the input arrive as arguments, never as part of the script.
const ASK_AND_RUN: &str = "on run argv
with timeout of 1800 seconds
return do shell script (quoted form of item 1 of argv) & \" \" & (quoted form of item 2 of argv) \
with prompt (item 3 of argv) with administrator privileges
end timeout
end run";

/// What to start. Windows lets you read your own programs without asking.
pub fn elevated_command(program: &Path, input: &Path, prompt: &str) -> (PathBuf, Vec<String>) {
    let text = |p: &Path| p.to_string_lossy().into_owned();
    if cfg!(target_os = "macos") {
        let arguments = vec!["-e".into(), ASK_AND_RUN.into(), text(program), text(input), prompt.into()];
        ("/usr/bin/osascript".into(), arguments)
    } else {
        (program.to_path_buf(), vec![text(input)])
    }
}

/// Returns the text the program printed, or an error code.
pub fn start(program: &Path, input: &Path, prompt: &str) -> Result<String, String> {
    let (command, arguments) = elevated_command(program, input, prompt);
    let out = Command::new(command).args(arguments).output().map_err(|_| "scan_failed")?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
    }
    // -128 is macOS for "the person pressed Cancel".
    let cancelled = String::from_utf8_lossy(&out.stderr).contains("-128");
    Err(if cancelled { "cancelled" } else { "scan_failed" }.into())
}

/// A file only you can read, removed when the guard goes.
struct Private(PathBuf);

impl Drop for Private {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn private_file(content: &[u8]) -> std::io::Result<(Private, PathBuf)> {
    let unique = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
    let dir = std::env::temp_dir().join(format!("wildledger-{}-{unique}", std::process::id()));
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(&dir)?;
    let guard = Private(dir);
    let path = guard.0.join("input.json");
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(&path)?.write_all(content)?;
    Ok((guard, path))
}

fn counts(answer: &str) -> Result<CardCounts, String> {
    let value: Value = serde_json::from_str(answer.trim()).map_err(|_| "scan_failed")?;
    if value["ok"] != true {
        let known = ["arena_not_running", "no_access", "not_found"];
        let code = value["error"].as_str().filter(|c| known.contains(c)).unwrap_or("scan_failed");
        return Err(code.to_string());
    }
    let found = value["counts"].as_object().ok_or("scan_failed")?;
    found.iter()
        .map(|(id, qty)| Some((id.parse().ok()?, qty.as_i64().filter(|q| *q > 0 && *q <= 400)?)))
        .collect::<Option<CardCounts>>()
        .filter(|c| !c.is_empty())
        .ok_or("scan_failed".into())
}

/// The last percentage the scan wrote.
pub fn progress(file: &Path) -> Option<u8> {
    std::fs::read_to_string(file).ok()?.lines().last()?.trim().parse().ok().filter(|p| *p <= 100)
}

/// Looking needs no rights, so it is done before asking for any.
pub fn arena_running() -> bool {
    if cfg!(target_os = "macos") {
        Command::new("/usr/bin/pgrep").args(["-x", "MTGA"]).status().is_ok_and(|s| s.success())
    } else {
        true // Windows asks for nothing: the scan itself reports a closed game.
    }
}

/// Hand `input` to the scan and read back what it found.
pub fn collect(input: &Value, running: bool, run: impl FnOnce(&Path) -> Result<String, String>) -> Result<CardCounts, String> {
    if !running {
        return Err("arena_not_running".into());
    }
    let (_guard, path) = private_file(input.to_string().as_bytes()).map_err(|_| "scan_failed")?;
    std::fs::File::create(path.with_file_name("progress")).map_err(|_| "scan_failed")?;
    counts(&run(&path)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn no_password_is_asked_when_arena_is_closed() {
        let failed = collect(&json!({}), false, |_| unreachable!("would ask for the password"));
        assert_eq!(failed.unwrap_err(), "arena_not_running");
    }

    #[test]
    fn odd_paths_stay_single_arguments() {
        let program = Path::new("/Apps/L'app è qui/\"x\"; rm -rf ~/wildledger-scan");
        let (command, arguments) = elevated_command(program, Path::new("/tmp/in put.json"), "Perché?");
        if cfg!(target_os = "macos") {
            assert_eq!(command, Path::new("/usr/bin/osascript"));
            assert_eq!(arguments[1], ASK_AND_RUN);
            assert_eq!(arguments[2], program.to_string_lossy());
            assert_eq!(arguments[3], "/tmp/in put.json");
        }
    }

    #[test]
    fn the_input_is_private_and_removed() {
        let mut seen = PathBuf::new();
        let failed = collect(&json!({"a": 1}), true, |path| {
            seen = path.to_path_buf();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                assert_eq!(std::fs::metadata(path).unwrap().permissions().mode() & 0o777, 0o600);
            }
            Err("cancelled".into())
        });
        assert_eq!(failed.unwrap_err(), "cancelled");
        assert!(!seen.as_os_str().is_empty() && !seen.exists());
    }

    #[test]
    fn only_a_real_answer_becomes_a_collection() {
        let answer = |text: &str| collect(&json!({}), true, |_| Ok(text.to_string()));
        assert_eq!(answer(r#"{"ok":true,"counts":{"7":4}}"#).unwrap()[&7], 4);
        assert_eq!(answer(r#"{"ok":false,"error":"arena_not_running"}"#).unwrap_err(), "arena_not_running");
        for bad in ["", "boom", r#"{"ok":false,"error":"<b>"}"#, r#"{"ok":true,"counts":{}}"#,
                    r#"{"ok":true,"counts":{"x":1}}"#, r#"{"ok":true,"counts":{"7":-1}}"#] {
            assert_eq!(answer(bad).unwrap_err(), "scan_failed", "{bad}");
        }
    }
}
