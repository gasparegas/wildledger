// No console window on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod reader;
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

#[derive(Default)]
struct Shared {
    engine: Mutex<slot::Slot>,
    scanning: AtomicBool,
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

fn scan(shared: &Shared, prompt: &str, remember: bool) -> Result<Value, String> {
    let program = scan_program()?;
    // The engine is not held while the person types the password and the scan runs.
    let input = shared.engine(|engine| Ok(engine.scan_input()))?.ok_or("no_decks")?;
    let running = scan_run::arena_running();
    let mac = cfg!(target_os = "macos");
    let mut installed = mac && reader::is_current(Path::new(reader::HELPER), &program);
    // Only install when there is something to read right after.
    if mac && remember && !installed && running {
        reader::install(&program, prompt)?;
        installed = true;
    }
    let counts = scan_run::collect(&input, running, |file| {
        if installed {
            reader::start(file)
        } else {
            scan_run::start(&program, file, prompt)
        }
    })?;
    shared.engine(|engine| engine.save_scan(&counts))
}

#[tauri::command(async)]
fn update_collection(shared: State<Shared>, prompt: String, remember: bool) -> Result<Value, String> {
    if shared.scanning.swap(true, Ordering::SeqCst) {
        return Err("busy".into());
    }
    let result = scan(&shared, &prompt, remember);
    shared.scanning.store(false, Ordering::SeqCst);
    result
}

/// Whether this system can install the reader, and whether it has.
#[tauri::command]
fn reader_status() -> Value {
    let installed = scan_program().is_ok_and(|p| reader::is_current(Path::new(reader::HELPER), &p));
    serde_json::json!({"supported": cfg!(target_os = "macos"), "installed": installed,
                       "present": Path::new(reader::HELPER).exists()})
}

#[tauri::command(async)]
fn remove_reader(prompt: String) -> Result<(), String> {
    reader::remove(&prompt)
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Shared::default())
        .invoke_handler(tauri::generate_handler![api, save_export, save_image, store_get, store_set, update_collection,
                                                 reader_status, remove_reader])
        .run(tauri::generate_context!())
        .expect("the window could not be opened");
}
