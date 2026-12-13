<#
.SYNOPSIS
  Baut ClipFarmer im Release-Modus und packt ein ZIP zum Weitergeben (z. B. als GitHub-Release).
.DESCRIPTION
  Ergebnis: dist\ClipFarmer-<Version>-windows-x64.zip mit
    clipfarmer.exe, clipfarmer-ui.exe, LIESMICH.txt, LICENSE, config.example.toml und
    THIRD-PARTY-NOTICES.txt (Lizenztexte aller eingebauten Rust-Bibliotheken und Schriften).
  FFmpeg wird nicht mitgeliefert (winget install Gyan.FFmpeg, siehe LIESMICH.txt).
.PARAMETER NoBuild
  Vorhandene Exe-Dateien aus target\release nehmen statt neu zu bauen.
.EXAMPLE
  powershell -ExecutionPolicy Bypass -File tools\package.ps1
#>
param([switch]$NoBuild)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root

$version = [regex]::Match((Get-Content "$root\Cargo.toml" -Raw), '(?m)^version\s*=\s*"([^"]+)"').Groups[1].Value
$name = "ClipFarmer-$version-windows-x64"
$dist = Join-Path $root 'dist'
$stage = Join-Path $dist $name
$zip = Join-Path $dist "$name.zip"

if (-not $NoBuild) {
  cargo build --release --workspace --locked
  if ($LASTEXITCODE -ne 0) { throw 'Release-Build fehlgeschlagen.' }
}
foreach ($exe in 'clipfarmer.exe', 'clipfarmer-ui.exe') {
  if (-not (Test-Path "$root\target\release\$exe")) { throw "target\release\$exe fehlt - erst ohne -NoBuild ausfuehren." }
}

# Nur die eigenen Ausgaben unter dist\ ersetzen.
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
if (Test-Path $zip) { Remove-Item $zip -Force }
New-Item -ItemType Directory -Force $stage | Out-Null

Copy-Item "$root\target\release\clipfarmer.exe", "$root\target\release\clipfarmer-ui.exe" $stage
Copy-Item "$root\packaging\LIESMICH.txt", "$root\LICENSE", "$root\config.example.toml" $stage

# ------------------------------------------------------------------ Lizenzen
# Alle Bibliotheken, die in den beiden Exe-Dateien landen: normale Abhaengigkeiten der
# Workspace-Crates fuer Windows x64 (ohne reine Build- und Test-Abhaengigkeiten).
$json = (cargo metadata --format-version 1 --locked --filter-platform x86_64-pc-windows-msvc) -join "`n"
if ($LASTEXITCODE -ne 0) { throw 'cargo metadata fehlgeschlagen.' }
Add-Type -AssemblyName System.Web.Extensions
$ser = New-Object System.Web.Script.Serialization.JavaScriptSerializer
$ser.MaxJsonLength = [int]::MaxValue
$meta = $ser.DeserializeObject($json)

$pkgs = @{}; foreach ($p in $meta['packages']) { $pkgs[$p['id']] = $p }
$nodes = @{}; foreach ($n in $meta['resolve']['nodes']) { $nodes[$n['id']] = $n }
$members = @{}; foreach ($id in $meta['workspace_members']) { $members[$id] = $true }

$used = @{}
$queue = New-Object System.Collections.Queue
foreach ($id in $members.Keys) { $queue.Enqueue($id) }
while ($queue.Count -gt 0) {
  $id = $queue.Dequeue()
  foreach ($d in $nodes[$id]['deps']) {
    $normal = $false
    foreach ($k in $d['dep_kinds']) { if ($null -eq $k['kind']) { $normal = $true } }
    if ($normal -and -not $used.ContainsKey($d['pkg'])) { $used[$d['pkg']] = $true; $queue.Enqueue($d['pkg']) }
  }
}

$texts = New-Object System.Collections.ArrayList     # eindeutige Lizenztexte
$textIndex = @{}                                      # Text -> Nummer
$list = New-Object System.Text.StringBuilder
$sorted = $used.Keys | Where-Object { -not $members.ContainsKey($_) } | ForEach-Object { $pkgs[$_] } | Sort-Object { $_['name'] }, { $_['version'] }
foreach ($p in $sorted) {
  $dir = Split-Path $p['manifest_path']
  $files = @(Get-ChildItem $dir -File | Where-Object { $_.Name -match '^(LICEN[CS]E|COPYING|COPYRIGHT|NOTICE)' })
  if ($p['license_file']) { $lf = Join-Path $dir $p['license_file']; if (Test-Path $lf) { $files += Get-Item $lf } }
  $refs = @()
  foreach ($f in ($files | Sort-Object FullName -Unique)) {
    $t = ([IO.File]::ReadAllText($f.FullName)).Trim() -replace "`r`n", "`n"
    if (-not $textIndex.ContainsKey($t)) { [void]$texts.Add($t); $textIndex[$t] = $texts.Count }
    $refs += "[$($textIndex[$t])]"
  }
  $lic = if ($p['license']) { $p['license'] } else { 'siehe Lizenztext' }
  $line = "{0} {1}  -  {2}" -f $p['name'], $p['version'], $lic
  if ($p['repository']) { $line += "  -  $($p['repository'])" }
  $line += if ($refs.Count) { "`n    Text: $($refs -join ', ')" } else { "`n    (kein Lizenztext im Paket enthalten; es gilt die genannte Standardlizenz)" }
  [void]$list.AppendLine($line)
}

$out = New-Object System.Text.StringBuilder
[void]$out.AppendLine("ClipFarmer $version - Lizenzen von Drittanbietern")
[void]$out.AppendLine('=' * 60)
[void]$out.AppendLine('')
[void]$out.AppendLine('ClipFarmer selbst steht unter der MIT-Lizenz (LICENSE). In die Exe-Dateien sind die')
[void]$out.AppendLine('folgenden Schriften und Rust-Bibliotheken eingebaut. Ihre Lizenztexte folgen unten.')
[void]$out.AppendLine('FFmpeg ist nicht enthalten; es wird getrennt installiert und als eigenes Programm gestartet.')
[void]$out.AppendLine('')
[void]$out.AppendLine('-' * 60)
[void]$out.AppendLine('SCHRIFTEN (Designs Aozora und Outlaw)')
[void]$out.AppendLine('-' * 60)
foreach ($f in Get-ChildItem "$root\crates\clipfarmer-ui\ui\fonts" -Filter *.txt | Sort-Object Name) {
  [void]$out.AppendLine('')
  [void]$out.AppendLine("### $($f.Name)")
  [void]$out.AppendLine('')
  [void]$out.AppendLine(([IO.File]::ReadAllText($f.FullName)).Trim())
}
[void]$out.AppendLine('')
[void]$out.AppendLine('-' * 60)
[void]$out.AppendLine("RUST-BIBLIOTHEKEN ($(@($sorted).Count))")
[void]$out.AppendLine('-' * 60)
[void]$out.AppendLine('')
[void]$out.Append($list.ToString())
[void]$out.AppendLine('')
[void]$out.AppendLine('-' * 60)
[void]$out.AppendLine('LIZENZTEXTE')
[void]$out.AppendLine('-' * 60)
for ($i = 0; $i -lt $texts.Count; $i++) {
  [void]$out.AppendLine('')
  [void]$out.AppendLine("[$($i + 1)]")
  [void]$out.AppendLine('')
  [void]$out.AppendLine($texts[$i])
}
$notice = ($out.ToString() -replace "`r`n", "`n") -replace "`n", "`r`n"
[IO.File]::WriteAllText("$stage\THIRD-PARTY-NOTICES.txt", $notice, (New-Object Text.UTF8Encoding $true))

# Textdateien mit Windows-Zeilenenden und BOM, damit jeder Editor sie richtig zeigt.
foreach ($t in 'LIESMICH.txt', 'LICENSE', 'config.example.toml') {
  $s = [IO.File]::ReadAllText("$stage\$t") -replace "`r`n", "`n" -replace "`n", "`r`n"
  [IO.File]::WriteAllText("$stage\$t", $s, (New-Object Text.UTF8Encoding $true))
}
Rename-Item "$stage\LICENSE" 'LICENSE.txt'

Compress-Archive -Path "$stage\*" -DestinationPath $zip
$hash = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower()
Write-Host ''
Write-Host "Fertig: $zip"
Write-Host ("Groesse: {0:N1} MB, {1} Bibliotheken, {2} verschiedene Lizenztexte" -f ((Get-Item $zip).Length / 1MB), @($sorted).Count, $texts.Count)
Write-Host "SHA-256: $hash"
