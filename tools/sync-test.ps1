<#
.SYNOPSIS
  Misst den Bild-Ton-Versatz von ClipFarmer automatisch.

.DESCRIPTION
  Spielt ~30 s lang ein Testvideo im Vollbild ab (dunkler Hintergrund, jede Sekunde
  blinkt ein weißes Quadrat und gleichzeitig piept es leise), lässt ClipFarmer dabei
  einen Clip aufnehmen und misst im Clip den Abstand zwischen Blitz und Piep.

  ClipFarmer darf währenddessen NICHT schon laufen (Einzelinstanz).

.PARAMETER SystemDevice
  Optional: Teil des Ausgabegeräte-Namens (z. B. "Realtek"). Dann wird eine Spur mit
  source = "system" gemessen statt der Programm-Spur "rest".

.EXAMPLE
  .\tools\sync-test.ps1
  .\tools\sync-test.ps1 -SystemDevice "G435"
#>
param(
    [string]$SystemDevice = "",
    [string]$Exe = "$PSScriptRoot\..\target\release\clipfarmer.exe"
)
# FFmpeg schreibt Statusmeldungen nach stderr; das darf kein Abbruch sein.
$ErrorActionPreference = 'Continue'
$env:Path = [Environment]::GetEnvironmentVariable('Path','Machine') + ';' + [Environment]::GetEnvironmentVariable('Path','User')
foreach ($t in 'ffmpeg','ffplay') { if (-not (Get-Command $t -ErrorAction SilentlyContinue)) { throw "$t nicht gefunden (winget install Gyan.FFmpeg)" } }
if (-not (Test-Path $Exe)) { throw "$Exe fehlt – erst 'cargo build --release' ausführen" }

$work = Join-Path $env:TEMP "ClipFarmer-synctest"
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory "$work\clips" | Out-Null

Write-Host "Erzeuge Testvideo …"
& ffmpeg -hide_banner -loglevel error -y `
    -f lavfi -i "color=c=0x202020:s=1920x1080:r=60:d=30,drawbox=x=760:y=340:w=400:h=400:c=white:t=fill:enable='lt(mod(t\,1)\,0.1)'" `
    -f lavfi -i "aevalsrc='if(lt(mod(t,1),0.1),0.3*sin(2*PI*1000*t),0)':s=48000:d=30" `
    -c:v libx264 -preset ultrafast -crf 18 -c:a aac -shortest "$work\sync.mkv"

# Ohne -SystemDevice landet der Testplayer (ffplay) in der "rest"-Spur (Process Loopback),
# mit -SystemDevice wird der komplette Ton dieses Ausgabegeräts gemessen.
$track = if ($SystemDevice) { "source = `"system`"`ndevice = `"$SystemDevice`"" } else { "source = `"rest`"" }
@"
[general]
notification = "none"
log_level = "debug"
[clip]
seconds_before = 10
seconds_after = 5
output_dir = '$work\clips'
[audio]
mix_track = false
[[audio.tracks]]
name = "Test"
$track
"@ | Set-Content -Encoding utf8 "$work\config.toml"

Write-Host "Starte ClipFarmer und Testvideo (ca. 40 s) …"
$cf = Start-Process -FilePath $Exe -ArgumentList "--config `"$work\config.toml`" --trigger-after 25 --exit-after 36" -PassThru
Start-Sleep 3
$fp = Start-Process -FilePath (Get-Command ffplay).Source -ArgumentList "-fs -autoexit -loglevel error -volume 30 `"$work\sync.mkv`"" -PassThru
$cf.WaitForExit(90000) | Out-Null
if (-not $fp.HasExited) { $fp.Kill() }

$clip = Get-ChildItem "$work\clips\*.mp4" | Select-Object -First 1
if (-not $clip) { throw "Kein Clip entstanden – siehe $env:LOCALAPPDATA\ClipFarmer\clipfarmer.log" }

# Bild: Einschaltmomente des Quadrats (Bildmitte), Ton: Beginn jedes Pieps.
# Der Bandpass um 1 kHz blendet anderen Ton (Musik, Chat) aus, der gleichzeitig läuft.
$v = & ffmpeg -hide_banner -i $clip.FullName -vf "crop=200:200:860:440,blackdetect=d=0.02:pix_th=0.5" -an -f null - 2>&1 |
    Select-String 'black_end:([\d.]+)' | ForEach-Object { [double]$_.Matches[0].Groups[1].Value }
$a = & ffmpeg -hide_banner -i $clip.FullName -af "bandpass=f=1000:width_type=h:w=60,bandpass=f=1000:width_type=h:w=60,silencedetect=n=-50dB:d=0.3" -vn -f null - 2>&1 |
    Select-String 'silence_end: ([\d.]+)' | ForEach-Object { [double]$_.Matches[0].Groups[1].Value }

$dur = [double](& ffprobe -v error -show_entries format=duration -of csv=p=0 $clip.FullName)
# Blitze am Clip-Ende sind Schnitt-Artefakte, nicht mitzählen.
$v = $v | Where-Object { $_ -lt $dur - 0.3 }
$d = foreach ($x in $v) {
    $m = $a | Sort-Object { [math]::Abs($_ - $x) } | Select-Object -First 1
    if ($null -ne $m -and [math]::Abs($m - $x) -lt 0.3) { [math]::Round(($m - $x) * 1000) }
}
if (-not $d) { throw "Keine Blitz/Piep-Paare gefunden (Ton stumm? anderes Ausgabegerät wählen: -SystemDevice)" }
$st = $d | Measure-Object -Average -Minimum -Maximum
Write-Host ""
Write-Host ("Ton minus Bild je Blitz (ms): " + ($d -join ', '))
$sorted = @($d | Sort-Object); $median = $sorted[[int][math]::Floor($sorted.Count / 2)]
Write-Host ("Median {0} ms · Mittel {1:N0} ms · min {2} ms · max {3} ms · {4} Messungen" -f $median, $st.Average, $st.Minimum, $st.Maximum, $st.Count)
Write-Host "Der Median ist maßgeblich (robust gegen Ausreißer durch anderen Ton, der gleichzeitig läuft)."
Write-Host "Positiv = Ton kommt später als das Bild. Unter ±45 ms gilt als lippensynchron."
Write-Host "(Enthält auch den Versatz des Testplayers ffplay selbst, typ. ±20 ms.)"
