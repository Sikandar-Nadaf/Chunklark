#define Stage "..\target\installer"

[Setup]
AppId=Chunklark.Desktop
AppName=Chunklark
AppVersion={#Version}
VersionInfoVersion={#Version}.0
VersionInfoProductVersion={#Version}.0
VersionInfoProductTextVersion={#Version}
AppPublisher=Chunklark
AppPublisherURL=https://github.com/Sikandar-Nadaf/Chunklark
DefaultDirName={localappdata}\Programs\Chunklark
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
DisableProgramGroupPage=yes
WizardStyle=modern
SetupIconFile={#Stage}\chunklark.ico
UninstallDisplayIcon={app}\chunklark.ico
OutputDir=..\target\dist
OutputBaseFilename=Chunklark-Setup-{#Version}-x64
Compression=lzma2/fast
SolidCompression=yes
RestartApplications=no
InfoAfterFile=extension.txt

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked
Name: "startup"; Description: "Start Chunklark in the background when I sign in"; Flags: unchecked

[Files]
Source: "..\target\x86_64-pc-windows-msvc\release\dashboard.exe"; DestDir: "{app}"; DestName: "Chunklark.exe"; Flags: ignoreversion
Source: "..\target\x86_64-pc-windows-msvc\release\chunklark.exe"; DestDir: "{app}"; DestName: "chunklark-host.exe"; Flags: ignoreversion
Source: "{#Stage}\chunklark.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Stage}\ffmpeg.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Stage}\FFmpeg-*.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Stage}\extension\*"; DestDir: "{app}\extension"; Flags: ignoreversion
Source: "extension.txt"; DestDir: "{app}"; Flags: ignoreversion; AfterInstall: WriteHostManifest

[Registry]
Root: HKCU; Subkey: "Software\Google\Chrome\NativeMessagingHosts\local.chunklark.installed"; ValueType: string; ValueData: "{app}\native-host.json"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Microsoft\Edge\NativeMessagingHosts\local.chunklark.installed"; ValueType: string; ValueData: "{app}\native-host.json"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueName: "Chunklark"; ValueType: string; ValueData: """{app}\Chunklark.exe"" --background"; Tasks: startup; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueName: "Chunklark"; Tasks: not startup; Flags: deletevalue

[Icons]
Name: "{userprograms}\Chunklark\Chunklark"; Filename: "{app}\Chunklark.exe"; IconFilename: "{app}\chunklark.ico"
Name: "{userprograms}\Chunklark\Browser extension"; Filename: "{app}\extension"
Name: "{userprograms}\Chunklark\Extension instructions"; Filename: "{app}\extension.txt"
Name: "{userdesktop}\Chunklark"; Filename: "{app}\Chunklark.exe"; IconFilename: "{app}\chunklark.ico"; Tasks: desktopicon

[Run]
Filename: "{app}\Chunklark.exe"; Description: "Open Chunklark"; Flags: nowait postinstall skipifsilent
Filename: "{app}\extension"; Description: "Show the browser extension folder"; Flags: shellexec postinstall nowait skipifsilent

[UninstallDelete]
Type: files; Name: "{app}\native-host.json"

[Code]
procedure WriteHostManifest;
var
  ExitCode: Integer;
begin
  if not Exec(ExpandConstant('{app}\chunklark-host.exe'), '--write-manifest',
              ExpandConstant('{app}'), SW_HIDE, ewWaitUntilTerminated, ExitCode)
     or (ExitCode <> 0) then
    RaiseException('Could not configure the Chunklark browser extension.');
end;
