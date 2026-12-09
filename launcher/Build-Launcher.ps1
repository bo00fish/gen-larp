# Compiles GEN-LARP.exe into ..\..\APP (beside gen-larp-engine.exe) using the built-in .NET 4.x csc.exe.
$ErrorActionPreference = 'Stop'
$launcherDir = $PSScriptRoot
$rootDir = Join-Path (Split-Path -Parent (Split-Path -Parent $launcherDir)) 'APP'
$outExe = Join-Path $rootDir 'GEN-LARP.exe'
$oldExe = Join-Path $rootDir 'GEN-LARP.old.exe'
if (Test-Path $oldExe) { Remove-Item -LiteralPath $oldExe -Force -ErrorAction SilentlyContinue }
if (Test-Path $outExe) {
    try {
        [System.IO.File]::OpenWrite($outExe).Close()
    } catch {
        Move-Item -LiteralPath $outExe -Destination $oldExe -Force
    }
}

$csc = 'C:\Windows\Microsoft.NET\Framework64\v4.0.30319\csc.exe'
if (-not (Test-Path $csc)) {
    throw "C# compiler not found at $csc"
}
$wpf = 'C:\Windows\Microsoft.NET\Framework64\v4.0.30319\WPF'
$coreDll = Join-Path $rootDir 'Microsoft.Web.WebView2.Core.dll'
$wpfDll = Join-Path $rootDir 'Microsoft.Web.WebView2.Wpf.dll'
if (-not (Test-Path $coreDll) -or -not (Test-Path $wpfDll)) {
    throw "WebView2 DLLs missing in $rootDir"
}

$args_ = @(
    '/nologo',
    '/target:winexe',
    '/platform:x64',
    '/optimize+',
    '/warnaserror-',
    "/out:$outExe",
    "/r:$wpf\PresentationCore.dll",
    "/r:$wpf\PresentationFramework.dll",
    "/r:$wpf\WindowsBase.dll",
    '/r:System.Xaml.dll',
    '/r:System.Windows.Forms.dll',
    '/r:System.Web.Extensions.dll',
    "/r:$coreDll",
    "/r:$wpfDll",
    (Join-Path $launcherDir 'ForgeDesktop.cs'),
    (Join-Path $launcherDir 'ForgeSoundtrack.cs')
)

& $csc @args_
if ($LASTEXITCODE -ne 0) {
    throw "csc.exe failed with exit code $LASTEXITCODE"
}
Write-Host "Built: $outExe"

# GEN-LARP: the launcher's pages, music and art go to APP\launcher, where GEN-LARP.exe reads them.
$webDir = Join-Path $rootDir 'launcher'
New-Item -ItemType Directory -Force $webDir | Out-Null
Get-ChildItem -LiteralPath $launcherDir | Where-Object { $_.Extension -notin '.cs', '.ps1' } |
    Copy-Item -Destination $webDir -Recurse -Force
Write-Host "Launcher files copied to: $webDir"
