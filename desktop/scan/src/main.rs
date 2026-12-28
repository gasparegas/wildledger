use std::path::PathBuf;

fn main() {
    let input = std::env::args_os().nth(1).map(PathBuf::from).unwrap_or_default();
    println!("{}", wildledger_scan::run(&input, wildledger_scan::memory::open_arena));
}
