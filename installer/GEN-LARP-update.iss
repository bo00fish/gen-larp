; GEN-LARP update: a small file for players who already have GEN-LARP. It
; finds the existing install (same AppId as GEN-LARP.iss) and replaces only
; the files that changed. Saves and settings are not touched. Built by installer\build.ps1 -Update (from the staged files in
; target\dist\GEN-LARP).
;
; The launcher runs it by itself after asking the player (apps\launcher\src\update.rs):
;   GEN-LARP-Update-x.exe /SILENT /DIR="<the launcher's folder>" /RELAUNCH=1
; which updates that folder, installed there by a setup or copied by hand, and opens it again.

#define AppName "GEN-LARP"
#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif
#define Stage "..\target\dist\GEN-LARP"

[Setup]
AppId={{6E0C3B5A-9F1D-4C2A-B7E4-5A1D2F3C4B60}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher=GEN-LARP
VersionInfoVersion={#AppVersion}
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\{#AppName}
UsePreviousAppDir=yes
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=yes
CreateUninstallRegKey=no
UpdateUninstallLogAppName=no
CloseApplications=yes
SetupIconFile=..\apps\launcher\assets\icon.ico
OutputDir=..\target\dist
OutputBaseFilename=GEN-LARP-Update-{#AppVersion}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.19041

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "arabic"; MessagesFile: "compiler:Languages\Arabic.isl"

; The replacement shaders belong to one engine: none of the last one's stay.
[InstallDelete]
Type: filesandordirs; Name: "{app}\shader-replace"
Type: files; Name: "{app}\dlss5\nvngx.dll_gen-larp-dlssnr.dll"

[Files]
Source: "{#Stage}\GEN-LARP.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Stage}\gen-larp-engine.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Stage}\mfg\*"; DestDir: "{app}\mfg"; Flags: ignoreversion recursesubdirs
Source: "{#Stage}\licenses\*"; DestDir: "{app}\licenses"; Flags: ignoreversion recursesubdirs
Source: "{#Stage}\NOTICE.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Stage}\CHANGELOG.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Stage}\shader-replace\*"; DestDir: "{app}\shader-replace"; Flags: ignoreversion recursesubdirs
Source: "{#Stage}\dlss5\README.txt"; DestDir: "{app}\dlss5"; Flags: ignoreversion

[Run]
Filename: "{app}\GEN-LARP.exe"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent
Filename: "{app}\GEN-LARP.exe"; Flags: nowait; Check: Relaunch

[Code]
function InstalledDir(): String;
var
  Dir: String;
begin
  Result := '';
  if RegQueryStringValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{6E0C3B5A-9F1D-4C2A-B7E4-5A1D2F3C4B60}_is1', 'InstallLocation', Dir) then
    Result := Dir;
end;

function Relaunch(): Boolean;
begin
  Result := WizardSilent() and (ExpandConstant('{param:RELAUNCH|0}') = '1');
end;

{ The folder the launcher named, if a launcher is in it. }
function NamedDir(): Boolean;
var
  Dir: String;
begin
  Dir := ExpandConstant('{param:DIR|}');
  Result := (Dir <> '') and FileExists(AddBackslash(Dir) + 'GEN-LARP.exe');
end;

{ The launcher that started this closes itself: its file must be free. }
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Tries: Integer;
  Exe: String;
begin
  Result := '';
  Exe := ExpandConstant('{app}\GEN-LARP.exe');
  for Tries := 1 to 40 do begin
    if not FileExists(Exe) or RenameFile(Exe, Exe + '.old') then begin
      RenameFile(Exe + '.old', Exe);
      Exit;
    end;
    Sleep(250);
  end;
end;

function InitializeSetup(): Boolean;
begin
  Result := (InstalledDir() <> '') or NamedDir();
  if not Result then
    MsgBox('GEN-LARP is not installed on this PC. Download and run GEN-LARP-Setup instead; this file only updates an existing install.', mbError, MB_OK);
end;
