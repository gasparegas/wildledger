// No console window on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(unix)]
mod reader;
mod arena;
mod scan_run;
mod slot;
mod store;

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::State;
use tauri_plugin_dialog::DialogExt;
use wildledger_core::{paths, Engine, Error};

/// The reader as built, to compare the installed one with.
const PROGRAM: &[u8] = include_bytes!(env!("SCAN_PROGRAM"));

/// The sentences of the system's password window stay here, out of the page's
/// reach, and come from the same file as every other text.
fn sentence(lang: &str, key: &str) -> String {
    let source = include_str!("../../../wildledger/web/i18n.js");
    let body = source.split_once("const TEXT = ").map_or("", |(_, b)| b.trim_end().trim_end_matches(';'));
    let text: Value = serde_json::from_str(body).unwrap_or_default();
    let found = text[lang][key].as_str().or_else(|| text["en"][key].as_str());
    found.unwrap_or("Wildledger").to_string()
}

#[derive(Default)]
struct Shared {
    engine: Mutex<slot::Slot>,
    scanning: AtomicBool,
    /// Where the running scan writes how far it got.
    progress: Mutex<Option<PathBuf>>,
}

impl Shared {
    /// Opened on first use, and again after Arena updates its cards.
    fn engine<T>(&self, work: impl FnOnce(&mut Engine) -> Result<T, Error>) -> Result<T, String> {
        let mut slot = self.engine.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        work(slot.engine(paths::card_database())?).map_err(|e| e.to_string())
    }
}

#[tauri::command(async)]
fn api(shared: State<Shared>, path: String, lang: String, body: Option<Value>) -> Result<Value, String> {
    shared.engine(|engine| engine.call(&path, &lang, body.as_ref()))
}

/// Ask where to save, then write. False when the person changes their mind.
fn save_as(app: &tauri::AppHandle, name: &str, bytes: &[u8]) -> Result<bool, String> {
    let Some(chosen) = app.dialog().file().set_file_name(name).blocking_save_file() else { return Ok(false) };
    let path = chosen.into_path().map_err(|e| e.to_string())?;
    std::fs::write(path, bytes).map_err(|e| e.to_string())?;
    Ok(true)
}

#[tauri::command(async)]
fn save_export(app: tauri::AppHandle, shared: State<Shared>, kind: String, lang: String) -> Result<bool, String> {
    let (name, bytes) = shared.engine(|engine| engine.export(&kind, &lang))?;
    save_as(&app, &name, &bytes)
}

#[tauri::command(async)]
fn save_image(app: tauri::AppHandle, bytes: Vec<u8>) -> Result<bool, String> {
    save_as(&app, "wildledger.png", &bytes)
}

#[tauri::command]
fn store_get(name: String) -> Result<Value, String> {
    store::get(&paths::data_dir(), &name)
}

#[tauri::command]
fn store_set(name: String, value: Value) -> Result<(), String> {
    store::set(&paths::data_dir(), &name, &value)
}

fn scan_program() -> Result<PathBuf, String> {
    let name = if cfg!(windows) { "wildledger-scan.exe" } else { "wildledger-scan" };
    let beside = std::env::current_exe().map_err(|_| "scan_failed")?.with_file_name(name);
    beside.is_file().then_some(beside).ok_or("scan_failed".into())
}

fn installed() -> bool {
    #[cfg(target_os = "macos")]
    return reader::is_usable(Path::new(reader::HELPER), PROGRAM, 0, reader::user());
    #[cfg(not(target_os = "macos"))]
    false
}

fn watch(shared: &Shared, input: &Path) {
    if let Ok(mut slot) = shared.progress.lock() {
        *slot = Some(input.with_file_name("progress"));
    }
}

/// Where the person is, for the guide.
#[tauri::command(async)]
fn arena_status(shared: State<Shared>) -> Value {
    let decks = shared.engine(|engine| Ok(engine.scan_input().is_some()));
    let database = decks.as_ref().err().is_none_or(|code| code != "no_database");
    serde_json::json!({"database": database, "running": arena::running(), "decks": decks.unwrap_or(false)})
}

#[tauri::command(async)]
fn open_releases() -> Result<(), String> {
    // A fixed address: the page cannot choose what gets opened.
    let opener = if cfg!(windows) { "explorer" } else { "/usr/bin/open" };
    quiet(opener).arg("https://github.com/gasparegas/wildledger/releases/latest").spawn().map_err(|_| "open_failed")?;
    Ok(())
}

#[tauri::command]
fn open_arena() -> Result<(), String> {
    arena::open()
}

#[tauri::command]
fn scan_progress(shared: State<Shared>) -> Option<u8> {
    scan_run::progress(shared.progress.lock().ok()?.as_deref()?)
}

fn scan(shared: &Shared, lang: &str, remember: bool) -> Result<Value, String> {
    let program = scan_program()?;
    // The engine is not held while the person types the password and the scan runs.
    let input = shared.engine(|engine| Ok(engine.scan_input()))?.ok_or("no_decks")?;
    let running = scan_run::arena_running();
    #[cfg(target_os = "macos")]
    {
        // Only install when there is something to read right after.
        if remember && running && !installed() {
            reader::install(&program, PROGRAM, &sentence(lang, "installPrompt"))?;
        }
        if installed() {
            match scan_run::collect(&input, running, |file| {
                watch(shared, file);
                reader::start(file)
            }) {
                // Refused or blocked: ask for the password as if nothing were installed.
                Err(code) if code == "no_access" || code == "scan_failed" => {}
                Err(code) => return Err(code),
                Ok(counts) => return shared.engine(|engine| engine.save_scan(&counts)),
            }
        }
    }
    let prompt = sentence(lang, "passwordPrompt");
    let counts = scan_run::collect(&input, running, |file| {
        watch(shared, file);
        scan_run::start(&program, file, &scan_run::hash(PROGRAM), &prompt)
    })?;
    shared.engine(|engine| engine.save_scan(&counts))
}

#[tauri::command(async)]
fn update_collection(shared: State<Shared>, lang: String, remember: bool) -> Result<Value, String> {
    if shared.scanning.swap(true, Ordering::SeqCst) {
        return Err("busy".into());
    }
    // Cleared even if the scan panics, or the button would stay busy until restart.
    struct Done<'a>(&'a std::sync::atomic::AtomicBool);
    impl Drop for Done<'_> {
        fn drop(&mut self) {
            self.0.store(false, Ordering::SeqCst);
        }
    }
    let _done = Done(&shared.scanning);
    scan(&shared, &lang, remember)
}

/// Whether this system can install the reader, and whether it has.
#[tauri::command]
fn reader_status() -> Value {
    let present = cfg!(target_os = "macos") && Path::new("/Library/PrivilegedHelperTools/io.github.gasparegas.wildledger-scan").exists();
    serde_json::json!({"supported": cfg!(target_os = "macos"), "installed": installed(), "present": present})
}

#[tauri::command(async)]
fn remove_reader(lang: String) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    return reader::remove(&sentence(&lang, "removePrompt"));
    #[cfg(not(target_os = "macos"))]
    Err(sentence(&lang, "errFailed"))
}

/// A program started without a console window flashing up on Windows.
pub fn quiet(program: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
    #[allow(unused_mut)]
    let mut command = std::process::Command::new(program);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000); // CREATE_NO_WINDOW
    command
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Shared::default())
        .invoke_handler(tauri::generate_handler![api, save_export, save_image, store_get, store_set, update_collection,
                                                 reader_status, remove_reader, scan_progress,
                                                 arena_status, open_arena, open_releases])
        .run(tauri::generate_context!())
        .expect("the window could not be opened");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_its_password_sentences() {
        for lang in ["en", "it", "fr", "de", "es", "pt", "ja", "ko"] {
            for key in ["installPrompt", "passwordPrompt", "removePrompt"] {
                let found = sentence(lang, key);
                assert!(found.len() > 20, "{lang} {key}");
                assert!(lang == "en" || found != sentence("en", key), "{lang} {key}");
            }
        }
    }
}
