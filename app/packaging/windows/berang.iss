; Berang's Windows installer, built by build-installer.ps1 with Inno Setup.
;
; It installs for the current user, so it asks for no administrator rights. The program goes to
; %LOCALAPPDATA%\Programs\Berang, and Berang keeps its settings, reading positions, and voices in
; %LOCALAPPDATA%\Berang (app/src/data.rs). The two folders are separate: an update or an uninstall replaces or
; removes the program and leaves what Berang saved.
;
; WinSparkle runs this file to update Berang, with the arguments in the appcast item (app/packaging/appcast.py).
; /LAUNCH=1 opens Berang again once the update is in.

#ifndef Version
  #error Pass the version: ISCC /DVersion=0.2.0
#endif
#ifndef Stage
  #error Pass the folder that holds berang-app.exe and WinSparkle.dll: ISCC /DStage=...
#endif

[Setup]
; Names this program to Windows, so an update replaces the install and does not add a second one. Never change it.
AppId={{6AAFA026-0410-47EE-9DDC-72034C239906}
AppName=Berang
AppVersion={#Version}
AppPublisher=Berang
AppPublisherURL=https://github.com/Mona-kecil/berang
AppSupportURL=https://github.com/Mona-kecil/berang/issues
DefaultDirName={autopf}\Berang
DisableProgramGroupPage=yes
DisableDirPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.19041
OutputBaseFilename=Berang-Setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
SetupIconFile=berang.ico
UninstallDisplayIcon={app}\berang.ico
UninstallDisplayName=Berang
CloseApplications=yes
RestartApplications=no
VersionInfoVersion={#Version}

[Files]
Source: "{#Stage}\berang-app.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Stage}\WinSparkle.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "berang.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Stage}\LICENSE.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Stage}\WinSparkle-LICENSE.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Berang"; Filename: "{app}\berang-app.exe"; Parameters: "--open"; IconFilename: "{app}\berang.ico"

[Run]
; The wizard's last page offers to open Berang. A silent install, such as an update, doesn't ask.
Filename: "{app}\berang-app.exe"; Parameters: "--open"; Description: "Open Berang"; Flags: nowait postinstall skipifsilent
; An update from WinSparkle quit Berang to install, so it opens Berang again, quietly in the tray.
Filename: "{app}\berang-app.exe"; Flags: nowait; Check: Relaunch

[UninstallRun]
; A Berang that is still running holds its files.
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM berang-app.exe"; Flags: runhidden; RunOnceId: "StopBerang"

[Code]
function Relaunch: Boolean;
begin
  Result := ExpandConstant('{param:LAUNCH|0}') = '1';
end;
