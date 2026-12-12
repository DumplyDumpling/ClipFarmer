//! Tray-Symbol mit Menü. Das Symbol zeigt den Zustand:
//! rot = Aufnahme läuft, orange = Clip wird gerade aufgenommen/gespeichert,
//! grau = startet / unterbrochen / Fehler.

use anyhow::Result;
use tray_icon::menu::{Menu, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayState {
    Starting,
    Recording,
    Clipping,
    Problem,
}

pub struct Tray {
    icon: TrayIcon,
    status_item: MenuItem,
    clip_item: MenuItem,
    pub id_ui: MenuId,
    pub id_clip: MenuId,
    pub id_folder: MenuId,
    pub id_config: MenuId,
    pub id_reload: MenuId,
    pub id_log: MenuId,
    pub id_quit: MenuId,
    state: TrayState,
}

/// Kreis mit weichem Rand, 32×32 RGBA.
fn make_icon(rgb: [u8; 3]) -> Icon {
    const N: usize = 32;
    let mut px = vec![0u8; N * N * 4];
    let c = (N as f32 - 1.0) / 2.0;
    for y in 0..N {
        for x in 0..N {
            let d = ((x as f32 - c).powi(2) + (y as f32 - c).powi(2)).sqrt();
            let (r_out, r_in) = (15.0f32, 11.0f32);
            // Außenring weiß (sichtbar auf dunkler und heller Taskleiste), innen Farbe.
            let a_out = (r_out - d + 0.5).clamp(0.0, 1.0);
            let a_in = (r_in - d + 0.5).clamp(0.0, 1.0);
            let i = (y * N + x) * 4;
            let col = [
                (rgb[0] as f32 * a_in + 255.0 * (1.0 - a_in)) as u8,
                (rgb[1] as f32 * a_in + 255.0 * (1.0 - a_in)) as u8,
                (rgb[2] as f32 * a_in + 255.0 * (1.0 - a_in)) as u8,
            ];
            px[i..i + 3].copy_from_slice(&col);
            px[i + 3] = (a_out * 255.0) as u8;
        }
    }
    Icon::from_rgba(px, N as u32, N as u32).expect("Icon-Daten gültig")
}

fn icon_for(state: TrayState) -> Icon {
    match state {
        TrayState::Recording => make_icon([0xE5, 0x39, 0x35]),
        TrayState::Clipping => make_icon([0xFB, 0x8C, 0x00]),
        TrayState::Starting | TrayState::Problem => make_icon([0x75, 0x75, 0x75]),
    }
}

impl Tray {
    pub fn new(hotkey: &str) -> Result<Self> {
        let menu = Menu::new();
        let status_item = MenuItem::new("Startet …", false, None);
        let ui = MenuItem::new("Übersicht öffnen", true, None);
        let clip_item = MenuItem::new(format!("Clip speichern ({hotkey})"), true, None);
        let folder = MenuItem::new("Clip-Ordner öffnen", true, None);
        let config = MenuItem::new("Konfiguration bearbeiten", true, None);
        let reload = MenuItem::new("Konfiguration neu laden", true, None);
        let log = MenuItem::new("Log öffnen", true, None);
        let quit = MenuItem::new("Beenden", true, None);
        menu.append_items(&[
            &status_item,
            &PredefinedMenuItem::separator(),
            &ui,
            &clip_item,
            &folder,
            &PredefinedMenuItem::separator(),
            &config,
            &reload,
            &log,
            &PredefinedMenuItem::separator(),
            &quit,
        ])?;
        let icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("ClipFarmer – startet …")
            .with_icon(icon_for(TrayState::Starting))
            .build()?;
        Ok(Tray {
            icon,
            id_ui: ui.id().clone(),
            id_clip: clip_item.id().clone(),
            id_folder: folder.id().clone(),
            id_config: config.id().clone(),
            id_reload: reload.id().clone(),
            id_log: log.id().clone(),
            id_quit: quit.id().clone(),
            status_item,
            clip_item,
            state: TrayState::Starting,
        })
    }

    pub fn set_state(&mut self, state: TrayState, status: &str) {
        if state != self.state {
            let _ = self.icon.set_icon(Some(icon_for(state)));
            self.state = state;
        }
        self.status_item.set_text(status);
        // Tooltip ist auf 127 Zeichen begrenzt.
        let tip: String = format!("ClipFarmer – {status}").chars().take(120).collect();
        let _ = self.icon.set_tooltip(Some(tip));
    }

    pub fn set_hotkey_label(&self, hotkey: &str) {
        self.clip_item
            .set_text(format!("Clip speichern ({hotkey})"));
    }
}
