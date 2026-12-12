//! Bettet das Windows-Manifest in clipfarmer.exe ein (Common Controls v6, DPI).
//!
//! Hintergrund: Im Workspace teilt sich das Tray-Programm die Menü-Bibliothek
//! (muda) mit der Tauri-Oberfläche; Cargo vereinheitlicht deren Features, und damit
//! importiert auch clipfarmer.exe `TaskDialogIndirect` aus comctl32 v6. Ohne
//! Manifest lädt Windows die alte comctl32 v5 und die exe startet nicht
//! (0xC0000139, Einstiegspunkt nicht gefunden).

fn main() {
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("clipfarmer.manifest");
    println!("cargo:rerun-if-changed={}", manifest.display());
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
    println!(
        "cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}",
        manifest.display()
    );
}
