//! Lokale Verbindung zwischen Oberfläche (clipfarmer-ui.exe) und Hintergrund-
//! programm (clipfarmer.exe): Named Pipe `\\.\pipe\ClipFarmer.<Benutzer>`, je
//! Verbindung eine JSON-Zeile hin und eine zurück. Nur lokale Clients (keine
//! Netzwerk-Pipes); die Oberfläche fragt den Status jede Sekunde ab, solange sie
//! offen ist.

use std::io::{BufRead, BufReader, Write};
use std::os::windows::io::FromRawHandle;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::{ERROR_PIPE_CONNECTED, GetLastError, INVALID_HANDLE_VALUE};
use windows::Win32::Storage::FileSystem::{FlushFileBuffers, PIPE_ACCESS_DUPLEX};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS,
    PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};
use windows::core::HSTRING;

fn pipe_name() -> String {
    let user = std::env::var("USERNAME").unwrap_or_default();
    format!(r"\\.\pipe\ClipFarmer.{user}")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Request {
    Status,
    /// Clip jetzt auslösen (wie der Hotkey).
    Clip,
    /// Konfiguration neu laden (nach dem Speichern der Einstellungen).
    Reload,
    /// Hintergrundprogramm beenden.
    Quit,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TrackStatus {
    pub name: String,
    /// Gerät bzw. gerade erfasste Programme; `None` = nichts gefunden.
    pub device: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Status {
    /// "recording", "clipping", "starting", "restarting", "problem"
    pub state: String,
    pub text: String,
    pub encoder: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub buffered_secs: f64,
    pub seconds_before: u32,
    pub seconds_after: u32,
    pub pending_clips: u32,
    pub hotkey: String,
    pub tracks: Vec<TrackStatus>,
    /// Zählt gespeicherte Clips seit Start (Oberfläche lädt dann die Bibliothek neu).
    pub clips_saved: u32,
    pub last_clip: Option<String>,
    pub last_error: Option<String>,
    pub output_dir: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Response {
    pub ok: bool,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub status: Option<Status>,
}

impl Response {
    pub fn ok() -> Self {
        Response { ok: true, error: None, status: None }
    }
    pub fn err(e: impl Into<String>) -> Self {
        Response { ok: false, error: Some(e.into()), status: None }
    }
}

/// Client: eine Anfrage senden. Fehler "läuft nicht", wenn kein Server da ist.
pub fn call(req: &Request) -> Result<Response> {
    let name = pipe_name();
    let mut f = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&name)
        .context("ClipFarmer läuft nicht")?;
    let mut line = serde_json::to_string(req)?;
    line.push('\n');
    f.write_all(line.as_bytes())?;
    f.flush()?;
    let mut resp = String::new();
    BufReader::new(f).read_line(&mut resp)?;
    if resp.trim().is_empty() {
        bail!("Keine Antwort von ClipFarmer");
    }
    Ok(serde_json::from_str(&resp)?)
}

/// Server: bedient Verbindungen nacheinander in einem eigenen Thread, bis der
/// Prozess endet. `handle` wird im Server-Thread aufgerufen.
pub fn serve<F>(handle: F) -> Result<()>
where
    F: Fn(Request) -> Response + Send + 'static,
{
    let name = HSTRING::from(pipe_name());
    std::thread::Builder::new().name("ipc".into()).spawn(move || {
        loop {
            // SAFETY: Name lebt während des Aufrufs; das Handle wird unten in ein File
            // übernommen und damit genau einmal geschlossen.
            let h = unsafe {
                CreateNamedPipeW(
                    &name,
                    PIPE_ACCESS_DUPLEX,
                    PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                    PIPE_UNLIMITED_INSTANCES,
                    64 * 1024,
                    64 * 1024,
                    0,
                    None,
                )
            };
            if h == INVALID_HANDLE_VALUE {
                tracing::error!("IPC: Pipe nicht anlegbar: {:?}", unsafe { GetLastError() });
                std::thread::sleep(Duration::from_secs(5));
                continue;
            }
            // SAFETY: gültiges Pipe-Handle.
            let connected = unsafe { ConnectNamedPipe(h, None) };
            if connected.is_err() && unsafe { GetLastError() } != ERROR_PIPE_CONNECTED {
                // SAFETY: Handle gehört uns.
                drop(unsafe { std::fs::File::from_raw_handle(h.0) });
                continue;
            }
            // SAFETY: Handle gehört ab jetzt dem File.
            let file = unsafe { std::fs::File::from_raw_handle(h.0) };
            let mut line = String::new();
            let mut reader = BufReader::new(&file);
            let resp = match reader.read_line(&mut line) {
                Ok(_) => match serde_json::from_str::<Request>(line.trim()) {
                    Ok(req) => handle(req),
                    Err(e) => Response::err(format!("Ungültige Anfrage: {e}")),
                },
                Err(e) => Response::err(format!("{e}")),
            };
            let mut out = serde_json::to_string(&resp).unwrap_or_else(|_| "{\"ok\":false}".into());
            out.push('\n');
            let mut w = &file;
            let _ = w.write_all(out.as_bytes());
            // SAFETY: gültiges Handle; Client liest die Antwort, bevor wir trennen.
            unsafe {
                let _ = FlushFileBuffers(windows::Win32::Foundation::HANDLE(h.0));
                let _ = DisconnectNamedPipe(windows::Win32::Foundation::HANDLE(h.0));
            }
            drop(file);
        }
    })?;
    Ok(())
}
