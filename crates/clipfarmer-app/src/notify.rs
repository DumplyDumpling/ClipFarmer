//! Rückmeldungen ohne Overlay: Windows-Toast und/oder kurzer Systemton.
//!
//! Toasts sind immer stumm. Der Ton kommt separat über PlaySound, damit er auch
//! dann hörbar ist, wenn Windows im Vollbild-Spiel Toasts unterdrückt.

use clipfarmer_core::config::Notification;
use tauri_winrt_notification::{Duration, Toast};
use windows::Win32::Media::Audio::{PlaySoundW, SND_ALIAS, SND_ASYNC, SND_NODEFAULT};
use windows::core::HSTRING;

fn toast(title: &str, text: &str) {
    let (title, text) = (title.to_string(), text.to_string());
    // Eigener Thread: WinRT-Aufrufe sollen die Nachrichtenschleife nicht aufhalten.
    std::thread::spawn(move || {
        let r = Toast::new(Toast::POWERSHELL_APP_ID)
            .title(&title)
            .text1(&text)
            .sound(None)
            .duration(Duration::Short)
            .show();
        if let Err(e) = r {
            tracing::debug!("Toast fehlgeschlagen: {e}");
        }
    });
}

fn sound(alias: &str) {
    // SAFETY: Alias-String lebt während des Aufrufs; SND_ASYNC kopiert ihn nicht weiter.
    unsafe {
        let ok = PlaySoundW(
            &HSTRING::from(alias),
            None,
            SND_ALIAS | SND_ASYNC | SND_NODEFAULT,
        );
        if !ok.as_bool() {
            let _ = PlaySoundW(
                &HSTRING::from("SystemAsterisk"),
                None,
                SND_ALIAS | SND_ASYNC | SND_NODEFAULT,
            );
        }
    }
}

/// Erfolgsmeldung nach dem Speichern.
pub fn success(mode: Notification, title: &str, text: &str) {
    if matches!(mode, Notification::Toast | Notification::Both) {
        toast(title, text);
    }
    if matches!(mode, Notification::Sound | Notification::Both) {
        sound("Notification.Default");
    }
}

/// Stille Info (nur Toast, kein Ton – landet sonst in der Aufnahme).
pub fn info(mode: Notification, title: &str, text: &str) {
    if matches!(mode, Notification::Toast | Notification::Both) {
        toast(title, text);
    }
}

/// Fehler: immer Toast, Ton nach Einstellung.
pub fn error(mode: Notification, title: &str, text: &str) {
    if mode != Notification::None {
        toast(title, text);
    }
    if matches!(mode, Notification::Sound | Notification::Both) {
        sound("SystemHand");
    }
}
