//! Macro recorder/player: global input hook (rdev) -> timed event list -> replay.

use rdev::{Button, EventType, Key};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::Running;

/// One recorded input; `d` = microseconds since the previous event.
#[derive(Serialize, Deserialize, Clone)]
pub struct Ev {
    d: u64,
    e: EventType,
}

#[derive(Serialize, Deserialize)]
struct MacroFile {
    version: u32,
    events: Vec<Ev>,
}

#[derive(Serialize)]
pub struct Info {
    events: usize,
    duration_ms: u64,
}

#[derive(Default)]
pub struct MacroState {
    recording: Arc<AtomicBool>,
    playing: Arc<AtomicBool>,
    gen: Arc<AtomicU64>,
    events: Arc<Mutex<Vec<Ev>>>,
    last: Arc<Mutex<Option<SystemTime>>>,
    hook: OnceLock<()>,
}

impl MacroState {
    pub fn busy(&self) -> bool {
        self.recording.load(Ordering::SeqCst) || self.playing.load(Ordering::SeqCst)
    }
    fn info(&self) -> Info {
        info(&self.events.lock().unwrap())
    }
}

fn info(ev: &[Ev]) -> Info {
    Info { events: ev.len(), duration_ms: ev.iter().map(|e| e.d).sum::<u64>() / 1000 }
}

#[tauri::command]
pub fn macro_record_start(st: State<MacroState>, clicker: State<Running>) -> Result<(), String> {
    if st.busy() || clicker.0.load(Ordering::SeqCst) {
        return Err("busy".into());
    }
    // rdev's hook can't be removed, so start it once and gate it with `recording`
    let (rec, evs, last) = (st.recording.clone(), st.events.clone(), st.last.clone());
    st.hook.get_or_init(move || {
        std::thread::spawn(move || {
            let _ = rdev::listen(move |event| {
                if !rec.load(Ordering::SeqCst) {
                    return;
                }
                let mut last = last.lock().unwrap();
                let d = match *last {
                    Some(t) => event.time.duration_since(t).unwrap_or_default().as_micros() as u64,
                    None => 0, // first event plays immediately
                };
                *last = Some(event.time);
                evs.lock().unwrap().push(Ev { d, e: event.event_type });
            });
        });
    });
    st.events.lock().unwrap().clear();
    *st.last.lock().unwrap() = None;
    st.recording.store(true, Ordering::SeqCst);
    Ok(())
}

/// `via_button`: drop the STOP click; otherwise drop the hotkey's key presses.
#[tauri::command]
pub fn macro_record_stop(st: State<MacroState>, via_button: bool) -> Info {
    st.recording.store(false, Ordering::SeqCst);
    let mut ev = st.events.lock().unwrap();
    trim(&mut ev, via_button);
    info(&ev)
}

fn trim(ev: &mut Vec<Ev>, via_button: bool) {
    while matches!(ev.first().map(|e| &e.e), Some(EventType::KeyRelease(_) | EventType::ButtonRelease(_))) {
        ev.remove(0);
    }
    if via_button {
        if let Some(i) = ev.iter().rposition(|e| matches!(e.e, EventType::ButtonPress(Button::Left))) {
            ev.truncate(i);
        }
    } else {
        while matches!(ev.last().map(|e| &e.e), Some(EventType::KeyPress(_))) {
            ev.pop();
        }
    }
    if let Some(f) = ev.first_mut() {
        f.d = 0;
    }
}

/// `repeat` 0 = loop until stopped. Emits "macro_progress" (loop number) and "macro_stopped".
#[tauri::command]
pub fn macro_play(
    app: AppHandle,
    st: State<MacroState>,
    clicker: State<Running>,
    speed: f64,
    repeat: u64,
) -> Result<(), String> {
    if st.busy() || clicker.0.load(Ordering::SeqCst) {
        return Err("busy".into());
    }
    let events = st.events.lock().unwrap().clone();
    if events.is_empty() {
        return Err("nothing recorded".into());
    }
    let speed = speed.clamp(0.1, 10.0);
    let (flag, gen_ctr) = (st.playing.clone(), st.gen.clone());
    flag.store(true, Ordering::SeqCst);
    let gen = gen_ctr.fetch_add(1, Ordering::SeqCst) + 1;
    std::thread::spawn(move || {
        let alive = || flag.load(Ordering::SeqCst) && gen_ctr.load(Ordering::SeqCst) == gen;
        let mut held_keys: Vec<Key> = Vec::new();
        let mut held_btns: Vec<Button> = Vec::new();
        let mut loop_n = 0u64;
        'outer: while alive() && (repeat == 0 || loop_n < repeat) {
            loop_n += 1;
            let _ = app.emit("macro_progress", loop_n);
            for ev in &events {
                // sleep in short slices so STOP reacts fast even on long pauses
                let until = Instant::now() + Duration::from_micros((ev.d as f64 / speed) as u64);
                while let Some(left) = until.checked_duration_since(Instant::now()) {
                    if !alive() {
                        break 'outer;
                    }
                    std::thread::sleep(left.min(Duration::from_millis(30)));
                }
                if !alive() {
                    break 'outer;
                }
                match ev.e {
                    EventType::KeyPress(k) => held_keys.push(k),
                    EventType::KeyRelease(k) => held_keys.retain(|h| *h != k),
                    EventType::ButtonPress(b) => held_btns.push(b),
                    EventType::ButtonRelease(b) => held_btns.retain(|h| *h != b),
                    _ => {}
                }
                match ev.e {
                    EventType::MouseMove { x, y } => move_to(x.round() as i32, y.round() as i32),
                    ref e => {
                        let _ = rdev::simulate(e);
                    }
                }
            }
        }
        // never leave keys or buttons stuck down when stopped mid-macro
        for k in held_keys {
            let _ = rdev::simulate(&EventType::KeyRelease(k));
        }
        for b in held_btns {
            let _ = rdev::simulate(&EventType::ButtonRelease(b));
        }
        if gen_ctr.load(Ordering::SeqCst) == gen {
            flag.store(false, Ordering::SeqCst);
            let _ = app.emit("macro_stopped", ());
        }
    });
    Ok(())
}

/// Maps a desktop pixel to SendInput's 0..=65535 range over the whole virtual desktop.
/// rdev 0.5 skips the desktop origin (breaks monitors left of/above the main one) and adds +1.
fn normalize(p: i32, origin: i32, size: i32) -> i32 {
    let span = (size - 1).max(1) as i64;
    (((p - origin) as i64 * 65535 + span / 2) / span) as i32
}

/// Moves the cursor to an exact desktop pixel (same coordinates the hook recorded;
/// the process is per-monitor DPI aware, so these are real pixels on every monitor).
fn move_to(x: i32, y: i32) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_MOUSE, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_MOVE, MOUSEEVENTF_VIRTUALDESK,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, SetCursorPos, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
    };
    unsafe {
        let (vx, vy) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN));
        let (vw, vh) = (GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN));
        // real input event, so apps see a genuine mouse move...
        let mut input: INPUT = std::mem::zeroed();
        input.r#type = INPUT_MOUSE;
        input.Anonymous.mi.dx = normalize(x, vx, vw);
        input.Anonymous.mi.dy = normalize(y, vy, vh);
        input.Anonymous.mi.dwFlags = MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK;
        SendInput(1, &input, std::mem::size_of::<INPUT>() as i32);
        // ...then snap to the exact pixel (the 65535 scale can be off by 1 px on wide desktops)
        SetCursorPos(x, y);
    }
}

#[tauri::command]
pub fn macro_stop(st: State<MacroState>) {
    st.playing.store(false, Ordering::SeqCst);
}

fn dir(app: &AppHandle) -> Result<PathBuf, String> {
    let d = app.path().app_data_dir().map_err(|e| e.to_string())?.join("macros");
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    Ok(d)
}

/// Keeps names to plain characters so a name can never point outside the macros folder.
fn clean(name: &str) -> Result<String, String> {
    let n: String = name.chars().filter(|c| c.is_ascii_alphanumeric() || " _-".contains(*c)).collect();
    let n = n.trim().to_string();
    if n.is_empty() { Err("invalid name".into()) } else { Ok(n) }
}

#[tauri::command]
pub fn macro_list(app: AppHandle) -> Result<Vec<String>, String> {
    let mut names: Vec<String> = std::fs::read_dir(dir(&app)?)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok()?.path().file_name()?.to_str()?.strip_suffix(".json").map(String::from))
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    Ok(names)
}

#[tauri::command]
pub fn macro_save(app: AppHandle, st: State<MacroState>, name: String) -> Result<String, String> {
    let name = clean(&name)?;
    let events = st.events.lock().unwrap().clone();
    if events.is_empty() {
        return Err("nothing recorded".into());
    }
    let json = serde_json::to_string(&MacroFile { version: 1, events }).map_err(|e| e.to_string())?;
    std::fs::write(dir(&app)?.join(format!("{name}.json")), json).map_err(|e| e.to_string())?;
    Ok(name)
}

/// Loads by saved name, or by a full path picked in the file dialog.
#[tauri::command]
pub fn macro_load(
    app: AppHandle,
    st: State<MacroState>,
    name: Option<String>,
    path: Option<String>,
) -> Result<Info, String> {
    if st.busy() {
        return Err("busy".into());
    }
    let p = match (path, name) {
        (Some(p), _) => PathBuf::from(p),
        (None, Some(n)) => dir(&app)?.join(format!("{}.json", clean(&n)?)),
        _ => return Err("no file".into()),
    };
    let text = std::fs::read_to_string(&p).map_err(|e| e.to_string())?;
    // parse fully before replacing, so a bad file keeps the current macro
    let file: MacroFile = serde_json::from_str(&text).map_err(|_| "not a macro file".to_string())?;
    *st.events.lock().unwrap() = file.events;
    Ok(st.info())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(e: EventType) -> Ev {
        Ev { d: 5, e }
    }

    #[test]
    fn trims_stop_click_and_hotkey() {
        let base = vec![
            ev(EventType::KeyRelease(Key::KeyA)),
            ev(EventType::KeyPress(Key::KeyB)),
            ev(EventType::MouseMove { x: 1.0, y: 1.0 }),
        ];
        let mut b = base.clone();
        b.extend([ev(EventType::ButtonPress(Button::Left)), ev(EventType::MouseMove { x: 2.0, y: 2.0 }), ev(EventType::ButtonRelease(Button::Left))]);
        trim(&mut b, true);
        assert_eq!(b.len(), 2);
        assert_eq!(b[0].d, 0);

        let mut k = base.clone();
        k.extend([ev(EventType::KeyPress(Key::F6))]);
        trim(&mut k, false);
        assert_eq!(k.len(), 2);
    }

    #[test]
    fn normalize_covers_virtual_desktop() {
        // desktop from x=-1080 to 5359 (6440 px wide)
        assert_eq!(normalize(-1080, -1080, 6440), 0);
        assert_eq!(normalize(5359, -1080, 6440), 65535);
        assert_eq!(normalize(0, -1080, 6440), 10992); // primary monitor's left edge, not 0
    }

    /// Moves the real cursor: run with `cargo test -- --ignored`.
    /// Visits each monitor's corners/centre and checks the cursor lands exactly there.
    #[test]
    #[ignore]
    fn move_to_is_pixel_exact_on_every_monitor() {
        use windows_sys::Win32::Foundation::POINT;
        use windows_sys::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
        use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;
        unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) }; // as the app does
        let pts = std::env::var("PTS").expect("PTS=x,y;x,y");
        let mut orig: POINT = unsafe { std::mem::zeroed() };
        unsafe { GetCursorPos(&mut orig) };
        let mut bad = vec![];
        for p in pts.split(';') {
            let (x, y) = p.split_once(',').unwrap();
            let (x, y): (i32, i32) = (x.parse().unwrap(), y.parse().unwrap());
            move_to(x, y);
            std::thread::sleep(Duration::from_millis(30));
            let mut c: POINT = unsafe { std::mem::zeroed() };
            unsafe { GetCursorPos(&mut c) };
            if (c.x, c.y) != (x, y) {
                bad.push(format!("({x},{y}) -> ({},{})", c.x, c.y));
            }
        }
        move_to(orig.x, orig.y);
        assert!(bad.is_empty(), "off target: {bad:?}");
    }

    #[test]
    fn clean_blocks_paths() {
        assert_eq!(clean("..\\..\\evil/x").unwrap(), "evilx");
        assert!(clean("../").is_err());
    }
}
