//! Ereignisse zwischen Kern und Oberfläche.
//!
//! Jeder Auslöser (Hotkey, Tray-Menü, später LoL-API oder Bilderkennung) erzeugt
//! dieselbe [`ClipRequest`]. Die Oberfläche (heute Tray, später Tauri) hört nur auf
//! [`EngineEvent`]s.

use std::path::PathBuf;

use chrono::{DateTime, Local};

use crate::clock::{self, Ticks};

/// Wer den Clip ausgelöst hat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trigger {
    Hotkey,
    Tray,
    /// Automatische Erkennung (Phase 3), mit einer kurzen Beschreibung, z. B. "LoL Pentakill".
    Auto(String),
}

#[derive(Debug, Clone)]
pub struct ClipRequest {
    /// Zeitpunkt des Auslösens auf der gemeinsamen Uhr.
    pub at: Ticks,
    /// Lokale Uhrzeit des Auslösens (für den Dateinamen).
    pub wall: DateTime<Local>,
    pub trigger: Trigger,
}

impl ClipRequest {
    pub fn now(trigger: Trigger) -> Self {
        ClipRequest { at: clock::now(), wall: Local::now(), trigger }
    }
}

#[derive(Debug, Clone)]
pub enum EngineEvent {
    /// Aufnahme läuft (nach Start oder Neustart von FFmpeg).
    RecordingStarted { encoder: String, width: u32, height: u32, fps: u32 },
    /// Aufnahme unterbrochen (FFmpeg abgestürzt, wird neu gestartet).
    RecordingInterrupted { reason: String },
    /// Hotkey angenommen; der Clip wird nach dem Nachlauf gespeichert.
    ClipPending { trigger: Trigger, save_in_secs: f64 },
    /// Erneuter Hotkey hat den laufenden Nachlauf verlängert.
    ClipExtended { save_in_secs: f64 },
    ClipSaved(SavedClip),
    ClipFailed { reason: String },
    /// Schwerer Fehler, Aufnahme ist gestoppt.
    Fatal { reason: String },
}

#[derive(Debug, Clone)]
pub struct SavedClip {
    pub path: PathBuf,
    /// Gesamtlänge in Sekunden.
    pub duration_secs: f64,
    /// Wie viele Sekunden vor dem (ersten) Auslösen der Clip beginnt.
    pub before_secs: f64,
    /// Wie viele Sekunden nach dem (letzten) Auslösen der Clip endet.
    pub after_secs: f64,
    /// War weniger Material im Buffer als verlangt?
    pub truncated: bool,
    pub audio_tracks: usize,
    pub size_bytes: u64,
}
