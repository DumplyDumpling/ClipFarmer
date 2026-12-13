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
#[derive(Default)]
pub struct Config {
    pub general: GeneralConfig,
    pub video: VideoConfig,
    pub clip: ClipConfig,
    pub audio: AudioConfig,
    pub ui: UiConfig,
}

/// Einstellungen nur für die Übersicht (die Aufnahme ignoriert sie). Bewusst
/// ohne `deny_unknown_fields` und ohne Prüfung in [`Config::validate`]: eine
/// neue Darstellungs-Option darf ein älteres Aufnahmeprogramm nie stoppen.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct UiConfig {
    /// Aussehen der Übersicht, siehe [`DESIGNS`].
    pub design: String,
    /// Exporte (Zuschneiden, Discord) direkt in den Unterordner "Saved" legen.
    pub exports_to_saved: bool,
    /// Animationen der Übersicht auf das Nötigste beschränken.
    pub reduce_motion: bool,
}

/// Verfügbare Designs der Übersicht (Wert, Anzeigename).
pub const DESIGNS: &[(&str, &str)] = &[
    ("original", "Original"),
    ("original-dark", "Original Darkmode"),
    ("aozora", "Aozora"),
    ("outlaw", "Outlaw"),
];

impl Default for UiConfig {
    fn default() -> Self {
        Self { design: "original".into(), exports_to_saved: true, reduce_motion: false }
    }
}

impl UiConfig {
    /// Fehler, wenn es das Design nicht gibt (für das Speichern in der Übersicht).
    pub fn validate(&self) -> Result<()> {
        if !DESIGNS.iter().any(|(d, _)| *d == self.design) {
            let list: Vec<&str> = DESIGNS.iter().map(|(d, _)| *d).collect();
            bail!("ui.design \"{}\" gibt es nicht (möglich: {})", self.design, list.join(", "));
        }
        Ok(())
    }

    /// Unbekanntes Design (z. B. Tippfehler in der Datei) → "original".
    pub fn normalized(mut self) -> Self {
        if self.validate().is_err() {
            self.design = Self::default().design;
        }
        self
    }
}

impl Config {
    /// Unterscheiden sich die Teile, die die laufende Aufnahme betreffen? (Sonst
    /// reicht beim Neuladen, Hotkey/Meldungen zu übernehmen, ohne den Buffer zu leeren.)
    pub fn recording_differs(&self, other: &Config) -> bool {
        let g = |c: &Config| (c.general.ffmpeg_path.clone(), c.general.temp_dir.clone(), c.general.ffmpeg_priority);
        self.video != other.video || self.clip != other.clip || self.audio != other.audio || g(self) != g(other)
    }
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
    /// Zusätzliche erste Spur "Gesamt" mit allen Spuren gemischt (hören alle
    /// Player/Discord), dahinter die Einzelspuren.
    pub mix_track: bool,
    /// AAC-Bitrate pro Spur in kbit/s.
    pub bitrate_kbps: u32,
    /// Ton gegenüber dem Bild verschieben (ms). Positiv = Ton später, negativ = früher.
    /// Gleicht feste Latenzen aus, z. B. von Audio-Software wie SteelSeries Sonar.
    pub offset_ms: i32,
    /// Tonspuren in Clip-Reihenfolge.
    pub tracks: Vec<TrackConfig>,
}

/// Eine Tonspur.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TrackConfig {
    /// Spurname im Clip, z. B. "Discord".
    pub name: String,
    pub source: TrackSource,
    /// Für microphone/system: Teil des Gerätenamens. Leer = Windows-Standardgerät.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    /// Für apps: Prozessnamen, z. B. ["Spotify.exe"].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub apps: Vec<String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum TrackSource {
    /// Programme nach Prozessname.
    Apps,
    /// Alle übrigen Programme mit Ton.
    Rest,
    Microphone,
    /// Kompletter Ton eines Ausgabegeräts.
    System,
}

impl TrackConfig {
    fn new(name: &str, source: TrackSource, apps: &[&str]) -> Self {
        TrackConfig {
            name: name.into(),
            source,
            device: None,
            apps: apps.iter().map(|s| s.to_string()).collect(),
            enabled: true,
        }
    }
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
            mix_track: true,
            bitrate_kbps: 160,
            offset_ms: 0,
            tracks: vec![
                TrackConfig::new("Spotify", TrackSource::Apps, &["Spotify.exe"]),
                TrackConfig::new("Mikrofon", TrackSource::Microphone, &[]),
                TrackConfig::new(
                    "Discord",
                    TrackSource::Apps,
                    &["Discord.exe", "DiscordPTB.exe", "DiscordCanary.exe"],
                ),
                TrackConfig::new("Spiel & Rest", TrackSource::Rest, &[]),
            ],
        }
    }
}

/// Prozesse von ClipFarmer selbst (auch die Vorschau in der Oberfläche) landen nie
/// in der "Rest"-Spur.
pub const OWN_PROCESSES: &[&str] = &["clipfarmer.exe", "clipfarmer-ui.exe"];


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
        if !v.width.is_multiple_of(2) || !v.height.is_multiple_of(2) {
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
        let tracks = &self.audio.tracks;
        if tracks.len() > 8 {
            bail!("Höchstens 8 Tonspuren");
        }
        for (i, t) in tracks.iter().enumerate() {
            if t.name.trim().is_empty() {
                bail!("Tonspur {}: Name fehlt", i + 1);
            }
            if tracks[..i].iter().any(|o| o.name.trim().eq_ignore_ascii_case(t.name.trim())) {
                bail!("Tonspur \"{}\" gibt es doppelt", t.name);
            }
            if t.source == TrackSource::Apps && t.apps.iter().all(|a| a.trim().is_empty()) {
                bail!("Tonspur \"{}\": apps braucht mindestens einen Prozessnamen", t.name);
            }
        }
        if tracks.iter().filter(|t| t.source == TrackSource::Rest).count() > 1 {
            bail!("Höchstens eine Tonspur mit source = \"rest\"");
        }
        // [ui] prüft nur die Übersicht (UiConfig::validate) – die Aufnahme braucht es nicht.
        Ok(())
    }

    /// Aktive Tonspuren als (Name, Quelle), in Clip-Reihenfolge.
    pub fn audio_sources(&self) -> Vec<(String, crate::audio::Source)> {
        use crate::audio::Source;
        if !self.audio.enabled {
            return Vec::new();
        }
        let active: Vec<&TrackConfig> = self.audio.tracks.iter().filter(|t| t.enabled).collect();
        // "Rest" schließt alle Programme aus, die eine eigene Spur haben.
        let mut excluded: Vec<String> = active
            .iter()
            .filter(|t| t.source == TrackSource::Apps)
            .flat_map(|t| t.apps.iter().map(|a| a.trim().to_string()))
            .filter(|a| !a.is_empty())
            .collect();
        excluded.extend(OWN_PROCESSES.iter().map(|s| s.to_string()));
        let dev = |d: &Option<String>| d.as_ref().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        active
            .iter()
            .map(|t| {
                let src = match t.source {
                    TrackSource::Apps => Source::Apps(t.apps.iter().map(|a| a.trim().to_string()).collect()),
                    TrackSource::Rest => Source::Rest(excluded.clone()),
                    TrackSource::Microphone => Source::Microphone(dev(&t.device)),
                    TrackSource::System => Source::SystemLoopback(dev(&t.device)),
                };
                (t.name.trim().to_string(), src)
            })
            .collect()
    }

    /// Als TOML (für die Einstellungen der Oberfläche).
    pub fn to_toml(&self) -> Result<String> {
        Ok(toml::to_string_pretty(self)?)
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
    fn tracks_and_rest_exclusions() {
        let cfg = Config::default();
        let src = cfg.audio_sources();
        assert_eq!(src.len(), 4);
        match &src[3].1 {
            crate::audio::Source::Rest(ex) => {
                assert!(ex.iter().any(|e| e == "Spotify.exe"));
                assert!(ex.iter().any(|e| e == "DiscordPTB.exe"));
                assert!(ex.iter().any(|e| e == "clipfarmer-ui.exe"));
            }
            other => panic!("erwartet Rest, war {other:?}"),
        }
        let custom = Config::from_toml(
            "[[audio.tracks]]\nname = \"Mic\"\nsource = \"microphone\"\ndevice = \"TONOR\"\n",
        )
        .unwrap();
        assert_eq!(custom.audio.tracks.len(), 1);
        assert!(Config::from_toml("[[audio.tracks]]\nname = \"A\"\nsource = \"apps\"\n").is_err());
    }

    #[test]
    fn toml_roundtrip() {
        let cfg = Config::default();
        assert_eq!(Config::from_toml(&cfg.to_toml().unwrap()).unwrap(), cfg);
    }

    #[test]
    fn rejects_odd_resolution() {
        assert!(Config::from_toml("[video]\nwidth = 1921\n").is_err());
    }

    #[test]
    fn ui_section_never_blocks_recording() {
        // Unbekanntes Design oder neuer [ui]-Schlüssel: Config bleibt gültig.
        let cfg = Config::from_toml("[ui]\ndesign = \"gibtsnicht\"\nkuenftige_option = 3\n").unwrap();
        assert!(cfg.ui.validate().is_err());
        assert_eq!(cfg.ui.clone().normalized().design, "original");
        let cfg = Config::from_toml("[ui]\ndesign = \"aozora\"\nreduce_motion = true\n").unwrap();
        assert!(cfg.ui.validate().is_ok());
        assert!(cfg.ui.reduce_motion);
        assert!(DESIGNS.iter().any(|(d, _)| *d == "original-dark"));
    }
}
