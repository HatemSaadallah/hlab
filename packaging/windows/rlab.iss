; Inno Setup script for the rlab Windows installer. Built by scripts/package-windows.ps1,
; which passes /DVersion=<version> and /DSourceDir=<folder with the two executables>.
#ifndef Version
  #define Version "0.0.0"
#endif

[Setup]
AppId={{4C1E6F0A-6B7D-4E2B-9A51-3D2F8B7C0E11}
AppName=rlab
AppVersion={#Version}
AppPublisher=rlab
DefaultDirName={autopf}\rlab
DefaultGroupName=rlab
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
OutputDir=..\..\dist
OutputBaseFilename=rlab-{#Version}-windows-x86_64-setup
SetupIconFile=..\..\assets\brand\rlab.ico
UninstallDisplayIcon={app}\rlab-desktop.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ChangesEnvironment=yes
LicenseFile=..\..\LICENSE

[Files]
Source: "{#SourceDir}\rlab-desktop.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\rlab.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\rlab"; Filename: "{app}\rlab-desktop.exe"
Name: "{autodesktop}\rlab"; Filename: "{app}\rlab-desktop.exe"; Tasks: desktopicon

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked

[Registry]
; Put the rlab CLI on the user's PATH so agents can call it.
Root: HKCU; Subkey: "Environment"; ValueType: expandsz; ValueName: "Path"; \
    ValueData: "{olddata};{app}"; Check: NeedsAddPath(ExpandConstant('{app}'))

[Code]
function NeedsAddPath(Dir: string): Boolean;
var
  Path: string;
begin
  if not RegQueryStringValue(HKEY_CURRENT_USER, 'Environment', 'Path', Path) then
    Path := '';
  Result := Pos(';' + Uppercase(Dir) + ';', ';' + Uppercase(Path) + ';') = 0;
end;

[Run]
Filename: "{app}\rlab-desktop.exe"; Description: "Start rlab"; Flags: nowait postinstall skipifsilent
