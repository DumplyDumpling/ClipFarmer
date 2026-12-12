//! Diagnose: Raw-Input-Hotkey-Erkennung ohne Tray. Gibt 20 s lang aus, was ankommt.
//! `cargo run -p clipfarmer-app --example rawkeys_probe -- "Ctrl+Shift+F9"`

#[path = "../src/rawkeys.rs"]
mod rawkeys;

fn main() {
    tracing_subscriber::fmt().with_env_filter("trace").init();
    let combo = std::env::args().nth(1).unwrap_or_else(|| "Ctrl+Shift+F9".into());
    let hk: global_hotkey::hotkey::HotKey = combo.parse().expect("Hotkey");
    let target: rawkeys::Target = Default::default();
    *target.lock().unwrap() = rawkeys::Combo::from_hotkey(&hk);
    println!("Ziel: {:?}", target.lock().unwrap());
    rawkeys::spawn(target, || println!(">>> HOTKEY ERKANNT")).expect("Raw Input");
    println!("bereit");
    std::thread::sleep(std::time::Duration::from_secs(20));
}
