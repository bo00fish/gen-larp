# Builds GEN-LARP-Setup-<version>.exe: release builds of the launcher and the
# engine, staged with the runtimes they need, then compiled by Inno Setup.
#
#   powershell -ExecutionPolicy Bypass -File installer\build.ps1 [-Version 0.1.0] [-App ..\APP] [-SkipBuild]
#
# Runtime files (DLSS, FSR, Streamline, D3D12 Agility SDK, the replacement
# shaders, the launcher's music) are taken from -App, an installed GEN-LARP
# folder. Personal files and third-party extras are never staged: logs,
# study reports, saved state, the Arabic patch and the MFG Unlocker.
param(
    [string]$Version = "0.1.0",
    [string]$App = (Join-Path $PSScriptRoot "..\..\APP"),
    # Microsoft's redistributable C++ runtime, as installed in Windows.
    [string]$VcRuntime = (Join-Path $env:SystemRoot "System32"),
    [switch]$SkipBuild
)
$ErrorActionPreference = "Stop"
$root = Resolve-Path (Join-Path $PSScriptRoot "..")
$App = Resolve-Path $App
$stage = Join-Path $root "target\dist\GEN-LARP"

if (-not $SkipBuild) {
    Push-Location $root
    cargo build --release -p larp -p gen-larp-launcher
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
    Pop-Location
}

if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory -Force $stage | Out-Null

# The two programs, fresh from the build.
Copy-Item (Join-Path $root "target\release\GEN-LARP.exe") $stage
Copy-Item (Join-Path $root "target\release\gen-larp-engine.exe") $stage

# Runtimes and assets from the app folder.
# The replacement shaders belong to this very engine build.
Copy-Item (Join-Path $root "target\shader-replace") (Join-Path $stage "shader-replace") -Recurse
foreach ($dir in "dlss", "fsr", "streamline", "D3D12", "licenses", "scripts") {
    $from = Join-Path $App $dir
    if (Test-Path $from) { Copy-Item $from (Join-Path $stage $dir) -Recurse }
}
New-Item -ItemType Directory -Force (Join-Path $stage "launcher") | Out-Null
foreach ($f in @("game-files.tsv")) {
    Copy-Item (Join-Path $root "apps\launcher\assets\$f") (Join-Path $stage "launcher\$f")
}
foreach ($f in "SDL3.dll", "controls.example.ini") {
    $from = Join-Path $App $f
    if (Test-Path $from) { Copy-Item $from $stage }
}

# MFG Unlocker by dashdogy (MIT): frame generation 3x/4x, with its licence.
$mfg = Join-Path $App "mfg\MFGUnlocker.dll"
if (Test-Path $mfg) {
    New-Item -ItemType Directory -Force (Join-Path $stage "mfg") | Out-Null
    Copy-Item $mfg (Join-Path $stage "mfg\MFGUnlocker.dll")
    New-Item -ItemType Directory -Force (Join-Path $stage "licenses") | Out-Null
    Copy-Item (Join-Path $PSScriptRoot "licenses\MFG-Unlocker.txt") (Join-Path $stage "licenses\MFG-Unlocker.txt")
}

# The Microsoft C++ runtime beside the programs (app-local, as LarpCity ships it).
foreach ($f in "vcruntime140.dll", "vcruntime140_1.dll", "msvcp140.dll") {
    Copy-Item (Join-Path $VcRuntime $f) $stage
}

# DLSS 5: the README only. NVIDIA's model
# (nvngx_dlssnr.dll) and other people's add-ons are never shipped.
$dlss5 = Join-Path $stage "dlss5"
New-Item -ItemType Directory -Force $dlss5 | Out-Null
Copy-Item (Join-Path $PSScriptRoot "dlss5-README.txt") (Join-Path $dlss5 "README.txt")
$forbidden = Get-ChildItem $stage -Recurse -File | Where-Object { $_.Name -ieq "nvngx_dlssnr.dll" -or $_.Extension -ieq ".addon64" -or $_.Name -ieq "tune.txt" }
if ($forbidden) { throw "not to be shipped: $($forbidden.FullName -join ', ')" }

# GPL-3.0: the licence and the credits travel with the binaries.
Copy-Item (Join-Path $root "LICENSE") (Join-Path $stage "LICENSE")
Copy-Item (Join-Path $root "NOTICE.md") (Join-Path $stage "NOTICE.md")
Copy-Item (Join-Path $root "CHANGELOG.md") (Join-Path $stage "CHANGELOG.md")
# Archivo, the overlay's fallback typeface, is in the engine (SIL OFL 1.1).
Copy-Item (Join-Path $root "crates\larp-overlay\assets\OFL.txt") (Join-Path $stage "licenses\Archivo-OFL.txt")
# Mods the player added are not GEN-LARP's to ship, nor their licences.
$mods = Join-Path $stage "licenses\Kerosene"
if (Test-Path $mods) { Remove-Item $mods -Recurse -Force }

$iscc = @(
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe",
    "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
    "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw "Inno Setup 6 is not installed (winget install JRSoftware.InnoSetup)" }
& $iscc "/DAppVersion=$Version" (Join-Path $PSScriptRoot "GEN-LARP.iss")
if ($LASTEXITCODE -ne 0) { throw "ISCC failed" }
# The small update for players who already have GEN-LARP (changed files only).
& $iscc "/DAppVersion=$Version" (Join-Path $PSScriptRoot "GEN-LARP-update.iss")
if ($LASTEXITCODE -ne 0) { throw "ISCC (update) failed" }
Get-Item (Join-Path $root "target\dist\GEN-LARP-Update-$Version.exe") | Select-Object FullName, @{n = "MB"; e = { [math]::Round($_.Length / 1MB) } }
Get-Item (Join-Path $root "target\dist\GEN-LARP-Setup-$Version.exe") | Select-Object FullName, @{n = "MB"; e = { [math]::Round($_.Length / 1MB) } }
