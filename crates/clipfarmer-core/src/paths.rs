//! Standardpfade und Suche nach ffmpeg.exe.

use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

fn env_dir(var: &str, fallback: &str) -> PathBuf {
    std::env::var_os(var).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(fallback))
}

/// %APPDATA%\ClipFarmer – Konfiguration.
pub fn config_dir() -> PathBuf {
    env_dir("APPDATA", ".").join("ClipFarmer")
}

pub fn default_config_path() -> PathBuf {
    config_dir().join("config.toml")
}

/// %LOCALAPPDATA%\ClipFarmer – Logdatei.
pub fn data_dir() -> PathBuf {
    env_dir("LOCALAPPDATA", ".").join("ClipFarmer")
}

/// %TEMP%\ClipFarmer – Ring-Buffer (überschreibbar per Config).
pub fn default_temp_root() -> PathBuf {
    std::env::temp_dir().join("ClipFarmer")
}

/// Ersetzt %VARIABLE% durch den Wert der Umgebungsvariable (unbekannte bleiben stehen).
pub fn expand_env(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    let mut out = String::with_capacity(s.len());
    let mut rest: &str = &s;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) if end > 0 => {
                let name = &after[..end];
                match std::env::var(name) {
                    Ok(val) => out.push_str(&val),
                    Err(_) => {
                        out.push('%');
                        out.push_str(name);
                        out.push('%');
                    }
                }
                rest = &after[end + 1..];
            }
            _ => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    PathBuf::from(out)
}

/// Sucht ffmpeg.exe: Config → neben der .exe → PATH → winget-Links.
pub fn find_ffmpeg(configured: Option<&Path>) -> Result<PathBuf> {
    if let Some(p) = configured {
        let p = expand_env(p);
        if p.is_file() {
            return Ok(p);
        }
        bail!("general.ffmpeg_path zeigt auf keine Datei: {}", p.display());
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent() {
            candidates.push(dir.join("ffmpeg.exe"));
            candidates.push(dir.join("ffmpeg").join("ffmpeg.exe"));
        }
    if let Some(path) = std::env::var_os("PATH") {
        candidates.extend(std::env::split_paths(&path).map(|d| d.join("ffmpeg.exe")));
    }
    // winget legt Links hier ab; der PATH-Eintrag fehlt in Prozessen, die vor der
    // Installation gestartet wurden (z. B. Explorer ohne Neuanmeldung).
    let local = env_dir("LOCALAPPDATA", ".");
    candidates.push(local.join(r"Microsoft\WinGet\Links\ffmpeg.exe"));
    if let Ok(rd) = std::fs::read_dir(local.join(r"Microsoft\WinGet\Packages")) {
        for e in rd.flatten() {
            if e.file_name().to_string_lossy().starts_with("Gyan.FFmpeg")
                && let Ok(inner) = std::fs::read_dir(e.path()) {
                    for i in inner.flatten() {
                        candidates.push(i.path().join(r"bin\ffmpeg.exe"));
                    }
                }
        }
    }
    for c in candidates {
        if c.is_file() {
            // winget-Links sind Symlinks: auflösen, damit wir die echte Datei starten.
            return Ok(std::fs::canonicalize(&c).map(strip_verbatim).unwrap_or(c));
        }
    }
    bail!(
        "ffmpeg.exe nicht gefunden. Installieren mit:  winget install Gyan.FFmpeg  \
         oder general.ffmpeg_path in der Konfiguration setzen."
    )
}

/// ffprobe.exe liegt bei allen üblichen FFmpeg-Builds neben ffmpeg.exe.
pub fn ffprobe_for(ffmpeg: &Path) -> PathBuf {
    ffmpeg.with_file_name("ffprobe.exe")
}

/// %LOCALAPPDATA%\ClipFarmer\thumbs – Vorschaubilder der Bibliothek.
pub fn thumbs_dir() -> PathBuf {
    data_dir().join("thumbs")
}

/// Einzelne Tonspuren des gerade geöffneten Clips (Vorschau in der Oberfläche).
pub fn preview_dir() -> PathBuf {
    data_dir().join("preview")
}

/// canonicalize liefert unter Windows `\\?\C:\…`; das mögen manche Programme nicht.
fn strip_verbatim(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC\\") => PathBuf::from(rest),
        _ => p,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expand_known_and_unknown() {
        // SAFETY: Test läuft einzeln; nur eine eigene Variable wird gesetzt.
        unsafe { std::env::set_var("CF_TEST_VAR", r"C:\x") };
        assert_eq!(expand_env(Path::new(r"%CF_TEST_VAR%\y")), PathBuf::from(r"C:\x\y"));
        assert_eq!(expand_env(Path::new(r"%NOPE_CF%\y")), PathBuf::from(r"%NOPE_CF%\y"));
        assert_eq!(expand_env(Path::new("100%")), PathBuf::from("100%"));
    }
}
