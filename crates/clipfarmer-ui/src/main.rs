//! ClipFarmer – Oberfläche (Phase 2): Clip-Bibliothek, Zuschneiden, Export
//! (Discord), Einstellungen, Status. Läuft nur, solange das Fenster offen ist; die
//! Aufnahme macht weiterhin clipfarmer.exe im Hintergrund (Verbindung per Pipe).
//!
//! Das Frontend (ui/) ist bewusst schlichtes HTML ohne Design – erst Funktion.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod winshell;

use std::collections::{HashMap, HashSet};
use std::fmt::Display;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use clipfarmer_core::config::Config;
use clipfarmer_core::export::{self, ExportJob, Mode, TrackMix};
use clipfarmer_core::ipc::{self, Request, Response};
use clipfarmer_core::library::{self, ClipInfo};
use clipfarmer_core::{audio, paths, procaudio};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use windows::Win32::Foundation::HWND;

type R<T> = Result<T, String>;

fn err(e: impl Display) -> String {
    format!("{e:#}")
}

/// Zwischenspeicher der ffprobe-Ergebnisse, Schlüssel = Pfad, gültig solange
/// Größe und Änderungszeit gleich sind. Wird in library.json gesichert.
#[derive(Default, Serialize, Deserialize)]
struct ProbeCache {
    entries: HashMap<PathBuf, CacheEntry>,
}

#[derive(Clone, Serialize, Deserialize)]
struct CacheEntry {
    size: u64,
    modified: i64,
    info: ClipInfo,
}

struct UiState {
    cache: Mutex<ProbeCache>,
    thumb_tx: Mutex<Option<Sender<(PathBuf, f64)>>>,
    thumb_pending: Mutex<HashSet<PathBuf>>,
    exports: Mutex<HashMap<u32, Arc<AtomicBool>>>,
    next_export: AtomicU32,
    pruned_thumbs: AtomicBool,
}

fn cache_file() -> PathBuf {
    paths::data_dir().join("library.json")
}

fn load_config() -> R<Config> {
    Config::load_or_create(&paths::default_config_path()).map_err(err)
}

fn ffmpeg_path() -> R<PathBuf> {
    let cfg = load_config()?;
    paths::find_ffmpeg(cfg.general.ffmpeg_path.as_deref()).map_err(err)
}

fn sibling_exe(name: &str) -> R<PathBuf> {
    let exe = std::env::current_exe().map_err(err)?;
    Ok(exe.parent().map(|d| d.join(name)).unwrap_or_else(|| PathBuf::from(name)))
}

// ---------------------------------------------------------------------------
// Status / Hintergrundprogramm
// ---------------------------------------------------------------------------

/// Anfrage an clipfarmer.exe. Läuft es nicht: `ok = false`, `error = "not_running"`.
#[tauri::command(async)]
fn ipc_call(req: Request) -> Response {
    ipc::call(&req).unwrap_or_else(|_| Response::err("not_running"))
}

#[tauri::command(async)]
fn start_clipper() -> R<()> {
    let exe = sibling_exe("clipfarmer.exe")?;
    std::process::Command::new(&exe).spawn().map_err(|e| format!("{}: {e}", exe.display()))?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Bibliothek
// ---------------------------------------------------------------------------

#[derive(Serialize)]
struct ClipEntry {
    #[serde(flatten)]
    info: ClipInfo,
    thumb: Option<PathBuf>,
}

#[derive(Serialize)]
struct Library {
    dir: PathBuf,
    clips: Vec<ClipEntry>,
}

#[tauri::command(async)]
fn library_list(app: AppHandle, state: State<'_, UiState>) -> R<Library> {
    let cfg = load_config()?;
    let dir = cfg.output_dir();
    let thumbs = paths::thumbs_dir();
    let _ = std::fs::create_dir_all(&thumbs);
    let scope = app.asset_protocol_scope();
    let _ = scope.allow_directory(&dir, false);
    let _ = scope.allow_directory(&thumbs, false);

    let ffmpeg = ffmpeg_path()?;
    let ffprobe = paths::ffprobe_for(&ffmpeg);
    let files = library::scan(&dir);

    // Neue/geänderte Dateien parallel einlesen.
    let todo: Vec<PathBuf> = {
        let c = state.cache.lock().unwrap();
        files
            .iter()
            .filter(|p| {
                let stamp = library::file_stamp(p);
                c.entries.get(*p).is_none_or(|e| Some((e.size, e.modified)) != stamp)
            })
            .cloned()
            .collect()
    };
    if !todo.is_empty() {
        let results: Mutex<Vec<(PathBuf, ClipInfo)>> = Mutex::new(Vec::new());
        let next = AtomicU32::new(0);
        std::thread::scope(|s| {
            for _ in 0..6.min(todo.len()) {
                s.spawn(|| {
                    loop {
                        let i = next.fetch_add(1, Ordering::SeqCst) as usize;
                        let Some(p) = todo.get(i) else { break };
                        match library::probe(&ffprobe, p) {
                            Ok(info) => results.lock().unwrap().push((p.clone(), info)),
                            Err(e) => tracing::warn!("{}: {e:#}", p.display()),
                        }
                    }
                });
            }
        });
        let mut c = state.cache.lock().unwrap();
        for (p, info) in results.into_inner().unwrap() {
            c.entries.insert(p, CacheEntry { size: info.size_bytes, modified: info.modified, info });
        }
    }
    let clips: Vec<ClipEntry> = {
        let mut c = state.cache.lock().unwrap();
        // Einträge zu gelöschten Dateien desselben Ordners entfernen.
        c.entries.retain(|p, _| p.parent() != Some(dir.as_path()) || files.contains(p));
        if let Ok(json) = serde_json::to_vec(&*c) {
            let _ = std::fs::write(cache_file(), json);
        }
        files
            .iter()
            .filter_map(|p| c.entries.get(p).map(|e| e.info.clone()))
            .map(|info| {
                let thumb = library::thumbnail_path(&thumbs, &info.path).filter(|t| t.is_file());
                ClipEntry { info, thumb }
            })
            .collect()
    };
    if !state.pruned_thumbs.swap(true, Ordering::SeqCst) {
        library::prune_thumbnails(&thumbs, &files);
    }
    // Fehlende Vorschaubilder im Hintergrund erzeugen; Meldung per Ereignis.
    if let Some(tx) = state.thumb_tx.lock().unwrap().as_ref() {
        let mut pending = state.thumb_pending.lock().unwrap();
        for c in clips.iter().filter(|c| c.thumb.is_none()) {
            if pending.insert(c.info.path.clone()) {
                let _ = tx.send((c.info.path.clone(), c.info.duration_secs));
            }
        }
    }
    Ok(Library { dir, clips })
}

fn thumb_worker(app: AppHandle, rx: std::sync::mpsc::Receiver<(PathBuf, f64)>) {
    let Ok(ffmpeg) = ffmpeg_path() else { return };
    let thumbs = paths::thumbs_dir();
    for (clip, dur) in rx {
        let res = library::ensure_thumbnail(&ffmpeg, &thumbs, &clip, dur);
        if let Some(s) = app.try_state::<UiState>() {
            s.thumb_pending.lock().unwrap().remove(&clip);
        }
        match res {
            Ok(t) => {
                let _ = app.emit("thumb-ready", serde_json::json!({ "path": clip, "thumb": t }));
            }
            Err(e) => tracing::warn!("Vorschaubild {}: {e:#}", clip.display()),
        }
    }
}

/// JavaScript-Fehler der Oberfläche ins Log schreiben.
#[tauri::command(async)]
fn log_js(msg: String) {
    tracing::warn!("JS: {msg}");
}

/// Alle Tonspuren eines Clips als Einzeldateien für die Live-Mischung im Editor.
#[tauri::command(async)]
fn preview_tracks(app: AppHandle, path: PathBuf, tracks: usize) -> R<Vec<PathBuf>> {
    let dir = paths::preview_dir();
    let _ = app.asset_protocol_scope().allow_directory(&dir, false);
    library::extract_tracks(&ffmpeg_path()?, &dir, &path, tracks).map_err(|e| {
        tracing::warn!("Vorschau-Spuren {}: {e:#}", path.display());
        err(e)
    })
}

/// Nur Dateien im Clip-Ordner dürfen umbenannt/gelöscht werden.
fn check_in_library(path: &Path) -> R<()> {
    let dir = load_config()?.output_dir();
    if path.parent() != Some(dir.as_path()) || !path.is_file() {
        return Err(format!("{} liegt nicht im Clip-Ordner", path.display()));
    }
    Ok(())
}

#[tauri::command(async)]
fn clip_rename(path: PathBuf, new_name: String) -> R<PathBuf> {
    check_in_library(&path)?;
    let clean: String = new_name
        .trim()
        .trim_end_matches(".mp4")
        .chars()
        .map(|c| if "\\/:*?\"<>|".contains(c) || c.is_control() { '_' } else { c })
        .collect();
    if clean.is_empty() {
        return Err("Name darf nicht leer sein".into());
    }
    let target = path.with_file_name(format!("{clean}.mp4"));
    if target.exists() {
        return Err(format!("\"{clean}\" gibt es schon"));
    }
    std::fs::rename(&path, &target).map_err(err)?;
    Ok(target)
}

#[tauri::command(async)]
fn clip_delete(path: PathBuf) -> R<()> {
    check_in_library(&path)?;
    winshell::recycle(&path).map_err(err)
}

#[tauri::command(async)]
fn reveal(path: PathBuf) {
    winshell::reveal(&path);
}

#[tauri::command(async)]
fn open_path(path: PathBuf) {
    // Ordner im Explorer, Dateien mit dem Standardprogramm.
    let _ = std::process::Command::new("explorer.exe").arg(&path).spawn();
}

/// Datei aus dem Fenster ziehen. Synchron = im UI-Thread, solange die Maustaste
/// gedrückt ist.
#[tauri::command]
fn drag_file(window: WebviewWindow, path: PathBuf) -> R<()> {
    let hwnd = window.hwnd().map_err(err)?;
    winshell::drag_file(HWND(hwnd.0 as *mut _), &path).map_err(err)
}

#[tauri::command]
fn copy_file(path: PathBuf) -> R<()> {
    winshell::copy_file(&path).map_err(err)
}

// ---------------------------------------------------------------------------
// Export
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct ExportRequest {
    input: PathBuf,
    start: f64,
    end: f64,
    mode: Mode,
    mix: Vec<TrackMix>,
}

#[derive(Clone, Serialize)]
struct ExportDone {
    id: u32,
    ok: bool,
    path: Option<PathBuf>,
    size_bytes: u64,
    detail: String,
    error: Option<String>,
}

#[tauri::command(async)]
fn export_start(app: AppHandle, state: State<'_, UiState>, req: ExportRequest) -> R<u32> {
    let ffmpeg = ffmpeg_path()?;
    let info = {
        let c = state.cache.lock().unwrap();
        c.entries.get(&req.input).map(|e| e.info.clone())
    };
    let info = match info {
        Some(i) => i,
        None => library::probe(&paths::ffprobe_for(&ffmpeg), &req.input).map_err(err)?,
    };
    let suffix = match req.mode {
        Mode::TargetSize { .. } => "discord",
        _ => "schnitt",
    };
    let job = ExportJob {
        output: export::output_name(&req.input, suffix),
        input: req.input,
        start: req.start.max(0.0),
        end: req.end.min(info.duration_secs),
        mode: req.mode,
        mix: req.mix,
        source_height: info.height,
        source_fps: info.fps,
        source_bytes: info.size_bytes,
        source_duration: info.duration_secs,
    };
    let id = state.next_export.fetch_add(1, Ordering::SeqCst) + 1;
    let cancel = Arc::new(AtomicBool::new(false));
    state.exports.lock().unwrap().insert(id, cancel.clone());
    std::thread::spawn(move || {
        let mut last = Instant::now() - Duration::from_secs(1);
        let res = export::run(&ffmpeg, &job, &cancel, |p| {
            if last.elapsed() > Duration::from_millis(150) {
                last = Instant::now();
                let _ = app.emit("export-progress", serde_json::json!({ "id": id, "progress": p }));
            }
        });
        match &res {
            Ok(r) => tracing::info!("Export fertig: {} ({} Bytes)", r.path.display(), r.size_bytes),
            Err(e) => tracing::warn!("Export fehlgeschlagen: {e:#}"),
        }
        let done = match res {
            Ok(r) => ExportDone {
                id,
                ok: true,
                path: Some(r.path),
                size_bytes: r.size_bytes,
                detail: if r.video_kbps > 0 {
                    format!("{}p, {} kbit/s, {}", r.height, r.video_kbps, r.encoder)
                } else {
                    r.encoder
                },
                error: None,
            },
            Err(e) => ExportDone { id, ok: false, path: None, size_bytes: 0, detail: String::new(), error: Some(err(e)) },
        };
        if let Some(s) = app.try_state::<UiState>() {
            s.exports.lock().unwrap().remove(&id);
        }
        let _ = app.emit("export-done", done);
    });
    Ok(id)
}

#[tauri::command(async)]
fn export_cancel(state: State<'_, UiState>, id: u32) {
    if let Some(c) = state.exports.lock().unwrap().get(&id) {
        c.store(true, Ordering::SeqCst);
    }
}

// ---------------------------------------------------------------------------
// Einstellungen
// ---------------------------------------------------------------------------

#[derive(Serialize)]
struct SettingsData {
    config: Config,
    defaults: Config,
    path: PathBuf,
    autostart: bool,
    outputs: Vec<String>,
    inputs: Vec<String>,
    audio_apps: Vec<String>,
}

#[tauri::command(async)]
fn settings_get() -> R<SettingsData> {
    Ok(SettingsData {
        config: load_config()?,
        defaults: Config::default(),
        path: paths::default_config_path(),
        autostart: winshell::autostart_enabled(),
        outputs: audio::list_devices(false),
        inputs: audio::list_devices(true),
        audio_apps: procaudio::session_apps(),
    })
}

#[tauri::command(async)]
fn audio_apps() -> Vec<String> {
    procaudio::session_apps()
}

/// Prüft, schreibt config.toml und lässt das Hintergrundprogramm neu laden.
#[tauri::command(async)]
fn settings_save(config: Config, autostart: bool) -> R<String> {
    config.validate().map_err(err)?;
    let toml = config.to_toml().map_err(err)?;
    let text = format!(
        "# ClipFarmer-Konfiguration – geschrieben von der Oberfläche.\n\
         # Alle Schlüssel mit Erklärung: config.example.toml bzw. README.\n\n{toml}"
    );
    let path = paths::default_config_path();
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(err)?;
    }
    std::fs::write(&path, text).map_err(err)?;
    winshell::set_autostart(autostart, &sibling_exe("clipfarmer.exe")?).map_err(err)?;
    match ipc::call(&Request::Reload) {
        Ok(r) if r.ok => Ok("Gespeichert und übernommen.".into()),
        Ok(r) => Ok(format!("Gespeichert. Übernehmen: {}", r.error.unwrap_or_default())),
        Err(_) => Ok("Gespeichert. ClipFarmer läuft gerade nicht – gilt beim nächsten Start.".into()),
    }
}

#[tauri::command(async)]
fn pick_folder(app: AppHandle) -> Option<PathBuf> {
    use tauri_plugin_dialog::DialogExt;
    app.dialog().file().blocking_pick_folder().and_then(|p| p.into_path().ok())
}

fn init_logging() {
    let dir = paths::data_dir();
    let _ = std::fs::create_dir_all(&dir);
    // Anhängen statt überschreiben (Fehler sollen den Neustart überleben); ab 1 MB neu.
    let log = dir.join("clipfarmer-ui.log");
    if std::fs::metadata(&log).is_ok_and(|m| m.len() > 1_000_000) {
        let _ = std::fs::remove_file(&log);
    }
    if let Ok(f) = std::fs::OpenOptions::new().create(true).append(true).open(&log) {
        tracing_subscriber::fmt()
            .with_env_filter(tracing_subscriber::EnvFilter::new("info"))
            .with_ansi(false)
            .with_target(false)
            .with_writer(Mutex::new(f))
            .init();
    }
}

fn main() {
    init_logging();
    let cache: ProbeCache = std::fs::read(cache_file())
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .manage(UiState {
            cache: Mutex::new(cache),
            thumb_tx: Mutex::new(None),
            thumb_pending: Mutex::new(HashSet::new()),
            exports: Mutex::new(HashMap::new()),
            next_export: AtomicU32::new(0),
            pruned_thumbs: AtomicBool::new(false),
        })
        .setup(|app| {
            let (tx, rx) = std::sync::mpsc::channel();
            *app.state::<UiState>().thumb_tx.lock().unwrap() = Some(tx);
            let handle = app.handle().clone();
            std::thread::spawn(move || thumb_worker(handle, rx));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            ipc_call,
            start_clipper,
            library_list,
            clip_rename,
            clip_delete,
            reveal,
            open_path,
            preview_tracks,
            log_js,
            drag_file,
            copy_file,
            export_start,
            export_cancel,
            settings_get,
            settings_save,
            audio_apps,
            pick_folder,
        ])
        .run(tauri::generate_context!())
        .expect("ClipFarmer-Oberfläche starten");
}
