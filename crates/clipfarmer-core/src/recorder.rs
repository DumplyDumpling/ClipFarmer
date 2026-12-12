//! Dauerhafte Bildschirmaufnahme in den Ring-Buffer.
//!
//! Ein FFmpeg-Prozess: `ddagrab` (Desktop Duplication API) → Zeitstempel-Anker →
//! GPU-Skalierung → GPU-Encoder → Segment-Muxer (MPEG-TS, je `segment_seconds`
//! lang, jedes beginnt mit einem Keyframe). Das Bild verlässt die Grafikkarte nicht.
//!
//! **Warum MPEG-TS?** TS-Segmente lassen sich byteweise aneinanderhängen. Beim
//! Speichern liest FFmpeg alle Segmente als *einen* Strom (3× schneller als der
//! concat-Demuxer mit Einzeldateien, gemessen) und sie sind auch nach einem
//! Absturz lesbar. TS-Zeitstempel laufen nach 26,5 h über; deshalb wird FFmpeg
//! nach 20 h Laufzeit neu gestartet, sobald kein Clip aussteht.
//!
//! **Zeitstempel:** `ddagrab` stempelt das erste Bild mit 0. Der `setpts`-Ausdruck
//! merkt sich beim ersten Bild die Systemzeit (`RTCTIME`) relativ zu unserem Anker
//! und verschiebt alle Bilder darum. Die Segmentzeiten in der CSV-Liste sind damit
//! "Sekunden seit Anker" und lassen sich exakt auf die QPC-Uhr umrechnen.
//!
//! Stürzt FFmpeg ab (z. B. weil ein Spiel in den Vollbildmodus wechselt und Desktop
//! Duplication den Zugriff verliert, `887a0026`), startet der Recorder es neu.
//! Der neue Lauf nutzt **denselben Anker** (dieselbe "Epoche"): seine Zeitstempel
//! setzen die alten nahtlos fort, nur mit einer Lücke von wenigen Sekunden. So bleibt
//! der Buffer vor dem Absturz für Clips nutzbar (die Lücke wird ein Standbild, der
//! Ton läuft synchron weiter). Eine neue Epoche gibt es nur beim planmäßigen
//! Neustart nach 20 h.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use crossbeam_channel::Sender;

use crate::clock::{self, ClockAnchor, TICKS_PER_SEC};
use crate::config::Config;
use crate::encoder::{self, Pipeline};
use crate::events::EngineEvent;
use crate::ffmpeg;
use crate::ringbuffer::{RingBuffer, Segment};

/// Höchstes Alter einer Epoche (TS-Zeitstempel laufen 26,5 h nach dem Anker über).
const MAX_EPOCH: Duration = Duration::from_secs(20 * 3600);

/// Zeitbasis, die sich alle FFmpeg-Läufe bis zum nächsten planmäßigen Neustart teilen.
struct Epoch {
    no: u32,
    anchor: ClockAnchor,
    started: Instant,
}

impl Epoch {
    fn new(no: u32) -> Self {
        Epoch { no, anchor: ClockAnchor::now(), started: Instant::now() }
    }
}

pub struct Recorder {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Recorder {
    pub fn start(
        cfg: Arc<Config>,
        ffmpeg_exe: PathBuf,
        pipeline: Pipeline,
        buffer_dir: PathBuf,
        ring: RingBuffer,
        events: Sender<EngineEvent>,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let stop2 = stop.clone();
        let thread = std::thread::Builder::new()
            .name("recorder".into())
            .spawn(move || supervise(&cfg, &ffmpeg_exe, &pipeline, &buffer_dir, &ring, &events, &stop2))
            .expect("Recorder-Thread starten");
        Recorder { stop, thread: Some(thread) }
    }

    /// Beendet FFmpeg sauber (das laufende Segment wird noch abgeschlossen).
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Baut die FFmpeg-Argumente für einen Lauf.
pub fn build_args(
    cfg: &Config,
    pipeline: &Pipeline,
    anchor_unix_us: i64,
    list_path: &Path,
    segment_pattern: &Path,
) -> Vec<String> {
    let seg = cfg.video.segment_seconds;
    let gop = cfg.video.fps * seg;
    let setpts = format!(
        "setpts='if(eq(N,0),st(0,RTCTIME-{anchor_unix_us}-T*1000000),0);(T+ld(0)/1000000)/TB'"
    );
    let mut a: Vec<String> = vec!["-loglevel".into(), "warning".into(), "-copyts".into()];
    a.push("-filter_complex".into());
    // setparams: Farbkennzeichnung BT.709 (sonst übernimmt der Encoder teils sRGB vom Desktop).
    a.push(format!(
        "{},{},{},setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709:range=tv",
        encoder::ddagrab_source(cfg),
        setpts,
        pipeline.filters
    ));
    a.extend(pipeline.codec_args.iter().cloned());
    a.extend([
        "-g".into(),
        gop.to_string(),
        // Keyframe je `seg` Sekunden, gemessen ab dem vorigen erzwungenen Keyframe
        // (nicht ab t=0: in einer Epoche beginnt ein neuer Lauf bei t = Epochenalter).
        // Ein halbes Bild Toleranz gegen Rundungsfehler.
        "-force_key_frames".into(),
        format!(
            "expr:if(isnan(prev_forced_t),1,gte(t,prev_forced_t+{seg}-{half}))",
            half = 0.5 / cfg.video.fps as f64
        ),
        "-f".into(),
        "segment".into(),
        "-segment_time".into(),
        seg.to_string(),
        "-segment_format".into(),
        "mpegts".into(),
        "-reset_timestamps".into(),
        "0".into(),
        "-segment_list".into(),
        list_path.to_string_lossy().into_owned(),
        "-segment_list_type".into(),
        "csv".into(),
        "-segment_list_flags".into(),
        "live".into(),
        segment_pattern.to_string_lossy().into_owned(),
    ]);
    a
}

struct Run {
    child: Child,
    list_path: PathBuf,
    list_pos: u64,
    stderr_tail: Arc<Mutex<VecDeque<String>>>,
    started: Instant,
    last_segment: Instant,
    got_first: bool,
}

fn spawn_run(
    cfg: &Config,
    ffmpeg_exe: &Path,
    pipeline: &Pipeline,
    dir: &Path,
    run: u32,
    anchor: &ClockAnchor,
) -> Result<Run> {
    let list_path = dir.join(format!("r{run:03}.csv"));
    let pattern = dir.join(format!("r{run:03}_%08d.ts"));
    let mut cmd = ffmpeg::command(ffmpeg_exe, cfg.general.ffmpeg_priority);
    cmd.args(build_args(cfg, pipeline, anchor.unix_us, &list_path, &pattern));
    cmd.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped());
    tracing::debug!("FFmpeg-Lauf {run}: {:?}", cmd);
    let mut child = ffmpeg::spawn(&mut cmd)?;

    let tail = Arc::new(Mutex::new(VecDeque::with_capacity(20)));
    let stderr = child.stderr.take().expect("stderr piped");
    let tail2 = tail.clone();
    std::thread::Builder::new()
        .name("ffmpeg-stderr".into())
        .spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                let line = line.trim().to_string();
                if line.is_empty() {
                    continue;
                }
                tracing::warn!(target: "ffmpeg", "{line}");
                let mut t = tail2.lock().unwrap();
                if t.len() == 20 {
                    t.pop_front();
                }
                t.push_back(line);
            }
        })
        .context("stderr-Thread")?;

    let now = Instant::now();
    Ok(Run {
        child,
        list_path,
        list_pos: 0,
        stderr_tail: tail,
        started: now,
        last_segment: now,
        got_first: false,
    })
}

/// Liest neue, vollständige Zeilen der CSV-Segmentliste.
fn read_new_lines(run: &mut Run) -> Vec<String> {
    let Ok(mut f) = std::fs::File::open(&run.list_path) else { return Vec::new() };
    if f.seek(SeekFrom::Start(run.list_pos)).is_err() {
        return Vec::new();
    }
    let mut buf = String::new();
    if f.read_to_string(&mut buf).is_err() {
        return Vec::new();
    }
    // Nur bis zum letzten Zeilenumbruch: eine halb geschriebene Zeile kommt beim nächsten Mal.
    let Some(last_nl) = buf.rfind('\n') else { return Vec::new() };
    run.list_pos += (last_nl + 1) as u64;
    buf[..=last_nl].lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect()
}

/// "r001_00000004.ts,4.167000,5.166000" → (Dateiname, Index, Start, Ende)
fn parse_line(line: &str) -> Option<(String, u64, f64, f64)> {
    let mut it = line.rsplitn(3, ',');
    let end: f64 = it.next()?.parse().ok()?;
    let start: f64 = it.next()?.parse().ok()?;
    let name = it.next()?.trim_matches('"').to_string();
    let idx: u64 = name.rsplit('_').next()?.split('.').next()?.parse().ok()?;
    Some((name, idx, start, end))
}

fn stop_child(child: &mut Child) {
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(b"q");
        let _ = stdin.flush();
    }
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        if let Ok(Some(_)) = child.try_wait() {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = child.kill();
    let _ = child.wait();
}

fn supervise(
    cfg: &Config,
    ffmpeg_exe: &Path,
    pipeline: &Pipeline,
    dir: &Path,
    ring: &RingBuffer,
    events: &Sender<EngineEvent>,
    stop: &AtomicBool,
) {
    let keep_ticks = cfg.buffer_seconds() as i64 * TICKS_PER_SEC;
    let seg_secs = cfg.video.segment_seconds as u64;
    // Keine neuen Segmente in dieser Zeit = FFmpeg hängt.
    let watchdog = Duration::from_secs((seg_secs * 5).max(10));
    let mut run_no: u32 = 0;
    let mut epoch = Epoch::new(1);
    let mut backoff = Duration::from_secs(1);

    while !stop.load(Ordering::SeqCst) {
        run_no += 1;
        let mut run = match spawn_run(cfg, ffmpeg_exe, pipeline, dir, run_no, &epoch.anchor) {
            Ok(r) => r,
            Err(e) => {
                let _ = events.send(EngineEvent::Fatal { reason: format!("{e:#}") });
                return;
            }
        };
        tracing::info!("Aufnahme gestartet (Lauf {run_no}, {})", pipeline.name);

        let failure: Option<String> = loop {
            if stop.load(Ordering::SeqCst) {
                stop_child(&mut run.child);
                break None;
            }
            for line in read_new_lines(&mut run) {
                let Some((name, idx, start, end)) = parse_line(&line) else {
                    tracing::warn!("Unlesbare Segmentzeile: {line}");
                    continue;
                };
                let path = dir.join(&name);
                // Segment 0: FFmpeg meldet als Start immer 0.0 statt der echten Zeit.
                // Ohne verlässlichen Start lässt es sich nicht synchronisieren → verwerfen.
                if idx == 0 {
                    let _ = std::fs::remove_file(&path);
                    continue;
                }
                ring.push(Segment {
                    path,
                    epoch: epoch.no,
                    start: epoch.anchor.video_secs_to_ticks(start),
                    end: epoch.anchor.video_secs_to_ticks(end),
                });
                run.last_segment = Instant::now();
                if !run.got_first {
                    run.got_first = true;
                    let _ = events.send(EngineEvent::RecordingStarted {
                        encoder: pipeline.label(),
                        width: cfg.video.width,
                        height: cfg.video.height,
                        fps: cfg.video.fps,
                    });
                }
            }
            ring.prune(clock::now() - keep_ticks);

            match run.child.try_wait() {
                Ok(Some(status)) => {
                    let tail: Vec<String> = run.stderr_tail.lock().unwrap().iter().cloned().collect();
                    break Some(format!(
                        "FFmpeg beendet ({status}): {}",
                        tail.iter().rev().take(3).rev().cloned().collect::<Vec<_>>().join(" | ")
                    ));
                }
                Ok(None) => {}
                Err(e) => break Some(format!("FFmpeg-Status unbekannt: {e}")),
            }
            let since = if run.got_first { run.last_segment } else { run.started };
            if since.elapsed() > watchdog + if run.got_first { Duration::ZERO } else { Duration::from_secs(10) } {
                stop_child(&mut run.child);
                break Some("FFmpeg liefert keine Segmente mehr".into());
            }
            // Vorbeugender Neustart mit neuer Epoche vor dem TS-Zeitstempel-Überlauf
            // (26,5 h nach dem Anker), nur ohne ausstehenden Clip.
            if epoch.started.elapsed() > MAX_EPOCH && ring.pin_floor().is_none() {
                tracing::info!("Planmäßiger FFmpeg-Neustart nach {} h", MAX_EPOCH.as_secs() / 3600);
                stop_child(&mut run.child);
                epoch = Epoch::new(epoch.no + 1);
                break Some(String::new());
            }
            std::thread::sleep(Duration::from_millis(200));
        };

        let Some(reason) = failure else { break };
        if stop.load(Ordering::SeqCst) {
            break;
        }
        if reason.is_empty() {
            continue; // planmäßiger Neustart: sofort, ohne Fehlermeldung
        }
        // Ein Lauf, der lange gut lief, setzt die Wartezeit zurück.
        if run.started.elapsed() > Duration::from_secs(60) {
            backoff = Duration::from_secs(1);
        }
        tracing::warn!("{reason} – Neustart in {} s", backoff.as_secs());
        let _ = events.send(EngineEvent::RecordingInterrupted { reason });
        let until = Instant::now() + backoff;
        while Instant::now() < until && !stop.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(100));
        }
        backoff = (backoff * 2).min(Duration::from_secs(10));
    }
    tracing::info!("Aufnahme beendet");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_csv_line() {
        let (name, idx, s, e) = parse_line("r001_00000004.ts,4.167000,5.166000").unwrap();
        assert_eq!(name, "r001_00000004.ts");
        assert_eq!(idx, 4);
        assert!((s - 4.167).abs() < 1e-9 && (e - 5.166).abs() < 1e-9);
    }
}
