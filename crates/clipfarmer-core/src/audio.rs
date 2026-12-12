//! Tonaufnahme über WASAPI: pro Tonspur eine Quelle.
//!
//! * Gerät: Mikrofon oder der komplette Systemsound eines Ausgabegeräts (Loopback).
//! * Programme: Process Loopback (siehe [`crate::procaudio`]) für eine Gruppe von
//!   Prozessnamen (z. B. Spotify) oder für "alles andere mit Ton" (Spiel, Browser …).
//!   Eine Spur kann so aus mehreren Prozessen bestehen; jeder hat einen eigenen
//!   Chunk-Strom, beim Speichern werden sie zeitgenau zusammengemischt.
//!
//! **Warum nicht in FFmpeg?** FFmpeg kann unter Windows kein WASAPI-Loopback.
//! Rohes Audio per Pipe an FFmpeg zu schicken wäre möglich, aber dann hängt die
//! Synchronität davon ab, wann FFmpeg die Pipe liest. Stattdessen:
//!
//! * Jedes WASAPI-Paket trägt den exakten QPC-Zeitpunkt seiner Aufnahme
//!   (`u64QPCPosition`). Wir speichern Pakete samt diesem Zeitstempel in kleinen
//!   Chunk-Dateien (eigener Ring-Buffer auf der Platte, 192 kB/s pro Spur).
//! * Beim Clip legen wir die Pakete an ihre Zeitstempel. Lücken werden mit Stille
//!   gefüllt. Das passiert z. B. bei Loopback, wenn nichts abgespielt wird, denn
//!   dann liefert Windows gar keine Pakete. Die Taktabweichung der Soundkarte
//!   wird dadurch automatisch ausgeglichen.
//! * Video und Audio liegen damit auf derselben Uhr, unabhängig von FFmpeg.
//!   AAC-Encoding passiert nur beim Speichern eines Clips (< 1 s CPU für 90 s Ton),
//!   nicht dauerhaft.

use std::collections::{HashMap, VecDeque};
use std::fs::File;
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR, AUDCLNT_SHAREMODE_SHARED,
    AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_LOOPBACK,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, DEVICE_STATE_ACTIVE, EDataFlow, IAudioCaptureClient,
    IAudioClient, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, WAVE_FORMAT_PCM,
    WAVEFORMATEX, eCapture, eConsole, eRender,
};
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize, STGM_READ,
};
use windows::core::PWSTR;

use crate::clock::{self, TICKS_PER_SEC, Ticks};
use crate::procaudio::{self, ProcInfo};
use crate::ringbuffer::RingBuffer;

pub const SAMPLE_RATE: u32 = 48_000;
pub const CHANNELS: u16 = 2;
/// Bytes pro Frame (s16 stereo).
pub const FRAME_BYTES: usize = 4;
/// Bis zu dieser Abweichung gelten zwei Pakete als lückenlos (5 ms).
const CONTIGUITY_TOLERANCE_FRAMES: i64 = (SAMPLE_RATE / 200) as i64;
/// Neue Chunk-Datei nach dieser Zeit.
const CHUNK_TICKS: Ticks = TICKS_PER_SEC;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// Systemsound per Loopback; `None` = Standard-Ausgabegerät, sonst Teil des Gerätenamens.
    SystemLoopback(Option<String>),
    /// Mikrofon; `None` = Standard-Aufnahmegerät, sonst Teil des Gerätenamens.
    Microphone(Option<String>),
    /// Programme mit diesen Prozessnamen (samt Unterprozessen), z. B. `["Spotify.exe"]`.
    Apps(Vec<String>),
    /// Alle anderen Programme, die gerade eine Audio-Session haben, außer diesen
    /// Prozessnamen (und deren Unterprozessen).
    Rest(Vec<String>),
}

impl Source {
    fn is_loopback(&self) -> bool {
        matches!(self, Source::SystemLoopback(_))
    }
    fn is_device(&self) -> bool {
        matches!(self, Source::SystemLoopback(_) | Source::Microphone(_))
    }
    /// Folgt dem Windows-Standardgerät (kein fester Name konfiguriert)?
    fn follows_default(&self) -> bool {
        matches!(self, Source::SystemLoopback(None) | Source::Microphone(None))
    }
}

#[derive(Debug, Clone)]
struct Chunk {
    path: PathBuf,
    start: Ticks,
    end: Ticks,
}

/// Chunk-Index eines einzelnen Aufnahmestroms (ein Gerät oder ein Prozess).
type ChunkList = Arc<Mutex<VecDeque<Chunk>>>;

#[derive(Default)]
struct Shared {
    /// Alle Ströme dieser Spur (bei Programm-Spuren einer pro erfasstem Prozess,
    /// auch beendete, solange sie noch Material im Buffer haben).
    streams: Vec<ChunkList>,
    /// Anzeige: Gerätename bzw. erfasste Programme.
    device: Option<String>,
}

pub struct AudioTrack {
    /// Spurname (erscheint als Name der Tonspur im Clip).
    pub name: String,
    pub source: Source,
    shared: Arc<Mutex<Shared>>,
    stop: Arc<AtomicBool>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl AudioTrack {
    /// Startet die Aufnahme in einem eigenen Thread. Fehlende Geräte/Programme sind
    /// kein Fehler: der Thread sucht alle 2 s erneut (z. B. Headset eingesteckt,
    /// Spotify gestartet).
    pub fn start(name: String, source: Source, dir: PathBuf, keep_secs: u32, ring: RingBuffer) -> Result<Self> {
        std::fs::create_dir_all(&dir).with_context(|| format!("{} anlegen", dir.display()))?;
        let shared = Arc::new(Mutex::new(Shared::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let (s2, st2, src2, n2) = (shared.clone(), stop.clone(), source.clone(), name.clone());
        let thread = std::thread::Builder::new()
            .name(format!("audio-{name}"))
            .spawn(move || {
                if src2.is_device() {
                    device_thread(n2, src2, dir, keep_secs, ring, s2, st2)
                } else {
                    apps_thread(n2, src2, dir, keep_secs, ring, s2, st2)
                }
            })
            .context("Audio-Thread starten")?;
        Ok(AudioTrack { name, source, shared, stop, thread: Mutex::new(Some(thread)) })
    }

    /// Gerätename bzw. Liste der gerade erfassten Programme.
    pub fn device_name(&self) -> Option<String> {
        self.shared.lock().unwrap().device.clone()
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        let t = self.thread.lock().unwrap().take();
        if let Some(t) = t {
            let _ = t.join();
        }
    }

    /// Schreibt genau den Bereich `[from, to)` als rohes PCM (s16le, 48 kHz, stereo).
    /// Mehrere Ströme (Prozesse) werden dabei zusammengemischt.
    pub fn render(&self, from: Ticks, to: Ticks, out: &Path) -> Result<()> {
        let lists: Vec<ChunkList> = self.shared.lock().unwrap().streams.clone();
        let total = ticks_to_frames(to - from).max(0) as usize;
        let mut acc = vec![0i16; total * CHANNELS as usize];
        for list in lists {
            let chunks: Vec<Chunk> =
                list.lock().unwrap().iter().filter(|c| c.end > from && c.start < to).cloned().collect();
            if chunks.is_empty() {
                continue;
            }
            let mut files = Vec::with_capacity(chunks.len());
            for c in &chunks {
                let mut data = Vec::new();
                // Die neueste Datei wird evtl. gerade beschrieben; unvollständige Pakete am
                // Ende werden von parse_chunk ignoriert. Eine schon gelöschte Datei (Prozess
                // beendet, Buffer abgelaufen) ist kein Fehler.
                if File::open(&c.path).and_then(|mut f| f.read_to_end(&mut data)).is_ok() {
                    files.push(data);
                }
            }
            let mut packets = Vec::new();
            for data in &files {
                parse_chunk(data, &mut packets);
            }
            place_packets(&packets, from, to, MixInto { acc: &mut acc, pos: 0 })?;
        }
        let mut w = BufWriter::new(File::create(out).with_context(|| format!("{} anlegen", out.display()))?);
        for s in &acc {
            w.write_all(&s.to_le_bytes())?;
        }
        w.flush()?;
        Ok(())
    }
}

/// Addiert s16le-Daten (mit Sättigung) auf einen Mischpuffer.
struct MixInto<'a> {
    acc: &'a mut [i16],
    pos: usize,
}

impl Write for MixInto<'_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        // place_packets schreibt immer ganze Frames, also gerade Byte-Anzahlen.
        debug_assert!(buf.len().is_multiple_of(2));
        for s in buf.as_chunks::<2>().0 {
            if let Some(a) = self.acc.get_mut(self.pos) {
                *a = a.saturating_add(i16::from_le_bytes(*s));
            }
            self.pos += 1;
        }
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Unhörbar leises Paket (Spitze ≤ −78 dBFS)? Solche Pakete (pausierte Programme
/// liefern dauernd Rauschen im untersten Bit) werden nicht gespeichert; die Lücke
/// wird beim Speichern zu Stille.
fn is_quiet(pcm: &[u8]) -> bool {
    pcm.as_chunks::<2>().0.iter().all(|s| i16::from_le_bytes(*s).unsigned_abs() <= 4)
}

impl Drop for AudioTrack {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Ein Paket aus einer Chunk-Datei: Zeitstempel, PCM-Daten, "Zeit unsicher".
pub(crate) struct Packet<'a> {
    pub t: Ticks,
    pub pcm: &'a [u8],
    pub unsure: bool,
}

/// Datensatz-Format: i64 Zeit | u32 Frames | u32 Flags | Frames × 4 Bytes PCM.
const HEADER: usize = 16;

fn encode_packet(t: Ticks, pcm: &[u8], unsure: bool, buf: &mut Vec<u8>) {
    buf.clear();
    buf.extend_from_slice(&t.to_le_bytes());
    buf.extend_from_slice(&((pcm.len() / FRAME_BYTES) as u32).to_le_bytes());
    buf.extend_from_slice(&(unsure as u32).to_le_bytes());
    buf.extend_from_slice(pcm);
}

fn parse_chunk<'a>(data: &'a [u8], out: &mut Vec<Packet<'a>>) {
    let mut p = 0;
    while p + HEADER <= data.len() {
        let t = i64::from_le_bytes(data[p..p + 8].try_into().unwrap());
        let frames = u32::from_le_bytes(data[p + 8..p + 12].try_into().unwrap()) as usize;
        let unsure = u32::from_le_bytes(data[p + 12..p + 16].try_into().unwrap()) != 0;
        let len = frames * FRAME_BYTES;
        if p + HEADER + len > data.len() {
            break;
        }
        out.push(Packet { t, pcm: &data[p + HEADER..p + HEADER + len], unsure });
        p += HEADER + len;
    }
}

fn ticks_to_frames(t: Ticks) -> i64 {
    // Kaufmännisch runden, auch für negative Zeiten (div_euclid = abrunden Richtung −∞).
    (t as i128 * SAMPLE_RATE as i128 + (TICKS_PER_SEC / 2) as i128).div_euclid(TICKS_PER_SEC as i128) as i64
}

/// Legt Pakete an ihre Zeitstempel und schreibt einen lückenlosen Strom für `[from, to)`.
pub(crate) fn place_packets(packets: &[Packet], from: Ticks, to: Ticks, mut w: impl Write) -> Result<()> {
    let total = ticks_to_frames(to - from).max(0);
    let mut written: i64 = 0;
    let silence = [0u8; FRAME_BYTES * 1024];
    let write_silence = |w: &mut dyn Write, mut n: i64| -> Result<()> {
        while n > 0 {
            let k = n.min(1024) as usize;
            w.write_all(&silence[..k * FRAME_BYTES])?;
            n -= k as i64;
        }
        Ok(())
    };
    for p in packets {
        if written >= total {
            break;
        }
        let frames = (p.pcm.len() / FRAME_BYTES) as i64;
        let mut pos = ticks_to_frames(p.t - from);
        if p.unsure || (pos - written).abs() <= CONTIGUITY_TOLERANCE_FRAMES {
            pos = written; // lückenlos an das vorige Paket anhängen
        }
        if pos + frames <= written {
            continue; // liegt komplett vor dem bereits geschriebenen Bereich
        }
        if pos > written {
            let gap = (pos - written).min(total - written);
            write_silence(&mut w, gap)?;
            written += gap;
            if written >= total {
                break;
            }
        }
        let skip = (written - pos).max(0);
        let take = (frames - skip).min(total - written);
        if take > 0 {
            let a = (skip as usize) * FRAME_BYTES;
            let b = a + (take as usize) * FRAME_BYTES;
            w.write_all(&p.pcm[a..b])?;
            written += take;
        }
    }
    if written < total {
        write_silence(&mut w, total - written)?;
    }
    w.flush()?;
    Ok(())
}

// ---------------------------------------------------------------------------
// WASAPI
// ---------------------------------------------------------------------------

struct ComGuard;
impl ComGuard {
    fn init() -> Self {
        // SAFETY: Einmal pro Thread; S_FALSE (schon initialisiert) ist in Ordnung.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        ComGuard
    }
}
impl Drop for ComGuard {
    fn drop(&mut self) {
        // SAFETY: Gegenstück zu CoInitializeEx im selben Thread.
        unsafe { CoUninitialize() };
    }
}

fn pwstr_to_string(p: PWSTR) -> String {
    // SAFETY: p kommt von einer COM-Funktion, die einen gültigen, nullterminierten String
    // liefert, den wir anschließend mit CoTaskMemFree freigeben.
    unsafe {
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as *const _));
        s
    }
}

fn device_id(dev: &IMMDevice) -> String {
    // SAFETY: COM-Aufruf an gültigem Interface.
    unsafe { dev.GetId() }.map(pwstr_to_string).unwrap_or_default()
}

fn device_name(dev: &IMMDevice) -> String {
    // SAFETY: COM-Aufrufe an gültigen Interfaces; PROPVARIANT wird von Windows befüllt.
    unsafe {
        dev.OpenPropertyStore(STGM_READ)
            .and_then(|store| store.GetValue(&PKEY_Device_FriendlyName))
            .and_then(|v| PropVariantToStringAlloc(&v))
            .map(pwstr_to_string)
            .unwrap_or_else(|_| "Unbekanntes Gerät".into())
    }
}

fn enumerator() -> Result<IMMDeviceEnumerator> {
    // SAFETY: Standard-COM-Instanziierung.
    Ok(unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }?)
}

/// Gerät zur Quelle suchen.
fn find_device(en: &IMMDeviceEnumerator, source: &Source) -> Result<IMMDevice> {
    // SAFETY: COM-Aufrufe an gültigen Interfaces.
    unsafe {
        let (flow, name) = match source {
            Source::SystemLoopback(n) => (eRender, n),
            Source::Microphone(n) => (eCapture, n),
            Source::Apps(_) | Source::Rest(_) => return Err(anyhow!("Programm-Quelle hat kein Gerät")),
        };
        let Some(name) = name else {
            return Ok(en.GetDefaultAudioEndpoint(flow, eConsole)?);
        };
        let wanted = name.to_lowercase();
        let list = en.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
        for i in 0..list.GetCount()? {
            let dev = list.Item(i)?;
            if device_name(&dev).to_lowercase().contains(&wanted) {
                return Ok(dev);
            }
        }
        let kind = if source.is_loopback() { "Ausgabegerät" } else { "Mikrofon" };
        Err(anyhow!("Kein {kind} mit \"{name}\" im Namen gefunden (aktiv?)"))
    }
}

/// Liste aller Geräte einer Richtung (für Logs/README: "welche Namen gibt es?").
pub fn list_devices(capture: bool) -> Vec<String> {
    let _com = ComGuard::init();
    let flow: EDataFlow = if capture { eCapture } else { eRender };
    let Ok(en) = enumerator() else { return Vec::new() };
    // SAFETY: COM-Aufrufe an gültigen Interfaces.
    unsafe {
        let Ok(list) = en.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) else { return Vec::new() };
        (0..list.GetCount().unwrap_or(0))
            .filter_map(|i| list.Item(i).ok())
            .map(|d| device_name(&d))
            .collect()
    }
}

struct Stream {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    device_id: String,
}

/// Unser Wunschformat. Windows wandelt das Mischformat des Geräts (z. B. 32-bit
/// float 7.1) selbst in 48 kHz / 16 bit / stereo um (AUTOCONVERTPCM).
fn wave_format() -> WAVEFORMATEX {
    WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: CHANNELS,
        nSamplesPerSec: SAMPLE_RATE,
        nAvgBytesPerSec: SAMPLE_RATE * FRAME_BYTES as u32,
        nBlockAlign: FRAME_BYTES as u16,
        wBitsPerSample: 16,
        cbSize: 0,
    }
}

/// Initialisiert und startet einen Capture-Client im gemeinsamen Modus.
fn start_client(client: &IAudioClient, loopback: bool) -> Result<IAudioCaptureClient> {
    let fmt = wave_format();
    let mut flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
    if loopback {
        flags |= AUDCLNT_STREAMFLAGS_LOOPBACK;
    }
    // SAFETY: COM-Aufrufe an gültigen Interfaces; `fmt` lebt während Initialize.
    unsafe {
        // 200 ms Puffer: wir lesen alle 10 ms, also viel Reserve gegen Ruckler.
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 2_000_000, 0, &fmt, None)?;
        let capture: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        Ok(capture)
    }
}

fn open_stream(en: &IMMDeviceEnumerator, source: &Source) -> Result<(Stream, String)> {
    let dev = find_device(en, source)?;
    let name = device_name(&dev);
    let id = device_id(&dev);
    // SAFETY: COM-Aufruf an gültigem Interface.
    let client: IAudioClient = unsafe { dev.Activate(CLSCTX_ALL, None) }?;
    let capture = start_client(&client, source.is_loopback())?;
    Ok((Stream { client, capture, device_id: id }, name))
}

/// Schreibt Pakete eines Stroms in rotierende Chunk-Dateien und pflegt dessen Index.
struct ChunkWriter {
    dir: PathBuf,
    tag: String,
    seq: u64,
    file: Option<File>,
    cur_start: Ticks,
    buf: Vec<u8>,
    list: ChunkList,
}

impl ChunkWriter {
    /// Neuer Strom, gleich in der Spur angemeldet.
    fn new(dir: &Path, tag: String, shared: &Arc<Mutex<Shared>>) -> Self {
        let list: ChunkList = Arc::default();
        shared.lock().unwrap().streams.push(list.clone());
        ChunkWriter { dir: dir.to_path_buf(), tag, seq: 0, file: None, cur_start: 0, buf: Vec::new(), list }
    }

    fn write(&mut self, t: Ticks, pcm: &[u8], unsure: bool) -> Result<()> {
        let frames = (pcm.len() / FRAME_BYTES) as i64;
        let end = t + frames * TICKS_PER_SEC / SAMPLE_RATE as i64;
        if self.file.is_none() || t - self.cur_start >= CHUNK_TICKS {
            self.seq += 1;
            let path = self.dir.join(format!("{}_{:08}.pcm", self.tag, self.seq));
            self.file = Some(File::create(&path).with_context(|| format!("{} anlegen", path.display()))?);
            self.cur_start = t;
            self.list.lock().unwrap().push_back(Chunk { path, start: t, end });
        }
        encode_packet(t, pcm, unsure, &mut self.buf);
        // Ein write pro Paket (~100/s): landet im Dateicache, sofort für render() lesbar.
        self.file.as_mut().unwrap().write_all(&self.buf)?;
        if let Some(c) = self.list.lock().unwrap().back_mut() {
            c.end = c.end.max(end);
        }
        Ok(())
    }

    /// Löscht Chunks, die vor `keep_from` enden. Den aktuellen (letzten) Chunk eines
    /// laufenden Stroms nie, bei einem beendeten Strom (`finished`) auch diesen.
    fn prune(&mut self, keep_from: Ticks, finished: bool) {
        let min_len = if finished { 0 } else { 1 };
        let doomed: Vec<PathBuf> = {
            let mut g = self.list.lock().unwrap();
            let mut v = Vec::new();
            while g.len() > min_len && g.front().is_some_and(|c| c.end < keep_from) {
                v.push(g.pop_front().unwrap().path);
            }
            v
        };
        if finished && !doomed.is_empty() {
            self.file = None; // Datei schließen, damit sie gelöscht werden kann
        }
        for p in doomed {
            let _ = std::fs::remove_file(p);
        }
    }

    fn is_empty(&self) -> bool {
        self.list.lock().unwrap().is_empty()
    }

    /// Strom aus der Spur abmelden (nachdem er leer ist).
    fn unregister(&self, shared: &Arc<Mutex<Shared>>) {
        shared.lock().unwrap().streams.retain(|l| !Arc::ptr_eq(l, &self.list));
    }
}

/// Löschgrenze: Buffer-Länge, aber nichts, was ein ausstehender Clip braucht.
fn prune_floor(ring: &RingBuffer, keep: Ticks) -> Ticks {
    let now_floor = clock::now() - keep;
    ring.pin_floor().map_or(now_floor, |p| p.min(now_floor))
}

fn device_thread(
    name: String,
    source: Source,
    dir: PathBuf,
    keep_secs: u32,
    ring: RingBuffer,
    shared: Arc<Mutex<Shared>>,
    stop: Arc<AtomicBool>,
) {
    let _com = ComGuard::init();
    let mut writer = ChunkWriter::new(&dir, "dev".into(), &shared);
    let keep = keep_secs as i64 * TICKS_PER_SEC;
    let mut last_error = String::new();

    while !stop.load(Ordering::SeqCst) {
        let result = enumerator().and_then(|en| {
            let (stream, dev) = open_stream(&en, &source)?;
            tracing::info!("{name}: Aufnahme von \"{dev}\"");
            shared.lock().unwrap().device = Some(dev);
            last_error.clear();
            run_stream(&en, &name, &source, &stream, &mut writer, &ring, keep, &stop)
        });
        if let Err(e) = result {
            let msg = format!("{e:#}");
            if msg != last_error {
                tracing::warn!("{name}: {msg} – neuer Versuch in 2 s");
                last_error = msg;
            }
            shared.lock().unwrap().device = None;
            let until = Instant::now() + Duration::from_secs(2);
            while Instant::now() < until && !stop.load(Ordering::SeqCst) {
                writer.prune(prune_floor(&ring, keep), false);
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }
}

/// Liest alle anstehenden Pakete eines Capture-Clients in den Writer.
/// Stille/unhörbare Pakete werden übersprungen. `stats` = (Pakete, davon leise).
fn drain(
    capture: &IAudioCaptureClient,
    writer: &mut ChunkWriter,
    fix: &mut ClockFix,
    title: &str,
    stats: &mut (u32, u32),
) -> Result<()> {
    // SAFETY: COM-Aufrufe an gültigen Interfaces; der Puffer ist zwischen GetBuffer
    // und ReleaseBuffer gültig und wird nur dort gelesen.
    unsafe {
        while capture.GetNextPacketSize()? > 0 {
            let mut data: *mut u8 = std::ptr::null_mut();
            let mut frames = 0u32;
            let mut flags = 0u32;
            let mut qpc = 0u64;
            capture.GetBuffer(&mut data, &mut frames, &mut flags, None, Some(&mut qpc))?;
            let len = frames as usize * FRAME_BYTES;
            let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null();
            let unsure = flags & AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR.0 as u32 != 0;
            let t = fix.correct(qpc as Ticks, frames, clock::now(), title);
            stats.0 += 1;
            let r = if silent || is_quiet(std::slice::from_raw_parts(data, len)) {
                stats.1 += 1;
                Ok(())
            } else {
                writer.write(t, std::slice::from_raw_parts(data, len), unsure)
            };
            capture.ReleaseBuffer(frames)?;
            r?;
        }
    }
    Ok(())
}

/// Ein per Process Loopback erfasster Prozess(baum).
struct ProcCapture {
    pid: u32,
    exe: String,
    client: IAudioClient,
    capture: IAudioCaptureClient,
    writer: ChunkWriter,
    fix: ClockFix,
}

/// Welche Prozess(bäume) gehören gerade zur Spur? Liefert Wurzel-PIDs.
fn wanted_pids(
    source: &Source,
    procs: &HashMap<u32, ProcInfo>,
    sessions: &[u32],
    own_pid: u32,
) -> Vec<u32> {
    let matches_any = |exe: &str, names: &[String]| names.iter().any(|n| procaudio::exe_matches(exe, n));
    match source {
        Source::Apps(names) => procs
            .values()
            .filter(|p| matches_any(&p.exe, names))
            // nur Wurzeln: Der Elternprozess gehört nicht selbst zur Gruppe
            .filter(|p| procs.get(&p.parent).is_none_or(|pp| !matches_any(&pp.exe, names)))
            .map(|p| p.pid)
            .collect(),
        Source::Rest(excluded) => {
            let candidates: Vec<u32> = sessions
                .iter()
                .copied()
                .filter(|&pid| {
                    let chain: Vec<u32> = std::iter::once(pid).chain(procaudio::ancestors(procs, pid)).collect();
                    chain.iter().all(|&p| {
                        p != own_pid && procs.get(&p).is_none_or(|info| !matches_any(&info.exe, excluded))
                    })
                })
                .collect();
            // Liegt ein Kandidat im Baum eines anderen, deckt der andere ihn schon ab.
            candidates
                .iter()
                .copied()
                .filter(|&pid| !procaudio::ancestors(procs, pid).iter().any(|a| candidates.contains(a)))
                .collect()
        }
        _ => Vec::new(),
    }
}

/// Spur aus Programmen: erfasst alle passenden Prozesse, passt die Auswahl alle 2 s an.
fn apps_thread(
    name: String,
    source: Source,
    dir: PathBuf,
    keep_secs: u32,
    ring: RingBuffer,
    shared: Arc<Mutex<Shared>>,
    stop: Arc<AtomicBool>,
) {
    let _com = ComGuard::init();
    let keep = keep_secs as i64 * TICKS_PER_SEC;
    let own_pid = std::process::id();
    let mut active: Vec<ProcCapture> = Vec::new();
    let mut retired: Vec<ChunkWriter> = Vec::new();
    // Fehlgeschlagene PIDs nicht dauernd neu versuchen.
    let mut failed: HashMap<u32, Instant> = HashMap::new();
    let mut stream_no = 0u32;
    let mut last_scan: Option<Instant> = None;
    let mut stats_since = Instant::now();
    let mut stats = (0u32, 0u32);
    let mut en: Option<IMMDeviceEnumerator> = None;

    while !stop.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(10));
        let mut i = 0;
        while i < active.len() {
            let c = &mut active[i];
            if let Err(e) = drain(&c.capture, &mut c.writer, &mut c.fix, &name, &mut stats) {
                tracing::info!("{name}: {} (PID {}) beendet: {e:#}", c.exe, c.pid);
                let c = active.swap_remove(i);
                // SAFETY: Stop an einem gestarteten Client ist immer erlaubt.
                unsafe {
                    let _ = c.client.Stop();
                }
                retired.push(c.writer);
            } else {
                i += 1;
            }
        }

        if last_scan.is_some_and(|t| t.elapsed() < Duration::from_secs(2)) {
            continue;
        }
        last_scan = Some(Instant::now());
        if en.is_none() {
            en = enumerator().ok();
        }
        let procs = procaudio::snapshot();
        let sessions = match (&source, &en) {
            (Source::Rest(_), Some(en)) => procaudio::session_pids(en),
            _ => Vec::new(),
        };
        let wanted = wanted_pids(&source, &procs, &sessions, own_pid);

        // Beendete Prozesse abmelden. "Rest" behält einen Prozess, solange er läuft,
        // auch wenn seine Session gerade abgelaufen ist (spart Neustarts).
        let mut i = 0;
        while i < active.len() {
            let c = &active[i];
            let alive = procs.get(&c.pid).is_some_and(|p| p.exe == c.exe);
            let keep_it = alive && (wanted.contains(&c.pid) || matches!(source, Source::Rest(_)));
            if keep_it {
                i += 1;
                continue;
            }
            let c = active.swap_remove(i);
            tracing::info!("{name}: {} (PID {}) nicht mehr erfasst", c.exe, c.pid);
            // SAFETY: Stop an einem gestarteten Client ist immer erlaubt.
            unsafe {
                let _ = c.client.Stop();
            }
            retired.push(c.writer);
        }

        // Neue Prozesse erfassen.
        failed.retain(|_, t| t.elapsed() < Duration::from_secs(30));
        for pid in wanted {
            if active.iter().any(|c| c.pid == pid) || failed.contains_key(&pid) {
                continue;
            }
            let exe = procs.get(&pid).map(|p| p.exe.clone()).unwrap_or_default();
            let opened = procaudio::activate_process_loopback(pid)
                .and_then(|client| start_client(&client, true).map(|cap| (client, cap)));
            match opened {
                Ok((client, capture)) => {
                    stream_no += 1;
                    tracing::info!("{name}: erfasse {exe} (PID {pid})");
                    active.push(ProcCapture {
                        pid,
                        exe,
                        client,
                        capture,
                        writer: ChunkWriter::new(&dir, format!("p{stream_no:03}"), &shared),
                        fix: ClockFix::default(),
                    });
                }
                Err(e) => {
                    tracing::warn!("{name}: {exe} (PID {pid}) nicht erfassbar: {e:#}");
                    failed.insert(pid, Instant::now());
                }
            }
        }

        let label = if active.is_empty() {
            None
        } else {
            let mut names: Vec<&str> = active.iter().map(|c| c.exe.as_str()).collect();
            names.sort_unstable();
            names.dedup();
            Some(names.join(", "))
        };
        shared.lock().unwrap().device = label;

        // Alte Chunks löschen; beendete Ströme verschwinden, sobald sie leer sind.
        let floor = prune_floor(&ring, keep);
        for c in &mut active {
            c.writer.prune(floor, false);
        }
        retired.retain_mut(|w| {
            w.prune(floor, true);
            if w.is_empty() {
                w.unregister(&shared);
                false
            } else {
                true
            }
        });

        if stats_since.elapsed() > Duration::from_secs(10) {
            tracing::debug!("{name}: {} Prozesse, {} Pakete ({} leise)", active.len(), stats.0, stats.1);
            stats = (0, 0);
            stats_since = Instant::now();
        }
    }
    for c in &active {
        // SAFETY: Stop an einem gestarteten Client ist immer erlaubt.
        unsafe {
            let _ = c.client.Stop();
        }
    }
}

/// Absicherung gegen Treiber mit falschen Paket-Zeitstempeln.
///
/// Normalerweise liefert WASAPI die QPC-Zeit der Aufnahme. Manche virtuellen
/// Treiber liefern aber Unsinn (gemessen: SteelSeries Sonar, um 2³²·10⁵ Ticks
/// versetzt). Liegt ein Zeitstempel mehr als 1 s neben "jetzt", schätzen wir den
/// konstanten Versatz: Ein Paket kann frühestens gelesen werden, wenn sein letztes
/// Sample aufgenommen ist, also gilt `Ende_Treiber − jetzt ≤ Versatz`. Das Maximum
/// über alle Pakete nähert sich dem echten Versatz (bis auf wenige ms).
#[derive(Default)]
struct ClockFix {
    offset: Option<Ticks>,
}

impl ClockFix {
    fn correct(&mut self, raw: Ticks, frames: u32, now: Ticks, title: &str) -> Ticks {
        let dur = frames as i64 * TICKS_PER_SEC / SAMPLE_RATE as i64;
        let candidate = raw + dur - now;
        match self.offset {
            None if candidate.abs() <= TICKS_PER_SEC => raw,
            None => {
                tracing::info!(
                    "{title}: Treiber liefert unplausible Zeitstempel (Versatz {:.0} s) – schätze Versatz selbst",
                    clock::secs(candidate)
                );
                self.offset = Some(candidate);
                raw - candidate
            }
            Some(o) => {
                let o = o.max(candidate);
                self.offset = Some(o);
                raw - o
            }
        }
    }
}

/// Liest Pakete, bis ein Fehler auftritt, das Standardgerät wechselt oder gestoppt wird.
#[allow(clippy::too_many_arguments)]
fn run_stream(
    en: &IMMDeviceEnumerator,
    name: &str,
    source: &Source,
    s: &Stream,
    writer: &mut ChunkWriter,
    ring: &RingBuffer,
    keep: Ticks,
    stop: &AtomicBool,
) -> Result<()> {
    let follows_default = source.follows_default();
    let mut last_check = Instant::now();
    // Diagnose: Pakete pro 10 s (Log-Level debug).
    let mut stat_since = Instant::now();
    let mut stats = (0u32, 0u32);
    let mut clock_fix = ClockFix::default();
    let result = (|| -> Result<()> {
        while !stop.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(10));
            drain(&s.capture, writer, &mut clock_fix, name, &mut stats)?;
            if stat_since.elapsed() > Duration::from_secs(10) {
                tracing::debug!("{name}: {} Pakete ({} leise)", stats.0, stats.1);
                stat_since = Instant::now();
                stats = (0, 0);
            }
            if last_check.elapsed() > Duration::from_secs(2) {
                last_check = Instant::now();
                writer.prune(prune_floor(ring, keep), false);
                // Ausgabegerät gewechselt (z. B. Kopfhörer statt Lautsprecher)? Dann neu öffnen,
                // sonst würde der Loopback weiter das alte, stumme Gerät aufnehmen.
                if follows_default
                    && let Ok(dev) = find_device(en, source)
                    && device_id(&dev) != s.device_id
                {
                    tracing::info!("{name}: Standardgerät gewechselt");
                    return Ok(());
                }
            }
        }
        Ok(())
    })();
    // SAFETY: Stop an einem gestarteten Client ist immer erlaubt.
    unsafe {
        let _ = s.client.Stop();
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pcm(frames: usize, v: u8) -> Vec<u8> {
        vec![v; frames * FRAME_BYTES]
    }

    fn render(packets: &[Packet], from: Ticks, to: Ticks) -> Vec<u8> {
        let mut out = Vec::new();
        place_packets(packets, from, to, &mut out).unwrap();
        out
    }

    const MS: Ticks = clock::TICKS_PER_MS;

    #[test]
    fn exact_length_and_gap_fill() {
        // 10 ms Ton bei 0, dann Stille-Lücke (keine Pakete), 10 ms Ton bei 100 ms
        let a = pcm(480, 1);
        let b = pcm(480, 2);
        let packets = [
            Packet { t: 0, pcm: &a, unsure: false },
            Packet { t: 100 * MS, pcm: &b, unsure: false },
        ];
        let out = render(&packets, 0, 200 * MS);
        assert_eq!(out.len(), 9600 * FRAME_BYTES); // 200 ms bei 48 kHz
        assert!(out[..480 * 4].iter().all(|&x| x == 1));
        assert!(out[480 * 4..4800 * 4].iter().all(|&x| x == 0));
        assert!(out[4800 * 4..5280 * 4].iter().all(|&x| x == 2));
        assert!(out[5280 * 4..].iter().all(|&x| x == 0));
    }

    #[test]
    fn small_jitter_is_contiguous_and_overlap_trimmed() {
        let a = pcm(480, 1);
        let b = pcm(480, 2);
        // b kommt 1 ms "zu früh" laut Zeitstempel: innerhalb der Toleranz → direkt anhängen
        let packets = [
            Packet { t: 0, pcm: &a, unsure: false },
            Packet { t: 9 * MS, pcm: &b, unsure: false },
        ];
        let out = render(&packets, 0, 20 * MS);
        assert!(out[..480 * 4].iter().all(|&x| x == 1));
        assert!(out[480 * 4..960 * 4].iter().all(|&x| x == 2));
    }

    #[test]
    fn starts_mid_packet() {
        let a = pcm(4800, 7); // 100 ms
        let packets = [Packet { t: 0, pcm: &a, unsure: false }];
        let out = render(&packets, 50 * MS, 150 * MS);
        assert_eq!(out.len(), 4800 * FRAME_BYTES);
        assert!(out[..2400 * 4].iter().all(|&x| x == 7));
        assert!(out[2400 * 4..].iter().all(|&x| x == 0));
    }

    #[test]
    fn clock_fix_passes_good_and_repairs_bad_timestamps() {
        let mut f = ClockFix::default();
        // plausibel: unverändert
        assert_eq!(f.correct(1_000 * MS, 480, 1_015 * MS, "t"), 1_000 * MS);
        // Sonar-artig: konstanter Riesenversatz, Lesen 5 ms bzw. 1 ms nach Paketende
        let bad = 429_496_729_600_000i64;
        let mut f = ClockFix::default();
        let t1 = f.correct(bad + 2_000 * MS, 480, 2_015 * MS, "t");
        assert_eq!(t1, 2_005 * MS); // erste Schätzung: 5 ms zu spät
        let t2 = f.correct(bad + 2_010 * MS, 480, 2_021 * MS, "t");
        assert_eq!(t2, 2_011 * MS); // Schätzung verbessert sich: nur noch 1 ms daneben
    }

    #[test]
    fn mix_saturates() {
        let mut acc = vec![30_000i16, -5, 7];
        let mut m = MixInto { acc: &mut acc, pos: 0 };
        m.write_all(&[10_000i16.to_le_bytes(), 5i16.to_le_bytes(), 1i16.to_le_bytes()].concat()).unwrap();
        assert_eq!(acc, vec![i16::MAX, 0, 8]);
        assert!(is_quiet(&[3i16.to_le_bytes(), (-4i16).to_le_bytes()].concat()));
        assert!(!is_quiet(&[5i16.to_le_bytes()].concat()));
    }

    #[test]
    fn rest_picks_session_roots_without_excluded_trees() {
        let p = |pid, parent, exe: &str| (pid, ProcInfo { pid, parent, exe: exe.into() });
        let procs: HashMap<u32, ProcInfo> = [
            p(1, 0, "explorer.exe"),
            p(10, 1, "Discord.exe"),
            p(11, 10, "Discord.exe"), // Discord-Audio im Kindprozess
            p(20, 1, "chrome.exe"),
            p(21, 20, "chrome.exe"), // Session im Kind, Eltern ebenfalls Session
            p(30, 1, "VALORANT.exe"),
            p(40, 1, "clipfarmer-ui.exe"),
            p(41, 40, "msedgewebview2.exe"), // Vorschau in unserer Oberfläche
        ]
        .into_iter()
        .collect();
        let sessions = [11, 20, 21, 30, 41];
        let src = Source::Rest(vec!["Discord.exe".into(), "clipfarmer-ui.exe".into()]);
        let mut got = wanted_pids(&src, &procs, &sessions, 999);
        got.sort();
        assert_eq!(got, vec![20, 30]);
        let apps = Source::Apps(vec!["Discord.exe".into()]);
        assert_eq!(wanted_pids(&apps, &procs, &[], 999), vec![10]);
    }

    #[test]
    fn chunk_roundtrip() {
        let mut buf = Vec::new();
        let mut file = Vec::new();
        encode_packet(123, &pcm(10, 3), false, &mut buf);
        file.extend_from_slice(&buf);
        encode_packet(456, &pcm(5, 4), true, &mut buf);
        file.extend_from_slice(&buf);
        file.extend_from_slice(&[1, 2, 3]); // halb geschriebenes Paket
        let mut v = Vec::new();
        parse_chunk(&file, &mut v);
        assert_eq!(v.len(), 2);
        assert_eq!((v[0].t, v[0].pcm.len(), v[0].unsure), (123, 40, false));
        assert_eq!((v[1].t, v[1].pcm.len(), v[1].unsure), (456, 20, true));
    }
}
