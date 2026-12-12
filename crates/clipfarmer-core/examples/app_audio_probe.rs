//! Testhilfe: Audio-Sessions auflisten und den Ton eines Prozesses (samt
//! Unterprozessen) 4 s lang per Process Loopback aufnehmen.
//!
//!     cargo run -p clipfarmer-core --example app_audio_probe -- [pid|exe-name]

use std::time::{Duration, Instant};

use clipfarmer_core::clock;
use clipfarmer_core::procaudio::{activate_process_loopback, exe_matches, session_pids, snapshot};
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_LOOPBACK, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, IAudioCaptureClient, IMMDeviceEnumerator,
    MMDeviceEnumerator, WAVE_FORMAT_PCM, WAVEFORMATEX,
};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};

fn main() -> anyhow::Result<()> {
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
    let en: IMMDeviceEnumerator = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
    let procs = snapshot();
    println!("Audio-Sessions:");
    for pid in session_pids(&en) {
        let exe = procs.get(&pid).map(|p| p.exe.as_str()).unwrap_or("?");
        println!("  {pid:>6}  {exe}");
    }
    let Some(arg) = std::env::args().nth(1) else { return Ok(()) };
    let pid: u32 = match arg.parse() {
        Ok(p) => p,
        Err(_) => {
            // Wurzelprozess des Namens: dessen Eltern heißen anders.
            procs
                .values()
                .filter(|p| exe_matches(&p.exe, &arg))
                .find(|p| procs.get(&p.parent).is_none_or(|pp| !exe_matches(&pp.exe, &arg)))
                .map(|p| p.pid)
                .ok_or_else(|| anyhow::anyhow!("{arg} läuft nicht"))?
        }
    };
    println!("Aufnahme von PID {pid} (mit Unterprozessen) für 4 s …");
    let t0 = Instant::now();
    let client = activate_process_loopback(pid)?;
    println!("  aktiviert in {:.0} ms", t0.elapsed().as_secs_f64() * 1000.0);
    let fmt = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: 2,
        nSamplesPerSec: 48_000,
        nAvgBytesPerSec: 48_000 * 4,
        nBlockAlign: 4,
        wBitsPerSample: 16,
        cbSize: 0,
    };
    unsafe {
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
            2_000_000,
            0,
            &fmt,
            None,
        )?;
        let cap: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        let (mut packets, mut frames_total, mut silent, mut peak) = (0u32, 0u64, 0u32, 0i16);
        let (mut dmin, mut dmax) = (i64::MAX, i64::MIN);
        let mut zero_qpc = 0;
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(4) {
            std::thread::sleep(Duration::from_millis(10));
            while cap.GetNextPacketSize()? > 0 {
                let mut data = std::ptr::null_mut();
                let (mut frames, mut flags, mut qpc) = (0u32, 0u32, 0u64);
                cap.GetBuffer(&mut data, &mut frames, &mut flags, None, Some(&mut qpc))?;
                let now = clock::now();
                packets += 1;
                frames_total += frames as u64;
                if qpc == 0 {
                    zero_qpc += 1;
                } else {
                    let d = now - qpc as i64;
                    dmin = dmin.min(d);
                    dmax = dmax.max(d);
                }
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
                    silent += 1;
                } else if !data.is_null() {
                    let s = std::slice::from_raw_parts(data as *const i16, frames as usize * 2);
                    peak = peak.max(s.iter().map(|v| v.saturating_abs()).max().unwrap_or(0));
                }
                cap.ReleaseBuffer(frames)?;
            }
        }
        client.Stop()?;
        println!(
            "  {packets} Pakete, {:.2} s Ton, {silent} still, Spitze {:.1} dBFS, QPC=0: {zero_qpc}, jetzt−QPC: {:.1} … {:.1} ms",
            frames_total as f64 / 48_000.0,
            20.0 * (peak.max(1) as f64 / 32768.0).log10(),
            dmin as f64 / 10_000.0,
            dmax as f64 / 10_000.0
        );
    }
    Ok(())
}
