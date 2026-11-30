; ModelDesk BIM's Windows setup, built with Inno Setup 6 (free; on GitHub's
; Windows runners already). It installs for the current user, with no
; administrator rights, into %LOCALAPPDATA%\Programs\ModelDesk BIM, makes Start
; menu and desktop shortcuts, adds an entry in Settings > Apps and starts
; ModelDesk BIM at the end. No script host runs at install or uninstall: the
; earlier IExpress setup ran a hidden PowerShell script, which antivirus
; heuristics took for malware (issue #53).
;
; Built by make-setup.ps1, which passes the version, the release date, the
; folder of staged files and the output folder:
;   ISCC /DVersion=1.2.1 /DReleaseDate=2026-11-28 /DStage=... /DOut=... ModelDeskBIM.iss

#ifndef Version
  #define Version "0.0.0"
#endif
#ifndef ReleaseDate
  #define ReleaseDate "0000-00-00"
#endif
#ifndef Stage
  #error Pass /DStage=<folder of staged files>
#endif
#ifndef Out
  #define Out "."
#endif

[Setup]
; never change: it ties every version's install and uninstall together
AppId={{8E0C3B52-6D1F-4A7E-9B64-2F5A7C91D3E8}
AppName=ModelDesk BIM
AppVersion={#Version}
AppVerName=ModelDesk BIM {#Version}
AppPublisher=ModelDesk BIM (modified from CreaBIM by Regis Benoit Brice Nde Tene)
AppPublisherURL=https://github.com/Sisyphus22/ModelDesk-BIM
AppSupportURL=https://github.com/Sisyphus22/ModelDesk-BIM/issues
AppUpdatesURL=https://github.com/Sisyphus22/ModelDesk-BIM/releases
VersionInfoVersion={#Version}
VersionInfoDescription=ModelDesk BIM setup
; for the current user, in the same folder the earlier setup used
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\ModelDesk BIM
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=yes
UsePreviousAppDir=no
LicenseFile={#Stage}\LICENSE
OutputDir={#Out}
OutputBaseFilename=ModelDeskBIM-{#Version}-{#ReleaseDate}-windows-x64-setup
SetupIconFile={#Stage}\modeldesk.ico
UninstallDisplayIcon={app}\ModelDeskBIM.exe
UninstallDisplayName=ModelDesk BIM
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
; an open ModelDesk BIM is closed for the update and started again after
CloseApplications=yes
RestartApplications=no

[Files]
Source: "{#Stage}\ModelDeskBIM.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Stage}\modeldesk-cli.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Stage}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Stage}\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Stage}\NOTICE.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Stage}\objects\*"; DestDir: "{app}\objects"; Flags: ignoreversion
Source: "{#Stage}\READ ME FIRST.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Stage}\VERSION.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\ModelDesk BIM"; Filename: "{app}\ModelDeskBIM.exe"; WorkingDir: "{app}"; Comment: "ModelDesk BIM, open-source BIM modeller"
Name: "{userdesktop}\ModelDesk BIM"; Filename: "{app}\ModelDeskBIM.exe"; WorkingDir: "{app}"; Comment: "ModelDesk BIM, open-source BIM modeller"

[Run]
Filename: "{app}\ModelDeskBIM.exe"; Description: "Start ModelDesk BIM"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; the program folder only; projects saved elsewhere are never touched
Type: dirifempty; Name: "{app}"
