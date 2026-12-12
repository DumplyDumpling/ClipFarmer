//! ClipFarmer-Kern: Replay-Buffer-Aufnahme und Clip-Speicherung für Windows.
//!
//! Bewusst ohne Oberfläche, damit später eine Tauri-App denselben Kern nutzt.
//! Einstieg: [`engine::Engine`].
//!
//! Anti-Cheat-sicher: Bild nur über die Desktop Duplication API (`ddagrab`),
//! Ton nur über WASAPI. Kein Zugriff auf Spielprozesse, keine Hooks, kein Overlay.

pub mod audio;
pub mod clip;
pub mod clock;
pub mod config;
pub mod encoder;
pub mod engine;
pub mod events;
pub mod export;
pub mod ffmpeg;
pub mod ipc;
pub mod library;
pub mod paths;
pub mod procaudio;
pub mod recorder;
pub mod ringbuffer;

pub use config::Config;
pub use engine::Engine;
pub use events::{ClipRequest, EngineEvent, SavedClip, Trigger};
