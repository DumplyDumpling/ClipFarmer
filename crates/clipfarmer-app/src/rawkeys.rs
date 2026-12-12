//! Hotkey zusätzlich über **Raw Input** erkennen.
//!
//! Warum: Manche Spiele (z. B. League of Legends im Match) melden ihre Tastatur mit
//! `RIDEV_NOHOTKEYS` an. Solange so ein Spiel im Vordergrund ist, liefert Windows
//! keine `RegisterHotKey`-Hotkeys anderer Programme aus. Raw Input mit
//! `RIDEV_INPUTSINK` bekommt die Tasten trotzdem.
//!
//! Das ist die offizielle Windows-Schnittstelle für Tastatur- und Maus-Eingaben
//! (Discord, Spiele und Eingabegeräte-Software nutzen sie). Es wird **kein** Hook
//! installiert, nichts in ein anderes Programm geladen und keine Taste verändert oder
//! geschluckt: ClipFarmer bekommt nur eine Kopie der Tastenereignisse und schaut, ob
//! die eingestellte Kombination dabei ist.
//!
//! Ein Druck kommt so ggf. doppelt an (Raw Input und `RegisterHotKey`); die
//! Hauptschleife verwirft den zweiten (400-ms-Sperre).

use std::cell::RefCell;
use std::sync::{Arc, Mutex};

use anyhow::{Result, bail};
use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::Input::{
    GetRawInputData, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_INPUT,
    RIDEV_INPUTSINK, RIM_TYPEKEYBOARD, RegisterRawInputDevices,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, HWND_MESSAGE, MSG,
    RI_KEY_BREAK, RegisterClassW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_INPUT, WNDCLASSW,
};
use windows::core::w;

/// Gesuchte Kombination: genau diese Modifier + Taste (virtueller Tastencode).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Combo {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub win: bool,
    pub vk: u16,
}

/// Wird bei jedem Neuladen der Konfiguration ersetzt.
pub type Target = Arc<Mutex<Option<Combo>>>;

impl Combo {
    #[allow(deprecated)] // SUPER: ältere Schreibweise von META, je nach Parser
    pub fn from_hotkey(hk: &HotKey) -> Option<Combo> {
        Some(Combo {
            ctrl: hk.mods.contains(Modifiers::CONTROL),
            shift: hk.mods.contains(Modifiers::SHIFT),
            alt: hk.mods.contains(Modifiers::ALT),
            win: hk.mods.contains(Modifiers::SUPER) || hk.mods.contains(Modifiers::META),
            vk: code_to_vk(hk.key)?,
        })
    }
}

/// Tastencode (W3C-Name) → Windows virtual key.
fn code_to_vk(code: Code) -> Option<u16> {
    let name = format!("{code:?}");
    if let Some(c) = name.strip_prefix("Key").filter(|c| c.len() == 1) {
        return Some(c.as_bytes()[0] as u16); // 'A'..'Z'
    }
    if let Some(d) = name.strip_prefix("Digit").filter(|d| d.len() == 1) {
        return Some(d.as_bytes()[0] as u16); // '0'..'9'
    }
    if let Some(n) = name
        .strip_prefix('F')
        .and_then(|n| n.parse::<u16>().ok())
        .filter(|n| (1..=24).contains(n))
    {
        return Some(0x70 + n - 1);
    }
    if let Some(n) = name
        .strip_prefix("Numpad")
        .and_then(|n| n.parse::<u16>().ok())
        .filter(|n| *n <= 9)
    {
        return Some(0x60 + n);
    }
    Some(match name.as_str() {
        "NumpadAdd" => 0x6B,
        "NumpadSubtract" => 0x6D,
        "NumpadMultiply" => 0x6A,
        "NumpadDivide" => 0x6F,
        "NumpadDecimal" => 0x6E,
        "Space" => 0x20,
        "Enter" | "NumpadEnter" => 0x0D,
        "Tab" => 0x09,
        "Escape" => 0x1B,
        "Backspace" => 0x08,
        "Insert" => 0x2D,
        "Delete" => 0x2E,
        "Home" => 0x24,
        "End" => 0x23,
        "PageUp" => 0x21,
        "PageDown" => 0x22,
        "ArrowLeft" => 0x25,
        "ArrowUp" => 0x26,
        "ArrowRight" => 0x27,
        "ArrowDown" => 0x28,
        "PrintScreen" => 0x2C,
        "ScrollLock" => 0x91,
        "Pause" => 0x13,
        "CapsLock" => 0x14,
        "NumLock" => 0x90,
        "Backquote" => 0xC0,
        "Minus" => 0xBD,
        "Equal" => 0xBB,
        "BracketLeft" => 0xDB,
        "BracketRight" => 0xDD,
        "Backslash" => 0xDC,
        "Semicolon" => 0xBA,
        "Quote" => 0xDE,
        "Comma" => 0xBC,
        "Period" => 0xBE,
        "Slash" => 0xBF,
        "IntlBackslash" => 0xE2,
        _ => return None,
    })
}

struct State {
    target: Target,
    on_press: Box<dyn Fn()>,
    /// Hauptaste gerade gedrückt (Tastenwiederholung ignorieren).
    down: bool,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn key_down(vk: VIRTUAL_KEY) -> bool {
    // SAFETY: liest nur den globalen Tastenzustand.
    (unsafe { GetAsyncKeyState(vk.0 as i32) } as u16 & 0x8000) != 0
}

fn on_key(vk: u16, released: bool) {
    STATE.with(|s| {
        let mut guard = s.borrow_mut();
        let Some(st) = guard.as_mut() else { return };
        let Some(c) = *st.target.lock().unwrap() else {
            return;
        };
        if vk != c.vk {
            return;
        }
        if released {
            st.down = false;
            return;
        }
        if st.down {
            return; // Wiederholung beim Gedrückthalten
        }
        st.down = true;
        let now = Combo {
            ctrl: key_down(VK_CONTROL),
            shift: key_down(VK_SHIFT),
            alt: key_down(VK_MENU),
            win: key_down(VK_LWIN) || key_down(VK_RWIN),
            vk,
        };
        if now == c {
            (st.on_press)();
        } else {
            tracing::debug!("Taste {vk:#x} gedrückt, Modifier passen nicht: {now:?}");
        }
    });
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_INPUT {
        let mut ri = RAWINPUT::default();
        let mut size = size_of::<RAWINPUT>() as u32;
        // SAFETY: lp ist das HRAWINPUT dieser Nachricht; der Puffer ist groß genug
        // für Tastatur-Daten (nur Tastaturen sind angemeldet).
        let n = unsafe {
            GetRawInputData(
                HRAWINPUT(lp.0 as _),
                RID_INPUT,
                Some(&mut ri as *mut RAWINPUT as *mut _),
                &mut size,
                size_of::<RAWINPUTHEADER>() as u32,
            )
        };
        tracing::trace!("WM_INPUT: {n} Bytes, Typ {}", ri.header.dwType);
        if n != u32::MAX && n > 0 && ri.header.dwType == RIM_TYPEKEYBOARD.0 {
            // SAFETY: dwType sagt, dass die Union Tastatur-Daten enthält.
            let kb = unsafe { ri.data.keyboard };
            on_key(kb.VKey, (kb.Flags as u32 & RI_KEY_BREAK) != 0);
        }
    }
    // WM_INPUT muss an DefWindowProc, damit Windows die Daten freigibt.
    // SAFETY: Standardbehandlung.
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

/// Startet den Empfänger in einem eigenen Thread (unsichtbares Nachrichtenfenster).
pub fn spawn(target: Target, on_press: impl Fn() + Send + 'static) -> Result<()> {
    let (tx, rx) = std::sync::mpsc::channel::<Result<(), String>>();
    std::thread::Builder::new()
        .name("rawkeys".into())
        .spawn(move || {
            STATE.with(|s| {
                *s.borrow_mut() = Some(State {
                    target,
                    on_press: Box::new(on_press),
                    down: false,
                })
            });
            // SAFETY: Fensterklasse und Nachrichtenfenster gehören diesem Thread; die
            // Schleife läuft bis Prozessende.
            unsafe {
                let inst = GetModuleHandleW(None).unwrap_or_default();
                let class = w!("ClipFarmerRawKeys");
                let wc = WNDCLASSW {
                    lpfnWndProc: Some(wndproc),
                    hInstance: inst.into(),
                    lpszClassName: class,
                    ..Default::default()
                };
                RegisterClassW(&wc);
                let hwnd = match CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    class,
                    w!(""),
                    WINDOW_STYLE(0),
                    0,
                    0,
                    0,
                    0,
                    Some(HWND_MESSAGE),
                    None,
                    Some(inst.into()),
                    None,
                ) {
                    Ok(h) => h,
                    Err(e) => {
                        let _ = tx.send(Err(format!("Fenster: {e}")));
                        return;
                    }
                };
                // Generic Desktop (0x01) / Keyboard (0x06), auch im Hintergrund.
                let dev = RAWINPUTDEVICE {
                    usUsagePage: 0x01,
                    usUsage: 0x06,
                    dwFlags: RIDEV_INPUTSINK,
                    hwndTarget: hwnd,
                };
                if let Err(e) = RegisterRawInputDevices(&[dev], size_of::<RAWINPUTDEVICE>() as u32)
                {
                    let _ = tx.send(Err(format!("RegisterRawInputDevices: {e}")));
                    return;
                }
                let _ = tx.send(Ok(()));
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                    DispatchMessageW(&msg);
                }
            }
        })?;
    match rx.recv() {
        Ok(Ok(())) => Ok(()),
        Ok(Err(e)) => bail!("Raw Input: {e}"),
        Err(_) => bail!("Raw Input: Thread beendet"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combos_from_config_strings() {
        let hk: HotKey = "Ctrl+Shift+F9".parse().unwrap();
        assert_eq!(
            Combo::from_hotkey(&hk),
            Some(Combo {
                ctrl: true,
                shift: true,
                alt: false,
                win: false,
                vk: 0x78
            })
        );
        let hk: HotKey = "Alt+KeyK".parse().unwrap();
        assert_eq!(
            Combo::from_hotkey(&hk).map(|c| (c.alt, c.ctrl, c.vk)),
            Some((true, false, b'K' as u16))
        );
        let hk: HotKey = "Ctrl+Digit5".parse().unwrap();
        assert_eq!(Combo::from_hotkey(&hk).map(|c| c.vk), Some(b'5' as u16));
        let hk: HotKey = "Shift+Numpad3".parse().unwrap();
        assert_eq!(Combo::from_hotkey(&hk).map(|c| c.vk), Some(0x63));
    }
}
