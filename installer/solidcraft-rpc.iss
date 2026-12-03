; Inno Setup script for SolidCraft RPC. Build with installer\build.ps1
#define AppName "SolidCraft RPC"
#define AppVersion "0.2.0"
#define AppExe "solidcraft-rpc.exe"

[Setup]
AppId={{93F0BD07-0C01-4D1D-9B19-C8DDD9EDB319}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher=SolidCraft RPC contributors
DefaultDirName={autopf}\{#AppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
LicenseFile=terms.txt
InfoBeforeFile=privacy.txt
OutputDir=..\dist
OutputBaseFilename=SolidCraftRPC-Setup-{#AppVersion}
SetupIconFile=..\assets\solidcraft-rpc.ico
UninstallDisplayIcon={app}\{#AppExe}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesInstallIn64BitMode=x64compatible
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "german"; MessagesFile: "compiler:Languages\German.isl"

[Tasks]
Name: "autostart"; Description: "Start {#AppName} with Windows"; GroupDescription: "Options:"

[Files]
Source: "..\target\release\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\TERMS.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\PRIVACY.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "SolidCraftRPC"; ValueData: """{app}\{#AppExe}"""; Tasks: autostart
; The app can toggle this value itself, so always remove it on uninstall.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "SolidCraftRPC"; Flags: uninsdeletevalue

[UninstallDelete]
Type: filesandordirs; Name: "{userappdata}\solidcraft-rpc"

[Run]
Filename: "{app}\{#AppExe}"; Description: "Launch {#AppName}"; Flags: nowait postinstall skipifsilent
