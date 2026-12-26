; Installs for the current user only, so no administrator is needed.
; Build with: iscc /DVersion=1.2.3 installer.iss
[Setup]
AppId=dev.allworkdone.backlight
AppName=Backlight
AppVersion={#Version}
AppPublisher=allworkdone
AppPublisherURL=https://github.com/allworkdone/backlight
VersionInfoVersion={#Version}
DefaultDirName={localappdata}\Programs\Backlight
DisableProgramGroupPage=yes
DisableDirPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
OutputDir=target\installer
OutputBaseFilename=Backlight-{#Version}-Windows-Experimental-Setup
SetupIconFile=ui\icon.ico
UninstallDisplayIcon={app}\Backlight.exe
WizardStyle=modern
Compression=lzma2
SolidCompression=yes

[Files]
Source: "target\release\backlight.exe"; DestDir: "{app}"; DestName: "Backlight.exe"; Flags: ignoreversion
Source: "target\THIRD_PARTY.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Backlight"; Filename: "{app}\Backlight.exe"

[Registry]
; The app adds this when asked to start at sign-in.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueName: "Backlight"; ValueType: none; Flags: dontcreatekey uninsdeletevalue

[Run]
Filename: "{app}\Backlight.exe"; Description: "Open Backlight"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{app}\Backlight.exe"; Parameters: "--quit"; RunOnceId: "Quit"

[Code]
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Code: Integer;
begin
  { An older copy turns the lights off and ends, so its file can be replaced. }
  if FileExists(ExpandConstant('{app}\Backlight.exe')) then
    Exec(ExpandConstant('{app}\Backlight.exe'), '--quit', '', SW_HIDE, ewWaitUntilTerminated, Code);
  Result := '';
end;
