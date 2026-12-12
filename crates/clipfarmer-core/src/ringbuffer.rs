//! Index der Videosegmente im Ring-Buffer.
//!
//! FFmpeg schreibt fortlaufend nummerierte Segmente und überschreibt nie etwas
//! selbst. Gelöscht wird nur hier: Segmente, die älter als die Puffergröße sind,
//! **außer** sie werden noch für einen ausstehenden Clip gebraucht
//! (`retain_from`). Damit kann nichts überschrieben werden, während ein Clip
//! zusammengesetzt wird – das wäre mit FFmpegs eigenem `segment_wrap` möglich.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use crate::clock::{TICKS_PER_SEC, Ticks};

/// Größte Lücke (z. B. FFmpeg-Neustart nach Alt-Tab), die ein Clip überbrücken darf.
/// Bleibt unter FFmpegs `dts_delta_threshold` (10 s), sonst "repariert" FFmpeg die
/// Lücke beim Speichern weg und der Ton liefe versetzt.
pub const MAX_GAP: Ticks = 8 * TICKS_PER_SEC;

#[derive(Debug, Clone)]
pub struct Segment {
    pub path: PathBuf,
    /// Zeitstempel-Epoche. Segmente derselben Epoche haben eine gemeinsame Zeitbasis
    /// und lassen sich auch über FFmpeg-Neustarts hinweg aneinanderhängen.
    pub epoch: u32,
    pub start: Ticks,
    pub end: Ticks,
}

#[derive(Default)]
struct Inner {
    segments: VecDeque<Segment>,
    /// Untergrenze, die nicht gelöscht werden darf (ältester ausstehender Clip-Beginn).
    pins: Vec<(u64, Ticks)>,
    next_pin: u64,
}

/// Gemeinsam genutzter Segment-Index (Recorder schreibt, Clipper liest).
#[derive(Clone, Default)]
pub struct RingBuffer {
    inner: Arc<Mutex<Inner>>,
}

/// Hält Segmente ab einem Zeitpunkt fest, bis der Pin fallen gelassen wird.
pub struct Pin {
    rb: RingBuffer,
    id: u64,
}

impl Drop for Pin {
    fn drop(&mut self) {
        let mut g = self.rb.inner.lock().unwrap();
        g.pins.retain(|(id, _)| *id != self.id);
    }
}

impl Pin {
    pub fn update(&self, from: Ticks) {
        let mut g = self.rb.inner.lock().unwrap();
        if let Some(p) = g.pins.iter_mut().find(|(id, _)| *id == self.id) {
            p.1 = from;
        }
    }
}

impl RingBuffer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&self, seg: Segment) {
        let mut g = self.inner.lock().unwrap();
        g.segments.push_back(seg);
    }

    /// Verhindert das Löschen von Segmenten, die nach `from` enden.
    pub fn pin(&self, from: Ticks) -> Pin {
        let mut g = self.inner.lock().unwrap();
        let id = g.next_pin;
        g.next_pin += 1;
        g.pins.push((id, from));
        Pin { rb: self.clone(), id }
    }

    /// Frühester gepinnter Zeitpunkt (gilt auch für die Audio-Puffer).
    pub fn pin_floor(&self) -> Option<Ticks> {
        self.inner.lock().unwrap().pins.iter().map(|p| p.1).min()
    }

    /// Entfernt Segmente, die vor `keep_from` enden (und nicht gepinnt sind),
    /// und löscht ihre Dateien.
    pub fn prune(&self, keep_from: Ticks) {
        let doomed: Vec<PathBuf> = {
            let mut g = self.inner.lock().unwrap();
            let limit = g.pins.iter().map(|p| p.1).fold(keep_from, i64::min);
            let mut out = Vec::new();
            while let Some(front) = g.segments.front() {
                if front.end < limit {
                    out.push(g.segments.pop_front().unwrap().path);
                } else {
                    break;
                }
            }
            out
        };
        for p in doomed {
            if let Err(e) = std::fs::remove_file(&p) {
                tracing::debug!("Segment {} nicht gelöscht: {e}", p.display());
            }
        }
    }

    /// Ende des neuesten fertigen Segments.
    pub fn latest_end(&self) -> Option<Ticks> {
        self.inner.lock().unwrap().segments.back().map(|s| s.end)
    }

    /// Ältester verfügbarer Zeitpunkt.
    pub fn earliest_start(&self) -> Option<Ticks> {
        self.inner.lock().unwrap().segments.front().map(|s| s.start)
    }

    /// Anzahl der Segmente im Buffer.
    pub fn len_segments(&self) -> usize {
        self.inner.lock().unwrap().segments.len()
    }

    /// Zusammenhängende Segmentfolge für den Bereich `[from, to]`.
    ///
    /// Ausgehend vom Segment mit `anchor` (dem Auslösezeitpunkt, sonst dem letzten
    /// davor) wird in beide Richtungen erweitert, solange die Epoche gleich bleibt und
    /// keine Lücke größer als [`MAX_GAP`] ist. Kleinere Lücken (FFmpeg-Neustart)
    /// werden im Clip zu einem kurzen Standbild.
    pub fn select(&self, from: Ticks, to: Ticks, anchor: Ticks) -> Vec<Segment> {
        let g = self.inner.lock().unwrap();
        let segs = &g.segments;
        if segs.is_empty() {
            return Vec::new();
        }
        let center = segs.iter().rposition(|s| s.start <= anchor).unwrap_or(0);
        let joins = |a: &Segment, b: &Segment| a.epoch == b.epoch && b.start - a.end <= MAX_GAP;
        let mut lo = center;
        while lo > 0 && joins(&segs[lo - 1], &segs[lo]) {
            lo -= 1;
        }
        let mut hi = center;
        while hi + 1 < segs.len() && joins(&segs[hi], &segs[hi + 1]) {
            hi += 1;
        }
        segs.range(lo..=hi).filter(|s| s.end > from && s.start < to).cloned().collect()
    }

    /// Entfernt alles (Dateien werden mit dem Sitzungsordner gelöscht).
    pub fn clear(&self) {
        self.inner.lock().unwrap().segments.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: i64 = TICKS_PER_SEC;

    fn seg(epoch: u32, start: i64, end: i64) -> Segment {
        Segment { path: PathBuf::from(format!("nonexistent_{epoch}_{start}.ts")), epoch, start, end }
    }

    fn starts(v: &[Segment]) -> Vec<i64> {
        v.iter().map(|s| s.start / S).collect()
    }

    #[test]
    fn select_picks_overlap() {
        let rb = RingBuffer::new();
        for i in 0..5 {
            rb.push(seg(1, i * S, (i + 1) * S));
        }
        let s = rb.select(S + S / 2, 3 * S + S / 2, 3 * S);
        assert_eq!(starts(&s), vec![1, 2, 3]);
    }

    #[test]
    fn select_bridges_small_gap_after_restart() {
        let rb = RingBuffer::new();
        for i in 0..5 {
            rb.push(seg(1, i * S, (i + 1) * S));
        }
        // FFmpeg-Neustart: 3 s Lücke, gleiche Epoche → wird überbrückt
        for i in 8..11 {
            rb.push(seg(1, i * S, (i + 1) * S));
        }
        let s = rb.select(0, 11 * S, 9 * S);
        assert_eq!(starts(&s), vec![0, 1, 2, 3, 4, 8, 9, 10]);
    }

    #[test]
    fn select_stops_at_large_gap_or_new_epoch() {
        let rb = RingBuffer::new();
        for i in 0..3 {
            rb.push(seg(1, i * S, (i + 1) * S));
        }
        // 20 s Lücke → nicht überbrücken
        for i in 23..26 {
            rb.push(seg(1, i * S, (i + 1) * S));
        }
        // neue Epoche ohne Lücke → nicht mischen
        for i in 26..28 {
            rb.push(seg(2, i * S, (i + 1) * S));
        }
        assert_eq!(starts(&rb.select(0, 30 * S, 24 * S)), vec![23, 24, 25]);
        assert_eq!(starts(&rb.select(0, 30 * S, 27 * S)), vec![26, 27]);
        assert_eq!(starts(&rb.select(0, 30 * S, S)), vec![0, 1, 2]);
    }

    #[test]
    fn prune_respects_pins() {
        let rb = RingBuffer::new();
        for i in 0..10 {
            rb.push(seg(1, i * 10, i * 10 + 10));
        }
        let pin = rb.pin(25);
        rb.prune(80);
        assert_eq!(rb.earliest_start(), Some(20));
        drop(pin);
        rb.prune(80);
        assert_eq!(rb.earliest_start(), Some(70));
    }
}
