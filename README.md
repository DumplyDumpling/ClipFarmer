# ClipFarmer

Ein sehr sparsamer Game-Clipper fÃ¼r Windows 10/11, als Alternative zu SteelSeries GG,
ShadowPlay und Medal. ClipFarmer lÃ¤uft im Infobereich der Taskleiste und nimmt
dauerhaft einen Replay-Buffer auf. Ein Druck auf **Ctrl+Shift+F9** speichert einen
Clip von **60 s vor bis 30 s nach** dem Tastendruck als MP4 (H.264 + AAC).

| | gemessen (Ryzen 7 5800X, RX 6800 XT, 1440p-Monitor â†’ 1080p30) |
|---|---|
| RAM | **86â€“91 MB** (ClipFarmer 15 MB + FFmpeg 71â€“76 MB), Spitze beim Speichern 137 MB |
| CPU im Dauerbetrieb | **0,2 %** der Gesamt-CPU (â‰ˆ 3 % eines Kerns) |
| CPU beim Speichern | ca. 1 s lang 1,5 Kerne (Ton-Encoding + ZusammenfÃ¼gen) |
| Speichern | 0,3â€“1,8 s nach Ende des Nachlaufs, Clip ist ~32 s nach dem Tastendruck fertig |
| Platte | Ring-Buffer â‰ˆ 125 MB, Clip (90 s, 12 Mbit/s) â‰ˆ 135 MB |
| Bild/Ton-Versatz | +22 â€¦ +32 ms (physisches AusgabegerÃ¤t), lippensynchron |

Details zur Messung: [Messwerte](#messwerte).

---

## Anti-Cheat-Sicherheit

ClipFarmer fasst kein Spiel an:

- **Bild** kommt nur Ã¼ber die **Desktop Duplication API** von Windows, Ã¼ber FFmpegs
  `ddagrab`. Das ist dieselbe offizielle Schnittstelle, die OBS fÃ¼r die Bildschirmaufnahme nutzt.
- **Ton** kommt nur Ã¼ber **WASAPI**: das Mikrofon, und fÃ¼r die Spuren pro Programm der
  *Process Loopback* von Windows. Dabei liefert der Windows-Audiodienst eine Kopie dessen,
  was ein Programm abspielt. Das Spiel selbst wird dabei nicht angefasst. Welche Programme
  gerade Ton haben, kommt aus der Audio-Sitzungsliste von Windows und aus einer
  Prozessliste (Toolhelp-Snapshot: nur Name und Eltern-PID). Es wird kein Handle auf
  einen Spielprozess geÃ¶ffnet.
- Den **Spielnamen** fÃ¼r die Bibliothek nimmt ClipFarmer beim Tastendruck aus dem Titel des
  Vordergrundfensters (`GetWindowText`), wie es jede Taskleiste tut.
- **Nicht** dabei: Injektion in Spielprozesse, Lesen von Spielspeicher, Hooks in
  DirectX/Vulkan und Overlays. RÃ¼ckmeldungen kommen als Windows-Toast oder Systemton. Die
  Ãœbersicht ist ein normales eigenes Fenster und kein Overlay.

Eine Garantie, dass jedes Anti-Cheat-System das fÃ¼r immer so sieht, kann niemand geben.
ClipFarmer nutzt aber ausschlieÃŸlich die Wege, die auch Windows selbst (Xbox Game Bar)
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

Danach ein **neues** Terminal Ã¶ffnen, damit der PATH stimmt.

### Bauen

```powershell
cd C:\Users\<du>\Projekte\ClipFarmer
cargo build --release --workspace
cargo test --workspace             # 28 Unit-Tests
```

Ergebnis in `target\release\`:

- `clipfarmer.exe` (3 MB) ist die Hintergrundaufnahme mit Tray-Symbol und Hotkey. Mehr braucht es zum Clippen nicht.
- `clipfarmer-ui.exe` (12 MB) ist die Ãœbersicht, siehe [Ãœbersicht](#Ã¼bersicht-clips-zuschneiden-discord-einstellungen).
  Sie lÃ¤uft nur, solange das Fenster offen ist, und nutzt die WebView2 von Windows.

FFmpeg wird automatisch gefunden,
und zwar in dieser Reihenfolge: Config â†’ `ffmpeg.exe` neben `clipfarmer.exe` â†’ PATH â†’
winget-Installation. FÃ¼r eine portable Version legst du `ffmpeg.exe` einfach neben `clipfarmer.exe`.

### Starten

Doppelklick auf `clipfarmer.exe`. Im Infobereich erscheint ein Punkt:

| Symbol | Bedeutung |
|---|---|
| ðŸ”´ rot | Aufnahme lÃ¤uft |
| ðŸŸ  orange | Clip wird gerade aufgenommen (Nachlauf) bzw. gespeichert |
| âšª grau | startet, Aufnahme unterbrochen (startet selbst neu) oder Fehler |

Der Start dauert etwa 2 s, weil der Encoder getestet wird. Rechtsklick auf das Symbol Ã¶ffnet das MenÃ¼:
Ãœbersicht Ã¶ffnen, Clip speichern, Clip-Ordner Ã¶ffnen, Konfiguration bearbeiten / neu laden, Log Ã¶ffnen, Beenden.
**Doppelklick** auf das Symbol Ã¶ffnet die Ãœbersicht.

**Mit Windows starten:** in der Ãœbersicht unter *Einstellungen â†’ Mit Windows starten*
(trÃ¤gt `clipfarmer.exe` unter `HKCU\â€¦\Run` ein, ohne Adminrechte).

Kommandozeile (zum Testen):

```
clipfarmer.exe --console               Log zusÃ¤tzlich im Terminal
clipfarmer.exe --config pfad.toml      andere Konfiguration
clipfarmer.exe --list-audio-devices    Namen der AudiogerÃ¤te anzeigen
clipfarmer.exe --trigger-after 70      (Test) Clip nach 70 s auslÃ¶sen, mehrfach mÃ¶glich
clipfarmer.exe --exit-after 120        (Test) nach 120 s beenden
```

---

## Ãœbersicht: Clips, Zuschneiden, Discord, Einstellungen

`clipfarmer-ui.exe` Ã¶ffnest du per Doppelklick auf das Tray-Symbol, Ã¼ber das Tray-MenÃ¼ oder
direkt. Das Aussehen ist absichtlich schlicht: Erst kommt die Funktion, das Design folgt spÃ¤ter.

**Clips.**
- Links stehen die Spiele mit der Anzahl ihrer Clips. Erkannt wird das Spiel am
  Vordergrundfenster beim Tastendruck; als Metadatum `game` steht es im MP4.
- Rechts liegen die Clips als Kacheln mit Vorschaubild, Datum, LÃ¤nge, GrÃ¶ÃŸe und Anzahl der
  Tonspuren. DarÃ¼ber gibt es Suche und Sortierung.
- Neue Clips erscheinen von selbst.
- Das Symbol **â ¿** auf jeder Kachel lÃ¤sst sich direkt in Discord oder den Explorer ziehen.

**Editor** (Klick auf eine Kachel):
- Video mit Zeitleiste; der blaue Bereich ist der Ausschnitt.
- Start und Ende setzt du per Eingabe, mit â€žStart/Ende = Positionâ€œ oder mit den Tasten
  **I**/**O**. Leertaste = Play/Pause.
- Tonspuren: HÃ¤kchen und LautstÃ¤rke (0â€“200 %) pro Spur bestimmen, was im Export landet.
  Standard: alle Einzelspuren gemischt, ohne â€žGesamtâ€œ (sonst wÃ¤re alles doppelt).
  Die Vorschau spielt nur Spur 1 ab, das ist eine Grenze der WebView.
- Umbenennen, LÃ¶schen (in den Papierkorb), Im Ordner zeigen.

**Export** (das Ergebnis liegt neben dem Original):

| Knopf | Datei | Was passiert |
|---|---|---|
| Schnell zuschneiden | `â€¦_schnitt.mp4` | Ohne Neukodierung (< 1 s). Alle Spuren bleiben getrennt, der Anfang liegt bis zu 1 s frÃ¼her. |
| Genau zuschneiden | `â€¦_schnitt.mp4` | Neu kodiert in voller QualitÃ¤t, framegenau, Ton aus den gewÃ¤hlten Spuren gemischt. |
| FÃ¼r Discord exportieren | `â€¦_discord.mp4` | ZielgrÃ¶ÃŸe 10 / 50 / 500 MB. Bitrate und AuflÃ¶sung (1080p â†’ 720p â†’ 480p) werden aus der LÃ¤nge berechnet; ist die Datei zu groÃŸ, wird nachkodiert. Eine Tonspur, damit Discord sie abspielt. |

Nach dem Export erscheint ein gelbes Feld **â€žHierher greifen und nach Discord ziehenâ€œ**:
gedrÃ¼ckt halten und in den Discord-Chat ziehen. Alternativ **Kopieren** und in Discord
**Strg+V**. Discord-Export nutzt die GPU (AMF/NVENC/QSV), sonst x264.

**Einstellungen.** Alles aus der `config.toml`, mit ErklÃ¤rungen:
- Hotkey: â€žNeu aufnehmenâ€œ und dann die Kombination drÃ¼cken.
- Sekunden davor und danach, Speicherordner, AuflÃ¶sung, fps, Bitrate (mit MB/min-Anzeige),
  Encoder, Monitor und Autostart.
- Die **Tonspurtabelle**: Name, Quelle (bestimmte Programme / alles andere / Mikrofon / ganzes
  AusgabegerÃ¤t), GerÃ¤t oder Programme. Programme, die gerade Ton abspielen, lassen sich
  aus einer Liste hinzufÃ¼gen. Spuren kannst du sortieren, hinzufÃ¼gen und entfernen.

â€žSpeichern und Ã¼bernehmenâ€œ prÃ¼ft die Werte, schreibt die `config.toml` und lÃ¤dt sie in der
Hintergrundaufnahme neu. Dabei startet die Aufnahme neu, der Buffer beginnt also leer.

**Statusleiste:**
- Zustand (Aufnahme lÃ¤uft / Clip wird aufgenommen / Fehler), Encoder, AuflÃ¶sung und
  Buffer-FÃ¼llstand.
- Welche Programme gerade in welcher Spur landen, und der Hotkey.
- Oben stehen â€žClip speichernâ€œ und â€žClipper beenden/startenâ€œ.

Die Ãœbersicht spricht mit der Hintergrundaufnahme Ã¼ber eine lokale Named Pipe
(`\\.\pipe\ClipFarmer.<Benutzer>`, nur fÃ¼r den eigenen Rechner). Ist die Ãœbersicht zu, kostet sie nichts.

---

## Konfiguration

Datei: `%APPDATA%\ClipFarmer\config.toml`. Sie wird beim ersten Start mit allen Optionen
als Kommentar angelegt, siehe [`config.example.toml`](config.example.toml). Nach dem
Ã„ndern im Tray-MenÃ¼ **â€žKonfiguration neu ladenâ€œ** klicken. Ein Fehler in der Datei wird
als Meldung angezeigt, die laufende Aufnahme bleibt dann bestehen.

| SchlÃ¼ssel | Standard | Bedeutung |
|---|---|---|
| `general.hotkey` | `"Ctrl+Shift+F9"` | Modifier `Ctrl`, `Shift`, `Alt`, `Win`; Tasten `A`â€“`Z`, `0`â€“`9`, `F1`â€“`F24` â€¦ |
| `general.notification` | `"both"` | `toast`, `sound`, `both`, `none` |
| `general.ffmpeg_path` | automatisch | Pfad zu `ffmpeg.exe` |
| `general.temp_dir` | `%TEMP%\ClipFarmer` | Ort des Ring-Buffers (SSD empfohlen) |
| `general.ffmpeg_priority` | `"above_normal"` | PrioritÃ¤t der Aufnahme (`below_normal` â€¦ `high`) |
| `general.log_level` | `"info"` | `debug` zeigt z. B. Audiopegel alle 10 s |
| `video.width` / `height` | `1920` / `1080` | ZielauflÃ¶sung (wird auf der GPU skaliert) |
| `video.fps` | `30` | |
| `video.bitrate_kbps` | `12000` | 12 Mbit/s â‰ˆ 1,5 MB/s |
| `video.encoder` | `"auto"` | `auto`, `nvenc`, `amf`, `qsv`, `x264` |
| `video.monitor` | `0` | Monitor-Index |
| `video.draw_mouse` | `true` | Mauszeiger mit aufnehmen |
| `video.segment_seconds` | `1` | SegmentlÃ¤nge = Keyframe-Abstand = Schnittgenauigkeit am Anfang |
| `clip.seconds_before` | `60` | |
| `clip.seconds_after` | `30` | |
| `clip.output_dir` | `%USERPROFILE%\Videos\ClipFarmer` | |
| `clip.retrigger` | `"extend"` | `extend` oder `separate`, siehe unten |
| `clip.max_clip_seconds` | `300` | Obergrenze fÃ¼r verlÃ¤ngerte Clips |
| `audio.enabled` | `true` | Ton komplett an/aus |
| `audio.mix_track` | `true` | ZusÃ¤tzliche Spur 1 â€žGesamtâ€œ mit allem gemischt (die meisten Player und Discord spielen nur Spur 1) |
| `audio.bitrate_kbps` | `160` | AAC pro Spur |
| `audio.offset_ms` | `0` | Ton verschieben (+ = spÃ¤ter), fÃ¼r feste Latenzen |
| `[[audio.tracks]]` | siehe unten | Liste der Tonspuren in Clip-Reihenfolge |

**Tonspuren.** Jede `[[audio.tracks]]` hat `name`, `source` und je nach Quelle `apps` oder `device`:

| `source` | Inhalt |
|---|---|
| `apps` | Ton bestimmter Programme samt Unterprozessen, `apps = ["Spotify.exe"]` |
| `rest` | alle anderen Programme mit Ton (Spiel, Browser, Wallpaper â€¦), ohne die aus `apps`-Spuren |
| `microphone` | Mikrofon; `device` = Teil des GerÃ¤tenamens, leer = Windows-Standard |
| `system` | kompletter Ton eines AusgabegerÃ¤ts (enthÃ¤lt alles, wie vor Phase 2) |

Standard: Spotify Â· Mikrofon Â· Discord (`Discord.exe`, `DiscordPTB.exe`, `DiscordCanary.exe`) Â·
Spiel & Rest. Die Programm-Spuren nutzen WASAPI *Process Loopback*: Windows liefert den Ton
eines Prozessbaums direkt aus der Audio-Engine, ohne den Prozess anzufassen (wie OBS
â€žAnwendungsaudioaufnahmeâ€œ). Programme werden alle 2 s neu gesucht. Wer spÃ¤ter startet, ist
ab dann dabei. SystemklÃ¤nge von Windows (Benachrichtigungen) sind in keiner Programm-Spur.

Dateinamen: `clip_2026-12-12_18-40-05.mp4`. MaÃŸgeblich ist der Zeitpunkt des (ersten) Tastendrucks.
Existiert der Name schon, wird `_2`, `_3` â€¦ angehÃ¤ngt.

### Hinweis fÃ¼r SteelSeries Sonar (und Ã¤hnliche Audio-Software)

Sonar macht â€žSonar â€“ Gamingâ€œ zum Windows-StandardgerÃ¤t. Dessen Loopback enthÃ¤lt **nur den
Spiel-Kanal**, Discord und anderer Chat fehlen. Der Gesamtmix liegt auf dem echten
AusgabegerÃ¤t, auf das Sonar ausgibt. Welches das ist, zeigt dieses Diagnose-Beispiel:

```powershell
cargo run --release --example audio_meter   # wÃ¤hrend Ton lÃ¤uft: zeigt Pegel aller GerÃ¤te
```

Auf dem Entwicklungsrechner war es `Speakers (Realtek(R) Audio)`. Dann:

```toml
[[audio.tracks]]
name = "Systemsound"
source = "system"
device = "Speakers (Realtek"
```

Mit den Programm-Spuren (Standard) ist das nicht nÃ¶tig: Process Loopback greift den Ton vor
Sonar ab.

Beachte: Dann sind auch die Stimmen deiner Mitspieler im Clip. AuÃŸerdem liefert der
Sonar-Treiber falsche Paket-Zeitstempel (um 2Â³Â²Â·10âµ Ticks versetzt). ClipFarmer erkennt
das und korrigiert es selbst (Log: â€žTreiber liefert unplausible Zeitstempelâ€œ).

---

## Wie es funktioniert

```
 â”Œâ”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€ FFmpeg (ein Prozess, Bild bleibt auf der GPU) â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”
 â”‚ ddagrab (Desktop Duplication) â†’ setpts (Zeitanker) â†’ vpp_amf / scale_d3d11 /    â”‚
 â”‚ scale_qsv (GPU-Skalierung) â†’ h264_amf / nvenc / qsv â†’ segment (1-s-MPEG-TS)      â”‚
 â””â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”¬â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”˜
                                            â”‚ r001_00000042.ts â€¦ + CSV-Liste
 â”Œâ”€â”€â”€â”€â”€â”€â”€â”€â”€â”€ ClipFarmer (Rust) â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â–¼â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”
 â”‚ Recorder: liest CSV, Segment-Index mit QPC-Zeiten, lÃ¶scht Altes, startet FFmpeg  â”‚
 â”‚           bei Absturz neu                                                        â”‚
 â”‚ Audio:    WASAPI-Loopback (+ Mikrofon) â†’ Pakete mit QPC-Zeitstempel â†’ 1-s-Chunks â”‚
 â”‚ Clipper:  Hotkey â†’ [Tâˆ’60, T+30] pinnen â†’ warten â†’ Segmente per stdin an FFmpeg,  â”‚
 â”‚           Ton exakt fÃ¼r denselben Zeitraum â†’ MP4 (Video copy, AAC)               â”‚
 â””â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”˜
```

**Gemeinsame Uhr.** Alles lÃ¤uft auf der QPC-Uhr von Windows (100-ns-Einheiten). WASAPI
stempelt jedes Audiopaket mit dieser Uhr. FÃ¼r das Video merkt sich ein `setpts`-Ausdruck
beim ersten Bild die Systemzeit (`RTCTIME`). ClipFarmer liest beim Start von FFmpeg
QPC und Systemzeit gleichzeitig ab und kann damit jede Segmentzeit exakt umrechnen.

**Warum Audio nicht in FFmpeg?** FFmpeg kann unter Windows kein WASAPI-Loopback. WÃ¼rde man
rohes Audio per Pipe an FFmpeg schicken, hinge die SynchronitÃ¤t davon ab, wann FFmpeg liest.
AuÃŸerdem wÃ¼rde AAC dauerhaft mitlaufen. So wird Ton nur beim Speichern kodiert. LÃ¼cken
(Loopback liefert bei Stille gar keine Pakete) werden anhand der Zeitstempel mit Stille
gefÃ¼llt. Damit gleicht sich auch die Taktabweichung der Soundkarte automatisch aus.

**Ring-Buffer.** FFmpeg Ã¼berschreibt nie selbst. Rust lÃ¶scht Segmente, die Ã¤lter als
`seconds_before + 12 s` sind, auÃŸer sie gehÃ¶ren zu einem ausstehenden Clip (Pin). So kann
wÃ¤hrend des ZusammenfÃ¼gens nichts Ã¼berschrieben werden.

**Schnitt.** Jedes Segment beginnt mit einem Keyframe, deshalb geht der Schnitt ohne
Neu-Encodieren (Stream-Copy). Der Anfang liegt am Keyframe vor âˆ’60 s, also hÃ¶chstens
`segment_seconds` (1 s) frÃ¼her. Das Ende ist framegenau bei +30 s. Der Ton wird exakt
fÃ¼r den tatsÃ¤chlichen Videozeitraum ausgeschnitten.

**Encoder-Wahl.** Beim Start wird jede Kandidatin ~1,5 s mit echtem Capture getestet. Die
erste, die â‰¥ 80 % der Bildrate schafft, gewinnt. Reihenfolge: NVENC (GPU-Skalierung, sonst
CPU-Skalierung) â†’ AMF â†’ QuickSync (GPU, sonst CPU) â†’ x264. Ein Beispiel dafÃ¼r, warum der
echte Test nÃ¶tig ist: Mit AMF schafft der Modus `usage=high_quality` auf der RX 6800 XT nur
10 fps, und `scale_d3d11` scheitert mit diesem AMD-Treiber ganz. Beides wurde gemessen.

### Projektstruktur

```
crates/clipfarmer-core/   Bibliothek ohne OberflÃ¤che (fÃ¼r die spÃ¤tere Tauri-App)
  src/engine.rs           Fassade: start / request_clip / status / shutdown
  src/recorder.rs         FFmpeg-Aufnahme + Ãœberwachung
  src/ringbuffer.rs       Segment-Index, Pins, LÃ¶schen
  src/audio.rs            WASAPI-Loopback/Mikrofon, Chunk-Puffer, Platzierung nach Zeitstempel
  src/clip.rs             Clip-Logik (Vorlauf, VerlÃ¤ngern, ZusammenfÃ¼gen)
  src/encoder.rs          Encoder-Kandidaten und Test
  src/config.rs           TOML-Konfiguration mit PrÃ¼fung
  src/events.rs           ClipRequest / EngineEvent (Schnittstelle zu OberflÃ¤che & AuslÃ¶sern)
  src/procaudio.rs        Process Loopback, Audio-Sitzungen, Prozessbaum
  src/library.rs          Clip-Liste, ffprobe-Infos, Vorschaubilder
  src/export.rs           Zuschneiden, Spuren mischen, Discord-ZielgrÃ¶ÃŸe
  src/ipc.rs              Named Pipe zwischen Ãœbersicht und Hintergrundaufnahme
  examples/               Diagnose (audio_meter, app_audio_probe, export_test, clip_once)
crates/clipfarmer-app/    Tray, globaler Hotkey, Toast/Ton, Pipe-Server (dÃ¼nne Schicht)
crates/clipfarmer-ui/     Ãœbersicht (Tauri 2): src/main.rs Befehle, src/winshell.rs Ziehen/
                          Kopieren/Papierkorb/Autostart, ui/ schlichtes HTML/JS ohne Node
tools/sync-test.ps1       misst den Bild-Ton-Versatz automatisch
tools/measure.ps1         misst RAM/CPU und testet den echten Hotkey
```

**Vorbereitet fÃ¼r spÃ¤ter.** Phase 3 (LoL Live Client
API, Bilderkennung fÃ¼r 5-Sterne-Pulls) ruft einfach `engine.request_clip(Trigger::Auto("â€¦"))`
auf, also dieselbe Funktion wie der Hotkey.

---

## Entscheidungen bei den SonderfÃ¤llen

- **Hotkey, bevor 60 s im Buffer sind:** Es wird gespeichert, was da ist. Die Meldung
  zeigt die echten Werte, z. B. â€ž7 s davor + 30 s danach Â· Buffer war kÃ¼rzerâ€œ.
- **Hotkey erneut wÃ¤hrend der 30 s Nachlauf â†’ Nachlauf verlÃ¤ngern** (`retrigger = "extend"`).
  Es entsteht *ein* Clip von (erster Druck âˆ’ 60 s) bis (letzter Druck + 30 s), hÃ¶chstens
  `max_clip_seconds` (300 s) lang. Grund: Zwei getrennte Clips wÃ¼rden sich zu zwei
  Dritteln Ã¼berschneiden, eine Szene mit mehreren Kills gehÃ¶rt in einen Clip. Mit
  `retrigger = "separate"` bekommt jeder Druck einen eigenen Clip.
- **Beenden wÃ¤hrend eines Nachlaufs:** Der Clip wird sofort mit dem vorhandenen Material
  gespeichert (Nachlauf kÃ¼rzer), statt ihn zu verwerfen oder das Beenden 30 s zu blockieren.
- **Beenden:** FFmpeg wird sauber gestoppt und der Temp-Ordner gelÃ¶scht. StÃ¼rzt ClipFarmer
  ab oder wird hart beendet, beendet Windows FFmpeg Ã¼ber ein Job-Objekt mit (getestet: keine
  verwaisten Prozesse). Die Reste lÃ¶scht der nÃ¤chste Start.
- **FFmpeg stÃ¼rzt ab / Alt-Tab / Vollbildwechsel im Spiel** (Desktop Duplication verliert
  den Zugriff, `887a0026` im Log): automatischer Neustart (1 s, dann steigend bis 10 s
  Wartezeit). Der neue Lauf setzt die Zeitbasis des alten fort, der Buffer davor bleibt
  erhalten. Im Clip wird die LÃ¼cke (meist ~3 s) zu einem Standbild, der Ton lÃ¤uft
  durchgehend und synchron weiter. LÃ¼cken Ã¼ber 8 s werden nicht Ã¼berbrÃ¼ckt: Dann beginnt
  der Clip nach der LÃ¼cke.
- **AusgabegerÃ¤t gewechselt** (z. B. Headset eingesteckt): Der Loopback folgt dem neuen
  StandardgerÃ¤t innerhalb von 2 s.
- **ClipFarmer zweimal gestartet:** Die zweite Instanz meldet â€žlÃ¤uft bereitsâ€œ und beendet sich.

---

## Testen

Jeder Schritt lÃ¤sst sich einzeln prÃ¼fen. Die Clips liegen in `%USERPROFILE%\Videos\ClipFarmer`,
das Log in `%LOCALAPPDATA%\ClipFarmer\clipfarmer.log`.

1. **Aufnahme + Ring-Buffer.** `clipfarmer.exe --console` starten. Im Log steht
   â€žEncoder gewÃ¤hlt: AMFâ€œ und â€žAufnahme gestartetâ€œ. Im Explorer
   `%TEMP%\ClipFarmer\session_<pid>\video` Ã¶ffnen: Dort entstehen jede Sekunde neue
   `.ts`-Dateien. Nach etwa 72 s bleibt die Anzahl konstant, weil alte gelÃ¶scht werden.
2. **Hotkey + Clip.** Nach mindestens 60 s **Ctrl+Shift+F9** drÃ¼cken. Das Symbol wird
   orange, und nach etwa 32 s kommen Ton und Toast â€žClip gespeichert â€¦ 90 s (60 s davor +
   30 s danach)â€œ. PrÃ¼fen: `ffprobe -v error -show_entries format=duration -of csv=p=0 <clip.mp4>`
   ergibt â‰ˆ 90,5.
   - Sonderfall kurzer Buffer: direkt nach dem Start drÃ¼cken. Die Meldung zeigt â€žBuffer war kÃ¼rzerâ€œ.
   - Sonderfall VerlÃ¤ngern: zweimal im Abstand von 10 s drÃ¼cken. Es entsteht ein Clip von â‰ˆ 100 s.
   - Sonderfall Beenden: drÃ¼cken und innerhalb von 30 s â€žBeendenâ€œ wÃ¤hlen. Der Clip wird sofort, kÃ¼rzer gespeichert.
3. **Ton.** WÃ¤hrend der Aufnahme etwas abspielen und den Clip in VLC ansehen. SynchronitÃ¤t automatisch messen:
   ```powershell
   powershell -ExecutionPolicy Bypass -File tools\sync-test.ps1                       # StandardgerÃ¤t
   powershell -ExecutionPolicy Bypass -File tools\sync-test.ps1 -SystemDevice Realtek # anderes GerÃ¤t
   ```
   Achtung: Das Skript zeigt ~30 s lang ein blinkendes Testbild im Vollbild und piept leise.
   MaÃŸgeblich ist der Median. Unter Â±45 ms gilt als lippensynchron.
   Tonspuren: Jeder Player spielt Spur 1 â€žGesamtâ€œ. In VLC erscheinen unter
   *Audio â†’ Audiospur* zusÃ¤tzlich die Einzelspuren (Standard: Spotify, Mikrofon, Discord,
   Spiel & Rest). Welche Programme gerade erfasst werden, steht im Log (â€žerfasse â€¦â€œ).
4. **Tray + Config.** Rechtsklick auf das Symbol, alle MenÃ¼punkte durchprobieren. In der
   Config z. B. `hotkey = "Ctrl+Alt+F8"` setzen und â€žKonfiguration neu ladenâ€œ klicken: Der
   MenÃ¼eintrag zeigt den neuen Hotkey, und der alte funktioniert nicht mehr.
5. **Ressourcen.** ClipFarmer beenden, dann:
   ```powershell
   powershell -ExecutionPolicy Bypass -File tools\measure.ps1            # Desktop
   powershell -ExecutionPolicy Bypass -File tools\measure.ps1 -WithLoad  # bewegtes Vollbild-Testbild
   ```
   Das Skript drÃ¼ckt selbst Ctrl+Shift+F9 und misst bis zum fertigen Clip. FÃ¼r Werte
   *im Spiel*: ClipFarmer normal starten, spielen und im Task-Manager unter â€žDetailsâ€œ
   `clipfarmer.exe` + `ffmpeg.exe` ansehen.
6. **Ãœbersicht.** Doppelklick auf das Tray-Symbol.
   - Die Statusleiste zeigt â€žAufnahme lÃ¤uftâ€œ, den Buffer und die erfassten Programme.
   - Im Spiel einen Clip speichern: Er erscheint nach ~32 s mit Spielname und Vorschaubild.
   - Clip Ã¶ffnen, mit I/O einen Ausschnitt wÃ¤hlen und â€žFÃ¼r Discord exportierenâ€œ (10 MB) klicken.
   - Das gelbe Feld in einen Discord-Chat ziehen. Alternativ â€žKopierenâ€œ und in Discord Strg+V.
   - Einstellungen: Hotkey neu aufnehmen und speichern. Die Statusleiste zeigt den neuen Hotkey.
   - Eine ungÃ¼ltige Eingabe (z. B. zwei Spuren mit gleichem Namen) wird mit Meldung abgelehnt.
   - Automatisch: `cargo run -p clipfarmer-core --example export_test --release -- <clip.mp4> <zielordner>`
     prÃ¼ft Einlesen, Vorschaubild, Schnell-Schnitt und Discord-Export.

---

## Messwerte

Gemessen am 12.12.2026 auf Windows 11 (Build 26300), Ryzen 7 5800X, Radeon RX 6800 XT
(AMF), Monitor 2560Ã—1440 @ 144 Hz, Aufnahme 1920Ã—1080 @ 30 fps, 12 Mbit/s, Systemsound an.

| Situation | CPU gesamt (16 Threads) | CPU in Kern-% | RAM Working Set | Private Bytes |
|---|---|---|---|---|
| Dauerbetrieb, Desktop | Ã˜ 0,20 % (max 0,68 %) | Ã˜ 3,1 % | Ã˜ 88 MB | 115 MB |
| Dauerbetrieb, bewegtes Vollbild | Ã˜ 0,20 % (max 0,39 %) | Ã˜ 3,2 % | Ã˜ 86 MB | 113 MB |
| Hotkey bis Clip fertig (inkl. Speichern) | Ã˜ 0,55 % (max 9,5 %) | max 152 % (â‰ˆ 1 s) | max 114 MB | 138 MB |

- Aufteilung RAM: ClipFarmer 15 MB, FFmpeg 71â€“76 MB (davon groÃŸteils GPU-/Treiber-Mappings von AMF).
- Speichern eines 90-s-Clips: 1,8 s (vorher mit Matroska-Segmenten 6,6 s, deshalb MPEG-TS).
- Bild-Ton-Versatz (`tools\sync-test.ps1`, Median, stabil Ã¼ber alle Blitze):
  - Loopback â€žSpeakers (Realtek)â€œ, wohin Sonar ausgibt: **+22 â€¦ +32 ms**.
  - Loopback â€žSonar â€“ Gamingâ€œ: âˆ’59 â€¦ âˆ’77 ms. Davon kommen ~85 ms vom Testplayer
    `ffplay`, der sein Bild um die angenommene Audio-Latenz verzÃ¶gert. Spiele tun das nicht.

**Nicht gemessen: echte Spiele.** Hier lief kein Spiel. Weil Capture und Encoding auf der
GPU laufen, sollte die CPU-Last im Spiel Ã¤hnlich niedrig sein. Die GPU teilt sich aber
Rechenzeit mit dem Spiel, siehe Grenzen. Miss im Spiel bitte selbst (Schritt 5).

---

## Bekannte Grenzen

- **Nur getestet mit AMD (AMF).** Die Wege fÃ¼r NVENC und QuickSync sind eingebaut und
  werden beim Start automatisch getestet, liefen aber noch nie auf echter NVIDIA- oder
  Intel-Hardware. FÃ¤llt alles durch, nimmt ClipFarmer x264 auf der CPU (deutlich mehr CPU-Last).
- **Echtes exklusives Vollbild** (manche Ã¤ltere DirectX-9/11-Spiele): Desktop Duplication
  verliert beim Moduswechsel kurz den Zugriff. FFmpeg startet automatisch neu, dadurch
  entsteht eine LÃ¼cke von etwa 1â€“3 s. Randloses Fenster ist ideal und auf Windows 10/11 meist Standard.
- **GPU voll ausgelastet:** Skalierung und Encoding teilen sich die GPU mit dem Spiel. Bei
  100 % GPU-Last kÃ¶nnen in der Aufnahme Bilder fehlen (doppelte Frames), das Spiel selbst
  bleibt unbeeinflusst. Abhilfe: `ffmpeg_priority = "high"` oder kleinere AuflÃ¶sung.
- **HDR:** Aufgenommen wird in 8 Bit SDR. Bei aktivem Windows-HDR wirken Clips blass.
- **Ein Monitor** (wÃ¤hlbar per `video.monitor`), keine Fensteraufnahme.
- **GeschÃ¼tzte Inhalte** (DRM-Video, UAC-Dialog, Strg+Alt+Entf) erscheinen schwarz oder eingefroren.
- **Schnittgenauigkeit am Anfang:** bis zu `segment_seconds` (1 s) frÃ¼her als verlangt. Ein
  exakter Anfang ginge nur mit Neu-Encodieren der ersten Sekunde.
- **BestÃ¤tigungston landet im Loopback.** Er kommt erst nach dem Speichern, kann also nur
  in einem *spÃ¤teren* Clip hÃ¶rbar sein. Wen das stÃ¶rt: `notification = "toast"` oder `"none"`.
- **Toasts:** Windows unterdrÃ¼ckt sie oft im Vollbild-Spiel (â€žNicht stÃ¶renâ€œ beim Spielen).
  Deshalb ist der Ton standardmÃ¤ÃŸig an. Toasts erscheinen vorerst unter dem Absendernamen
  â€žWindows PowerShellâ€œ, weil eine eigene App-ID erst mit einem Installer kommt.
- **Vorschau in der Ãœbersicht** spielt nur die erste Tonspur ab. Der Export nutzt trotzdem
  alle gewÃ¤hlten Spuren.
- **Programm-Spuren** brauchen Windows 10 2004 oder neuer. Ein Programm wird spÃ¤testens 2 s
  nach seinem ersten Ton erfasst; die Sekunden davor fehlen in seiner Spur.
- **Sonar und Co.:** siehe [Hinweis fÃ¼r SteelSeries Sonar](#hinweis-fÃ¼r-steelseries-sonar-und-Ã¤hnliche-audio-software).
  Feste Latenzen solcher Software gleicht `audio.offset_ms` aus.
- **Sehr lange Laufzeit:** Nach 20 h startet FFmpeg einmal planmÃ¤ÃŸig neu (TS-Zeitstempel
  laufen nach 26,5 h Ã¼ber). Das passiert nur, wenn gerade kein Clip aussteht. Ein Clip direkt
  danach beginnt erst nach dem Neustart.
- **Platzbedarf:** Der Ring-Buffer schreibt dauerhaft â‰ˆ 1,5 MB/s auf die Platte (SSD: unkritisch,
  â‰ˆ 130 GB pro 24 h Laufzeit). `temp_dir` lÃ¤sst sich auf eine andere Platte legen.

## Lizenz

MIT
