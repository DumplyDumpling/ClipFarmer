//! Kleine Win32-Helfer: Nachrichtenschleife wecken, Einzelinstanz, Konsole, Dateien öffnen.

use std::path::Path;

use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentThreadId};
use windows::Win32::UI::WindowsAndMessaging::{
    MB_ICONERROR, MB_ICONINFORMATION, MB_OK, MessageBoxW, PostThreadMessageW, WM_APP,
};
use windows::core::HSTRING;

/// Nachricht, mit der Hintergrund-Threads die Hauptschleife wecken.
pub const WM_WAKE: u32 = WM_APP + 1;

pub fn current_thread_id() -> u32 {
    // SAFETY: keine Parameter.
    unsafe { GetCurrentThreadId() }
}

pub fn wake(thread_id: u32) {
    // SAFETY: Fehlschlag (Thread beendet) ist harmlos.
    unsafe {
        let _ = PostThreadMessageW(thread_id, WM_WAKE, Default::default(), Default::default());
    }
}

/// Hält einen benannten Mutex; existiert er schon, läuft ClipFarmer bereits.
pub struct SingleInstance(#[allow(dead_code)] HANDLE);

impl SingleInstance {
    pub fn acquire() -> Option<Self> {
        // SAFETY: Name ist ein gültiger String; das Handle wird bis Prozessende gehalten.
        unsafe {
            let h = CreateMutexW(
                None,
                true,
                &HSTRING::from("Local\\ClipFarmer.SingleInstance"),
            )
            .ok()?;
            if GetLastError() == ERROR_ALREADY_EXISTS {
                return None;
            }
            Some(SingleInstance(h))
        }
    }
}

/// Hängt sich an die Konsole des aufrufenden Terminals (für `--console`).
pub fn attach_console() -> bool {
    // SAFETY: einfacher Win32-Aufruf.
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS).is_ok() }
}

pub fn message_box(title: &str, text: &str, error: bool) {
    let style = MB_OK
        | if error {
            MB_ICONERROR
        } else {
            MB_ICONINFORMATION
        };
    // SAFETY: Strings leben während des Aufrufs.
    unsafe {
        MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(title), style);
    }
}

/// Ordner im Explorer öffnen.
pub fn open_folder(p: &Path) {
    let _ = std::fs::create_dir_all(p);
    let _ = std::process::Command::new("explorer.exe").arg(p).spawn();
}

/// Textdatei im Editor öffnen.
pub fn open_text(p: &Path) {
    let _ = std::process::Command::new("notepad.exe").arg(p).spawn();
}
