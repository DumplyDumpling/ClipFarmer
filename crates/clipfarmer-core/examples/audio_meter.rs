//! Diagnose: zeigt 5 s lang den Spitzenpegel jedes aktiven Ausgabegeräts.
//! Damit findet man heraus, über welches (physische) Gerät der Ton wirklich läuft –
//! z. B. wohin SteelSeries Sonar mischt.
//!
//!     cargo run --release --example audio_meter

use std::time::Duration;

use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::{DEVICE_STATE_ACTIVE, IMMDeviceEnumerator, MMDeviceEnumerator, eRender};
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, STGM_READ};

fn main() -> windows::core::Result<()> {
    // SAFETY: Diagnose-Programm; COM-Aufrufe an gültigen Interfaces.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let list = en.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        let mut devs = Vec::new();
        for i in 0..list.GetCount()? {
            let d = list.Item(i)?;
            let name = d
                .OpenPropertyStore(STGM_READ)
                .and_then(|s| s.GetValue(&PKEY_Device_FriendlyName))
                .and_then(|v| PropVariantToStringAlloc(&v))
                .map(|p| p.to_string().unwrap_or_default())
                .unwrap_or_default();
            let meter: IAudioMeterInformation = d.Activate(CLSCTX_ALL, None)?;
            devs.push((name, meter, 0f32));
        }
        for _ in 0..50 {
            std::thread::sleep(Duration::from_millis(100));
            for (_, m, peak) in devs.iter_mut() {
                *peak = peak.max(m.GetPeakValue().unwrap_or(0.0));
            }
        }
        println!("Spitzenpegel der letzten 5 s:");
        for (name, _, peak) in &devs {
            let db = if *peak > 0.0 { 20.0 * peak.log10() } else { -99.0 };
            println!("  {db:6.1} dB  {name}");
        }
    }
    Ok(())
}
