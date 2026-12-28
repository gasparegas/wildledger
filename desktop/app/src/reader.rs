//! The optional installed reader: one password now, none afterwards.
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const HELPER: &str = "/Library/PrivilegedHelperTools/io.github.gasparegas.wildledger-scan";

/// Arguments: the bundled reader, where it goes, who may use it, the hash it
/// must have, the sentence shown. The copy is checked while only root can touch
/// it, and an older one loses its rights before it is removed, links included.
const INSTALL: &str = r#"on run argv
set {source, helper, who, hash, sentence} to argv
set h to quoted form of helper
set n to quoted form of (helper & ".new")
set u to quoted form of (helper & ".uid")
set d to "/Library/PrivilegedHelperTools"
set steps to "umask 022 && /bin/mkdir -p " & d & " && test -n \"$(/usr/bin/find " & d & " -maxdepth 0 -user root ! -perm +022)\""
set steps to steps & " && /bin/rm -f " & n & " && /usr/bin/install -o root -g wheel -m 700 " & quoted form of source & " " & n
set steps to steps & " && test \"$(/usr/bin/shasum -a 256 " & n & " | /usr/bin/cut -c1-64)\" = " & quoted form of hash
set steps to steps & " && { test ! -e " & h & " || /bin/chmod 0 " & h & "; } && /bin/rm -f " & h & " " & u
set steps to steps & " && /bin/echo " & quoted form of who & " > " & u & " && /bin/chmod 4755 " & n & " && /bin/mv " & n & " " & h
do shell script steps with prompt sentence with administrator privileges
end run"#;

const REMOVE: &str = r#"on run argv
set {helper, sentence} to argv
set h to quoted form of helper
set steps to "{ test ! -e " & h & " || /bin/chmod 0 " & h & "; } && /bin/rm -f " & h
set steps to steps & " " & quoted form of (helper & ".uid") & " " & quoted form of (helper & ".new")
do shell script steps with prompt sentence with administrator privileges
end run"#;

fn script(code: &str, values: &[&str]) -> (PathBuf, Vec<String>) {
    let arguments = ["-e", code].iter().chain(values).map(|s| s.to_string()).collect();
    ("/usr/bin/osascript".into(), arguments)
}

fn hash(program: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(program).iter().map(|b| format!("{b:02x}")).collect()
}

pub fn install_command(bundled: &Path, user: u32, program: &[u8], prompt: &str) -> (PathBuf, Vec<String>) {
    script(INSTALL, &[&bundled.to_string_lossy(), HELPER, &user.to_string(), &hash(program), prompt])
}

pub fn remove_command(prompt: &str) -> (PathBuf, Vec<String>) {
    script(REMOVE, &[HELPER, prompt])
}

/// Installed by `owner` with its rights intact, for this person, and the same
/// program this version of the app carries. Anything less and the password
/// window is used instead.
pub fn is_usable(installed: &Path, program: &[u8], owner: u32, user: u32) -> bool {
    use std::os::unix::fs::MetadataExt;
    let Ok(info) = std::fs::symlink_metadata(installed) else { return false };
    let mut allowed = installed.as_os_str().to_owned();
    allowed.push(".uid");
    info.is_file()
        && info.uid() == owner
        && info.mode() & 0o7777 == 0o4755
        && std::fs::read_to_string(allowed).is_ok_and(|t| t.trim() == user.to_string())
        && std::fs::read(installed).is_ok_and(|found| found == program)
}

pub fn user() -> u32 {
    extern "C" {
        fn getuid() -> u32;
    }
    // SAFETY: only reads.
    unsafe { getuid() }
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

pub fn install(bundled: &Path, program: &[u8], prompt: &str) -> Result<(), String> {
    finish(install_command(bundled, user(), program, prompt))
}

pub fn remove(prompt: &str) -> Result<(), String> {
    finish(remove_command(prompt))
}

/// Run the installed reader, handing it the request on standard input.
pub fn start(request: &Path) -> Result<String, String> {
    let input = std::fs::File::open(request).map_err(|_| "scan_failed")?;
    // It reports how far it got on standard error, which goes into our own file.
    let progress = std::fs::OpenOptions::new().append(true).open(request.with_file_name("progress"));
    let out = Command::new(HELPER)
        .stdin(Stdio::from(input))
        .stderr(progress.map_or_else(|_| Stdio::null(), Stdio::from))
        .output()
        .map_err(|_| "scan_failed")?;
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
        let (command, arguments) = install_command(odd, 501, b"abc", "Perché?");
        assert_eq!(command, Path::new("/usr/bin/osascript"));
        assert_eq!(arguments[1], INSTALL);
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(arguments[2..], [&odd.to_string_lossy(), HELPER, "501", abc, "Perché?"]);
        let (_, arguments) = remove_command("p");
        assert_eq!(arguments[2..], [HELPER, "p"]);
    }

    #[test]
    fn only_an_intact_reader_of_this_person_is_used() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("wl-reader-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (file, uid_file) = (dir.join("reader"), dir.join("reader.uid"));
        let me = user();
        let mode = |m| std::fs::set_permissions(&file, std::fs::Permissions::from_mode(m)).unwrap();
        let _ = std::fs::remove_file(&file);
        assert!(!is_usable(&file, b"v2", me, me), "missing");
        std::fs::write(&file, "v2").unwrap();
        std::fs::write(&uid_file, format!("{me}\n")).unwrap();
        mode(0o4755);
        assert!(is_usable(&file, b"v2", me, me));
        assert!(!is_usable(&file, b"v3", me, me), "from an older app");
        assert!(!is_usable(&file, b"v2", me + 1, me), "not owned by the installer");
        assert!(!is_usable(&file, b"v2", me, me + 1), "installed for somebody else");
        mode(0o755);
        assert!(!is_usable(&file, b"v2", me, me), "lost its rights");
        mode(0o4755);
        std::fs::remove_file(&uid_file).unwrap();
        assert!(!is_usable(&file, b"v2", me, me), "nobody allowed");
    }
}
