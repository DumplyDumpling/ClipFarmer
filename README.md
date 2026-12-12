# ClipFarmer

Ein sehr sparsamer Game-Clipper für Windows 10/11, als Alternative zu SteelSeries GG,
ShadowPlay und Medal. ClipFarmer läuft im Infobereich der Taskleiste und nimmt
dauerhaft einen Replay-Buffer auf. Ein Druck auf **Ctrl+Shift+F9** speichert einen
Clip von **60 s vor bis 30 s nach** dem Tastendruck als MP4 (H.264 + AAC).

| | gemessen (Ryzen 7 5800X, RX 6800 XT, 1440p-Monitor → 1080p30) |
|---|---|
| RAM | **86–91 MB** (ClipFarmer 15 MB + FFmpeg 71–76 MB), Spitze beim Speichern 137 MB |
| CPU im Dauerbetrieb | **0,2 %** der Gesamt-CPU (≈ 3 % eines Kerns) |
| CPU beim Speichern | ca. 1 s lang 1,5 Kerne (Ton-Encoding + Zusammenfügen) |
| Speichern | 0,3–1,8 s nach Ende des Nachlaufs, Clip ist ~32 s nach dem Tastendruck fertig |
| Platte | Ring-Buffer ≈ 125 MB, Clip (90 s, 12 Mbit/s) ≈ 135 MB |
| Bild/Ton-Versatz | +22 … +32 ms (physisches Ausgabegerät), lippensynchron |

Details zur Messung: [Messwerte](#messwerte).

---

## Anti-Cheat-Sicherheit

ClipFarmer fasst kein Spiel an:

- **Bild** kommt nur über die **Desktop Duplication API** von Windows, über FFmpegs
  `ddagrab`. Das ist dieselbe offizielle Schnittstelle, die OBS für die Bildschirmaufnahme nutzt.
- **Ton** kommt nur über **WASAPI**: Loopback des Ausgabegeräts und optional das Mikrofon.
- **Nicht** dabei: Injektion in Spielprozesse, Lesen von Spielspeicher, Hooks in
  DirectX/Vulkan und Overlays. Rückmeldungen kommen als Windows-Toast oder Systemton.

Eine Garantie, dass jedes Anti-Cheat-System das für immer so sieht, kann niemand geben.
ClipFarmer nutzt aber ausschließlich die Wege, die auch Windows selbst (Xbox Game Bar)
und OBS benutzen.

---

## Installation und Bauen

### Voraussetzungen (einmalig)

```powershell
winget install Microsoft.VisualStudio.2022.BuildTools --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
winget install Rustlang.Rustup
winget install Gyan.FFmpeg
winget install Git.Git
```

Danach ein **neues** Terminal öffnen, damit der PATH stimmt.

### Bauen

```powershell
cd C:\Users\<du>\Projekte\ClipFarmer
cargo build --release
cargo test -p clipfarmer-core      # 18 Unit-Tests
```

Ergebnis: `target\release\clipfarmer.exe` (eine Datei). FFmpeg wird automatisch gefunden,
und zwar in dieser Reihenfolge: Config → `ffmpeg.exe` neben `clipfarmer.exe` → PATH →
winget-Installation. Für eine portable Version legst du `ffmpeg.exe` einfach neben `clipfarmer.exe`.

### Starten

Doppelklick auf `clipfarmer.exe`. Im Infobereich erscheint ein Punkt:

| Symbol | Bedeutung |
|---|---|
| 🔴 rot | Aufnahme läuft |
| 🟠 orange | Clip wird gerade aufgenommen (Nachlauf) bzw. gespeichert |
| ⚪ grau | startet, Aufnahme unterbrochen (startet selbst neu) oder Fehler |

Der Start dauert etwa 2 s, weil der Encoder getestet wird. Rechtsklick auf das Symbol öffnet das Menü:
Clip speichern, Clip-Ordner öffnen, Konfiguration bearbeiten / neu laden, Log öffnen, Beenden.

**Mit Windows starten:** `Win+R` → `shell:startup` → dort eine Verknüpfung zu `clipfarmer.exe` anlegen.

Kommandozeile (zum Testen):

```
clipfarmer.exe --console               Log zusätzlich im Terminal
clipfarmer.exe --config pfad.toml      andere Konfiguration
clipfarmer.exe --list-audio-devices    Namen der Audiogeräte anzeigen
clipfarmer.exe --trigger-after 70      (Test) Clip nach 70 s auslösen, mehrfach möglich
clipfarmer.exe --exit-after 120        (Test) nach 120 s beenden
```

---

## Konfiguration

Datei: `%APPDATA%\ClipFarmer\config.toml`. Sie wird beim ersten Start mit allen Optionen
als Kommentar angelegt, siehe [`config.example.toml`](config.example.toml). Nach dem
Ändern im Tray-Menü **„Konfiguration neu laden“** klicken. Ein Fehler in der Datei wird
als Meldung angezeigt, die laufende Aufnahme bleibt dann bestehen.

| Schlüssel | Standard | Bedeutung |
|---|---|---|
| `general.hotkey` | `"Ctrl+Shift+F9"` | Modifier `Ctrl`, `Shift`, `Alt`, `Win`; Tasten `A`–`Z`, `0`–`9`, `F1`–`F24` … |
| `general.notification` | `"both"` | `toast`, `sound`, `both`, `none` |
| `general.ffmpeg_path` | automatisch | Pfad zu `ffmpeg.exe` |
| `general.temp_dir` | `%TEMP%\ClipFarmer` | Ort des Ring-Buffers (SSD empfohlen) |
| `general.ffmpeg_priority` | `"above_normal"` | Priorität der Aufnahme (`below_normal` … `high`) |
| `general.log_level` | `"info"` | `debug` zeigt z. B. Audiopegel alle 10 s |
| `video.width` / `height` | `1920` / `1080` | Zielauflösung (wird auf der GPU skaliert) |
| `video.fps` | `30` | |
| `video.bitrate_kbps` | `12000` | 12 Mbit/s ≈ 1,5 MB/s |
| `video.encoder` | `"auto"` | `auto`, `nvenc`, `amf`, `qsv`, `x264` |
| `video.monitor` | `0` | Monitor-Index |
| `video.draw_mouse` | `true` | Mauszeiger mit aufnehmen |
| `video.segment_seconds` | `1` | Segmentlänge = Keyframe-Abstand = Schnittgenauigkeit am Anfang |
| `clip.seconds_before` | `60` | |
| `clip.seconds_after` | `30` | |
| `clip.output_dir` | `%USERPROFILE%\Videos\ClipFarmer` | |
| `clip.retrigger` | `"extend"` | `extend` oder `separate`, siehe unten |
| `clip.max_clip_seconds` | `300` | Obergrenze für verlängerte Clips |
| `audio.enabled` | `true` | Ton komplett an/aus |
| `audio.mix_track` | `true` | Zusätzliche Spur 1 „Gesamt“ mit allem gemischt (die meisten Player und Discord spielen nur Spur 1) |
| `audio.bitrate_kbps` | `160` | AAC pro Spur |
| `audio.offset_ms` | `0` | Ton verschieben (+ = später), für feste Latenzen |
| `[[audio.tracks]]` | siehe unten | Liste der Tonspuren in Clip-Reihenfolge |

**Tonspuren.** Jede `[[audio.tracks]]` hat `name`, `source` und je nach Quelle `apps` oder `device`:

| `source` | Inhalt |
|---|---|
| `apps` | Ton bestimmter Programme samt Unterprozessen, `apps = ["Spotify.exe"]` |
| `rest` | alle anderen Programme mit Ton (Spiel, Browser, Wallpaper …), ohne die aus `apps`-Spuren |
| `microphone` | Mikrofon; `device` = Teil des Gerätenamens, leer = Windows-Standard |
| `system` | kompletter Ton eines Ausgabegeräts (enthält alles, wie vor Phase 2) |

Standard: Spotify · Mikrofon · Discord (`Discord.exe`, `DiscordPTB.exe`, `DiscordCanary.exe`) ·
Spiel & Rest. Die Programm-Spuren nutzen WASAPI *Process Loopback*: Windows liefert den Ton
eines Prozessbaums direkt aus der Audio-Engine, ohne den Prozess anzufassen (wie OBS
„Anwendungsaudioaufnahme“). Programme werden alle 2 s neu gesucht. Wer später startet, ist
ab dann dabei. Systemklänge von Windows (Benachrichtigungen) sind in keiner Programm-Spur.

Dateinamen: `clip_2026-12-12_18-40-05.mp4`. Maßgeblich ist der Zeitpunkt des (ersten) Tastendrucks.
Existiert der Name schon, wird `_2`, `_3` … angehängt.

### Hinweis für SteelSeries Sonar (und ähnliche Audio-Software)

Sonar macht „Sonar – Gaming“ zum Windows-Standardgerät. Dessen Loopback enthält **nur den
Spiel-Kanal**, Discord und anderer Chat fehlen. Der Gesamtmix liegt auf dem echten
Ausgabegerät, auf das Sonar ausgibt. Welches das ist, zeigt dieses Diagnose-Beispiel:

```powershell
cargo run --release --example audio_meter   # während Ton läuft: zeigt Pegel aller Geräte
```

Auf dem Entwicklungsrechner war es `Speakers (Realtek(R) Audio)`. Dann:

```toml
[[audio.tracks]]
name = "Systemsound"
source = "system"
device = "Speakers (Realtek"
```

Mit den Programm-Spuren (Standard) ist das nicht nötig: Process Loopback greift den Ton vor
Sonar ab.

Beachte: Dann sind auch die Stimmen deiner Mitspieler im Clip. Außerdem liefert der
Sonar-Treiber falsche Paket-Zeitstempel (um 2³²·10⁵ Ticks versetzt). ClipFarmer erkennt
das und korrigiert es selbst (Log: „Treiber liefert unplausible Zeitstempel“).

---

## Wie es funktioniert

```
 ┌───────────────── FFmpeg (ein Prozess, Bild bleibt auf der GPU) ─────────────────┐
 │ ddagrab (Desktop Duplication) → setpts (Zeitanker) → vpp_amf / scale_d3d11 /    │
 │ scale_qsv (GPU-Skalierung) → h264_amf / nvenc / qsv → segment (1-s-MPEG-TS)      │
 └──────────────────────────────────────────┬──────────────────────────────────────┘
                                            │ r001_00000042.ts … + CSV-Liste
 ┌────────── ClipFarmer (Rust) ─────────────▼──────────────────────────────────────┐
 │ Recorder: liest CSV, Segment-Index mit QPC-Zeiten, löscht Altes, startet FFmpeg  │
 │           bei Absturz neu                                                        │
 │ Audio:    WASAPI-Loopback (+ Mikrofon) → Pakete mit QPC-Zeitstempel → 1-s-Chunks │
 │ Clipper:  Hotkey → [T−60, T+30] pinnen → warten → Segmente per stdin an FFmpeg,  │
 │           Ton exakt für denselben Zeitraum → MP4 (Video copy, AAC)               │
 └──────────────────────────────────────────────────────────────────────────────────┘
```

**Gemeinsame Uhr.** Alles läuft auf der QPC-Uhr von Windows (100-ns-Einheiten). WASAPI
stempelt jedes Audiopaket mit dieser Uhr. Für das Video merkt sich ein `setpts`-Ausdruck
beim ersten Bild die Systemzeit (`RTCTIME`). ClipFarmer liest beim Start von FFmpeg
QPC und Systemzeit gleichzeitig ab und kann damit jede Segmentzeit exakt umrechnen.

**Warum Audio nicht in FFmpeg?** FFmpeg kann unter Windows kein WASAPI-Loopback. Würde man
rohes Audio per Pipe an FFmpeg schicken, hinge die Synchronität davon ab, wann FFmpeg liest.
Außerdem würde AAC dauerhaft mitlaufen. So wird Ton nur beim Speichern kodiert. Lücken
(Loopback liefert bei Stille gar keine Pakete) werden anhand der Zeitstempel mit Stille
gefüllt. Damit gleicht sich auch die Taktabweichung der Soundkarte automatisch aus.

**Ring-Buffer.** FFmpeg überschreibt nie selbst. Rust löscht Segmente, die älter als
`seconds_before + 12 s` sind, außer sie gehören zu einem ausstehenden Clip (Pin). So kann
während des Zusammenfügens nichts überschrieben werden.

**Schnitt.** Jedes Segment beginnt mit einem Keyframe, deshalb geht der Schnitt ohne
Neu-Encodieren (Stream-Copy). Der Anfang liegt am Keyframe vor −60 s, also höchstens
`segment_seconds` (1 s) früher. Das Ende ist framegenau bei +30 s. Der Ton wird exakt
für den tatsächlichen Videozeitraum ausgeschnitten.

**Encoder-Wahl.** Beim Start wird jede Kandidatin ~1,5 s mit echtem Capture getestet. Die
erste, die ≥ 80 % der Bildrate schafft, gewinnt. Reihenfolge: NVENC (GPU-Skalierung, sonst
CPU-Skalierung) → AMF → QuickSync (GPU, sonst CPU) → x264. Ein Beispiel dafür, warum der
echte Test nötig ist: Mit AMF schafft der Modus `usage=high_quality` auf der RX 6800 XT nur
10 fps, und `scale_d3d11` scheitert mit diesem AMD-Treiber ganz. Beides wurde gemessen.

### Projektstruktur

```
crates/clipfarmer-core/   Bibliothek ohne Oberfläche (für die spätere Tauri-App)
  src/engine.rs           Fassade: start / request_clip / status / shutdown
  src/recorder.rs         FFmpeg-Aufnahme + Überwachung
  src/ringbuffer.rs       Segment-Index, Pins, Löschen
  src/audio.rs            WASAPI-Loopback/Mikrofon, Chunk-Puffer, Platzierung nach Zeitstempel
  src/clip.rs             Clip-Logik (Vorlauf, Verlängern, Zusammenfügen)
  src/encoder.rs          Encoder-Kandidaten und Test
  src/config.rs           TOML-Konfiguration mit Prüfung
  src/events.rs           ClipRequest / EngineEvent (Schnittstelle zu Oberfläche & Auslösern)
  examples/audio_meter.rs Diagnose: Pegel aller Ausgabegeräte
crates/clipfarmer-app/    Tray, globaler Hotkey, Toast/Ton (dünne Schicht)
tools/sync-test.ps1       misst den Bild-Ton-Versatz automatisch
tools/measure.ps1         misst RAM/CPU und testet den echten Hotkey
```

**Vorbereitet für später.** Phase 2 (Tauri-Trim-Fenster, Discord-Export) wird eine neue
Crate, die `clipfarmer-core` einbindet und `EngineEvent`s anzeigt. Phase 3 (LoL Live Client
API, Bilderkennung für 5-Sterne-Pulls) ruft einfach `engine.request_clip(Trigger::Auto("…"))`
auf, also dieselbe Funktion wie der Hotkey.

---

## Entscheidungen bei den Sonderfällen

- **Hotkey, bevor 60 s im Buffer sind:** Es wird gespeichert, was da ist. Die Meldung
  zeigt die echten Werte, z. B. „7 s davor + 30 s danach · Buffer war kürzer“.
- **Hotkey erneut während der 30 s Nachlauf → Nachlauf verlängern** (`retrigger = "extend"`).
  Es entsteht *ein* Clip von (erster Druck − 60 s) bis (letzter Druck + 30 s), höchstens
  `max_clip_seconds` (300 s) lang. Grund: Zwei getrennte Clips würden sich zu zwei
  Dritteln überschneiden, eine Szene mit mehreren Kills gehört in einen Clip. Mit
  `retrigger = "separate"` bekommt jeder Druck einen eigenen Clip.
- **Beenden während eines Nachlaufs:** Der Clip wird sofort mit dem vorhandenen Material
  gespeichert (Nachlauf kürzer), statt ihn zu verwerfen oder das Beenden 30 s zu blockieren.
- **Beenden:** FFmpeg wird sauber gestoppt und der Temp-Ordner gelöscht. Stürzt ClipFarmer
  ab oder wird hart beendet, beendet Windows FFmpeg über ein Job-Objekt mit (getestet: keine
  verwaisten Prozesse). Die Reste löscht der nächste Start.
- **FFmpeg stürzt ab / Alt-Tab / Vollbildwechsel im Spiel** (Desktop Duplication verliert
  den Zugriff, `887a0026` im Log): automatischer Neustart (1 s, dann steigend bis 10 s
  Wartezeit). Der neue Lauf setzt die Zeitbasis des alten fort, der Buffer davor bleibt
  erhalten. Im Clip wird die Lücke (meist ~3 s) zu einem Standbild, der Ton läuft
  durchgehend und synchron weiter. Lücken über 8 s werden nicht überbrückt: Dann beginnt
  der Clip nach der Lücke.
- **Ausgabegerät gewechselt** (z. B. Headset eingesteckt): Der Loopback folgt dem neuen
  Standardgerät innerhalb von 2 s.
- **ClipFarmer zweimal gestartet:** Die zweite Instanz meldet „läuft bereits“ und beendet sich.

---

## Testen

Jeder Schritt lässt sich einzeln prüfen. Die Clips liegen in `%USERPROFILE%\Videos\ClipFarmer`,
das Log in `%LOCALAPPDATA%\ClipFarmer\clipfarmer.log`.

1. **Aufnahme + Ring-Buffer.** `clipfarmer.exe --console` starten. Im Log steht
   „Encoder gewählt: AMF“ und „Aufnahme gestartet“. Im Explorer
   `%TEMP%\ClipFarmer\session_<pid>\video` öffnen: Dort entstehen jede Sekunde neue
   `.ts`-Dateien. Nach etwa 72 s bleibt die Anzahl konstant, weil alte gelöscht werden.
2. **Hotkey + Clip.** Nach mindestens 60 s **Ctrl+Shift+F9** drücken. Das Symbol wird
   orange, und nach etwa 32 s kommen Ton und Toast „Clip gespeichert … 90 s (60 s davor +
   30 s danach)“. Prüfen: `ffprobe -v error -show_entries format=duration -of csv=p=0 <clip.mp4>`
   ergibt ≈ 90,5.
   - Sonderfall kurzer Buffer: direkt nach dem Start drücken. Die Meldung zeigt „Buffer war kürzer“.
   - Sonderfall Verlängern: zweimal im Abstand von 10 s drücken. Es entsteht ein Clip von ≈ 100 s.
   - Sonderfall Beenden: drücken und innerhalb von 30 s „Beenden“ wählen. Der Clip wird sofort, kürzer gespeichert.
3. **Ton.** Während der Aufnahme etwas abspielen und den Clip in VLC ansehen. Synchronität automatisch messen:
   ```powershell
   powershell -ExecutionPolicy Bypass -File tools\sync-test.ps1                       # Standardgerät
   powershell -ExecutionPolicy Bypass -File tools\sync-test.ps1 -SystemDevice Realtek # anderes Gerät
   ```
   Achtung: Das Skript zeigt ~30 s lang ein blinkendes Testbild im Vollbild und piept leise.
   Maßgeblich ist der Median. Unter ±45 ms gilt als lippensynchron.
   Tonspuren: Jeder Player spielt Spur 1 „Gesamt“. In VLC erscheinen unter
   *Audio → Audiospur* zusätzlich die Einzelspuren (Standard: Spotify, Mikrofon, Discord,
   Spiel & Rest). Welche Programme gerade erfasst werden, steht im Log („erfasse …“).
4. **Tray + Config.** Rechtsklick auf das Symbol, alle Menüpunkte durchprobieren. In der
   Config z. B. `hotkey = "Ctrl+Alt+F8"` setzen und „Konfiguration neu laden“ klicken: Der
   Menüeintrag zeigt den neuen Hotkey, und der alte funktioniert nicht mehr.
5. **Ressourcen.** ClipFarmer beenden, dann:
   ```powershell
   powershell -ExecutionPolicy Bypass -File tools\measure.ps1            # Desktop
   powershell -ExecutionPolicy Bypass -File tools\measure.ps1 -WithLoad  # bewegtes Vollbild-Testbild
   ```
   Das Skript drückt selbst Ctrl+Shift+F9 und misst bis zum fertigen Clip. Für Werte
   *im Spiel*: ClipFarmer normal starten, spielen und im Task-Manager unter „Details“
   `clipfarmer.exe` + `ffmpeg.exe` ansehen.

---

## Messwerte

Gemessen am 12.12.2026 auf Windows 11 (Build 26300), Ryzen 7 5800X, Radeon RX 6800 XT
(AMF), Monitor 2560×1440 @ 144 Hz, Aufnahme 1920×1080 @ 30 fps, 12 Mbit/s, Systemsound an.

| Situation | CPU gesamt (16 Threads) | CPU in Kern-% | RAM Working Set | Private Bytes |
|---|---|---|---|---|
| Dauerbetrieb, Desktop | Ø 0,20 % (max 0,68 %) | Ø 3,1 % | Ø 88 MB | 115 MB |
| Dauerbetrieb, bewegtes Vollbild | Ø 0,20 % (max 0,39 %) | Ø 3,2 % | Ø 86 MB | 113 MB |
| Hotkey bis Clip fertig (inkl. Speichern) | Ø 0,55 % (max 9,5 %) | max 152 % (≈ 1 s) | max 114 MB | 138 MB |

- Aufteilung RAM: ClipFarmer 15 MB, FFmpeg 71–76 MB (davon großteils GPU-/Treiber-Mappings von AMF).
- Speichern eines 90-s-Clips: 1,8 s (vorher mit Matroska-Segmenten 6,6 s, deshalb MPEG-TS).
- Bild-Ton-Versatz (`tools\sync-test.ps1`, Median, stabil über alle Blitze):
  - Loopback „Speakers (Realtek)“, wohin Sonar ausgibt: **+22 … +32 ms**.
  - Loopback „Sonar – Gaming“: −59 … −77 ms. Davon kommen ~85 ms vom Testplayer
    `ffplay`, der sein Bild um die angenommene Audio-Latenz verzögert. Spiele tun das nicht.

**Nicht gemessen: echte Spiele.** Hier lief kein Spiel. Weil Capture und Encoding auf der
GPU laufen, sollte die CPU-Last im Spiel ähnlich niedrig sein. Die GPU teilt sich aber
Rechenzeit mit dem Spiel, siehe Grenzen. Miss im Spiel bitte selbst (Schritt 5).

---

## Bekannte Grenzen

- **Nur getestet mit AMD (AMF).** Die Wege für NVENC und QuickSync sind eingebaut und
  werden beim Start automatisch getestet, liefen aber noch nie auf echter NVIDIA- oder
  Intel-Hardware. Fällt alles durch, nimmt ClipFarmer x264 auf der CPU (deutlich mehr CPU-Last).
- **Echtes exklusives Vollbild** (manche ältere DirectX-9/11-Spiele): Desktop Duplication
  verliert beim Moduswechsel kurz den Zugriff. FFmpeg startet automatisch neu, dadurch
  entsteht eine Lücke von etwa 1–3 s. Randloses Fenster ist ideal und auf Windows 10/11 meist Standard.
- **GPU voll ausgelastet:** Skalierung und Encoding teilen sich die GPU mit dem Spiel. Bei
  100 % GPU-Last können in der Aufnahme Bilder fehlen (doppelte Frames), das Spiel selbst
  bleibt unbeeinflusst. Abhilfe: `ffmpeg_priority = "high"` oder kleinere Auflösung.
- **HDR:** Aufgenommen wird in 8 Bit SDR. Bei aktivem Windows-HDR wirken Clips blass.
- **Ein Monitor** (wählbar per `video.monitor`), keine Fensteraufnahme.
- **Geschützte Inhalte** (DRM-Video, UAC-Dialog, Strg+Alt+Entf) erscheinen schwarz oder eingefroren.
- **Schnittgenauigkeit am Anfang:** bis zu `segment_seconds` (1 s) früher als verlangt. Ein
  exakter Anfang ginge nur mit Neu-Encodieren der ersten Sekunde.
- **Bestätigungston landet im Loopback.** Er kommt erst nach dem Speichern, kann also nur
  in einem *späteren* Clip hörbar sein. Wen das stört: `notification = "toast"` oder `"none"`.
- **Toasts:** Windows unterdrückt sie oft im Vollbild-Spiel („Nicht stören“ beim Spielen).
  Deshalb ist der Ton standardmäßig an. Toasts erscheinen vorerst unter dem Absendernamen
  „Windows PowerShell“, weil eine eigene App-ID erst mit einem Installer (Phase 2) kommt.
- **Sonar und Co.:** siehe [Hinweis für SteelSeries Sonar](#hinweis-für-steelseries-sonar-und-ähnliche-audio-software).
  Feste Latenzen solcher Software gleicht `audio.offset_ms` aus.
- **Sehr lange Laufzeit:** Nach 20 h startet FFmpeg einmal planmäßig neu (TS-Zeitstempel
  laufen nach 26,5 h über). Das passiert nur, wenn gerade kein Clip aussteht. Ein Clip direkt
  danach beginnt erst nach dem Neustart.
- **Platzbedarf:** Der Ring-Buffer schreibt dauerhaft ≈ 1,5 MB/s auf die Platte (SSD: unkritisch,
  ≈ 130 GB pro 24 h Laufzeit). `temp_dir` lässt sich auf eine andere Platte legen.

## Lizenz

MIT
