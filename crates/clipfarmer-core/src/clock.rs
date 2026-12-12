//! Eine gemeinsame, monotone Zeitbasis für Video, Audio und Hotkeys.
//!
//! Alle Zeitpunkte im Programm sind [`Ticks`]: 100-ns-Einheiten des
//! Windows-Performance-Counters (QPC). Das ist dieselbe Einheit, in der WASAPI
//! die Aufnahmezeit jedes Audiopakets liefert (`u64QPCPosition`). Video und Audio
//! landen dadurch ohne Umrechnung auf derselben Uhr.

use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};

/// Zeitpunkt bzw. Dauer in 100-ns-Einheiten der QPC-Uhr.
pub type Ticks = i64;

pub const TICKS_PER_SEC: i64 = 10_000_000;
pub const TICKS_PER_MS: i64 = 10_000;

fn qpc_frequency() -> i64 {
    static FREQ: OnceLock<i64> = OnceLock::new();
    *FREQ.get_or_init(|| {
        let mut f = 0i64;
        // SAFETY: Zeiger auf eine lokale Variable; die Funktion kann ab Windows XP nicht fehlschlagen.
        unsafe { QueryPerformanceFrequency(&mut f).expect("QueryPerformanceFrequency") };
        f
    })
}

/// Aktuelle Zeit auf der QPC-Uhr in 100-ns-Einheiten.
pub fn now() -> Ticks {
    let mut c = 0i64;
    // SAFETY: Zeiger auf eine lokale Variable; die Funktion kann ab Windows XP nicht fehlschlagen.
    unsafe { QueryPerformanceCounter(&mut c).expect("QueryPerformanceCounter") };
    let f = qpc_frequency();
    ((c as i128 * TICKS_PER_SEC as i128) / f as i128) as i64
}

/// Systemzeit (UTC) in Mikrosekunden seit 1970, so wie FFmpegs `RTCTIME`.
pub fn unix_micros() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_micros() as i64)
        .unwrap_or(0)
}

/// Ein gleichzeitig abgelesenes Paar aus QPC-Zeit und Systemzeit.
///
/// FFmpeg stempelt das erste Videobild mit der Systemzeit (`RTCTIME`); mit diesem
/// Anker rechnen wir das auf die QPC-Uhr um.
#[derive(Clone, Copy, Debug)]
pub struct ClockAnchor {
    pub qpc: Ticks,
    pub unix_us: i64,
}

impl ClockAnchor {
    pub fn now() -> Self {
        // Systemzeit zwischen zwei QPC-Ablesungen lesen und die Mitte nehmen:
        // Fehler dadurch < 1 µs statt "irgendwann im Aufruf".
        let a = now();
        let unix_us = unix_micros();
        let b = now();
        ClockAnchor { qpc: a + (b - a) / 2, unix_us }
    }

    /// Wandelt Sekunden relativ zu `unix_us` (wie sie in den Videosegmenten stehen) in QPC-Ticks.
    pub fn video_secs_to_ticks(&self, secs: f64) -> Ticks {
        self.qpc + (secs * TICKS_PER_SEC as f64).round() as i64
    }
}

pub fn secs(t: Ticks) -> f64 {
    t as f64 / TICKS_PER_SEC as f64
}

pub fn from_secs(s: f64) -> Ticks {
    (s * TICKS_PER_SEC as f64).round() as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn now_is_monotonic_and_scaled() {
        let a = now();
        std::thread::sleep(std::time::Duration::from_millis(50));
        let b = now();
        let d = b - a;
        assert!((45 * TICKS_PER_MS..500 * TICKS_PER_MS).contains(&d), "delta {d}");
    }

    #[test]
    fn anchor_conversion() {
        let a = ClockAnchor { qpc: 1_000, unix_us: 0 };
        assert_eq!(a.video_secs_to_ticks(1.5), 1_000 + 15_000_000);
    }
}
