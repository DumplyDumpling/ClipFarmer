//! Testhilfe: Engine ohne Tray/Hotkey starten, nach N Sekunden einen Clip auslösen,
//! auf das Ergebnis warten und beenden.
//!
//!     cargo run --release -p clipfarmer-core --example clip_once -- <config.toml> <sekunden>
//!
//! Gibt die Engine-Ereignisse auf stdout aus. Läuft auch neben einer laufenden
//! ClipFarmer-Instanz (eigener Sitzungsordner).

use std::time::{Duration, Instant};

use clipfarmer_core::{Config, Engine, EngineEvent, Trigger};

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let cfg_path = args.get(1).expect("Pfad zur config.toml");
    let after: u64 = args.get(2).map(|s| s.parse()).transpose()?.unwrap_or(30);

    let cfg = Config::from_toml(&std::fs::read_to_string(cfg_path)?)?;
    let (engine, events) = Engine::start(cfg)?;
    println!("PID {}", std::process::id());

    let t0 = Instant::now();
    let mut triggered = false;
    loop {
        if let Ok(ev) = events.recv_timeout(Duration::from_millis(200)) {
            println!("[{:6.1}] {ev:?}", t0.elapsed().as_secs_f64());
            if matches!(ev, EngineEvent::ClipSaved(_) | EngineEvent::ClipFailed { .. } | EngineEvent::Fatal { .. }) {
                break;
            }
        }
        if !triggered && t0.elapsed() >= Duration::from_secs(after) {
            triggered = true;
            println!("[{:6.1}] Clip auslösen", t0.elapsed().as_secs_f64());
            engine.request_clip(Trigger::Tray);
        }
        if t0.elapsed() > Duration::from_secs(after + 180) {
            println!("Zeitüberschreitung");
            break;
        }
    }
    engine.shutdown();
    Ok(())
}
