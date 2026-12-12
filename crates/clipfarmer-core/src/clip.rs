//! Clip-Anfragen annehmen, Nachlauf abwarten, Clip zusammensetzen.
//!
//! Ablauf pro Clip:
//! 1. Auslösen bei Zeit `T`: Bereich `[T − davor, T + danach]` wird vorgemerkt und
//!    im Ring-Buffer gepinnt (nichts davon wird gelöscht).
//! 2. Erneutes Auslösen im Nachlauf: bei `retrigger = "extend"` wird das Ende auf
//!    `T₂ + danach` verschoben (höchstens bis `max_clip_seconds`).
//! 3. Sobald ein fertiges Segment über das Ende reicht, wird gespeichert:
//!    Videosegmente per Stream-Copy (kein Neu-Encodieren), Ton exakt für denselben
//!    Zeitraum aus den Audio-Puffern, AAC-kodiert, alles in eine MP4.
//!
//! Der Clip beginnt am letzten Keyframe vor `T − davor` (höchstens
//! `segment_seconds` früher) und endet framegenau bei `T + danach`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use crossbeam_channel::{Receiver, RecvTimeoutError, Sender};

use crate::audio::{AudioTrack, CHANNELS, SAMPLE_RATE};
use crate::clock::{self, TICKS_PER_SEC, Ticks};
use crate::config::{Config, Priority, Retrigger};
use crate::events::{ClipRequest, EngineEvent, SavedClip};
use crate::ffmpeg;
use crate::ringbuffer::{Pin, RingBuffer};

/// Vorgemerkter Clip.
pub(crate) struct Pending {
    pub first: ClipRequest,
    pub last_at: Ticks,
    pub start: Ticks,
    pub end: Ticks,
    pub pin: Option<Pin>,
}

pub(crate) enum Accepted {
    New { save_in: Ticks },
    Extended { save_in: Ticks },
}

/// Reine Logik der Vormerkung (ohne Threads/Dateien, damit testbar).
pub(crate) fn accept(pending: &mut Vec<Pending>, req: ClipRequest, cfg: &Config) -> Accepted {
    let before = cfg.clip.seconds_before as i64 * TICKS_PER_SEC;
    let after = cfg.clip.seconds_after as i64 * TICKS_PER_SEC;
    let max = cfg.clip.max_clip_seconds as i64 * TICKS_PER_SEC;
    if cfg.clip.retrigger == Retrigger::Extend
        && let Some(p) = pending.iter_mut().rev().find(|p| req.at <= p.end) {
            let new_end = (req.at + after).min(p.start + max).max(p.end);
            p.end = new_end;
            p.last_at = req.at;
            return Accepted::Extended { save_in: new_end - req.at };
        }
    let p = Pending { last_at: req.at, start: req.at - before, end: req.at + after, first: req, pin: None };
    let save_in = p.end - p.last_at;
    pending.push(p);
    Accepted::New { save_in }
}

pub struct Clipper {
    tx: Option<Sender<ClipRequest>>,
    thread: Option<JoinHandle<()>>,
}

pub struct ClipContext {
    pub cfg: Arc<Config>,
    pub ffmpeg: PathBuf,
    pub ring: RingBuffer,
    pub tracks: Arc<Vec<AudioTrack>>,
    pub work_dir: PathBuf,
    pub events: Sender<EngineEvent>,
}

impl Clipper {
    pub fn start(ctx: ClipContext) -> Self {
        let (tx, rx) = crossbeam_channel::unbounded();
        let thread = std::thread::Builder::new()
            .name("clipper".into())
            .spawn(move || run(ctx, rx))
            .expect("Clipper-Thread starten");
        Clipper { tx: Some(tx), thread: Some(thread) }
    }

    pub fn request(&self, req: ClipRequest) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(req);
        }
    }

    /// Beendet den Clipper. Vorgemerkte Clips werden sofort mit dem vorhandenen
    /// Material gespeichert (Nachlauf ggf. kürzer), statt verworfen.
    pub fn shutdown(&mut self) {
        self.tx.take();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for Clipper {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn run(ctx: ClipContext, rx: Receiver<ClipRequest>) {
    let mut pending: Vec<Pending> = Vec::new();
    let mut counter: u32 = 0;
    // Wie lange über das geplante Ende hinaus auf Material gewartet wird, bevor mit dem
    // Vorhandenen gespeichert wird (z. B. wenn FFmpeg gerade neu startet).
    let grace = (3 * ctx.cfg.video.segment_seconds as i64 + 10) * TICKS_PER_SEC;
    let mut shutting_down = false;

    loop {
        if !shutting_down {
            match rx.recv_timeout(Duration::from_millis(250)) {
                Ok(req) => {
                    tracing::info!("Clip ausgelöst ({:?})", req.trigger);
                    let trigger = req.trigger.clone();
                    match accept(&mut pending, req, &ctx.cfg) {
                        Accepted::New { save_in } => {
                            let p = pending.last_mut().unwrap();
                            p.pin = Some(ctx.ring.pin(p.start));
                            let _ = ctx.events.send(EngineEvent::ClipPending {
                                trigger,
                                save_in_secs: clock::secs(save_in),
                            });
                        }
                        Accepted::Extended { save_in } => {
                            tracing::info!("Nachlauf verlängert, speichert in {:.0} s", clock::secs(save_in));
                            let _ = ctx.events.send(EngineEvent::ClipExtended { save_in_secs: clock::secs(save_in) });
                        }
                    }
                    continue;
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => shutting_down = true,
            }
        }

        let now = clock::now();
        let latest = ctx.ring.latest_end();
        let mut i = 0;
        while i < pending.len() {
            let p = &pending[i];
            let ready = latest.is_some_and(|l| l >= p.end) || now > p.end + grace || shutting_down;
            if !ready {
                i += 1;
                continue;
            }
            let p = pending.remove(i);
            counter += 1;
            let started = std::time::Instant::now();
            let ev = match save(&ctx, &p, counter) {
                Ok(saved) => {
                    tracing::info!(
                        "Clip gespeichert: {} ({:.1} s, {:.1} s davor, {:.1} s danach; Speichern dauerte {:.1} s)",
                        saved.path.display(),
                        saved.duration_secs,
                        saved.before_secs,
                        saved.after_secs,
                        started.elapsed().as_secs_f64()
                    );
                    EngineEvent::ClipSaved(saved)
                }
                Err(e) => {
                    tracing::error!("Clip fehlgeschlagen: {e:#}");
                    EngineEvent::ClipFailed { reason: format!("{e:#}") }
                }
            };
            let _ = ctx.events.send(ev);
            // `p.pin` fällt hier weg → Segmente dürfen wieder gelöscht werden.
        }
        if shutting_down && pending.is_empty() {
            break;
        }
    }
}

fn unique_path(dir: &Path, stem: &str) -> PathBuf {
    let mut p = dir.join(format!("{stem}.mp4"));
    let mut n = 2;
    while p.exists() {
        p = dir.join(format!("{stem}_{n}.mp4"));
        n += 1;
    }
    p
}

fn save(ctx: &ClipContext, p: &Pending, counter: u32) -> Result<SavedClip> {
    let cfg = &ctx.cfg;
    let segs = ctx.ring.select(p.start, p.end, p.first.at);
    if segs.is_empty() {
        bail!("Noch kein Videomaterial im Buffer (Aufnahme startet gerade?)");
    }
    let v_start = segs[0].start;
    let v_end = p.end.min(segs.last().unwrap().end);
    if v_end <= v_start {
        bail!("Kein Material im gewünschten Zeitraum");
    }
    let dur = clock::secs(v_end - v_start);

    let work = ctx.work_dir.join(format!("clip_{counter:04}"));
    std::fs::create_dir_all(&work).with_context(|| format!("{} anlegen", work.display()))?;
    let result = (|| -> Result<SavedClip> {
        // Ton exakt für [v_start, v_end) aus den Puffern holen. offset_ms > 0 heißt
        // "Ton später": dann stammt der Ton an Clip-Position x von Echtzeit x − offset.
        let off = cfg.audio.offset_ms as i64 * clock::TICKS_PER_MS;
        let mut audio_inputs = Vec::new();
        for (i, t) in ctx.tracks.iter().enumerate() {
            let out = work.join(format!("audio{i}.pcm"));
            t.render(v_start - off, v_end - off, &out)?;
            audio_inputs.push((out, t.name.clone()));
        }

        let out_dir = cfg.output_dir();
        std::fs::create_dir_all(&out_dir).with_context(|| format!("Speicherordner {} anlegen", out_dir.display()))?;
        let stem = format!("clip_{}", p.first.wall.format("%Y-%m-%d_%H-%M-%S"));
        let final_path = unique_path(&out_dir, &stem);
        let part_path = final_path.with_extension("mp4.part");

        // Beim Speichern nicht mit dem Spiel um CPU konkurrieren.
        // Video: alle TS-Segmente hintereinander als ein Strom über stdin.
        let mut cmd = ffmpeg::command(&ctx.ffmpeg, Priority::BelowNormal);
        cmd.args(["-loglevel", "error", "-y", "-f", "mpegts", "-i", "pipe:0"]);
        for (path, _) in &audio_inputs {
            cmd.args(["-f", "s16le", "-ar", &SAMPLE_RATE.to_string(), "-ac", &CHANNELS.to_string(), "-i"]);
            cmd.arg(path);
        }
        // Ausgabespuren: (Quelle für -map, Titel)
        let mut tracks: Vec<(String, String)> = Vec::new();
        if cfg.audio.mix_track && audio_inputs.len() >= 2 {
            // Viele Player (und Discord) spielen nur Spur 1 → dort alles gemischt.
            // normalize=0: Pegel nicht teilen, so klingt es wie live gehört.
            let ins: String = (1..=audio_inputs.len()).map(|i| format!("[{i}:a]")).collect();
            cmd.arg("-filter_complex").arg(format!(
                "{ins}amix=inputs={}:duration=first:normalize=0[mix]",
                audio_inputs.len()
            ));
            tracks.push(("[mix]".into(), "Gesamt".into()));
        }
        for (i, (_, title)) in audio_inputs.iter().enumerate() {
            tracks.push((format!("{}:a:0", i + 1), title.to_string()));
        }
        cmd.args(["-map", "0:v:0"]);
        for (src, _) in &tracks {
            cmd.args(["-map", src]);
        }
        cmd.args(["-c:v", "copy"]);
        if !tracks.is_empty() {
            cmd.args(["-c:a", "aac", "-b:a", &format!("{}k", cfg.audio.bitrate_kbps)]);
        }
        for (i, (_, title)) in tracks.iter().enumerate() {
            // handler_name wird von Playern (VLC, MPC) als Spurname angezeigt.
            cmd.arg(format!("-metadata:s:a:{i}")).arg(format!("handler_name={title}"));
            cmd.arg(format!("-disposition:a:{i}")).arg(if i == 0 { "default" } else { "0" });
        }
        // Spiel im Vordergrund beim Auslösen; eigenes MP4-Tag "game" (use_metadata_tags).
        let game = p.first.foreground.as_ref().and_then(|f| f.game_name());
        if let Some(g) = &game {
            cmd.arg("-metadata").arg(format!("game={g}"));
        }
        cmd.args(["-metadata", "encoder_app=ClipFarmer"]);
        cmd.args(["-t", &format!("{dur:.3}"), "-movflags", "+faststart+use_metadata_tags", "-f", "mp4"]);
        cmd.arg(&part_path);
        let seg_paths: Vec<PathBuf> = segs.iter().map(|s| s.path.clone()).collect();
        let res = ffmpeg::run_fed(cmd, Duration::from_secs(120), move |mut stdin| {
            for p in &seg_paths {
                let mut f = std::fs::File::open(p)?;
                std::io::copy(&mut f, &mut stdin)?;
            }
            Ok(())
        })?;
        if !res.success {
            let _ = std::fs::remove_file(&part_path);
            bail!("FFmpeg: {}", ffmpeg::tail(&res.stderr, 3));
        }
        std::fs::rename(&part_path, &final_path).context("Clip umbenennen")?;
        let size_bytes = std::fs::metadata(&final_path).map(|m| m.len()).unwrap_or(0);

        let seg_ticks = cfg.video.segment_seconds as i64 * TICKS_PER_SEC;
        let truncated = v_start > p.start + seg_ticks / 10 || v_end < p.end - seg_ticks;
        Ok(SavedClip {
            path: final_path,
            duration_secs: dur,
            before_secs: clock::secs(p.first.at - v_start),
            after_secs: clock::secs(v_end - p.last_at),
            truncated,
            audio_tracks: tracks.len(),
            size_bytes,
            game,
        })
    })();
    let _ = std::fs::remove_dir_all(&work);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::Trigger;
    use chrono::Local;

    fn req(at_secs: i64) -> ClipRequest {
        ClipRequest { at: at_secs * TICKS_PER_SEC, wall: Local::now(), trigger: Trigger::Hotkey, foreground: None }
    }

    #[test]
    fn extend_during_post_roll() {
        let cfg = Config::default(); // 60 / 30, extend, max 300
        let mut v = Vec::new();
        assert!(matches!(accept(&mut v, req(1000), &cfg), Accepted::New { .. }));
        // 20 s später: innerhalb des Nachlaufs → verlängern
        assert!(matches!(accept(&mut v, req(1020), &cfg), Accepted::Extended { .. }));
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].start, 940 * TICKS_PER_SEC);
        assert_eq!(v[0].end, 1050 * TICKS_PER_SEC);
        // nach dem Nachlauf → neuer Clip
        assert!(matches!(accept(&mut v, req(1060), &cfg), Accepted::New { .. }));
        assert_eq!(v.len(), 2);
    }

    #[test]
    fn extend_is_capped() {
        let cfg = Config::default();
        let mut v = Vec::new();
        accept(&mut v, req(0), &cfg);
        // ständig nachdrücken: Ende wächst höchstens bis start + 300 s
        for t in (25..400).step_by(25) {
            accept(&mut v, req(t), &cfg);
        }
        assert_eq!(v[0].end, (-60 + 300) * TICKS_PER_SEC);
        // ein Druck nach dem gekappten Ende erzeugt einen neuen Clip
        assert!(v.len() >= 2);
    }

    #[test]
    fn separate_mode() {
        let mut cfg = Config::default();
        cfg.clip.retrigger = Retrigger::Separate;
        let mut v = Vec::new();
        accept(&mut v, req(100), &cfg);
        accept(&mut v, req(110), &cfg);
        assert_eq!(v.len(), 2);
        assert_eq!(v[1].start, 50 * TICKS_PER_SEC);
    }
}
