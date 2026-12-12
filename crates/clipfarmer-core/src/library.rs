//! Clip-Bibliothek: Clips im Speicherordner auflisten, Eigenschaften per ffprobe
//! lesen, Vorschaubilder erzeugen. Keine eigene Datenbank: alles, was ein Clip
//! über sich weiß (Spiel, Spurnamen), steht in der MP4-Datei selbst.

use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::config::Priority;
use crate::ffmpeg;

/// Was die Oberfläche über einen Clip anzeigt.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipInfo {
    pub path: PathBuf,
    /// Dateiname ohne ".mp4".
    pub name: String,
    pub size_bytes: u64,
    /// Änderungszeit, Sekunden seit 1970.
    pub modified: i64,
    pub duration_secs: f64,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    /// Spiel im Vordergrund beim Aufnehmen (Tag "game"), falls bekannt.
    pub game: Option<String>,
    /// Tonspuren in Dateireihenfolge (Spurnamen).
    pub audio_tracks: Vec<String>,
    /// Liegt im Unterordner "Saved" (geschützt vor "Alle auswählen → Löschen").
    #[serde(default)]
    pub saved: bool,
}

/// Unterordner des Clip-Ordners für behaltene Clips.
pub const SAVED_DIR: &str = "Saved";

pub fn saved_dir(output_dir: &Path) -> PathBuf {
    output_dir.join(SAVED_DIR)
}

pub fn is_saved(path: &Path) -> bool {
    path.parent()
        .and_then(Path::file_name)
        .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(SAVED_DIR))
}

/// Liegt `path` direkt im Clip-Ordner oder in dessen "Saved"?
pub fn in_library(output_dir: &Path, path: &Path) -> bool {
    let parent = path.parent();
    parent == Some(output_dir) || parent == Some(saved_dir(output_dir).as_path())
}

/// Freier Dateiname "<stem>.mp4" in `dir`, bei Bedarf "<stem>_2.mp4" usw.
pub fn unique_path(dir: &Path, stem: &str) -> PathBuf {
    let mut p = dir.join(format!("{stem}.mp4"));
    let mut n = 2;
    while p.exists() {
        p = dir.join(format!("{stem}_{n}.mp4"));
        n += 1;
    }
    p
}

/// Verschiebt einen Clip in den Ordner `to` (gleiches Laufwerk → sofort). Liegt er
/// schon dort, passiert nichts. Gibt den neuen Pfad zurück.
pub fn move_clip(path: &Path, to: &Path) -> Result<PathBuf> {
    if path.parent() == Some(to) {
        return Ok(path.to_path_buf());
    }
    std::fs::create_dir_all(to).with_context(|| format!("{} anlegen", to.display()))?;
    let stem = path.file_stem().context("Dateiname")?.to_string_lossy();
    let target = unique_path(to, &stem);
    std::fs::rename(path, &target).with_context(|| format!("{} verschieben (wird die Datei gerade benutzt?)", path.display()))?;
    Ok(target)
}

/// Datei-Eckdaten zum Erkennen geänderter Dateien (Cache-Schlüssel).
pub fn file_stamp(path: &Path) -> Option<(u64, i64)> {
    let m = std::fs::metadata(path).ok()?;
    let t = m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs() as i64;
    Some((m.len(), t))
}

/// Alle fertigen Clips (*.mp4) im Ordner und in seinem "Saved", neueste zuerst.
/// Andere Unterordner werden nicht durchsucht; halb geschriebene Dateien heißen
/// *.mp4.part und fallen heraus.
pub fn scan(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<(i64, PathBuf)> = [dir.to_path_buf(), saved_dir(dir)]
        .iter()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flat_map(|rd| rd.flatten())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("mp4")))
        .filter_map(|p| file_stamp(&p).map(|(_, t)| (t, p)))
        .collect();
    v.sort_by_key(|a| std::cmp::Reverse(a.0));
    v.into_iter().map(|(_, p)| p).collect()
}

/// Liest Dauer, Auflösung, Spiel und Spurnamen per ffprobe.
pub fn probe(ffprobe: &Path, path: &Path) -> Result<ClipInfo> {
    let mut cmd = ffmpeg::command_plain(ffprobe, Priority::BelowNormal);
    cmd.args(["-v", "error", "-print_format", "json", "-show_format", "-show_streams"]);
    cmd.arg(path);
    let out = ffmpeg::output(cmd, Duration::from_secs(20))?;
    let json: serde_json::Value = serde_json::from_slice(&out).context("ffprobe-Ausgabe lesen")?;
    let (size_bytes, modified) = file_stamp(path).unwrap_or((0, 0));
    let fmt = &json["format"];
    let duration_secs = fmt["duration"].as_str().and_then(|s| s.parse().ok()).unwrap_or(0.0);
    let game = fmt["tags"]["game"].as_str().map(str::to_string).filter(|s| !s.is_empty());
    let mut info = ClipInfo {
        path: path.to_path_buf(),
        name: path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
        size_bytes,
        modified,
        duration_secs,
        width: 0,
        height: 0,
        fps: 0.0,
        game,
        audio_tracks: Vec::new(),
        saved: is_saved(path),
    };
    let Some(streams) = json["streams"].as_array() else { bail!("keine Streams") };
    for s in streams {
        match s["codec_type"].as_str() {
            Some("video") if info.width == 0 => {
                info.width = s["width"].as_u64().unwrap_or(0) as u32;
                info.height = s["height"].as_u64().unwrap_or(0) as u32;
                info.fps = parse_rate(s["avg_frame_rate"].as_str().unwrap_or("0/1"));
            }
            Some("audio") => {
                let n = info.audio_tracks.len() + 1;
                let name = s["tags"]["handler_name"]
                    .as_str()
                    .filter(|h| !h.is_empty() && *h != "SoundHandler")
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("Spur {n}"));
                info.audio_tracks.push(name);
            }
            _ => {}
        }
    }
    Ok(info)
}

fn parse_rate(s: &str) -> f64 {
    let mut it = s.split('/');
    let a: f64 = it.next().and_then(|x| x.parse().ok()).unwrap_or(0.0);
    let b: f64 = it.next().and_then(|x| x.parse().ok()).unwrap_or(1.0);
    if b == 0.0 { 0.0 } else { a / b }
}

/// Pfad des Vorschaubilds; ändert sich, wenn sich die Datei ändert.
pub fn thumbnail_path(thumbs: &Path, clip: &Path) -> Option<PathBuf> {
    let (size, t) = file_stamp(clip)?;
    let name = clip.file_stem()?.to_string_lossy();
    // Dateinamen sind im Clip-Ordner eindeutig; Größe+Zeit machen den Cache-Eintrag eindeutig.
    let safe: String = name.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    Some(thumbs.join(format!("{safe}_{size}_{t}.jpg")))
}

/// Erzeugt (falls noch nicht vorhanden) ein Vorschaubild 320 px breit, aus etwa
/// einem Drittel des Clips.
pub fn ensure_thumbnail(ffmpeg_exe: &Path, thumbs: &Path, clip: &Path, duration: f64) -> Result<PathBuf> {
    let out = thumbnail_path(thumbs, clip).context("Clip nicht lesbar")?;
    if out.is_file() {
        return Ok(out);
    }
    std::fs::create_dir_all(thumbs)?;
    let at = (duration / 3.0).max(0.0);
    let mut cmd = ffmpeg::command(ffmpeg_exe, Priority::BelowNormal);
    cmd.args(["-loglevel", "error", "-y", "-ss", &format!("{at:.2}"), "-i"]);
    cmd.arg(clip);
    cmd.args(["-frames:v", "1", "-vf", "scale=320:-2", "-q:v", "4"]);
    cmd.arg(&out);
    let r = ffmpeg::run(cmd, Duration::from_secs(30))?;
    if !r.success || !out.is_file() {
        bail!("Vorschaubild: {}", ffmpeg::tail(&r.stderr, 2));
    }
    Ok(out)
}

/// Legt jede Tonspur eines Clips als eigene .m4a ab (ohne Neukodierung, ~0,1 s),
/// damit die Oberfläche alle Spuren gleichzeitig abspielen und live mischen kann –
/// das Video-Element im WebView spielt sonst nur die erste Spur.
/// Dateien anderer Clips im Ordner werden dabei entfernt.
pub fn extract_tracks(ffmpeg_exe: &Path, dir: &Path, clip: &Path, tracks: usize) -> Result<Vec<PathBuf>> {
    let base = thumbnail_path(dir, clip).context("Clip nicht lesbar")?;
    let prefix = base.file_stem().context("Name")?.to_string_lossy().into_owned();
    std::fs::create_dir_all(dir)?;
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            if !e.file_name().to_string_lossy().starts_with(&prefix) {
                let _ = std::fs::remove_file(e.path()); // in Benutzung → bleibt bis zum nächsten Mal
            }
        }
    }
    let outs: Vec<PathBuf> = (0..tracks).map(|i| dir.join(format!("{prefix}_a{i}.m4a"))).collect();
    if outs.iter().all(|p| p.is_file()) {
        return Ok(outs);
    }
    let mut cmd = ffmpeg::command(ffmpeg_exe, Priority::BelowNormal);
    cmd.args(["-loglevel", "error", "-y", "-i"]);
    cmd.arg(clip);
    let parts: Vec<PathBuf> = outs.iter().map(|p| p.with_extension("part.m4a")).collect();
    for (i, p) in parts.iter().enumerate() {
        cmd.args(["-map", &format!("0:a:{i}"), "-c", "copy", "-f", "mp4"]);
        cmd.arg(p);
    }
    let r = ffmpeg::run(cmd, std::time::Duration::from_secs(60))?;
    if !r.success {
        anyhow::bail!("FFmpeg: {}", ffmpeg::tail(&r.stderr, 3));
    }
    for (p, o) in parts.iter().zip(&outs) {
        std::fs::rename(p, o)?;
    }
    Ok(outs)
}

/// Löscht Vorschaubilder, zu denen es keinen Clip mehr gibt (Größe/Zeit stimmen nicht).
pub fn prune_thumbnails(thumbs: &Path, clips: &[PathBuf]) {
    let keep: Vec<PathBuf> = clips.iter().filter_map(|c| thumbnail_path(thumbs, c)).collect();
    let Ok(rd) = std::fs::read_dir(thumbs) else { return };
    for e in rd.flatten() {
        if !keep.contains(&e.path()) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_folder_and_moves() {
        let root = std::env::temp_dir().join(format!("cf_lib_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let a = root.join("clip_a.mp4");
        std::fs::write(&a, b"x").unwrap();
        std::fs::create_dir_all(saved_dir(&root)).unwrap();
        std::fs::write(saved_dir(&root).join("clip_a.mp4"), b"y").unwrap();

        assert!(in_library(&root, &a));
        assert!(!in_library(&root, &root.join("sub").join("x.mp4")));
        assert!(!is_saved(&a));
        assert_eq!(scan(&root).len(), 2);

        // Namenskonflikt in Saved → _2
        let moved = move_clip(&a, &saved_dir(&root)).unwrap();
        assert_eq!(moved, saved_dir(&root).join("clip_a_2.mp4"));
        assert!(is_saved(&moved) && in_library(&root, &moved));
        let back = move_clip(&moved, &root).unwrap();
        assert_eq!(back, root.join("clip_a_2.mp4"));
        let _ = std::fs::remove_dir_all(&root);
    }
}