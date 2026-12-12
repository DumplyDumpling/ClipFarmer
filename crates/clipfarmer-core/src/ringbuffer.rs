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

use crate::clock::Ticks;

#[derive(Debug, Clone)]
pub struct Segment {
    pub path: PathBuf,
    /// FFmpeg-Lauf. Ein neuer Lauf (nach Absturz/Neustart) ist eine Lücke im Material.
    pub run: u32,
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

    /// Lückenlose Segmentfolge für den Bereich `[from, to]`.
    ///
    /// Es wird der FFmpeg-Lauf genommen, der `anchor` (den Auslösezeitpunkt) enthält
    /// bzw. der letzte Lauf davor. Segmente anderer Läufe sind durch eine Lücke getrennt
    /// und werden nicht hineingemischt.
    pub fn select(&self, from: Ticks, to: Ticks, anchor: Ticks) -> Vec<Segment> {
        let g = self.inner.lock().unwrap();
        let run = g
            .segments
            .iter()
            .rev()
            .find(|s| s.start <= anchor)
            .or_else(|| g.segments.front())
            .map(|s| s.run);
        let Some(run) = run else { return Vec::new() };
        g.segments
            .iter()
            .filter(|s| s.run == run && s.end > from && s.start < to)
            .cloned()
            .collect()
    }

    /// Entfernt alles (Dateien werden mit dem Sitzungsordner gelöscht).
    pub fn clear(&self) {
        self.inner.lock().unwrap().segments.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seg(run: u32, start: i64, end: i64) -> Segment {
        Segment { path: PathBuf::from(format!("nonexistent_{run}_{start}.mkv")), run, start, end }
    }

    #[test]
    fn select_picks_overlap_in_anchor_run() {
        let rb = RingBuffer::new();
        for i in 0..5 {
            rb.push(seg(1, i * 10, i * 10 + 10));
        }
        // Lücke durch Neustart, dann Lauf 2
        for i in 6..9 {
            rb.push(seg(2, i * 10, i * 10 + 10));
        }
        let s = rb.select(15, 35, 30);
        assert_eq!(s.iter().map(|s| s.start).collect::<Vec<_>>(), vec![10, 20, 30]);
        // Anker in Lauf 2: Lauf-1-Material wird nicht gemischt
        let s = rb.select(0, 85, 70);
        assert!(s.iter().all(|s| s.run == 2));
        assert_eq!(s.first().unwrap().start, 60);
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
