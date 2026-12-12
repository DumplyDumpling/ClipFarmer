//! Konfiguration aus einer TOML-Datei.
//!
//! Jeder Wert hat einen Standard, die Datei darf also leer sein oder nur einzelne
//! Werte enthalten. Unbekannte Schlüssel sind ein Fehler, damit sich Tippfehler
//! nicht still verstecken.

use std::fmt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::paths;

/// Inhalt einer frisch angelegten config.toml (alle Werte auskommentiert = Standard).
pub const EXAMPLE_CONFIG: &str = include_str!("../../../config.example.toml");

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub general: GeneralConfig,
    pub video: VideoConfig,
    pub clip: ClipConfig,
    pub audio: AudioConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct GeneralConfig {
    /// Globale Tastenkombination, z. B. "Ctrl+Shift+F9".
    pub hotkey: String,
    /// Rückmeldung nach dem Speichern.
    pub notification: Notification,
    /// Pfad zu ffmpeg.exe. Leer = automatisch suchen.
    pub ffmpeg_path: Option<PathBuf>,
    /// Ordner für den Ring-Buffer. Leer = %TEMP%\ClipFarmer.
    pub temp_dir: Option<PathBuf>,
    /// Priorität des FFmpeg-Prozesses.
    pub ffmpeg_priority: Priority,
    /// Log-Level: error, warn, info, debug, trace.
    pub log_level: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct VideoConfig {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    /// Videobitrate in kbit/s.
    pub bitrate_kbps: u32,
    pub encoder: EncoderChoice,
    /// Monitor-Index (0 = Hauptmonitor laut Desktop Duplication).
    pub monitor: u32,
    pub draw_mouse: bool,
    /// Länge eines Ring-Buffer-Segments in Sekunden; gleichzeitig der Keyframe-Abstand.
    /// Bestimmt die Schnittgenauigkeit am Clip-Anfang.
    pub segment_seconds: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct ClipConfig {
    pub seconds_before: u32,
    pub seconds_after: u32,
    /// Speicherordner; %VARIABLEN% werden ersetzt.
    pub output_dir: PathBuf,
    /// Verhalten bei erneutem Hotkey während des Nachlaufs.
    pub retrigger: Retrigger,
    /// Obergrenze für die Länge eines (verlängerten) Clips in Sekunden.
    pub max_clip_seconds: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct AudioConfig {
    pub enabled: bool,
    /// Systemsound (WASAPI-Loopback eines Ausgabegeräts).
    pub system: bool,
    /// Teil des Namens des Ausgabegeräts, dessen Ton aufgenommen wird.
    /// Leer = Standard-Ausgabegerät von Windows (folgt Gerätewechseln automatisch).
    pub system_device: Option<String>,
    /// Mikrofon als zweite Tonspur.
    pub microphone: bool,
    /// Teil des Gerätenamens, z. B. "Yeti". Leer = Standard-Aufnahmegerät.
    pub microphone_device: Option<String>,
    /// AAC-Bitrate pro Spur in kbit/s.
    pub bitrate_kbps: u32,
    /// Ton gegenüber dem Bild verschieben (ms). Positiv = Ton später, negativ = früher.
    /// Gleicht feste Latenzen aus, z. B. von Audio-Software wie SteelSeries Sonar.
    pub offset_ms: i32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum EncoderChoice {
    Auto,
    Nvenc,
    Amf,
    Qsv,
    X264,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Retrigger {
    /// Nachlauf verlängern: ein Clip von (erster Druck − davor) bis (letzter Druck + danach).
    Extend,
    /// Für jeden Druck einen eigenen Clip anlegen.
    Separate,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Notification {
    Toast,
    Sound,
    Both,
    None,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Priority {
    BelowNormal,
    Normal,
    AboveNormal,
    High,
}

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            hotkey: "Ctrl+Shift+F9".into(),
            notification: Notification::Both,
            ffmpeg_path: None,
            temp_dir: None,
            ffmpeg_priority: Priority::AboveNormal,
            log_level: "info".into(),
        }
    }
}

impl Default for VideoConfig {
    fn default() -> Self {
        Self {
            width: 1920,
            height: 1080,
            fps: 30,
            bitrate_kbps: 12_000,
            encoder: EncoderChoice::Auto,
            monitor: 0,
            draw_mouse: true,
            segment_seconds: 1,
        }
    }
}

impl Default for ClipConfig {
    fn default() -> Self {
        Self {
            seconds_before: 60,
            seconds_after: 30,
            output_dir: PathBuf::from(r"%USERPROFILE%\Videos\ClipFarmer"),
            retrigger: Retrigger::Extend,
            max_clip_seconds: 300,
        }
    }
}

impl Default for AudioConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            system: true,
            system_device: None,
            microphone: false,
            microphone_device: None,
            bitrate_kbps: 160,
            offset_ms: 0,
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            general: GeneralConfig::default(),
            video: VideoConfig::default(),
            clip: ClipConfig::default(),
            audio: AudioConfig::default(),
        }
    }
}

impl fmt::Display for EncoderChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            EncoderChoice::Auto => "auto",
            EncoderChoice::Nvenc => "nvenc",
            EncoderChoice::Amf => "amf",
            EncoderChoice::Qsv => "qsv",
            EncoderChoice::X264 => "x264",
        };
        f.write_str(s)
    }
}

impl Config {
    /// Liest die Datei. Fehlt sie, wird sie mit der kommentierten Vorlage angelegt.
    pub fn load_or_create(path: &Path) -> Result<Self> {
        if !path.exists() {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)
                    .with_context(|| format!("Ordner {} anlegen", dir.display()))?;
            }
            std::fs::write(path, EXAMPLE_CONFIG)
                .with_context(|| format!("{} anlegen", path.display()))?;
            tracing::info!("Neue Konfiguration angelegt: {}", path.display());
        }
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("{} lesen", path.display()))?;
        Self::from_toml(&text).with_context(|| format!("Fehler in {}", path.display()))
    }

    pub fn from_toml(text: &str) -> Result<Self> {
        let cfg: Config = toml::from_str(text)?;
        cfg.validate()?;
        Ok(cfg)
    }

    pub fn validate(&self) -> Result<()> {
        let v = &self.video;
        if v.width < 320 || v.height < 240 || v.width > 7680 || v.height > 4320 {
            bail!("video.width/height außerhalb von 320x240 … 7680x4320");
        }
        if v.width % 2 != 0 || v.height % 2 != 0 {
            bail!("video.width und video.height müssen gerade Zahlen sein");
        }
        if !(1..=240).contains(&v.fps) {
            bail!("video.fps muss zwischen 1 und 240 liegen");
        }
        if !(500..=200_000).contains(&v.bitrate_kbps) {
            bail!("video.bitrate_kbps muss zwischen 500 und 200000 liegen");
        }
        if !(1..=10).contains(&v.segment_seconds) {
            bail!("video.segment_seconds muss zwischen 1 und 10 liegen");
        }
        let c = &self.clip;
        if c.seconds_before > 1800 || c.seconds_after > 600 {
            bail!("clip.seconds_before ≤ 1800 und clip.seconds_after ≤ 600");
        }
        if c.seconds_before + c.seconds_after == 0 {
            bail!("clip.seconds_before + clip.seconds_after muss größer als 0 sein");
        }
        if c.max_clip_seconds < c.seconds_before + c.seconds_after {
            bail!("clip.max_clip_seconds muss mindestens seconds_before + seconds_after sein");
        }
        if !(32..=512).contains(&self.audio.bitrate_kbps) {
            bail!("audio.bitrate_kbps muss zwischen 32 und 512 liegen");
        }
        if !(-1000..=1000).contains(&self.audio.offset_ms) {
            bail!("audio.offset_ms muss zwischen -1000 und 1000 liegen");
        }
        if self.general.hotkey.trim().is_empty() {
            bail!("general.hotkey darf nicht leer sein");
        }
        Ok(())
    }

    /// Speicherordner mit ersetzten %VARIABLEN%.
    pub fn output_dir(&self) -> PathBuf {
        paths::expand_env(&self.clip.output_dir)
    }

    /// Wie lange Segmente im Ring-Buffer bleiben (Sekunden).
    pub fn buffer_seconds(&self) -> u32 {
        // Vorlauf + Reserve, damit ein Clip auch bei kurzer Verzögerung vollständig ist.
        self.clip.seconds_before + 2 * self.video.segment_seconds + 10
    }

    pub fn audio_system(&self) -> bool {
        self.audio.enabled && self.audio.system
    }

    pub fn audio_mic(&self) -> bool {
        self.audio.enabled && self.audio.microphone
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn example_config_parses_to_defaults() {
        let cfg = Config::from_toml(EXAMPLE_CONFIG).expect("Vorlage muss gültig sein");
        assert_eq!(cfg, Config::default());
    }

    #[test]
    fn empty_config_is_default() {
        assert_eq!(Config::from_toml("").unwrap(), Config::default());
    }

    #[test]
    fn partial_override() {
        let cfg = Config::from_toml(
            "[video]\nfps = 60\n[clip]\nretrigger = \"separate\"\n[general]\nencoder_dummy = 1\n",
        );
        assert!(cfg.is_err(), "unbekannter Schlüssel muss abgelehnt werden");
        let cfg = Config::from_toml("[video]\nfps = 60\n[clip]\nretrigger = \"separate\"\n").unwrap();
        assert_eq!(cfg.video.fps, 60);
        assert_eq!(cfg.clip.retrigger, Retrigger::Separate);
        assert_eq!(cfg.video.width, 1920);
    }

    #[test]
    fn rejects_odd_resolution() {
        assert!(Config::from_toml("[video]\nwidth = 1921\n").is_err());
    }
}
