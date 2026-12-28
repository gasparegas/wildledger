//! The optional installed reader: one password now, none afterwards.
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const HELPER: &str = "/Library/PrivilegedHelperTools/io.github.gasparegas.wildledger-scan";

/// Arguments: the bundled reader, where it goes, who may use it, the sentence shown.
const INSTALL: &str = "on run argv
set helper to quoted form of item 2 of argv
set allowed to quoted form of (item 2 of argv & \".uid\")
set steps to \"/bin/mkdir -p /Library/PrivilegedHelperTools && /bin/rm -f \" & helper & \" \" & allowed
set steps to steps & \" && /usr/bin/install -o root -g wheel -m 4755 \" & quoted form of item 1 of argv & \" \" & helper
set steps to steps & \" && umask 022 && /bin/echo \" & quoted form of item 3 of argv & \" > \" & allowed
do shell script steps with prompt (item 4 of argv) with administrator privileges
end run";

const REMOVE: &str = "on run argv
set steps to \"/bin/rm -f \" & quoted form of item 1 of argv & \" \" & quoted form of (item 1 of argv & \".uid\")
do shell script steps with prompt (item 2 of argv) with administrator privileges
end run";

fn script(code: &str, values: &[&str]) -> (PathBuf, Vec<String>) {
    let arguments = ["-e", code].iter().chain(values).map(|s| s.to_string()).collect();
    ("/usr/bin/osascript".into(), arguments)
}

pub fn install_command(bundled: &Path, user: u32, prompt: &str) -> (PathBuf, Vec<String>) {
    script(INSTALL, &[&bundled.to_string_lossy(), HELPER, &user.to_string(), prompt])
}

pub fn remove_command(prompt: &str) -> (PathBuf, Vec<String>) {
    script(REMOVE, &[HELPER, prompt])
}

/// Installed, and the same program this version of the app carries.
pub fn is_current(installed: &Path, bundled: &Path) -> bool {
    matches!((std::fs::read(installed), std::fs::read(bundled)), (Ok(a), Ok(b)) if a == b)
}

fn finish((command, arguments): (PathBuf, Vec<String>)) -> Result<(), String> {
    let out = Command::new(command).args(arguments).output().map_err(|_| "scan_failed")?;
    if out.status.success() {
        return Ok(());
    }
    // -128 is macOS for "the person pressed Cancel".
    let cancelled = String::from_utf8_lossy(&out.stderr).contains("-128");
    Err(if cancelled { "cancelled" } else { "scan_failed" }.into())
}

extern "C" {
    #[cfg(unix)]
    fn getuid() -> u32;
}

pub fn install(bundled: &Path, prompt: &str) -> Result<(), String> {
    #[cfg(unix)]
    // SAFETY: only reads.
    let user = unsafe { getuid() };
    #[cfg(not(unix))]
    let user = 0;
    finish(install_command(bundled, user, prompt))
}

pub fn remove(prompt: &str) -> Result<(), String> {
    finish(remove_command(prompt))
}

/// Run the installed reader, handing it the request on standard input.
pub fn start(request: &Path) -> Result<String, String> {
    let input = std::fs::File::open(request).map_err(|_| "scan_failed")?;
    let out = Command::new(HELPER).stdin(Stdio::from(input)).output().map_err(|_| "scan_failed")?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err("scan_failed".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn paths_and_user_never_become_part_of_the_script() {
        let odd = Path::new("/Apps/L'app; rm -rf ~/wildledger-scan");
        let (command, arguments) = install_command(odd, 501, "Perché?");
        assert_eq!(command, Path::new("/usr/bin/osascript"));
        assert_eq!(arguments[1], INSTALL);
        assert_eq!(arguments[2..], [odd.to_string_lossy().into_owned(), HELPER.into(), "501".into(), "Perché?".into()]);
        let (_, arguments) = remove_command("p");
        assert_eq!(arguments[2..], [HELPER.to_string(), "p".to_string()]);
    }

    #[test]
    fn an_old_or_missing_reader_is_not_used() {
        let dir = std::env::temp_dir().join(format!("wl-reader-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (installed, bundled) = (dir.join("installed"), dir.join("bundled"));
        std::fs::write(&bundled, "v2").unwrap();
        assert!(!is_current(&installed, &bundled));
        std::fs::write(&installed, "v1").unwrap();
        assert!(!is_current(&installed, &bundled));
        std::fs::write(&installed, "v2").unwrap();
        assert!(is_current(&installed, &bundled));
    }
}
