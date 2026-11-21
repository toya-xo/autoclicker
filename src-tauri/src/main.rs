#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod macros;

use enigo::{Button, Direction, Enigo, Mouse, Settings};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

#[derive(Default)]
struct Running(Arc<AtomicBool>, Arc<AtomicU64>);

/// `max_clicks` 0 = no limit. Emits "clicks" (count, at most every 50 ms) and "stopped".
#[tauri::command]
fn start(
    app: AppHandle,
    interval_ms: u64,
    button: String,
    max_clicks: u64,
    running: State<Running>,
    mac: State<macros::MacroState>,
) -> Result<(), String> {
    if mac.busy() {
        return Err("macro is busy".into());
    }
    let button = match button.as_str() {
        "left" => Button::Left,
        "right" => Button::Right,
        "middle" => Button::Middle,
        other => return Err(format!("unknown button: {other}")),
    };
    // swap returns the old value: already running -> do nothing
    if running.0.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    let flag = running.0.clone();
    // generation id: a quick stop+start must not leave the old thread clicking too
    let gen_ctr = running.1.clone();
    let gen = gen_ctr.fetch_add(1, Ordering::SeqCst) + 1;
    let interval = Duration::from_millis(interval_ms.max(1));
    std::thread::spawn(move || {
        let alive = || flag.load(Ordering::SeqCst) && gen_ctr.load(Ordering::SeqCst) == gen;
        let mut count: u64 = 0;
        let mut last_emit = Instant::now();
        if let Ok(mut enigo) = Enigo::new(&Settings::default()) {
            while alive() && (max_clicks == 0 || count < max_clicks) {
                let _ = enigo.button(button, Direction::Click);
                count += 1;
                // throttled so very fast intervals don't flood the UI
                if last_emit.elapsed() >= Duration::from_millis(50) {
                    let _ = app.emit("clicks", count);
                    last_emit = Instant::now();
                }
                std::thread::sleep(interval);
            }
        }
        if gen_ctr.load(Ordering::SeqCst) == gen {
            let _ = app.emit("clicks", count);
            flag.store(false, Ordering::SeqCst);
            let _ = app.emit("stopped", ());
        }
    });
    Ok(())
}

#[tauri::command]
fn stop(running: State<Running>) {
    running.0.store(false, Ordering::SeqCst);
}

#[tauri::command]
fn is_running(running: State<Running>) -> bool {
    running.0.load(Ordering::SeqCst)
}

/// Replaces the single toggle hotkey; `key` is like "F6" or "Ctrl+Shift+KeyK".
#[tauri::command]
fn set_hotkey(app: AppHandle, key: String) -> Result<(), String> {
    let shortcut: Shortcut = key.parse().map_err(|e| format!("{e}"))?;
    let gs = app.global_shortcut();
    gs.unregister_all().map_err(|e| e.to_string())?;
    gs.register(shortcut).map_err(|e| e.to_string())
}

fn main() {
    tauri::Builder::default()
        .manage(Running::default())
        .manage(macros::MacroState::default())
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    // only one shortcut is ever registered; the page owns the settings
                    if event.state == ShortcutState::Pressed {
                        let _ = app.emit("toggle", ());
                    }
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            start,
            stop,
            is_running,
            set_hotkey,
            macros::macro_record_start,
            macros::macro_record_stop,
            macros::macro_play,
            macros::macro_stop,
            macros::macro_list,
            macros::macro_save,
            macros::macro_load
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
