//! Zuschneiden und Exportieren von Clips (Phase 2).
//!
//! * [`Mode::Copy`]: ohne Neukodierung, alle Spuren bleiben erhalten. Dauert unter
//!   einer Sekunde. Der Anfang springt auf den Keyframe davor (im Buffer liegt jede
//!   Sekunde einer, also höchstens 1 s früher).
//! * [`Mode::Quality`]: framegenau neu kodiert (GPU), Ton aus den gewählten Spuren
//!   gemischt, Bitrate wie das Original.
//! * [`Mode::TargetSize`]: wie Quality, aber Bitrate und Auflösung so gewählt, dass
//!   die Datei unter eine Größe passt (Discord: 10 MB). Ist das Ergebnis doch zu
//!   groß, wird mit kleinerer Bitrate wiederholt.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

use crate::config::Priority;
use crate::ffmpeg;

/// Eine Tonspur der Quelldatei (Index unter den Audiospuren) mit Lautstärke (1.0 = 100 %).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackMix {
    pub index: usize,
    pub volume: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Mode {
    Copy,
    Quality,
    TargetSize { max_bytes: u64 },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportJob {
    pub input: PathBuf,
    pub output: PathBuf,
    pub start: f64,
    pub end: f64,
    pub mode: Mode,
    /// Für Quality/TargetSize: welche Tonspuren in den (einen) Ausgabeton kommen.
    pub mix: Vec<TrackMix>,
    /// Eckdaten der Quelle (aus der Bibliothek).
    pub source_height: u32,
    pub source_fps: f64,
    pub source_bytes: u64,
    pub source_duration: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExportResult {
    pub path: PathBuf,
    pub size_bytes: u64,
    pub encoder: String,
    pub height: u32,
    pub video_kbps: u32,
}

/// Bester verfügbarer H.264-Encoder für Dateien (einmal ermittelt).
pub fn file_encoder(ffmpeg_exe: &Path) -> &'static str {
    static ENC: OnceLock<&'static str> = OnceLock::new();
    ENC.get_or_init(|| {
        for enc in ["h264_amf", "h264_nvenc", "h264_qsv"] {
            let mut cmd = ffmpeg::command(ffmpeg_exe, Priority::BelowNormal);
            cmd.args(["-loglevel", "error", "-f", "lavfi", "-i", "color=c=black:s=640x360:r=30:d=0.5"]);
            cmd.args(["-pix_fmt", "yuv420p", "-c:v", enc, "-f", "null", "-"]);
            if ffmpeg::run(cmd, Duration::from_secs(15)).is_ok_and(|r| r.success) {
                tracing::info!("Export-Encoder: {enc}");
                return enc;
            }
        }
        tracing::info!("Export-Encoder: libx264 (kein GPU-Encoder verfügbar)");
        "libx264"
    })
}

fn rate_args(enc: &str, kbps: u32) -> Vec<String> {
    let b = format!("{kbps}k");
    let mut v: Vec<String> = Vec::new();
    match enc {
        "h264_amf" => v.extend(["-rc", "cbr", "-quality", "balanced"].map(String::from)),
        "h264_nvenc" => v.extend(["-rc", "cbr", "-preset", "p5"].map(String::from)),
        "libx264" => v.extend(["-preset", "veryfast"].map(String::from)),
        _ => {}
    }
    v.extend(["-b:v".into(), b.clone(), "-maxrate".into(), b.clone(), "-bufsize".into(), b]);
    v
}

/// Ausgabehöhe für eine Videobitrate (nie größer als die Quelle).
fn height_for(kbps: u32, source: u32) -> u32 {
    let h = match kbps {
        k if k >= 2500 => 1080,
        k if k >= 1200 => 720,
        k if k >= 600 => 480,
        _ => 360,
    };
    h.min(source.max(360))
}

/// Audiofilter für die gewählten Spuren → Label `[aout]`; `None` = ohne Ton.
fn audio_filter(mix: &[TrackMix]) -> Option<String> {
    match mix {
        [] => None,
        [m] => Some(format!("[0:a:{}]volume={:.3}[aout]", m.index, m.volume)),
        many => {
            let mut f = String::new();
            for (i, m) in many.iter().enumerate() {
                f.push_str(&format!("[0:a:{}]volume={:.3}[a{i}];", m.index, m.volume));
            }
            for i in 0..many.len() {
                f.push_str(&format!("[a{i}]"));
            }
            f.push_str(&format!("amix=inputs={}:duration=first:normalize=0[aout]", many.len()));
            Some(f)
        }
    }
}

/// Führt den Export aus. `progress` bekommt 0.0 … 1.0.
pub fn run(
    ffmpeg_exe: &Path,
    job: &ExportJob,
    cancel: &AtomicBool,
    mut progress: impl FnMut(f64),
) -> Result<ExportResult> {
    let dur = job.end - job.start;
    if dur <= 0.1 {
        bail!("Ausschnitt ist zu kurz");
    }
    if job.output == job.input {
        bail!("Ziel darf nicht die Quelldatei sein");
    }
    let part = job.output.with_extension("mp4.part");
    let result = match &job.mode {
        Mode::Copy => {
            let mut cmd = ffmpeg::command(ffmpeg_exe, Priority::BelowNormal);
            cmd.args(["-loglevel", "error", "-y", "-ss", &format!("{:.3}", job.start), "-i"]);
            cmd.arg(&job.input);
            cmd.args(["-t", &format!("{dur:.3}"), "-map", "0", "-c", "copy", "-map_metadata", "0"]);
            cmd.args(["-avoid_negative_ts", "make_zero", "-movflags", "+faststart+use_metadata_tags", "-f", "mp4"]);
            cmd.arg(&part);
            let r = ffmpeg::run_progress(cmd, Duration::from_secs(300), cancel, |t| progress((t / dur).min(1.0)))?;
            if !r.success {
                bail!("FFmpeg: {}", ffmpeg::tail(&r.stderr, 3));
            }
            ExportResult { path: job.output.clone(), size_bytes: 0, encoder: "Kopie".into(), height: job.source_height, video_kbps: 0 }
        }
        Mode::Quality => {
            // Bitrate wie die Quelle (Gesamtbitrate minus grob der Ton), mindestens 4 Mbit/s.
            let src_kbps = if job.source_duration > 0.0 {
                (job.source_bytes as f64 * 8.0 / 1000.0 / job.source_duration) as u32
            } else {
                12_000
            };
            let kbps = src_kbps.saturating_sub(600).clamp(4_000, 50_000);
            encode(ffmpeg_exe, job, kbps, job.source_height, 160, &part, cancel, &mut |p| progress(p))?
        }
        Mode::TargetSize { max_bytes } => {
            let audio_kbps = if job.mix.is_empty() { 0 } else { 96 };
            // 7 % Reserve für Container und Ratenschwankungen.
            let total_kbps = (*max_bytes as f64 * 8.0 / 1000.0 / dur * 0.93) as u32;
            let mut video_kbps = total_kbps.saturating_sub(audio_kbps);
            if video_kbps < 150 {
                bail!(
                    "{:.0} s passen nicht in {:.0} MB – Ausschnitt kürzen",
                    dur,
                    *max_bytes as f64 / 1_048_576.0
                );
            }
            let mut attempt = 0;
            loop {
                let h = height_for(video_kbps, job.source_height);
                let base = attempt as f64 / 3.0;
                let res = encode(ffmpeg_exe, job, video_kbps, h, audio_kbps, &part, cancel, &mut |p| {
                    progress((base + p / 3.0).min(1.0))
                })?;
                let size = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(u64::MAX);
                if size <= *max_bytes {
                    break res;
                }
                attempt += 1;
                if attempt >= 3 {
                    let _ = std::fs::remove_file(&part);
                    bail!("Zielgröße nicht erreicht ({:.1} MB)", size as f64 / 1_048_576.0);
                }
                let factor = *max_bytes as f64 / size as f64 * 0.95;
                tracing::info!(
                    "Export {:.1} MB zu groß, neuer Versuch mit {:.0} %",
                    size as f64 / 1_048_576.0,
                    factor * 100.0
                );
                video_kbps = ((video_kbps as f64) * factor) as u32;
            }
        }
    };
    if job.output.exists() {
        let _ = std::fs::remove_file(&job.output);
    }
    std::fs::rename(&part, &job.output)?;
    progress(1.0);
    let size_bytes = std::fs::metadata(&job.output).map(|m| m.len()).unwrap_or(0);
    Ok(ExportResult { size_bytes, ..result })
}

#[allow(clippy::too_many_arguments)]
fn encode(
    ffmpeg_exe: &Path,
    job: &ExportJob,
    video_kbps: u32,
    height: u32,
    audio_kbps: u32,
    out: &Path,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f64),
) -> Result<ExportResult> {
    let enc = file_encoder(ffmpeg_exe);
    let dur = job.end - job.start;
    let mut cmd = ffmpeg::command(ffmpeg_exe, Priority::BelowNormal);
    cmd.args(["-loglevel", "error", "-y", "-ss", &format!("{:.3}", job.start), "-i"]);
    cmd.arg(&job.input);
    cmd.args(["-t", &format!("{dur:.3}")]);
    cmd.args(["-map", "0:v:0"]);
    let mut vf = format!("scale=-2:{height}:flags=bicubic");
    if job.source_fps > 61.0 {
        vf.push_str(",fps=60");
    }
    cmd.args(["-vf", &vf, "-pix_fmt", "yuv420p", "-c:v", enc]);
    cmd.args(rate_args(enc, video_kbps));
    if let Some(af) = audio_filter(&job.mix) {
        cmd.args(["-filter_complex", &af, "-map", "[aout]", "-c:a", "aac", "-b:a", &format!("{audio_kbps}k")]);
    } else {
        cmd.arg("-an");
    }
    cmd.args(["-map_metadata", "0", "-movflags", "+faststart+use_metadata_tags", "-f", "mp4"]);
    cmd.arg(out);
    tracing::info!("Export: {enc}, {height}p, {video_kbps} kbit/s, {:.1} s", dur);
    let r = ffmpeg::run_progress(cmd, Duration::from_secs(1800), cancel, |t| progress((t / dur).min(1.0)))?;
    if !r.success {
        let _ = std::fs::remove_file(out);
        bail!("FFmpeg: {}", ffmpeg::tail(&r.stderr, 3));
    }
    Ok(ExportResult { path: job.output.clone(), size_bytes: 0, encoder: enc.into(), height, video_kbps })
}

/// Endungen, die ClipFarmer an Exporte hängt.
pub const EXPORT_SUFFIXES: &[&str] = &["schnitt", "discord"];

/// Freier Dateiname in `dir`: "<name>_<suffix>.mp4", bei Bedarf "_2" usw. Eine
/// vorhandene Export-Endung der Quelle wird ersetzt (kein "_schnitt_discord").
pub fn output_name(dir: &Path, input: &Path, suffix: &str) -> PathBuf {
    let stem = input.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    crate::library::unique_path(dir, &format!("{}_{suffix}", base_name(&stem)))
}

/// "clip_x_discord_2" → "clip_x".
fn base_name(stem: &str) -> &str {
    let mut s = stem;
    // optionale Nummer "_2" …
    if let Some((head, n)) = s.rsplit_once('_')
        && !n.is_empty()
        && n.chars().all(|c| c.is_ascii_digit())
        && EXPORT_SUFFIXES.iter().any(|x| head.ends_with(&format!("_{x}")))
    {
        s = head;
    }
    for x in EXPORT_SUFFIXES {
        if let Some(head) = s.strip_suffix(&format!("_{x}")) {
            return head;
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn height_follows_bitrate() {
        assert_eq!(height_for(800, 1080), 480);
        assert_eq!(height_for(5000, 1080), 1080);
        assert_eq!(height_for(5000, 720), 720);
        assert_eq!(height_for(100, 1080), 360);
    }

    #[test]
    fn export_names_replace_suffix() {
        assert_eq!(base_name("clip_2026-12-12_22-47-19"), "clip_2026-12-12_22-47-19");
        assert_eq!(base_name("clip_x_schnitt"), "clip_x");
        assert_eq!(base_name("clip_x_discord_3"), "clip_x");
        assert_eq!(base_name("mein_clip_2"), "mein_clip_2");
    }

    #[test]
    fn audio_filter_shapes() {
        assert_eq!(audio_filter(&[]), None);
        assert_eq!(
            audio_filter(&[TrackMix { index: 2, volume: 0.5 }]).unwrap(),
            "[0:a:2]volume=0.500[aout]"
        );
        let f = audio_filter(&[TrackMix { index: 1, volume: 1.0 }, TrackMix { index: 3, volume: 2.0 }]).unwrap();
        assert!(f.ends_with("[a0][a1]amix=inputs=2:duration=first:normalize=0[aout]"));
    }
}
