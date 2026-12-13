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

## Download (ohne selbst zu bauen)

1. Unter **Releases** (rechts auf der GitHub-Seite) das ZIP
   `ClipFarmer-<Version>-windows-x64.zip` herunterladen.
2. An einen festen Ort entpacken, z. B. `C:\Tools\ClipFarmer`.
3. Einmalig FFmpeg installieren: `winget install Gyan.FFmpeg`.
4. `clipfarmer.exe` starten. Weil die Datei nicht signiert ist, warnt Windows beim ersten
   Mal: „Weitere Informationen“ → „Trotzdem ausführen“.

Alles Weitere steht in der `LIESMICH.txt` im ZIP.

---

## Anti-Cheat-Sicherheit

ClipFarmer fasst kein Spiel an:

- **Bild** kommt nur über die **Desktop Duplication API** von Windows, über FFmpegs
  `ddagrab`. Das ist dieselbe offizielle Schnittstelle, die OBS für die Bildschirmaufnahme nutzt.
- **Ton** kommt nur über **WASAPI**: das Mikrofon, und für die Spuren pro Programm der
  *Process Loopback* von Windows. Dabei liefert der Windows-Audiodienst eine Kopie dessen,
  was ein Programm abspielt. Das Spiel selbst wird dabei nicht angefasst. Welche Programme
  gerade Ton haben, kommt aus der Audio-Sitzungsliste von Windows und aus einer
  Prozessliste (Toolhelp-Snapshot: nur Name und Eltern-PID). Es wird kein Handle auf
  einen Spielprozess geöffnet.
- Der **Hotkey** wird zweimal angemeldet. Zum einen über `RegisterHotKey`. Zum anderen über
  **Raw Input** (`RIDEV_INPUTSINK`), die normale Windows-Schnittstelle für Tastatureingaben,
  die auch Discord & Co. nutzen. Raw Input ist nötig, weil manche Spiele (League of Legends
  im Match) mit `RIDEV_NOHOTKEYS` alle Hotkeys anderer Programme sperren. Raw Input liefert
  nur eine Kopie der Tastenereignisse: kein Hook, keine DLL in einem anderen Prozess, keine
  Taste wird verändert oder zurückgehalten.
- Den **Spielnamen** für die Bibliothek nimmt ClipFarmer beim Tastendruck aus dem Titel des
  Vordergrundfensters (`GetWindowText`), wie es jede Taskleiste tut.
- **Nicht** dabei: Injektion in Spielprozesse, Lesen von Spielspeicher, Hooks in
  DirectX/Vulkan und Overlays. Rückmeldungen kommen als Windows-Toast oder Systemton. Die
  Übersicht ist ein normales eigenes Fenster und kein Overlay.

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
cargo build --release --workspace
cargo test --workspace             # Unit-Tests
```

Ergebnis in `target\release\`:

- `clipfarmer.exe` (3 MB) ist die Hintergrundaufnahme mit Tray-Symbol und Hotkey. Mehr braucht es zum Clippen nicht.
- `clipfarmer-ui.exe` (12 MB) ist die Übersicht, siehe [Übersicht](#übersicht-clips-zuschneiden-discord-einstellungen).
  Sie läuft nur, solange das Fenster offen ist, und nutzt die WebView2 von Windows.

FFmpeg wird automatisch gefunden,
und zwar in dieser Reihenfolge: Config → `ffmpeg.exe` neben `clipfarmer.exe` → PATH →
winget-Installation. Für eine portable Version legst du `ffmpeg.exe` einfach neben `clipfarmer.exe`.

Beide Exe-Dateien brauchen außer Windows nichts. Die VC-Runtime ist fest eingebunden, ein
„Visual C++ Redistributable“ ist also nicht nötig. Die WebView2 ist bei Windows 11 und
aktuellen Windows-10-Versionen dabei.

### Paket zum Weitergeben (z. B. als GitHub-Release)

```powershell
powershell -ExecutionPolicy Bypass -File tools\package.ps1
```

Das Skript baut im Release-Modus und legt `dist\ClipFarmer-<Version>-windows-x64.zip` an. Darin:
- die beiden Exe-Dateien,
- `LIESMICH.txt` (Kurzanleitung, Quelle: `packaging\LIESMICH.txt`),
- `LICENSE.txt` und `config.example.toml`,
- `THIRD-PARTY-NOTICES.txt` mit den Lizenztexten aller eingebauten Rust-Bibliotheken und
  Schriften, automatisch aus `cargo metadata` gesammelt.

FFmpeg liegt bewusst nicht bei: Es ist groß, hat eigene Lizenzbedingungen und wird mit
`winget install Gyan.FFmpeg` aktuell gehalten. Die Version steht in `Cargo.toml` unter
`[workspace.package]`.

### Starten

Doppelklick auf `clipfarmer.exe`. Im Infobereich erscheint ein Punkt:

| Symbol | Bedeutung |
|---|---|
| 🔴 rot | Aufnahme läuft |
| 🟠 orange | Clip wird gerade aufgenommen (Nachlauf) bzw. gespeichert |
| ⚪ grau | startet, Aufnahme unterbrochen (startet selbst neu) oder Fehler |

Der Start dauert etwa 2 s, weil der Encoder getestet wird. Rechtsklick auf das Symbol öffnet das Menü:
Übersicht öffnen, Clip speichern, Clip-Ordner öffnen, Konfiguration bearbeiten / neu laden, Log öffnen, Beenden.
**Doppelklick** auf das Symbol öffnet die Übersicht.

**Mit Windows starten:** in der Übersicht unter *Einstellungen → Mit Windows starten*
(trägt `clipfarmer.exe` unter `HKCU\…\Run` ein, ohne Adminrechte).

Kommandozeile (zum Testen):

```
clipfarmer.exe --console               Log zusätzlich im Terminal
clipfarmer.exe --config pfad.toml      andere Konfiguration
clipfarmer.exe --list-audio-devices    Namen der Audiogeräte anzeigen
clipfarmer.exe --trigger-after 70      (Test) Clip nach 70 s auslösen, mehrfach möglich
clipfarmer.exe --exit-after 120        (Test) nach 120 s beenden
```

---

## Übersicht: Clips, Zuschneiden, Discord, Einstellungen

`clipfarmer-ui.exe` öffnest du per Doppelklick auf das Tray-Symbol, über das Tray-Menü oder
direkt. Das Aussehen wählst du in den Einstellungen unter *Darstellung → Designmodus*, siehe
[Designs](#designs).

**Clips.**
- Links stehen die Spiele mit der Anzahl ihrer Clips. Erkannt wird das Spiel am
  Vordergrundfenster beim Tastendruck; als Metadatum `game` steht es im MP4.
- Rechts liegen die Clips als Kacheln mit Vorschaubild, Datum, Länge, Größe und Anzahl der
  Tonspuren. Darüber gibt es Suche und Sortierung.
- Neue Clips erscheinen von selbst.
- Das Symbol **⠿** auf jeder Kachel lässt sich direkt in Discord oder den Explorer ziehen.
- **Bereiche:** „Alle Clips“, „Nicht gespeichert“, „★ Saved“. Dazu Filter nach Spiel,
  Zeitraum (heute, 7/30 Tage, älter als 7/30 Tage), Art (Originale / Bearbeitete) und Suche.
- **Auswählen:** Häkchen auf der Kachel, Strg+Klick oder Umschalt+Klick (Bereich).
  Strg+A = alle auswählen, Esc = Auswahl aufheben, Entf = löschen.
- **Saved (behalten):** ☆ auf der Kachel oder „★ Behalten“ verschiebt einen Clip in den
  Unterordner `Saved` des Clip-Ordners. **„Alle auswählen“ lässt Saved-Clips aus**, nur in
  der Ansicht „★ Saved“ selbst werden sie mit ausgewählt. Wer Saved-Clips doch löscht,
  bekommt eine zusätzliche Warnung.
- **Löschen** verschiebt in den Papierkorb, mehrere Clips in einem Schritt.

**Editor** (Klick auf eine Kachel):
- **Zuschneiden:** die blauen Griffe an den Enden der Zeitleiste ziehen. Den blauen Bereich
  in der Mitte ziehen verschiebt den ganzen Ausschnitt. Alternativ **I**/**O** an der
  aktuellen Position, oder Zahlen eingeben. Leertaste = Play/Pause, ←/→ = 1 s,
  `,`/`.` = ein Bild. Abgespielt wird nur der Ausschnitt (abschaltbar).
- **Live-Mischung:** Alle Tonspuren laufen gleichzeitig. Häkchen und Lautstärke (0–200 %,
  Doppelklick = 100 %) hört man sofort, ein Pegel zeigt, ob auf der Spur etwas ist.
  Genau so landet es im Export. Standard: alle Einzelspuren, ohne „Gesamt“ (sonst wäre alles doppelt).
- Neben „Für Discord exportieren“ steht vorab, welche Auflösung bei dieser Länge herauskommt.
- Umbenennen, Löschen (in den Papierkorb), Im Ordner zeigen.

**Export:**

Exporte landen standardmäßig gleich in `Saved`. Das lässt sich per Häkchen im Editor oder
in den Einstellungen unter *Darstellung* ändern. Eine vorhandene Endung wird ersetzt: aus
`clip_x_schnitt` wird `clip_x_discord`, nicht `clip_x_schnitt_discord`.

| Knopf | Datei | Was passiert |
|---|---|---|
| Schnell zuschneiden | `…_schnitt.mp4` | Ohne Neukodierung (< 1 s). Alle Spuren bleiben getrennt, der Anfang liegt bis zu 1 s früher. |
| Genau zuschneiden | `…_schnitt.mp4` | Neu kodiert in voller Qualität, framegenau, Ton aus den gewählten Spuren gemischt. |
| Für Discord exportieren | `…_discord.mp4` | Zielgröße 10 / 50 / 500 MB. Bitrate und Auflösung (1080p → 720p → 480p) werden aus der Länge berechnet; ist die Datei zu groß, wird nachkodiert. Eine Tonspur, damit Discord sie abspielt. |

Nach dem Export erscheint ein gelbes Feld **„Hierher greifen und nach Discord ziehen“**:
gedrückt halten und in den Discord-Chat ziehen. Alternativ **Kopieren** und in Discord
**Strg+V**. Discord-Export nutzt die GPU (AMF/NVENC/QSV), sonst x264.

**Einstellungen.** Alles aus der `config.toml`, mit Erklärungen:
- Hotkey: „Neu aufnehmen“ und dann die Kombination drücken.
- Sekunden davor und danach, Speicherordner, Auflösung, fps, Bitrate (mit MB/min-Anzeige),
  Encoder, Monitor und Autostart.
- Die **Tonspurtabelle**: Name, Quelle (bestimmte Programme / alles andere / Mikrofon / ganzes
  Ausgabegerät), Gerät oder Programme. Programme, die gerade Ton abspielen, lassen sich
  aus einer Liste hinzufügen. Spuren kannst du sortieren, hinzufügen und entfernen.

„Speichern und übernehmen“ prüft die Werte, schreibt die `config.toml` und lädt sie in der
Hintergrundaufnahme neu. Dabei startet die Aufnahme neu, der Buffer beginnt also leer.

**Statusleiste:**
- Zustand (Aufnahme läuft / Clip wird aufgenommen / Fehler), Encoder, Auflösung und
  Buffer-Füllstand.
- Welche Programme gerade in welcher Spur landen, und der Hotkey.
- Oben stehen „Clip speichern“ und „Clipper beenden/starten“.

Die Übersicht spricht mit der Hintergrundaufnahme über eine lokale Named Pipe
(`\\.\pipe\ClipFarmer.<Benutzer>`, nur für den eigenen Rechner). Ist die Übersicht zu, kostet sie nichts.

### Designs

Einstellungen → *Darstellung* → **Designmodus**, dann „Speichern und übernehmen“. Der Wechsel
wirkt sofort, die Aufnahme läuft dabei weiter.

| Design | Aussehen |
|---|---|
| **Original** | Schlicht, hell, normale Windows-Fensterleiste. |
| **Original Darkmode** | Wie Original, in dunklen, warmen Grautönen. |
| **Aozora** (青空, „blauer Himmel“) | Anime-Himmel oben, warmes Papier als „Logbuch“ in der Mitte, dunkle Instrumentenleiste unten. Eigene Titelleiste, Schriften und Animationen. |
| **Outlaw** | Wilder Westen um 1899, nachts am Lagerfeuer: Tafelberge, Kakteen und Telegrafenleitung unter dem Sternenhimmel, darauf Papiere wie Kontobuch, Telegramm und Fotografie. Eigene Titelleiste, Schriften und Animationen. |

**Aozora und Outlaw gemeinsam:**
- **Eigene Titelleiste:** Ziehen verschiebt das Fenster, Doppelklick maximiert, rechts
  Minimieren/Maximieren/Schließen. Die Fenstergröße ziehst du wie gewohnt an den Rändern.
- **Sparsam:**
  - Dauerbewegungen (Himmel, Glut) laufen mit 24 Bildern/s, unabhängig von der
    Bildwiederholrate des Monitors. Gemessen auf einem 144-Hz-Bildschirm mit offenem
    Fenster im Vordergrund: grob 10–25 % eines CPU-Kerns, je nach Fenstergröße.
  - Ist das Fenster minimiert oder länger als 4 s im Hintergrund (z. B. im Spiel), steht
    alles still (≈ 2 %).
  - Im Editor laufen Pegel und Tonmischung nur während der Wiedergabe.
- **„Animationen reduzieren“** (Einstellungen → *Darstellung*, oder die Windows-Einstellung
  „Animationseffekte“ aus): Die Szene steht still, Übergänge und Flug-Effekte entfallen (≈ 2 %).
- **Schriften** liegen unter `crates/clipfarmer-ui/ui/fonts` und sind in die Exe eingebaut.
  Es wird nichts aus dem Internet geladen. Lizenztexte liegen daneben: Unbounded, M PLUS 1,
  Martian Mono, Rye und Old Standard TT unter der SIL Open Font License, Special Elite unter
  der Apache License 2.0.

**Aozora im Einzelnen:**
- **Farben haben eine Bedeutung:** Himmelblau = Auswahl, Bernstein = Aktion/Saved,
  Koralle = Aufnahme/Löschen. Jede Tonspur hat ihre feste Farbe (Spotify Moos, Mikrofon
  Koralle, Discord Flieder, Spiel & Rest Himmel, Gesamt Bernstein), ebenso jedes Spiel.
- **Animationen:**
  - Ziehende Wolken und Lichtpunkte am Himmel.
  - Kacheln „landen“ beim Laden.
  - Der Aufnahmepunkt atmet.
  - Beim Clip-Speichern füllt sich der Knopf bis zum Ende des Nachlaufs, danach fliegt ein
    Papierflieger zur Bibliothek.
  - Beim Behalten fliegen Sterne zu „Saved“.
  - Meldungen erscheinen als kleine Kärtchen statt als Fenster.

**Outlaw im Einzelnen:**
- **Papiere statt Panels:**
  - Die Seitenleiste ist ein Kontobuch mit roter Randlinie, Punktlinien und
    Zeigehand (☛) am gewählten Eintrag.
  - Clips sind alte Fotografien: sepiagetönt, beim Darüberfahren oder Auswählen in Farbe.
  - Einstellungen sind ein Formular mit römischen Abschnittsnummern, darunter ein Holzbrett
    mit den Speicher-Knöpfen.
- **Zeichen:**
  - Ausgewählte Clips umkreist ein roter Stift.
  - Saved-Clips tragen ein rotes Wachssiegel, bearbeitete einen blauen Gummistempel und
    neue einen roten „NEU“-Stempel.
  - Die Statusleiste ist ein Telegrafenstreifen mit Schreibmaschinentasten.
- **Farben:** Messing = Aktion, Blutrot = Aufnahme/Löschen/Auswahl, Violett = Discord. Jede
  Tonspur hat ihre feste Farbe (Spotify Salbei, Mikrofon Rot, Discord Violett, Spiel & Rest
  Türkis, Gesamt Messing).
- **Animationen:**
  - Funkelnde Sterne, gelegentlich eine Sternschnuppe.
  - Aufsteigende Glut, Staub im Laternenlicht und flackerndes Feuer.
  - Kacheln werden wie Karten ausgeteilt.
- **Beim Clip-Speichern:**
  - Die Revolvertrommel im Knopf lädt während des Nachlaufs Kammer für Kammer und dreht sich.
  - Ist der Clip fertig, blitzt das Blitzpulver eines Fotografen auf, mit Rauch.
  - Die Meldung kommt als Telegramm.
- **Beim Behalten** fliegen Goldnuggets ins Kontobuch zu „Saved“, und das Siegel wird
  aufgedrückt.
- **Im Editor:**
  - Das Video sitzt in einem Messingrahmen, die Zeitleiste ist ein Filmstreifen.
  - Der Export-Fortschritt brennt als Zündschnur ab.
  - Das fertige Ergebnis kommt als Depesche mit Siegel zum Ziehen nach Discord.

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
| `ui.design` | `"original"` | Aussehen der Übersicht: `original`, `original-dark` (Original Darkmode), `aozora` oder `outlaw` |
| `ui.reduce_motion` | `false` | Animationen in den Designs Aozora und Outlaw reduzieren |
| `ui.exports_to_saved` | `true` | Exporte direkt in den Unterordner `Saved` legen |

Ändern sich nur Hotkey, Meldungen oder `ui.*`, läuft die Aufnahme beim Neuladen weiter und
der Buffer bleibt erhalten. Bei allen anderen Änderungen startet sie neu. Der Abschnitt
`[ui]` betrifft nur die Übersicht: Ein unbekannter Wert dort (z. B. ein Design einer neueren
Version) hält die Aufnahme nie an. Die Übersicht nimmt dann „Original“.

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
  src/procaudio.rs        Process Loopback, Audio-Sitzungen, Prozessbaum
  src/library.rs          Clip-Liste, ffprobe-Infos, Vorschaubilder
  src/export.rs           Zuschneiden, Spuren mischen, Discord-Zielgröße
  src/ipc.rs              Named Pipe zwischen Übersicht und Hintergrundaufnahme
  examples/               Diagnose (audio_meter, app_audio_probe, export_test, clip_once)
crates/clipfarmer-app/    Tray, globaler Hotkey, Toast/Ton, Pipe-Server (dünne Schicht)
crates/clipfarmer-ui/     Übersicht (Tauri 2): src/main.rs Befehle, src/winshell.rs Ziehen/
                          Kopieren/Papierkorb/Autostart, ui/ HTML/JS ohne Node:
                          app.js Funktion, style.css Original(-Darkmode),
                          shell.js Gemeinsames der Designs (Titelleiste, Takt,
                          Meldungen), aozora.css/.js und outlaw.css/.js die
                          Designs, fonts/ (OFL bzw. Apache-2.0)
tools/sync-test.ps1       misst den Bild-Ton-Versatz automatisch
tools/measure.ps1         misst RAM/CPU und testet den echten Hotkey
tools/package.ps1         baut das ZIP zum Weitergeben (dist\)
packaging/LIESMICH.txt    Kurzanleitung, die ins ZIP kommt
```

**Vorbereitet für später.** Phase 3 (LoL Live Client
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
- **Spiel sperrt Hotkeys** (z. B. League of Legends im Match): Der Hotkey wird dann über
  Raw Input erkannt. Im Log steht „Hotkey erkannt (Raw Input)“ statt „(RegisterHotKey)“.
  Ist die Kombination von einem anderen Programm belegt, funktioniert sie trotzdem über Raw
  Input; sie wird dann aber nicht verschluckt, das Spiel sieht die Taste also auch.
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
6. **Übersicht.** Doppelklick auf das Tray-Symbol.
   - Die Statusleiste zeigt „Aufnahme läuft“, den Buffer und die erfassten Programme.
   - Im Spiel einen Clip speichern: Er erscheint nach ~32 s mit Spielname und Vorschaubild.
   - Clip öffnen, mit I/O einen Ausschnitt wählen und „Für Discord exportieren“ (10 MB) klicken.
   - Das gelbe Feld in einen Discord-Chat ziehen. Alternativ „Kopieren“ und in Discord Strg+V.
   - Einstellungen: Hotkey neu aufnehmen und speichern. Die Statusleiste zeigt den neuen Hotkey.
   - Eine ungültige Eingabe (z. B. zwei Spuren mit gleichem Namen) wird mit Meldung abgelehnt.
   - Automatisch: `cargo run -p clipfarmer-core --example export_test --release -- <clip.mp4> <zielordner>`
     prüft Einlesen, Vorschaubild, Schnell-Schnitt und Discord-Export.
   - Entwickeln, während die eigene Übersicht offen bleibt: Ein **Debug-Build** startet mit
     `CLIPFARMER_UI_MULTI=1` eine zweite Übersicht. Mit `WEBVIEW2_USER_DATA_FOLDER` bekommt
     sie ein eigenes WebView-Profil, mit einem anderen `APPDATA` eine eigene Konfiguration.
     Release-Builds ignorieren die Variable.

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
  „Windows PowerShell“, weil eine eigene App-ID erst mit einem Installer kommt.
- **Programm-Spuren** brauchen Windows 10 2004 oder neuer. Ein Programm wird spätestens 2 s
  nach seinem ersten Ton erfasst; die Sekunden davor fehlen in seiner Spur.
- **Sonar und Co.:** siehe [Hinweis für SteelSeries Sonar](#hinweis-für-steelseries-sonar-und-ähnliche-audio-software).
  Feste Latenzen solcher Software gleicht `audio.offset_ms` aus.
- **Sehr lange Laufzeit:** Nach 20 h startet FFmpeg einmal planmäßig neu (TS-Zeitstempel
  laufen nach 26,5 h über). Das passiert nur, wenn gerade kein Clip aussteht. Ein Clip direkt
  danach beginnt erst nach dem Neustart.
- **Platzbedarf:** Der Ring-Buffer schreibt dauerhaft ≈ 1,5 MB/s auf die Platte (SSD: unkritisch,
  ≈ 130 GB pro 24 h Laufzeit). `temp_dir` lässt sich auf eine andere Platte legen.

## Lizenz

MIT. Die mitgelieferten Schriften unter `crates/clipfarmer-ui/ui/fonts` behalten ihre eigenen
Lizenzen (SIL Open Font License bzw. Apache License 2.0, Texte im selben Ordner).
