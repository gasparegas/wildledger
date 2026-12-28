use std::io::Read;
use std::path::PathBuf;
use wildledger_scan::{caller, memory, run, run_piped, Caller, UID_FILE};

fn main() {
    let (real, effective) = memory::ids();
    let allowed = std::fs::File::open(UID_FILE).ok().and_then(|file| {
        let mut text = String::new();
        file.take(32).read_to_string(&mut text).ok()?;
        Some(text)
    });
    let answer = match caller(real, effective, allowed.as_deref()) {
        Caller::Plain => {
            let input = std::env::args_os().nth(1).map(PathBuf::from).unwrap_or_default();
            run(&input, memory::open_arena)
        }
        Caller::Installed => {
            run_piped(std::io::stdin().lock(), memory::open_arena, &mut |percent| eprintln!("{percent}"))
        }
        Caller::Refused => serde_json::json!({"ok": false, "error": "no_access"}),
    };
    println!("{answer}");
}
