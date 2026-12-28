use std::path::PathBuf;
use wildledger_scan::{caller, memory, run, run_piped, Caller};

fn main() {
    let (real, effective) = memory::ids();
    // Written by root next to the installed reader: who may use it.
    let allowed = std::env::current_exe().ok().and_then(|exe| {
        let mut file = exe.into_os_string();
        file.push(".uid");
        std::fs::read_to_string(file).ok()
    });
    let answer = match caller(real, effective, allowed.as_deref()) {
        Caller::Plain => {
            let input = std::env::args_os().nth(1).map(PathBuf::from).unwrap_or_default();
            run(&input, memory::open_arena)
        }
        Caller::Installed => run_piped(std::io::stdin().lock(), memory::open_arena),
        Caller::Refused => serde_json::json!({"ok": false, "error": "no_access"}),
    };
    println!("{answer}");
}
