//! Ton einzelner Programme: WASAPI **Process Loopback** (Windows 10 2004+ / 11).
//!
//! `ActivateAudioInterfaceAsync(VAD\Process_Loopback)` liefert einen Capture-Client,
//! der nur den Ton eines Prozessbaums enthält (z. B. Discord samt Unterprozessen).
//! Das Abgreifen passiert vollständig in der Windows-Audio-Engine: kein Zugriff
//! auf den Zielprozess, kein Handle, keine Injektion – Anti-Cheat-neutral
//! (dieselbe API nutzt OBS für "Anwendungsaudioaufnahme").
//!
//! Prozessnamen und Elternprozesse kommen aus einem Toolhelp-Snapshot (wie im
//! Task-Manager), ebenfalls ohne den Prozess selbst zu öffnen.

use std::collections::HashMap;
use std::mem::ManuallyDrop;
use std::sync::mpsc::{SyncSender, sync_channel};
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use windows::Win32::Foundation::{CloseHandle, S_OK};
use windows::Win32::Media::Audio::{
    AUDIOCLIENT_ACTIVATION_PARAMS, AUDIOCLIENT_ACTIVATION_PARAMS_0,
    AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK, AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS,
    ActivateAudioInterfaceAsync, AudioSessionStateExpired, DEVICE_STATE_ACTIVE, IActivateAudioInterfaceAsyncOperation,
    IActivateAudioInterfaceCompletionHandler, IActivateAudioInterfaceCompletionHandler_Impl, IAudioClient,
    IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator,
    PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE, VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, eRender,
};
use windows::Win32::System::Com::StructuredStorage::{
    PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0,
};
use windows::Win32::System::Com::{BLOB, CLSCTX_ALL, IAgileObject, IAgileObject_Impl};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Variant::VT_BLOB;
use windows_core::{HRESULT, IUnknown, Interface, Ref, implement};

/// Ein laufender Prozess laut Snapshot.
#[derive(Debug, Clone)]
pub struct ProcInfo {
    pub pid: u32,
    pub parent: u32,
    /// Dateiname, z. B. "Discord.exe".
    pub exe: String,
}

/// Alle Prozesse (pid → Info). Öffnet keinen Prozess.
pub fn snapshot() -> HashMap<u32, ProcInfo> {
    let mut out = HashMap::new();
    // SAFETY: Snapshot-Handle wird nur hier benutzt und wieder geschlossen;
    // PROCESSENTRY32W hat die verlangte dwSize.
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut ok = Process32FirstW(snap, &mut e).is_ok();
        while ok {
            let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
            let exe = String::from_utf16_lossy(&e.szExeFile[..len]);
            out.insert(e.th32ProcessID, ProcInfo { pid: e.th32ProcessID, parent: e.th32ParentProcessID, exe });
            ok = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    out
}

/// Kette der Vorfahren (ohne `pid` selbst), mit Schutz gegen Zyklen durch
/// wiederverwendete PIDs.
pub fn ancestors(procs: &HashMap<u32, ProcInfo>, pid: u32) -> Vec<u32> {
    let mut out = Vec::new();
    let mut cur = pid;
    while let Some(p) = procs.get(&cur) {
        if p.parent == 0 || p.parent == pid || p.parent == cur || out.contains(&p.parent) || out.len() > 64 {
            break;
        }
        out.push(p.parent);
        cur = p.parent;
    }
    out
}

/// Vergleicht Prozessnamen ohne Groß-/Kleinschreibung; ".exe" darf fehlen.
pub fn exe_matches(exe: &str, wanted: &str) -> bool {
    let norm = |s: &str| {
        let s = s.trim().to_lowercase();
        s.strip_suffix(".exe").map(str::to_string).unwrap_or(s)
    };
    norm(exe) == norm(wanted)
}

/// Prozesse, die gerade eine Audio-Session auf einem Ausgabegerät haben
/// (ohne Windows-Systemklänge und abgelaufene Sessions).
pub fn session_pids(en: &IMMDeviceEnumerator) -> Vec<u32> {
    let mut pids = Vec::new();
    // SAFETY: COM-Aufrufe an gültigen Interfaces.
    unsafe {
        let Ok(devs) = en.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) else { return pids };
        for i in 0..devs.GetCount().unwrap_or(0) {
            let Ok(dev) = devs.Item(i) else { continue };
            let Ok(mgr) = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
            let Ok(list) = mgr.GetSessionEnumerator() else { continue };
            for j in 0..list.GetCount().unwrap_or(0) {
                let Ok(ctl) = list.GetSession(j) else { continue };
                if ctl.GetState().is_ok_and(|s| s == AudioSessionStateExpired) {
                    continue;
                }
                let Ok(ctl2) = ctl.cast::<IAudioSessionControl2>() else { continue };
                if ctl2.IsSystemSoundsSession() == S_OK {
                    continue;
                }
                if let Ok(pid) = ctl2.GetProcessId()
                    && pid != 0
                    && !pids.contains(&pid)
                {
                    pids.push(pid);
                }
            }
        }
    }
    pids
}

/// Prozessnamen aller Programme, die gerade eine Audio-Session haben (für die
/// Auswahl in den Einstellungen). Initialisiert COM im aufrufenden Thread selbst.
pub fn session_apps() -> Vec<String> {
    use windows::Win32::Media::Audio::MMDeviceEnumerator;
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
    // SAFETY: COM-Initialisierung für diesen Thread (S_FALSE = schon initialisiert).
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    // SAFETY: Standard-COM-Instanziierung.
    let Ok(en) = (unsafe { CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) }) else {
        return Vec::new();
    };
    let procs = snapshot();
    // ClipFarmer selbst (Hinweiston, Vorschau im WebView-Kindprozess) nicht anbieten.
    let own = |pid: u32| {
        std::iter::once(pid)
            .chain(ancestors(&procs, pid))
            .filter_map(|p| procs.get(&p))
            .any(|p| crate::config::OWN_PROCESSES.iter().any(|o| exe_matches(&p.exe, o)))
    };
    let mut names: Vec<String> = session_pids(&en)
        .into_iter()
        .filter(|&pid| !own(pid))
        .filter_map(|pid| procs.get(&pid).map(|p| p.exe.clone()))
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    names
}

#[implement(IActivateAudioInterfaceCompletionHandler, IAgileObject)]
struct Completion(SyncSender<()>);

impl IActivateAudioInterfaceCompletionHandler_Impl for Completion_Impl {
    fn ActivateCompleted(&self, _op: Ref<IActivateAudioInterfaceAsyncOperation>) -> windows_core::Result<()> {
        let _ = self.0.try_send(());
        Ok(())
    }
}

impl IAgileObject_Impl for Completion_Impl {}

/// Audio-Client, der den Ton von `pid` und allen seinen Unterprozessen aufnimmt.
/// Muss danach mit `AUDCLNT_STREAMFLAGS_LOOPBACK` initialisiert werden.
pub fn activate_process_loopback(pid: u32) -> Result<IAudioClient> {
    let mut params = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: pid,
                ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
            },
        },
    };
    // ManuallyDrop: Der Blob zeigt auf `params` auf dem Stack und darf nicht von
    // PropVariantClear freigegeben werden.
    let pv = ManuallyDrop::new(PROPVARIANT {
        Anonymous: PROPVARIANT_0 {
            Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 {
                vt: VT_BLOB,
                wReserved1: 0,
                wReserved2: 0,
                wReserved3: 0,
                Anonymous: PROPVARIANT_0_0_0 {
                    blob: BLOB {
                        cbSize: size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
                        pBlobData: &mut params as *mut _ as *mut u8,
                    },
                },
            }),
        },
    });
    let (tx, rx) = sync_channel(1);
    let handler: IActivateAudioInterfaceCompletionHandler = Completion(tx).into();
    // SAFETY: `pv` und `params` leben bis nach Abschluss (wir warten unten darauf).
    let op = unsafe {
        ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
            &IAudioClient::IID,
            Some(&*pv as *const PROPVARIANT),
            &handler,
        )
    }
    .context("ActivateAudioInterfaceAsync")?;
    rx.recv_timeout(Duration::from_secs(5))
        .map_err(|_| anyhow!("Process Loopback: keine Antwort von Windows"))?;
    let mut hr = HRESULT(0);
    let mut unk: Option<IUnknown> = None;
    // SAFETY: Abschluss wurde signalisiert, das Ergebnis ist abrufbar.
    unsafe { op.GetActivateResult(&mut hr, &mut unk) }?;
    hr.ok().with_context(|| format!("Process Loopback für PID {pid}"))?;
    let unk = unk.ok_or_else(|| anyhow!("Process Loopback: kein Interface"))?;
    Ok(unk.cast()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exe_names_match_loosely() {
        assert!(exe_matches("Discord.exe", "discord"));
        assert!(exe_matches("Spotify.exe", "Spotify.exe"));
        assert!(!exe_matches("DiscordPTB.exe", "Discord.exe"));
    }

    #[test]
    fn ancestors_stop_on_cycles() {
        let mut m = HashMap::new();
        m.insert(3, ProcInfo { pid: 3, parent: 2, exe: "c".into() });
        m.insert(2, ProcInfo { pid: 2, parent: 1, exe: "b".into() });
        m.insert(1, ProcInfo { pid: 1, parent: 3, exe: "a".into() }); // PID-Wiederverwendung
        assert_eq!(ancestors(&m, 3), vec![2, 1]);
    }
}
