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
    /// Fenster im Vordergrund beim Auslösen (für "Spiel" in der Bibliothek).
    pub foreground: Option<Foreground>,
}

/// Vordergrundfenster: Prozess-ID und Titel. Der Prozessname wird erst beim
/// Speichern per Snapshot nachgeschlagen (kein Handle auf den Prozess).
#[derive(Debug, Clone)]
pub struct Foreground {
    pub pid: u32,
    pub title: String,
}

impl Foreground {
    pub fn now() -> Option<Self> {
        use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId};
        // SAFETY: Reine Abfragen; der Puffer lebt während des Aufrufs.
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.is_invalid() {
                return None;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            let mut buf = [0u16; 256];
            let n = GetWindowTextW(hwnd, &mut buf).max(0) as usize;
            Some(Foreground { pid, title: String::from_utf16_lossy(&buf[..n]) })
        }
    }

    /// Anzeigename des Spiels: der Fenstertitel, wenn er kurz ist (Spiele heißen
    /// meist wie ihr Fenster), sonst der Prozessname ohne ".exe". Desktop und
    /// ClipFarmer selbst ergeben `None`.
    pub fn game_name(&self) -> Option<String> {
        let procs = crate::procaudio::snapshot();
        let exe = procs.get(&self.pid).map(|p| p.exe.clone()).unwrap_or_default();
        let ignore = [
            "explorer.exe",
            "clipfarmer.exe",
            "clipfarmer-ui.exe",
            "SearchHost.exe",
            "StartMenuExperienceHost.exe",
            "ShellExperienceHost.exe",
            "LockApp.exe",
        ];
        if exe.is_empty() || ignore.iter().any(|i| crate::procaudio::exe_matches(&exe, i)) {
            return None;
        }
        let title = self.title.trim();
        if !title.is_empty() && title.chars().count() <= 40 {
            return Some(title.to_string());
        }
        Some(exe.strip_suffix(".exe").or(exe.strip_suffix(".EXE")).unwrap_or(&exe).to_string())
    }
}

impl ClipRequest {
    pub fn now(trigger: Trigger) -> Self {
        ClipRequest { at: clock::now(), wall: Local::now(), trigger, foreground: Foreground::now() }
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
    /// Spiel/Programm im Vordergrund beim Auslösen.
    pub game: Option<String>,
}
