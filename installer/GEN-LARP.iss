; GEN-LARP setup: one file that installs the launcher, the engine and the
; runtimes they need. Built by installer\build.ps1 (it stages the files in
; target\dist\GEN-LARP first). The game itself is not included: the
; launcher asks for the player's own copy.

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
; Per-user: no administrator prompt, and the install folder stays writable
; (the launcher keeps settings, caches and saves in it).
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
SetupIconFile=..\apps\launcher\assets\icon.ico
UninstallDisplayIcon={app}\GEN-LARP.exe
UninstallDisplayName={#AppName}
OutputDir=..\target\dist
OutputBaseFilename=GEN-LARP-Setup-{#AppVersion}
Compression=lzma2/max
LZMAUseSeparateProcess=yes
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.19041
LicenseFile={#Stage}\LICENSE

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "arabic"; MessagesFile: "compiler:Languages\Arabic.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Dirs]
; Settings, caches, saves and benchmarks (paths.rs: an installed copy keeps them here).
Name: "{app}\USERDATA"

; The replacement shaders belong to one engine: none of the last one's stay.
[InstallDelete]
Type: filesandordirs; Name: "{app}\shader-replace"
Type: files; Name: "{app}\dlss5\nvngx.dll_gen-larp-dlssnr.dll"

[Files]
Source: "{#Stage}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\GEN-LARP.exe"
Name: "{group}\{cm:UninstallProgram,{#AppName}}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\GEN-LARP.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\GEN-LARP.exe"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
Type: filesandordirs; Name: "{app}\logs"
Type: filesandordirs; Name: "{app}\study"
Type: files; Name: "{app}\options.ini"
Type: files; Name: "{app}\bindings.ini"
Type: files; Name: "{app}\launcher\launcher-state.json"

[Code]
// Saves, settings and the shader cache are the player's: asked before they go.
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if (CurUninstallStep = usPostUninstall) and DirExists(ExpandConstant('{app}\USERDATA')) then
    if MsgBox('Also delete your GEN-LARP saves, settings and shader cache?', mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
      DelTree(ExpandConstant('{app}\USERDATA'), True, True, True);
end;
