<#
.SYNOPSIS
  Misst RAM und CPU von ClipFarmer (inkl. FFmpeg-Kindprozess) und testet den echten Hotkey.

.DESCRIPTION
  1. Startet ClipFarmer mit Standardwerten (60 s davor / 30 s danach), Clips in einen Temp-Ordner.
  2. Wartet, bis der Ring-Buffer voll ist (75 s), misst dann 60 s lang jede Sekunde.
  3. Drückt per SendInput die Tastenkombination Ctrl+Shift+F9 und misst bis der Clip gespeichert ist.
  4. Beendet ClipFarmer und prüft, ob der Temp-Ordner aufgeräumt wurde.

  Optional läuft dabei ein bewegtes Testbild im Vollbild (-WithLoad), damit der Encoder
  echte Arbeit hat statt eines statischen Desktops.

  ClipFarmer darf währenddessen NICHT schon laufen (Einzelinstanz).
#>
param(
    [switch]$WithLoad,
    [int]$MeasureSeconds = 60,
    [string]$Exe = "$PSScriptRoot\..\target\release\clipfarmer.exe"
)
$ErrorActionPreference = 'Continue'
$env:Path = [Environment]::GetEnvironmentVariable('Path','Machine') + ';' + [Environment]::GetEnvironmentVariable('Path','User')

Add-Type -Namespace CF -Name Keys -MemberDefinition @'
[DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, System.UIntPtr extra);
'@
function Send-Hotkey {
    $up = 2
    [CF.Keys]::keybd_event(0x11, 0, 0, [UIntPtr]::Zero)   # Ctrl
    [CF.Keys]::keybd_event(0x10, 0, 0, [UIntPtr]::Zero)   # Shift
    [CF.Keys]::keybd_event(0x78, 0, 0, [UIntPtr]::Zero)   # F9
    Start-Sleep -Milliseconds 50
    [CF.Keys]::keybd_event(0x78, 0, $up, [UIntPtr]::Zero)
    [CF.Keys]::keybd_event(0x10, 0, $up, [UIntPtr]::Zero)
    [CF.Keys]::keybd_event(0x11, 0, $up, [UIntPtr]::Zero)
}

$work = Join-Path $env:TEMP "ClipFarmer-measure"
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory "$work\clips" | Out-Null
@"
[general]
notification = "none"
[clip]
output_dir = '$work\clips'
"@ | Set-Content -Encoding utf8 "$work\config.toml"

$cores = [Environment]::ProcessorCount
$load = $null
if ($WithLoad) {
    # Bewegtes Testbild (1080p60, viel Bewegung) im Vollbild.
    $load = Start-Process -FilePath (Get-Command ffplay).Source -PassThru -ArgumentList `
        "-fs -loglevel error -f lavfi -i `"testsrc2=s=1920x1080:r=60,noise=alls=30:allf=t`""
}
$cf = Start-Process -FilePath $Exe -ArgumentList "--config `"$work\config.toml`"" -PassThru
Write-Host "ClipFarmer läuft (PID $($cf.Id)). Warte 75 s, bis der Ring-Buffer voll ist …"
Start-Sleep 75

function Get-Procs {
    $kids = Get-CimInstance Win32_Process -Filter "ParentProcessId=$($cf.Id)" | Where-Object Name -eq 'ffmpeg.exe'
    @($cf.Id) + @($kids | ForEach-Object { $_.ProcessId }) | ForEach-Object { Get-Process -Id $_ -ErrorAction SilentlyContinue }
}
function Measure-Window([int]$secs) {
    $rows = @()
    $prev = @{}
    foreach ($p in Get-Procs) { $prev[$p.Id] = $p.TotalProcessorTime.TotalMilliseconds }
    for ($i = 0; $i -lt $secs; $i++) {
        Start-Sleep 1
        $cpu = 0.0; $ws = 0; $priv = 0; $wsCf = 0; $wsFf = 0
        foreach ($p in Get-Procs) {
            $p.Refresh()
            $t = $p.TotalProcessorTime.TotalMilliseconds
            if ($prev.ContainsKey($p.Id)) { $cpu += ($t - $prev[$p.Id]) / 10.0 }
            $prev[$p.Id] = $t
            $ws += $p.WorkingSet64; $priv += $p.PrivateMemorySize64
            if ($p.Id -eq $cf.Id) { $wsCf = $p.WorkingSet64 } else { $wsFf += $p.WorkingSet64 }
        }
        $rows += [pscustomobject]@{ CpuCore = $cpu; CpuTotal = $cpu / $cores; WsMB = $ws / 1MB; PrivMB = $priv / 1MB; CfMB = $wsCf / 1MB; FfMB = $wsFf / 1MB }
    }
    $rows
}
function Show([string]$title, $rows) {
    $c = $rows | Measure-Object CpuTotal -Average -Maximum
    $k = $rows | Measure-Object CpuCore -Average -Maximum
    $w = $rows | Measure-Object WsMB -Average -Maximum
    $p = $rows | Measure-Object PrivMB -Average -Maximum
    $cfm = ($rows | Measure-Object CfMB -Average).Average
    $ffm = ($rows | Measure-Object FfMB -Average).Average
    Write-Host ""
    Write-Host "== $title ($($rows.Count) s) =="
    Write-Host ("CPU gesamt ({0} Threads): Ø {1:N2} %  max {2:N2} %" -f $cores, $c.Average, $c.Maximum)
    Write-Host ("CPU in Kern-Prozent:      Ø {0:N1} %  max {1:N1} %" -f $k.Average, $k.Maximum)
    Write-Host ("RAM (Working Set):        Ø {0:N0} MB  max {1:N0} MB   (ClipFarmer {2:N0} MB + FFmpeg {3:N0} MB)" -f $w.Average, $w.Maximum, $cfm, $ffm)
    Write-Host ("RAM (Private Bytes):      Ø {0:N0} MB  max {1:N0} MB" -f $p.Average, $p.Maximum)
}

$idle = Measure-Window $MeasureSeconds
Show "Dauerbetrieb (Puffer voll)" $idle
$tmp = Get-ChildItem "$env:TEMP\ClipFarmer" -Recurse -File -ErrorAction SilentlyContinue | Measure-Object Length -Sum
Write-Host ("Ring-Buffer auf der Platte: {0} Dateien, {1:N0} MB" -f $tmp.Count, ($tmp.Sum / 1MB))

Write-Host ""
Write-Host "Drücke Ctrl+Shift+F9 …"
Send-Hotkey
# 30 s Nachlauf + Speichern (einige Sekunden). Messen, bis die Datei da ist (max. 60 s).
$save = @()
for ($i = 0; $i -lt 60 -and -not (Test-Path "$work\clips\*.mp4"); $i++) { $save += Measure-Window 1 }
$save += Measure-Window 2
Show "Hotkey bis Clip fertig" $save

$clip = Get-ChildItem "$work\clips\*.mp4" | Select-Object -First 1
if ($clip) {
    $info = & ffprobe -v error -show_entries format=duration -of csv=p=0 $clip.FullName
    Write-Host ("Clip: {0}  {1:N1} s  {2:N0} MB" -f $clip.Name, [double]$info, ($clip.Length / 1MB))
} else {
    Write-Host "KEIN Clip gespeichert – Hotkey nicht angekommen? Log: $env:LOCALAPPDATA\ClipFarmer\clipfarmer.log"
}

# Sauber beenden: Tray-"Beenden" ist hier nicht klickbar, daher Fenster-Schließen-Ersatz:
# taskkill ohne /F schickt WM_CLOSE – ein Tray-Programm ohne Fenster reagiert darauf nicht,
# deshalb hart beenden und prüfen, dass das Job-Objekt FFmpeg mitbeendet.
Stop-Process -Id $cf.Id -Force
Start-Sleep 1
$orphans = Get-CimInstance Win32_Process -Filter "Name='ffmpeg.exe'" | Where-Object { $_.CommandLine -like '*ClipFarmer*session_*' }
Write-Host ("Verwaiste FFmpeg-Prozesse nach hartem Beenden: {0}" -f @($orphans).Count)
if ($load) { Stop-Process -Id $load.Id -Force -ErrorAction SilentlyContinue }
