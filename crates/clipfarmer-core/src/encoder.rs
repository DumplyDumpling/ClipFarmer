//! Auswahl des Video-Encoders und der passenden GPU-Filterkette.
//!
//! Für jeden Encoder gibt es eine oder mehrere Varianten (zuerst die rein auf der
//! GPU laufende). Beim Start wird jede Kandidatin ~1,5 s lang mit echtem
//! Bildschirm-Capture getestet; die erste, die stabil die volle Bildrate schafft,
//! gewinnt. So fallen z. B. Treiber-Eigenheiten (siehe README) automatisch auf.

use std::path::Path;
use std::time::Duration;

use anyhow::{Result, bail};

use crate::config::{Config, EncoderChoice};
use crate::ffmpeg;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EncoderKind {
    Nvenc,
    Amf,
    Qsv,
    X264,
}

impl EncoderKind {
    pub fn label(self) -> &'static str {
        match self {
            EncoderKind::Nvenc => "NVENC",
            EncoderKind::Amf => "AMF",
            EncoderKind::Qsv => "QuickSync",
            EncoderKind::X264 => "x264 (CPU)",
        }
    }
}

/// Eine getestete Kombination aus Skalier-Filter und Encoder-Optionen.
#[derive(Debug, Clone)]
pub struct Pipeline {
    pub kind: EncoderKind,
    /// Kurzname für Logs, z. B. "amf/vpp_amf".
    pub name: &'static str,
    /// Filter nach `ddagrab` (und nach dem Zeitstempel-Anker), ohne führendes Komma.
    pub filters: String,
    /// Alle Optionen ab `-c:v` (ohne Keyframe-Optionen, die setzt der Recorder).
    pub codec_args: Vec<String>,
}

impl Pipeline {
    pub fn label(&self) -> String {
        self.kind.label().to_string()
    }
}

/// `ddagrab`-Quelle für den konfigurierten Monitor.
pub fn ddagrab_source(cfg: &Config) -> String {
    format!(
        "ddagrab=output_idx={}:framerate={}:draw_mouse={}",
        cfg.video.monitor,
        cfg.video.fps,
        if cfg.video.draw_mouse { 1 } else { 0 }
    )
}

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

/// Alle Kandidaten in Prüfreihenfolge.
pub fn candidates(cfg: &Config) -> Vec<Pipeline> {
    let (w, h) = (cfg.video.width, cfg.video.height);
    let b = cfg.video.bitrate_kbps;
    let rate = vec![
        "-b:v".to_string(),
        format!("{b}k"),
        "-maxrate".into(),
        format!("{}k", b * 3 / 2),
        "-bufsize".into(),
        format!("{}k", b * 2),
    ];
    // Farbraum-Kennzeichnung, damit Player BT.709 (HD-Standard) annehmen.
    let color = s(&[
        "-color_primaries", "bt709", "-color_trc", "bt709", "-colorspace", "bt709", "-color_range", "tv",
    ]);
    // CPU-Skalierung (nur Notlösung): Bild von der GPU holen, skalieren, nach YUV wandeln.
    let cpu_scale = |pix: &str| {
        format!(
            "hwdownload,format=bgra,scale={w}:{h}:flags=bilinear:out_color_matrix=bt709:out_range=tv,format={pix}"
        )
    };

    let with = |mut a: Vec<String>, extra: &[Vec<String>]| {
        for e in extra {
            a.extend(e.iter().cloned());
        }
        a
    };

    let amf = Pipeline {
        kind: EncoderKind::Amf,
        name: "amf/vpp_amf",
        filters: format!(
            "vpp_amf=w={w}:h={h}:format=nv12:color_profile=bt709:out_color_range=studio"
        ),
        // usage=transcoding: "high_quality" schafft auf RDNA2 nur ~10 fps (gemessen).
        codec_args: with(
            s(&["-c:v", "h264_amf", "-usage", "transcoding", "-quality", "balanced", "-rc", "vbr_peak", "-bf", "0", "-profile:v", "high"]),
            &[rate.clone(), color.clone()],
        ),
    };
    let nvenc_args = with(
        s(&["-c:v", "h264_nvenc", "-preset", "p4", "-tune", "ll", "-rc", "vbr", "-bf", "0", "-profile:v", "high"]),
        &[rate.clone(), color.clone()],
    );
    let nvenc_gpu = Pipeline {
        kind: EncoderKind::Nvenc,
        name: "nvenc/scale_d3d11",
        filters: format!("scale_d3d11=width={w}:height={h}:format=nv12"),
        codec_args: nvenc_args.clone(),
    };
    let nvenc_cpu = Pipeline {
        kind: EncoderKind::Nvenc,
        name: "nvenc/cpu-scale",
        filters: cpu_scale("nv12"),
        codec_args: nvenc_args,
    };
    let qsv_args = with(
        s(&["-c:v", "h264_qsv", "-preset", "veryfast", "-bf", "0", "-look_ahead", "0", "-profile:v", "high"]),
        &[rate.clone(), color.clone()],
    );
    let qsv_gpu = Pipeline {
        kind: EncoderKind::Qsv,
        name: "qsv/scale_qsv",
        filters: format!("hwmap=derive_device=qsv,format=qsv,scale_qsv=w={w}:h={h}:format=nv12"),
        codec_args: qsv_args.clone(),
    };
    let qsv_cpu = Pipeline {
        kind: EncoderKind::Qsv,
        name: "qsv/cpu-scale",
        filters: cpu_scale("nv12"),
        codec_args: qsv_args,
    };
    let x264 = Pipeline {
        kind: EncoderKind::X264,
        name: "x264/cpu",
        filters: cpu_scale("yuv420p"),
        codec_args: with(
            s(&["-c:v", "libx264", "-preset", "veryfast", "-tune", "zerolatency", "-bf", "0", "-sc_threshold", "0", "-profile:v", "high"]),
            &[rate, color],
        ),
    };

    match cfg.video.encoder {
        EncoderChoice::Auto => vec![nvenc_gpu, nvenc_cpu, amf, qsv_gpu, qsv_cpu, x264],
        EncoderChoice::Nvenc => vec![nvenc_gpu, nvenc_cpu],
        EncoderChoice::Amf => vec![amf],
        EncoderChoice::Qsv => vec![qsv_gpu, qsv_cpu],
        EncoderChoice::X264 => vec![x264],
    }
}

/// Testet eine Kandidatin mit echtem Capture. Erfolg = Prozess ok und ≥ 80 % der Bilder.
fn probe(cfg: &Config, ffmpeg_exe: &Path, p: &Pipeline) -> Result<()> {
    const SECS: f64 = 1.5;
    let mut cmd = ffmpeg::command(ffmpeg_exe, cfg.general.ffmpeg_priority);
    cmd.args(["-loglevel", "error", "-stats", "-filter_complex"]);
    cmd.arg(format!("{},{}", ddagrab_source(cfg), p.filters));
    cmd.args(&p.codec_args);
    cmd.args(["-t", &SECS.to_string(), "-f", "null", "-"]);
    let out = ffmpeg::run(cmd, Duration::from_secs(20))?;
    if !out.success {
        bail!("{}", ffmpeg::tail(&out.stderr, 2));
    }
    // Letzte Statuszeile "frame=   45 fps=…" auswerten.
    let frames = out
        .stderr
        .rsplit("frame=")
        .next()
        .and_then(|t| t.split_whitespace().next())
        .and_then(|n| n.parse::<f64>().ok())
        .unwrap_or(0.0);
    let expected = SECS * cfg.video.fps as f64;
    if frames < expected * 0.8 {
        bail!("nur {frames} von {expected} Bildern – zu langsam");
    }
    Ok(())
}

/// Wählt die erste funktionierende Pipeline.
pub fn select(cfg: &Config, ffmpeg_exe: &Path) -> Result<Pipeline> {
    let mut errors = Vec::new();
    for p in candidates(cfg) {
        match probe(cfg, ffmpeg_exe, &p) {
            Ok(()) => {
                tracing::info!("Encoder gewählt: {} ({})", p.kind.label(), p.name);
                return Ok(p);
            }
            Err(e) => {
                tracing::info!("Encoder {} nicht nutzbar: {e:#}", p.name);
                errors.push(format!("{}: {e:#}", p.name));
            }
        }
    }
    bail!("Kein Encoder funktioniert:\n{}", errors.join("\n"))
}
