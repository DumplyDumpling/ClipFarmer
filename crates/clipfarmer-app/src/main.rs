//! ClipFarmer – Tray-Programm.
//!
//! Dünne Schicht über `clipfarmer-core`: Tray-Symbol, globaler Hotkey,
//! Benachrichtigungen. Die ganze Aufnahme-Logik steckt im Kern.

// Im Release-Build kein Konsolenfenster (mit --console hängt es sich an das Terminal).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod notify;
mod tray;
mod winutil;

use std::fs::File;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow};
use clipfarmer_core::config::Notification;
use clipfarmer_core::{ClipRequest, Config, Engine, EngineEvent, Trigger, paths};
use crossbeam_channel::{Receiver, Sender};
use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use tray_icon::menu::{MenuEvent, MenuId};
use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, GetMessageW, MSG, TranslateMessage};

use crate::tray::{Tray, TrayState};

enum AppMsg {
    Clip(ClipRequest),
    Menu(MenuId),
    Engine(EngineEvent),
    EngineStarted(Result<Engine, String>),
    Quit,
}

/// Schickt eine Nachricht an die Hauptschleife und weckt sie.
#[derive(Clone)]
struct Waker {
    tx: Sender<AppMsg>,
    thread_id: u32,
}

impl Waker {
    fn send(&self, m: AppMsg) {
        let _ = self.tx.send(m);
        winutil::wake(self.thread_id);
    }
}

#[derive(Default)]
struct Args {
    config: Option<PathBuf>,
    console: bool,
    list_devices: bool,
    /// Nur zum Testen: Clip nach N Sekunden auslösen (mehrfach möglich).
    trigger_after: Vec<f64>,
    /// Nur zum Testen: nach N Sekunden beenden.
    exit_after: Option<f64>,
}

impl Args {
    fn parse() -> Result<Args> {
        let mut a = Args::default();
        let mut it = std::env::args().skip(1);
        while let Some(arg) = it.next() {
            let mut num = |name: &str| -> Result<f64> {
                it.next()
                    .and_then(|v| v.parse().ok())
                    .ok_or_else(|| anyhow!("{name} erwartet eine Zahl (Sekunden)"))
            };
            match arg.as_str() {
                "--config" => a.config = Some(it.next().context("--config erwartet einen Pfad")?.into()),
                "--console" => a.console = true,
                "--list-audio-devices" => {
                    a.list_devices = true;
                    a.console = true;
                }
                "--trigger-after" => a.trigger_after.push(num("--trigger-after")?),
                "--exit-after" => a.exit_after = Some(num("--exit-after")?),
                "-h" | "--help" => {
                    winutil::attach_console();
                    println!(
                        "ClipFarmer – Replay-Buffer-Clipper\n\n\
                         Optionen:\n  --config <pfad>         andere Konfigurationsdatei\n  \
                         --console               Log zusätzlich im Terminal ausgeben\n  \
                         --list-audio-devices    Audiogeräte auflisten\n  \
                         --trigger-after <s>     (Test) Clip nach s Sekunden auslösen, mehrfach möglich\n  \
                         --exit-after <s>        (Test) nach s Sekunden beenden"
                    );
                    std::process::exit(0);
                }
                other => return Err(anyhow!("Unbekannte Option: {other} (siehe --help)")),
            }
        }
        Ok(a)
    }
}

fn init_logging(level: &str, console: bool) {
    use tracing_subscriber::EnvFilter;
    use tracing_subscriber::fmt::writer::MakeWriterExt;

    let dir = paths::data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let log = dir.join("clipfarmer.log");
    let _ = std::fs::rename(&log, dir.join("clipfarmer.old.log"));
    let filter = EnvFilter::try_new(format!("{level},global_hotkey=warn,tray_icon=warn,muda=warn"))
        .unwrap_or_else(|_| EnvFilter::new("info"));
    let builder = tracing_subscriber::fmt().with_env_filter(filter).with_ansi(false).with_target(false);
    match File::create(&log) {
        Ok(f) if console => builder.with_writer(Mutex::new(f).and(std::io::stderr)).init(),
        Ok(f) => builder.with_writer(Mutex::new(f)).init(),
        Err(_) => builder.with_writer(std::io::stderr).init(),
    }
}

/// "Ctrl+Shift+F9" → HotKey. Erlaubt zusätzlich "Win" als Modifier.
fn parse_hotkey(s: &str) -> Result<HotKey> {
    let norm: Vec<String> = s
        .split('+')
        .map(|t| {
            let t = t.trim();
            match t.to_ascii_lowercase().as_str() {
                "win" | "windows" => "Super".to_string(),
                _ => t.to_string(),
            }
        })
        .collect();
    norm.join("+")
        .parse::<HotKey>()
        .map_err(|e| anyhow!("Hotkey \"{s}\" ungültig: {e}"))
}

struct App {
    cfg: Config,
    config_path: PathBuf,
    engine: Option<Engine>,
    /// Engine wird gerade im Hintergrund gestartet (Encoder-Test). Nur dann muss
    /// "Beenden" auf `EngineStarted` warten.
    starting: bool,
    /// Die Engine läuft, aber FFmpeg startet nach einer Unterbrechung neu (nur Anzeige).
    restarting: bool,
    quitting: bool,
    tray: Tray,
    hk_manager: GlobalHotKeyManager,
    hotkey: Option<HotKey>,
    waker: Waker,
    events_tx: Sender<EngineEvent>,
    pending_clips: u32,
    recording_label: Option<String>,
    last_hotkey: Option<Instant>,
}

impl App {
    fn notification(&self) -> Notification {
        self.cfg.general.notification
    }

    fn register_hotkey(&mut self) {
        if let Some(old) = self.hotkey.take() {
            let _ = self.hk_manager.unregister(old);
        }
        let result = parse_hotkey(&self.cfg.general.hotkey).and_then(|hk| {
            self.hk_manager
                .register(hk)
                .map_err(|e| anyhow!("Hotkey {} nicht registrierbar (von anderem Programm belegt?): {e}", self.cfg.general.hotkey))?;
            Ok(hk)
        });
        match result {
            Ok(hk) => {
                tracing::info!("Hotkey: {}", self.cfg.general.hotkey);
                self.hotkey = Some(hk);
                self.tray.set_hotkey_label(&self.cfg.general.hotkey);
            }
            Err(e) => {
                tracing::error!("{e:#}");
                notify::error(self.notification(), "ClipFarmer: Hotkey-Problem", &format!("{e:#}"));
                self.tray.set_hotkey_label("kein Hotkey");
            }
        }
    }

    fn start_engine(&mut self) {
        self.starting = true;
        self.recording_label = None;
        self.tray.set_state(TrayState::Starting, "Startet (Encoder-Test) …");
        let (cfg, tx, w) = (self.cfg.clone(), self.events_tx.clone(), self.waker.clone());
        std::thread::Builder::new()
            .name("engine-start".into())
            .spawn(move || {
                let r = Engine::start_with_events(cfg, tx).map_err(|e| format!("{e:#}"));
                w.send(AppMsg::EngineStarted(r));
            })
            .expect("Thread starten");
    }

    fn stop_engine(&mut self) {
        if let Some(e) = self.engine.take() {
            self.tray.set_state(TrayState::Starting, "Beende Aufnahme …");
            e.shutdown();
        }
        self.pending_clips = 0;
        self.restarting = false;
    }

    fn refresh_tray(&mut self) {
        let (state, text) = if self.pending_clips > 0 {
            (TrayState::Clipping, "Clip wird aufgenommen …".to_string())
        } else if let Some(l) = &self.recording_label {
            (TrayState::Recording, l.clone())
        } else if self.starting {
            (TrayState::Starting, "Startet …".to_string())
        } else if self.restarting {
            (TrayState::Starting, "Aufnahme startet neu …".to_string())
        } else {
            (TrayState::Problem, "Aufnahme läuft nicht".to_string())
        };
        self.tray.set_state(state, &text);
    }

    fn handle(&mut self, msg: AppMsg) {
        match msg {
            AppMsg::Clip(req) => {
                // Tastenwiederholung/Prellen abfangen.
                if req.trigger == Trigger::Hotkey {
                    if self.last_hotkey.is_some_and(|t| t.elapsed() < Duration::from_millis(400)) {
                        return;
                    }
                    self.last_hotkey = Some(Instant::now());
                }
                match &self.engine {
                    Some(e) => e.request(req),
                    None => notify::error(
                        self.notification(),
                        "ClipFarmer",
                        "Aufnahme läuft noch nicht – kein Clip möglich.",
                    ),
                }
            }
            AppMsg::Menu(id) => self.handle_menu(id),
            AppMsg::Engine(ev) => self.handle_engine_event(ev),
            AppMsg::EngineStarted(r) => {
                self.starting = false;
                match r {
                    Ok(engine) => {
                        if self.quitting {
                            engine.shutdown();
                        } else {
                            self.engine = Some(engine);
                            self.tray.set_state(TrayState::Starting, "Aufnahme startet …");
                        }
                    }
                    Err(e) => {
                        tracing::error!("Start fehlgeschlagen: {e}");
                        self.tray.set_state(TrayState::Problem, "Fehler – siehe Log");
                        notify::error(self.notification(), "ClipFarmer konnte nicht starten", &e);
                    }
                }
            }
            AppMsg::Quit => self.quitting = true,
        }
    }

    fn handle_menu(&mut self, id: MenuId) {
        let t = &self.tray;
        if id == t.id_clip {
            self.handle(AppMsg::Clip(ClipRequest::now(Trigger::Tray)));
        } else if id == t.id_folder {
            winutil::open_folder(&self.cfg.output_dir());
        } else if id == t.id_config {
            winutil::open_text(&self.config_path);
        } else if id == t.id_log {
            winutil::open_text(&paths::data_dir().join("clipfarmer.log"));
        } else if id == t.id_reload {
            self.reload_config();
        } else if id == t.id_quit {
            tracing::info!("Beenden über das Tray-Menü");
            self.quitting = true;
        }
    }

    fn reload_config(&mut self) {
        if self.starting {
            tracing::info!("Neu laden übersprungen: Aufnahme startet gerade");
            notify::info(self.notification(), "ClipFarmer", "Startet gerade – bitte gleich noch einmal neu laden.");
            return;
        }
        match Config::load_or_create(&self.config_path) {
            Ok(cfg) => {
                tracing::info!("Konfiguration neu geladen");
                self.stop_engine();
                self.cfg = cfg;
                self.register_hotkey();
                self.start_engine();
            }
            Err(e) => {
                tracing::error!("{e:#}");
                notify::error(self.notification(), "Konfiguration fehlerhaft", &format!("{e:#}"));
            }
        }
    }

    fn handle_engine_event(&mut self, ev: EngineEvent) {
        let n = self.notification();
        match ev {
            EngineEvent::RecordingStarted { encoder, width, height, fps } => {
                self.recording_label = Some(format!("Aufnahme läuft · {encoder} · {width}×{height} · {fps} fps"));
                self.restarting = false;
            }
            EngineEvent::RecordingInterrupted { reason } => {
                tracing::warn!("Aufnahme unterbrochen: {reason}");
                self.recording_label = None;
                self.restarting = true; // Recorder startet selbst neu
            }
            EngineEvent::ClipPending { save_in_secs, .. } => {
                self.pending_clips += 1;
                notify::info(n, "Clip vorgemerkt", &format!("Wird in {save_in_secs:.0} s gespeichert."));
            }
            EngineEvent::ClipExtended { save_in_secs } => {
                notify::info(n, "Clip verlängert", &format!("Wird in {save_in_secs:.0} s gespeichert."));
            }
            EngineEvent::ClipSaved(s) => {
                self.pending_clips = self.pending_clips.saturating_sub(1);
                let name = s.path.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
                let mut text = format!(
                    "{name}\n{:.0} s ({:.0} s davor + {:.0} s danach) · {:.0} MB",
                    s.duration_secs,
                    s.before_secs,
                    s.after_secs,
                    s.size_bytes as f64 / 1e6
                );
                if s.truncated {
                    text.push_str(" · Buffer war kürzer");
                }
                notify::success(n, "Clip gespeichert", &text);
            }
            EngineEvent::ClipFailed { reason } => {
                self.pending_clips = self.pending_clips.saturating_sub(1);
                notify::error(n, "Clip fehlgeschlagen", &reason);
            }
            EngineEvent::Fatal { reason } => {
                self.recording_label = None;
                self.restarting = false;
                notify::error(n, "Aufnahme gestoppt", &reason);
            }
        }
        self.refresh_tray();
    }
}

fn run(args: Args, cfg: Config, config_path: PathBuf) -> Result<()> {
    let (tx, rx): (Sender<AppMsg>, Receiver<AppMsg>) = crossbeam_channel::unbounded();
    let waker = Waker { tx, thread_id: winutil::current_thread_id() };

    // Hotkey- und Menü-Ereignisse kommen aus Fensterprozeduren dieses Threads.
    // Der Zeitstempel wird sofort genommen, nicht erst bei der Verarbeitung.
    let w = waker.clone();
    GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
        if e.state() == HotKeyState::Pressed {
            w.send(AppMsg::Clip(ClipRequest::now(Trigger::Hotkey)));
        }
    }));
    let w = waker.clone();
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| w.send(AppMsg::Menu(e.id)))));

    // Ereignisse aus dem Kern weiterreichen (ein Kanal für alle Engine-Neustarts).
    let (events_tx, events_rx) = crossbeam_channel::unbounded::<EngineEvent>();
    let w = waker.clone();
    std::thread::Builder::new().name("events".into()).spawn(move || {
        for ev in events_rx {
            w.send(AppMsg::Engine(ev));
        }
    })?;

    for secs in &args.trigger_after {
        let (w, secs) = (waker.clone(), *secs);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs_f64(secs));
            tracing::info!("Test-Auslöser nach {secs} s");
            w.send(AppMsg::Clip(ClipRequest::now(Trigger::Auto(format!("--trigger-after {secs}")))));
        });
    }
    if let Some(secs) = args.exit_after {
        let w = waker.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs_f64(secs));
            tracing::info!("Test-Ende nach {secs} s");
            w.send(AppMsg::Quit);
        });
    }

    let tray = Tray::new(&cfg.general.hotkey)?;
    let mut app = App {
        hk_manager: GlobalHotKeyManager::new().map_err(|e| anyhow!("Hotkey-System: {e}"))?,
        cfg,
        config_path,
        engine: None,
        starting: false,
        restarting: false,
        quitting: false,
        tray,
        hotkey: None,
        waker,
        events_tx,
        pending_clips: 0,
        recording_label: None,
        last_hotkey: None,
    };
    app.register_hotkey();
    app.start_engine();

    // Win32-Nachrichtenschleife: blockiert ohne CPU-Last, bis etwas passiert.
    let mut msg = MSG::default();
    loop {
        // SAFETY: Standard-Nachrichtenschleife des Threads, der Tray und Hotkey besitzt.
        let r = unsafe { GetMessageW(&mut msg, None, 0, 0) };
        if r.0 <= 0 {
            break;
        }
        if msg.hwnd.is_invalid() && msg.message == winutil::WM_WAKE {
            // Thread-Nachricht: nur Wecker, Inhalt kommt über den Kanal.
        } else {
            // SAFETY: msg stammt aus GetMessageW.
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        while let Ok(m) = rx.try_recv() {
            app.handle(m);
        }
        if app.quitting && !app.starting {
            break;
        }
    }

    tracing::info!("Beende ClipFarmer …");
    app.stop_engine();
    if let Some(hk) = app.hotkey.take() {
        let _ = app.hk_manager.unregister(hk);
    }
    drop(app);
    tracing::info!("Beendet.");
    Ok(())
}

fn main() {
    let args = match Args::parse() {
        Ok(a) => a,
        Err(e) => {
            winutil::attach_console();
            eprintln!("{e:#}");
            winutil::message_box("ClipFarmer", &format!("{e:#}"), true);
            std::process::exit(2);
        }
    };
    if args.console {
        winutil::attach_console();
    }
    if args.list_devices {
        println!("Ausgabegeräte (Systemsound):");
        for d in clipfarmer_core::audio::list_devices(false) {
            println!("  {d}");
        }
        println!("Aufnahmegeräte (für audio.microphone_device):");
        for d in clipfarmer_core::audio::list_devices(true) {
            println!("  {d}");
        }
        return;
    }

    // Zuerst prüfen: eine zweite Instanz darf das Log der ersten nicht anfassen.
    let Some(_instance) = winutil::SingleInstance::acquire() else {
        eprintln!("ClipFarmer läuft bereits.");
        winutil::message_box("ClipFarmer", "ClipFarmer läuft bereits (Symbol im Infobereich der Taskleiste).", false);
        return;
    };

    let config_path = args.config.clone().unwrap_or_else(paths::default_config_path);
    let cfg = match Config::load_or_create(&config_path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{e:#}");
            winutil::message_box("ClipFarmer – Konfigurationsfehler", &format!("{e:#}"), true);
            std::process::exit(1);
        }
    };
    init_logging(&cfg.general.log_level, args.console);
    tracing::info!("ClipFarmer {} – Konfiguration: {}", env!("CARGO_PKG_VERSION"), config_path.display());

    if let Err(e) = run(args, cfg, config_path) {
        tracing::error!("{e:#}");
        winutil::message_box("ClipFarmer – Fehler", &format!("{e:#}"), true);
        std::process::exit(1);
    }
}
