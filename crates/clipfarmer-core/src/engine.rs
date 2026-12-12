//! Fassade des Kerns: startet Aufnahme, Audio und Clipper, nimmt Clip-Anfragen an.
//!
//! Die Oberfläche (Tray heute, Tauri in Phase 2) und automatische Auslöser
//! (Phase 3) sprechen nur mit [`Engine`].

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result};
use crossbeam_channel::{Receiver, Sender};

use crate::audio::{AudioTrack, Source};
use crate::clip::{ClipContext, Clipper};
use crate::config::Config;
use crate::encoder::{self, Pipeline};
use crate::events::{ClipRequest, EngineEvent, Trigger};
use crate::paths;
use crate::recorder::Recorder;
use crate::ringbuffer::RingBuffer;

pub struct Engine {
    cfg: Arc<Config>,
    pipeline: Pipeline,
    session_dir: PathBuf,
    ring: RingBuffer,
    tracks: Arc<Vec<AudioTrack>>,
    recorder: Option<Recorder>,
    clipper: Option<Clipper>,
    events_tx: Sender<EngineEvent>,
}

/// Kurzinfo für Tooltip/Oberfläche.
#[derive(Debug, Clone)]
pub struct Status {
    pub encoder: String,
    pub buffered_secs: f64,
    pub audio_devices: Vec<(String, Option<String>)>,
}

impl Engine {
    /// Startet alles. Dauert 1–5 s (Encoder-Test).
    pub fn start(cfg: Config) -> Result<(Engine, Receiver<EngineEvent>)> {
        let (tx, rx) = crossbeam_channel::unbounded();
        let engine = Self::start_with_events(cfg, tx)?;
        Ok((engine, rx))
    }

    /// Wie [`Engine::start`], aber mit vorhandenem Ereigniskanal (für Neustart nach Config-Änderung).
    pub fn start_with_events(cfg: Config, events_tx: Sender<EngineEvent>) -> Result<Engine> {
        let cfg = Arc::new(cfg);
        let ffmpeg = paths::find_ffmpeg(cfg.general.ffmpeg_path.as_deref())?;
        tracing::info!("FFmpeg: {}", ffmpeg.display());

        let temp_root = cfg
            .general
            .temp_dir
            .as_deref()
            .map(paths::expand_env)
            .unwrap_or_else(paths::default_temp_root);
        cleanup_stale_sessions(&temp_root);
        let session_dir = temp_root.join(format!("session_{}", std::process::id()));
        let video_dir = session_dir.join("video");
        let audio_dir = session_dir.join("audio");
        std::fs::create_dir_all(&video_dir)
            .with_context(|| format!("Temp-Ordner {} anlegen", video_dir.display()))?;

        let pipeline = encoder::select(&cfg, &ffmpeg)?;
        let ring = RingBuffer::new();

        // Audio-Puffer etwas länger halten als Video: Clips beginnen am Keyframe davor.
        let keep_audio = cfg.buffer_seconds() + cfg.video.segment_seconds + 5;
        let mut tracks = Vec::new();
        let nonempty = |s: &Option<String>| s.clone().filter(|s| !s.trim().is_empty());
        if cfg.audio_system() {
            let src = Source::SystemLoopback(nonempty(&cfg.audio.system_device));
            tracks.push(AudioTrack::start(src, audio_dir.clone(), keep_audio, ring.clone())?);
        }
        if cfg.audio_mic() {
            let src = Source::Microphone(nonempty(&cfg.audio.microphone_device));
            tracks.push(AudioTrack::start(src, audio_dir.clone(), keep_audio, ring.clone())?);
        }
        let tracks = Arc::new(tracks);

        let recorder = Recorder::start(
            cfg.clone(),
            ffmpeg.clone(),
            pipeline.clone(),
            video_dir,
            ring.clone(),
            events_tx.clone(),
        );
        let clipper = Clipper::start(ClipContext {
            cfg: cfg.clone(),
            ffmpeg,
            ring: ring.clone(),
            tracks: tracks.clone(),
            work_dir: session_dir.clone(),
            events: events_tx.clone(),
        });

        Ok(Engine {
            cfg,
            pipeline,
            session_dir,
            ring,
            tracks,
            recorder: Some(recorder),
            clipper: Some(clipper),
            events_tx,
        })
    }

    pub fn config(&self) -> &Config {
        &self.cfg
    }

    /// Clip auslösen – von Hotkey, Tray oder (später) automatischer Erkennung.
    pub fn request_clip(&self, trigger: Trigger) {
        self.request(ClipRequest::now(trigger));
    }

    pub fn request(&self, req: ClipRequest) {
        if let Some(c) = &self.clipper {
            c.request(req);
        }
    }

    /// Ereigniskanal-Sender, z. B. für Auslöser in anderen Threads.
    pub fn events_sender(&self) -> Sender<EngineEvent> {
        self.events_tx.clone()
    }

    pub fn status(&self) -> Status {
        let buffered = match (self.ring.earliest_start(), self.ring.latest_end()) {
            (Some(a), Some(b)) => crate::clock::secs(b - a),
            _ => 0.0,
        };
        Status {
            encoder: self.pipeline.label(),
            buffered_secs: buffered,
            audio_devices: self
                .tracks
                .iter()
                .map(|t| (t.source.title().to_string(), t.device_name()))
                .collect(),
        }
    }

    /// Geordnetes Herunterfahren: ausstehende Clips speichern, Aufnahme stoppen,
    /// Temp-Ordner löschen.
    pub fn shutdown(mut self) {
        self.shutdown_inner();
    }

    fn shutdown_inner(&mut self) {
        if let Some(mut c) = self.clipper.take() {
            c.shutdown();
        }
        if let Some(mut r) = self.recorder.take() {
            r.stop();
        }
        for t in self.tracks.iter() {
            t.stop();
        }
        self.ring.clear();
        if self.session_dir.exists() {
            match std::fs::remove_dir_all(&self.session_dir) {
                Ok(()) => tracing::info!("Temp-Ordner gelöscht: {}", self.session_dir.display()),
                Err(e) => tracing::warn!("Temp-Ordner {} nicht gelöscht: {e}", self.session_dir.display()),
            }
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.shutdown_inner();
    }
}

/// Löscht Sitzungsordner früherer Läufe, deren Prozess nicht mehr läuft (z. B. nach Absturz).
fn cleanup_stale_sessions(root: &Path) {
    let Ok(rd) = std::fs::read_dir(root) else { return };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Some(pid) = name.strip_prefix("session_").and_then(|p| p.parse::<u32>().ok()) else {
            continue;
        };
        if pid == std::process::id() || process_alive(pid) {
            continue;
        }
        match std::fs::remove_dir_all(e.path()) {
            Ok(()) => tracing::info!("Alte Temp-Dateien entfernt: {}", e.path().display()),
            Err(err) => tracing::warn!("Alte Temp-Dateien {} nicht entfernt: {err}", e.path().display()),
        }
    }
}

fn process_alive(pid: u32) -> bool {
    use windows::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
    use windows::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    // SAFETY: Handle wird nur lokal benutzt und geschlossen.
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        let mut code = 0u32;
        let alive = GetExitCodeProcess(h, &mut code).is_ok() && code == STILL_ACTIVE.0 as u32;
        let _ = CloseHandle(h);
        alive
    }
}
