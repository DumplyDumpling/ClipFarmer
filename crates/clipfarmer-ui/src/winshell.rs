//! Windows-Shell-Funktionen für die Oberfläche: Datei aus dem Fenster ziehen
//! (z. B. nach Discord), Datei in die Zwischenablage (Strg+V in Discord), in den
//! Papierkorb verschieben, im Explorer zeigen, Autostart.
//!
//! Ziehen und Kopieren nutzen das Datenobjekt, das auch der Explorer für eine Datei
//! erzeugt – Zielprogramme sehen also genau dasselbe wie beim Ziehen aus dem Explorer.

use std::path::Path;

use anyhow::{Context, Result, bail};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::IDataObject;
use windows::Win32::System::Ole::{DROPEFFECT_COPY, OleFlushClipboard, OleInitialize, OleSetClipboard};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, REG_SZ,
};
use windows::Win32::UI::Shell::{
    BHID_DataObject, FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, IShellItem,
    SHCreateItemFromParsingName, SHDoDragDrop, SHFILEOPSTRUCTW, SHFileOperationW,
};
use windows::core::{HSTRING, PCWSTR};

fn data_object(path: &Path) -> Result<IDataObject> {
    // SAFETY: Pfad-String lebt während der Aufrufe; COM ist im Hauptthread initialisiert.
    unsafe {
        let _ = OleInitialize(None);
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None)
            .with_context(|| format!("{} nicht gefunden", path.display()))?;
        Ok(item.BindToHandler(None, &BHID_DataObject)?)
    }
}

/// Startet das Ziehen einer Datei. Muss im UI-Thread laufen, solange die Maustaste
/// gedrückt ist; kehrt nach dem Loslassen zurück.
pub fn drag_file(hwnd: HWND, path: &Path) -> Result<()> {
    let obj = data_object(path)?;
    // SAFETY: gültiges Fenster und Datenobjekt; ohne eigene Drop-Source nimmt die
    // Shell ihre Standard-Implementierung samt Vorschaubild.
    unsafe { SHDoDragDrop(Some(hwnd), &obj, None, DROPEFFECT_COPY) }?;
    Ok(())
}

/// Legt die Datei in die Zwischenablage, als hätte man sie im Explorer kopiert.
pub fn copy_file(path: &Path) -> Result<()> {
    let obj = data_object(path)?;
    // SAFETY: Datenobjekt ist gültig; Flush rendert es in die Zwischenablage, damit
    // es auch nach dem Schließen der Oberfläche verfügbar bleibt.
    unsafe {
        OleSetClipboard(&obj)?;
        OleFlushClipboard()?;
    }
    Ok(())
}

/// Dateien in einem Vorgang in den Papierkorb verschieben (rückgängig machbar).
pub fn recycle(paths: &[std::path::PathBuf]) -> Result<()> {
    // Doppelt nullterminierte Liste: "a\0b\0\0".
    let mut from: Vec<u16> = Vec::new();
    for p in paths {
        from.extend(p.as_os_str().encode_wide_vec());
        from.push(0);
    }
    from.push(0);
    let mut op = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: PCWSTR(from.as_ptr()),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI).0 as u16,
        ..Default::default()
    };
    // SAFETY: `from` lebt während des Aufrufs.
    let r = unsafe { SHFileOperationW(&mut op) };
    if r != 0 || op.fAnyOperationsAborted.as_bool() {
        bail!("Löschen fehlgeschlagen (Code {r})");
    }
    Ok(())
}

trait EncodeWideVec {
    fn encode_wide_vec(&self) -> Vec<u16>;
}
impl EncodeWideVec for std::ffi::OsStr {
    fn encode_wide_vec(&self) -> Vec<u16> {
        use std::os::windows::ffi::OsStrExt;
        self.encode_wide().collect()
    }
}

/// Explorer öffnen und die Datei markieren.
pub fn reveal(path: &Path) {
    let _ = std::process::Command::new("explorer.exe").arg(format!("/select,{}", path.display())).spawn();
}

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "ClipFarmer";

/// Ist ClipFarmer im Autostart eingetragen?
pub fn autostart_enabled() -> bool {
    let mut size = 0u32;
    // SAFETY: Nur Größe abfragen; Strings leben während des Aufrufs.
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(RUN_KEY),
            &HSTRING::from(RUN_VALUE),
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut size),
        )
        .is_ok()
    }
}

/// Autostart an/aus: startet das Hintergrundprogramm `exe` bei der Anmeldung.
pub fn set_autostart(on: bool, exe: &Path) -> Result<()> {
    // SAFETY: Strings/Puffer leben während der Aufrufe.
    unsafe {
        if on {
            let value: Vec<u16> = format!("\"{}\"", exe.display()).encode_utf16().chain([0]).collect();
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                &HSTRING::from(RUN_KEY),
                &HSTRING::from(RUN_VALUE),
                REG_SZ.0,
                Some(value.as_ptr() as *const _),
                (value.len() * 2) as u32,
            )
            .ok()?;
        } else {
            let r = RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(RUN_KEY), &HSTRING::from(RUN_VALUE));
            // "nicht vorhanden" ist kein Fehler
            if r.is_err() && autostart_enabled() {
                r.ok()?;
            }
        }
    }
    Ok(())
}
