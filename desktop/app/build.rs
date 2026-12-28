fn main() {
    // The reader is also built into the app, so that what gets installed with
    // rights is checked against what the app was built with.
    let manifest = std::env::var("CARGO_MANIFEST_DIR").expect("set by cargo");
    let target = std::env::var("TARGET").expect("set by cargo");
    let suffix = if target.contains("windows") { ".exe" } else { "" };
    let program = format!("{manifest}/binaries/wildledger-scan-{target}{suffix}");
    println!("cargo:rustc-env=SCAN_PROGRAM={program}");
    println!("cargo:rerun-if-changed={program}");
    tauri_build::build()
}
