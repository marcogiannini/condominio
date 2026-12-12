; Inno Setup – installer per utente corrente (non richiede privilegi di amministratore)
#define AppName "Amministrabile"
#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif

[Setup]
AppId={{6B1E5C7A-3F52-4C0E-9A57-CONDOMINIO001}
AppName={#AppName}
AppVersion={#AppVersion}
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
PrivilegesRequired=lowest
OutputDir=..\dist
OutputBaseFilename=Amministrabile_Setup
Compression=lzma2
SolidCompression=yes
ArchitecturesInstallIn64BitMode=x64compatible
WizardStyle=modern
SetupIconFile=condominio.ico
UninstallDisplayIcon={app}\amministrabile.exe
UninstallDisplayName={#AppName}

[Languages]
Name: "italian"; MessagesFile: "compiler:Languages\Italian.isl"

[Tasks]
Name: "desktopicon"; Description: "Crea un'icona sul desktop"; Flags: unchecked

[Files]
Source: "..\target\release\amministrabile.exe"; DestDir: "{app}"; Flags: ignoreversion

[InstallDelete]
Type: files; Name: "{app}\condominio.exe"

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\amministrabile.exe"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\amministrabile.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\amministrabile.exe"; Description: "Avvia {#AppName}"; Flags: nowait postinstall skipifsilent
; I dati degli utenti (in %APPDATA%) NON vengono toccati dalla disinstallazione.
