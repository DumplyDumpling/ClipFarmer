//! Testhilfe: Clip einlesen, Vorschaubild, schnelles Zuschneiden, Discord-Export.
//!
//!     cargo run --release -p clipfarmer-core --example export_test -- <clip.mp4> <ausgabeordner>

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use clipfarmer_core::export::{self, ExportJob, Mode, TrackMix};
use clipfarmer_core::{library, paths};

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let clip = PathBuf::from(&args[1]);
    let out_dir = PathBuf::from(&args[2]);
    std::fs::create_dir_all(&out_dir)?;
    let ffmpeg = paths::find_ffmpeg(None)?;
    let ffprobe = paths::ffprobe_for(&ffmpeg);

    let t = Instant::now();
    let info = library::probe(&ffprobe, &clip)?;
    println!("probe {:.0} ms: {info:?}", t.elapsed().as_secs_f64() * 1000.0);
    let t = Instant::now();
    let thumb = library::ensure_thumbnail(&ffmpeg, &out_dir, &clip, info.duration_secs)?;
    println!("thumb {:.0} ms: {}", t.elapsed().as_secs_f64() * 1000.0, thumb.display());

    let cancel = AtomicBool::new(false);
    let base = ExportJob {
        input: clip.clone(),
        output: out_dir.join("trim_copy.mp4"),
        start: 2.5,
        end: info.duration_secs - 2.0,
        mode: Mode::Copy,
        mix: Vec::new(),
        source_height: info.height,
        source_fps: info.fps,
        source_bytes: info.size_bytes,
        source_duration: info.duration_secs,
    };
    let t = Instant::now();
    let r = export::run(&ffmpeg, &base, &cancel, |_| {})?;
    println!("copy {:.0} ms: {r:?}", t.elapsed().as_secs_f64() * 1000.0);

    // Discord: Mikrofon (Spur-Index 2) + Spiel & Rest (4), Mikrofon etwas lauter.
    let mix: Vec<TrackMix> = info
        .audio_tracks
        .iter()
        .enumerate()
        .filter(|(_, n)| n.as_str() == "Mikrofon" || n.as_str() == "Spiel & Rest")
        .map(|(i, n)| TrackMix { index: i, volume: if n == "Mikrofon" { 1.5 } else { 1.0 } })
        .collect();
    println!("Mix: {mix:?}");
    let job = ExportJob {
        output: out_dir.join("discord.mp4"),
        start: 0.0,
        end: info.duration_secs,
        mode: Mode::TargetSize { max_bytes: 10 * 1024 * 1024 },
        mix,
        ..base
    };
    let t = Instant::now();
    let mut last = -1.0;
    let r = export::run(&ffmpeg, &job, &cancel, |p| {
        if p - last >= 0.25 {
            println!("  {:.0} %", p * 100.0);
            last = p;
        }
    })?;
    println!("discord {:.1} s: {r:?}", t.elapsed().as_secs_f64());
    Ok(())
}
