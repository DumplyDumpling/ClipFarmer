//! ClipFarmer – Tray-Programm.
//!
//! Dünne Schicht über `clipfarmer-core`: Tray-Symbol, globaler Hotkey,
//! Benachrichtigungen. Die ganze Aufnahme-Logik steckt im Kern.

// Im Release-Build kein Konsolenfenster (mit --console hängt es sich an das Terminal).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod notify;
mod rawkeys;
mod tray;
mod winutil;

use std::fs::File;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow};
use clipfarmer_core::config::Notification;
use clipfarmer_core::ipc::{self, Request, Response, TrackStatus};
use clipfarmer_core::{ClipRequest, Config, Engine, EngineEvent, Trigger, paths};
use crossbeam_channel::{Receiver, Sender};
use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use tray_icon::TrayIconEvent;
use tray_icon::menu::{MenuEvent, MenuId};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, MSG, TranslateMessage,
};

use crate::tray::{Tray, TrayState};

enum AppMsg {
    Clip(ClipRequest),
    Menu(MenuId),
    Engine(EngineEvent),
    EngineStarted(Result<Engine, String>),
    /// Anfrage der Oberfläche über die Pipe; Antwort über den Kanal.
    Ipc(Request, Sender<Response>),
    OpenUi,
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
                "--config" => {
                    a.config = Some(it.next().context("--config erwartet einen Pfad")?.into())
                }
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
    let filter = EnvFilter::try_new(format!(
        "{level},global_hotkey=warn,tray_icon=warn,muda=warn"
    ))
    .unwrap_or_else(|_| EnvFilter::new("info"));
    let builder = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false)
        .with_target(false);
    match File::create(&log) {
        Ok(f) if console => builder
            .with_writer(Mutex::new(f).and(std::io::stderr))
            .init(),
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
    /// Kombination für den Raw-Input-Empfänger (None = aus).
    raw_target: rawkeys::Target,
    /// Raw-Input-Empfänger läuft.
    raw_ok: bool,
    waker: Waker,
    events_tx: Sender<EngineEvent>,
    pending_clips: u32,
    recording_label: Option<String>,
    last_hotkey: Option<Instant>,
    clips_saved: u32,
    last_clip: Option<String>,
    last_error: Option<String>,
}

impl App {
    fn notification(&self) -> Notification {
        self.cfg.general.notification
    }

    /// Meldet den Hotkey auf zwei Wegen an: `RegisterHotKey` (schluckt die Taste, geht
    /// fast überall) und Raw Input (geht auch in Spielen, die Hotkeys sperren, z. B. LoL).
    fn register_hotkey(&mut self) {
        if let Some(old) = self.hotkey.take() {
            let _ = self.hk_manager.unregister(old);
        }
        *self.raw_target.lock().unwrap() = None;
        let hk = match parse_hotkey(&self.cfg.general.hotkey) {
            Ok(hk) => hk,
            Err(e) => {
                tracing::error!("{e:#}");
                notify::error(
                    self.notification(),
                    "ClipFarmer: Hotkey-Problem",
                    &format!("{e:#}"),
                );
                self.tray.set_hotkey_label("kein Hotkey");
                return;
            }
        };
        let raw = if self.raw_ok {
            rawkeys::Combo::from_hotkey(&hk)
        } else {
            None
        };
        *self.raw_target.lock().unwrap() = raw;
        match self.hk_manager.register(hk) {
            Ok(()) => self.hotkey = Some(hk),
            Err(e) if raw.is_some() => {
                tracing::warn!(
                    "Hotkey {} ist von einem anderen Programm belegt ({e}); er wird nur über Raw Input erkannt",
                    self.cfg.general.hotkey
                );
            }
            Err(e) => {
                let msg = format!(
                    "Hotkey {} nicht registrierbar (von anderem Programm belegt?): {e}",
                    self.cfg.general.hotkey
                );
                tracing::error!("{msg}");
                notify::error(self.notification(), "ClipFarmer: Hotkey-Problem", &msg);
                self.tray.set_hotkey_label("kein Hotkey");
                return;
            }
        }
        tracing::info!(
            "Hotkey: {} (RegisterHotKey: {}, Raw Input: {})",
            self.cfg.general.hotkey,
            if self.hotkey.is_some() { "ja" } else { "nein" },
            if raw.is_some() { "ja" } else { "nein" }
        );
        self.tray.set_hotkey_label(&self.cfg.general.hotkey);
    }

    fn hotkey_active(&self) -> bool {
        self.hotkey.is_some() || self.raw_target.lock().unwrap().is_some()
    }

    fn start_engine(&mut self) {
        self.starting = true;
        self.recording_label = None;
        self.tray
            .set_state(TrayState::Starting, "Startet (Encoder-Test) …");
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
            self.tray
                .set_state(TrayState::Starting, "Beende Aufnahme …");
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
                    if self
                        .last_hotkey
                        .is_some_and(|t| t.elapsed() < Duration::from_millis(400))
                    {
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
                            self.tray
                                .set_state(TrayState::Starting, "Aufnahme startet …");
                        }
                    }
                    Err(e) => {
                        tracing::error!("Start fehlgeschlagen: {e}");
                        self.tray
                            .set_state(TrayState::Problem, "Fehler – siehe Log");
                        notify::error(self.notification(), "ClipFarmer konnte nicht starten", &e);
                    }
                }
            }
            AppMsg::Ipc(req, reply) => {
                let resp = self.handle_ipc(req);
                let _ = reply.send(resp);
            }
            AppMsg::OpenUi => open_ui(),
            AppMsg::Quit => self.quitting = true,
        }
    }

    fn handle_ipc(&mut self, req: Request) -> Response {
        match req {
            Request::Status => Response {
                ok: true,
                error: None,
                status: Some(self.status()),
            },
            Request::Clip => {
                self.handle(AppMsg::Clip(ClipRequest::now(Trigger::Tray)));
                Response::ok()
            }
            Request::Reload => match self.reload_config() {
                Ok(()) => Response::ok(),
                Err(e) => Response::err(e),
            },
            Request::Quit => {
                tracing::info!("Beenden über die Oberfläche");
                self.quitting = true;
                Response::ok()
            }
        }
    }

    fn status(&self) -> ipc::Status {
        let (state, text) = if self.pending_clips > 0 {
            ("clipping", "Clip wird aufgenommen …".to_string())
        } else if let Some(l) = &self.recording_label {
            ("recording", l.clone())
        } else if self.starting {
            ("starting", "Startet …".to_string())
        } else if self.restarting {
            ("restarting", "Aufnahme startet neu …".to_string())
        } else {
            ("problem", "Aufnahme läuft nicht".to_string())
        };
        let mut s = ipc::Status {
            state: state.into(),
            text,
            width: self.cfg.video.width,
            height: self.cfg.video.height,
            fps: self.cfg.video.fps,
            seconds_before: self.cfg.clip.seconds_before,
            seconds_after: self.cfg.clip.seconds_after,
            pending_clips: self.pending_clips,
            hotkey: if self.hotkey_active() {
                self.cfg.general.hotkey.clone()
            } else {
                String::new()
            },
            clips_saved: self.clips_saved,
            last_clip: self.last_clip.clone(),
            last_error: self.last_error.clone(),
            output_dir: self.cfg.output_dir().to_string_lossy().into_owned(),
            ..Default::default()
        };
        if let Some(e) = &self.engine {
            let st = e.status();
            s.encoder = st.encoder;
            s.buffered_secs = st.buffered_secs;
            s.tracks = st
                .audio_devices
                .into_iter()
                .map(|(name, device)| TrackStatus { name, device })
                .collect();
        }
        s
    }

    fn handle_menu(&mut self, id: MenuId) {
        let t = &self.tray;
        if id == t.id_ui {
            open_ui();
        } else if id == t.id_clip {
            self.handle(AppMsg::Clip(ClipRequest::now(Trigger::Tray)));
        } else if id == t.id_folder {
            winutil::open_folder(&self.cfg.output_dir());
        } else if id == t.id_config {
            winutil::open_text(&self.config_path);
        } else if id == t.id_log {
            winutil::open_text(&paths::data_dir().join("clipfarmer.log"));
        } else if id == t.id_reload {
            if let Err(e) = self.reload_config() {
                notify::info(self.notification(), "ClipFarmer", &e);
            }
        } else if id == t.id_quit {
            tracing::info!("Beenden über das Tray-Menü");
            self.quitting = true;
        }
    }

    fn reload_config(&mut self) -> Result<(), String> {
        if self.starting {
            tracing::info!("Neu laden übersprungen: Aufnahme startet gerade");
            return Err("Startet gerade – bitte gleich noch einmal neu laden.".into());
        }
        match Config::load_or_create(&self.config_path) {
            Ok(cfg) => {
                let restart = cfg.recording_differs(&self.cfg) || self.engine.is_none();
                tracing::info!(
                    "Konfiguration neu geladen{}",
                    if restart { "" } else { " (Aufnahme läuft weiter, Buffer bleibt)" }
                );
                if restart {
                    self.stop_engine();
                }
                self.cfg = cfg;
                self.register_hotkey();
                if restart {
                    self.start_engine();
                }
                Ok(())
            }
            Err(e) => {
                tracing::error!("{e:#}");
                notify::error(
                    self.notification(),
                    "Konfiguration fehlerhaft",
                    &format!("{e:#}"),
                );
                Err(format!("{e:#}"))
            }
        }
    }

    fn handle_engine_event(&mut self, ev: EngineEvent) {
        let n = self.notification();
        match ev {
            EngineEvent::RecordingStarted {
                encoder,
                width,
                height,
                fps,
            } => {
                self.recording_label = Some(format!(
                    "Aufnahme läuft · {encoder} · {width}×{height} · {fps} fps"
                ));
                self.restarting = false;
            }
            EngineEvent::RecordingInterrupted { reason } => {
                tracing::warn!("Aufnahme unterbrochen: {reason}");
                self.recording_label = None;
                self.restarting = true; // Recorder startet selbst neu
            }
            EngineEvent::ClipPending { save_in_secs, .. } => {
                self.pending_clips += 1;
                notify::info(
                    n,
                    "Clip vorgemerkt",
                    &format!("Wird in {save_in_secs:.0} s gespeichert."),
                );
            }
            EngineEvent::ClipExtended { save_in_secs } => {
                notify::info(
                    n,
                    "Clip verlängert",
                    &format!("Wird in {save_in_secs:.0} s gespeichert."),
                );
            }
            EngineEvent::ClipSaved(s) => {
                self.pending_clips = self.pending_clips.saturating_sub(1);
                self.clips_saved += 1;
                self.last_clip = Some(s.path.to_string_lossy().into_owned());
                self.last_error = None;
                let name = s
                    .path
                    .file_name()
                    .map(|f| f.to_string_lossy().into_owned())
                    .unwrap_or_default();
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
                self.last_error = Some(reason.clone());
                notify::error(n, "Clip fehlgeschlagen", &reason);
            }
            EngineEvent::Fatal { reason } => {
                self.recording_label = None;
                self.restarting = false;
                self.last_error = Some(reason.clone());
                notify::error(n, "Aufnahme gestoppt", &reason);
            }
        }
        self.refresh_tray();
    }
}

/// Startet die Oberfläche (liegt neben clipfarmer.exe). Läuft sie schon, holt sie
/// sich selbst in den Vordergrund (Einzelinstanz der Oberfläche).
fn open_ui() {
    let Some(ui) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.join("clipfarmer-ui.exe")))
    else {
        return;
    };
    if !ui.is_file() {
        winutil::message_box(
            "ClipFarmer",
            &format!("Oberfläche nicht gefunden:\n{}", ui.display()),
            true,
        );
        return;
    }
    if let Err(e) = std::process::Command::new(&ui).spawn() {
        tracing::error!("Oberfläche starten: {e}");
    }
}

fn run(args: Args, cfg: Config, config_path: PathBuf) -> Result<()> {
    let (tx, rx): (Sender<AppMsg>, Receiver<AppMsg>) = crossbeam_channel::unbounded();
    let waker = Waker {
        tx,
        thread_id: winutil::current_thread_id(),
    };

    // Hotkey- und Menü-Ereignisse kommen aus Fensterprozeduren dieses Threads.
    // Der Zeitstempel wird sofort genommen, nicht erst bei der Verarbeitung.
    let w = waker.clone();
    GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
        if e.state() == HotKeyState::Pressed {
            tracing::info!("Hotkey erkannt (RegisterHotKey)");
            w.send(AppMsg::Clip(ClipRequest::now(Trigger::Hotkey)));
        }
    }));
    let w = waker.clone();
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
        w.send(AppMsg::Menu(e.id))
    })));
    let w = waker.clone();
    TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
        if matches!(e, TrayIconEvent::DoubleClick { .. }) {
            w.send(AppMsg::OpenUi);
        }
    }));

    // Oberfläche: Anfragen über die Pipe im Hauptthread beantworten.
    let w = waker.clone();
    ipc::serve(move |req| {
        let (tx, rx) = crossbeam_channel::bounded(1);
        w.send(AppMsg::Ipc(req, tx));
        rx.recv_timeout(Duration::from_secs(15))
            .unwrap_or_else(|_| Response::err("Keine Antwort (beschäftigt)"))
    })?;

    // Ereignisse aus dem Kern weiterreichen (ein Kanal für alle Engine-Neustarts).
    let (events_tx, events_rx) = crossbeam_channel::unbounded::<EngineEvent>();
    let w = waker.clone();
    std::thread::Builder::new()
        .name("events".into())
        .spawn(move || {
            for ev in events_rx {
                w.send(AppMsg::Engine(ev));
            }
        })?;

    for secs in &args.trigger_after {
        let (w, secs) = (waker.clone(), *secs);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs_f64(secs));
            tracing::info!("Test-Auslöser nach {secs} s");
            w.send(AppMsg::Clip(ClipRequest::now(Trigger::Auto(format!(
                "--trigger-after {secs}"
            )))));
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

    // Zweiter Weg für den Hotkey (siehe rawkeys.rs).
    let raw_target: rawkeys::Target = Default::default();
    let w = waker.clone();
    let raw_ok = match rawkeys::spawn(raw_target.clone(), move || {
        tracing::info!("Hotkey erkannt (Raw Input)");
        w.send(AppMsg::Clip(ClipRequest::now(Trigger::Hotkey)));
    }) {
        Ok(()) => true,
        Err(e) => {
            tracing::warn!("{e:#} – Hotkey nur über RegisterHotKey");
            false
        }
    };

    let tray = Tray::new(&cfg.general.hotkey)?;
    let mut app = App {
        raw_target,
        raw_ok,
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
        clips_saved: 0,
        last_clip: None,
        last_error: None,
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
        println!("Aufnahmegeräte (für Tonspuren mit source = \"microphone\"):");
        for d in clipfarmer_core::audio::list_devices(true) {
            println!("  {d}");
        }
        return;
    }

    // Zuerst prüfen: eine zweite Instanz darf das Log der ersten nicht anfassen.
    let Some(_instance) = winutil::SingleInstance::acquire() else {
        eprintln!("ClipFarmer läuft bereits.");
        winutil::message_box(
            "ClipFarmer",
            "ClipFarmer läuft bereits (Symbol im Infobereich der Taskleiste).",
            false,
        );
        return;
    };

    let config_path = args
        .config
        .clone()
        .unwrap_or_else(paths::default_config_path);
    let cfg = match Config::load_or_create(&config_path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{e:#}");
            winutil::message_box("ClipFarmer – Konfigurationsfehler", &format!("{e:#}"), true);
            std::process::exit(1);
        }
    };
    init_logging(&cfg.general.log_level, args.console);
    tracing::info!(
        "ClipFarmer {} – Konfiguration: {}",
        env!("CARGO_PKG_VERSION"),
        config_path.display()
    );

    if let Err(e) = run(args, cfg, config_path) {
        tracing::error!("{e:#}");
        winutil::message_box("ClipFarmer – Fehler", &format!("{e:#}"), true);
        std::process::exit(1);
    }
}
