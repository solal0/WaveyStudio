; Wavey Studio's Windows setup (Inno Setup 6). Per user, no admin: it installs
; to %LOCALAPPDATA%\Programs\Wavey Studio, which the editor can write to, so the
; auto-updater keeps working and moves DisplayVersion along
; (crates/wavey_studio/src/updater/compat.rs, which also holds the AppId).
;
; Built by .github/release/package.sh:
;   ISCC /DVersion=<version> /DSource=<staged package folder>
;        /DOutput=<out dir> /DRepo=<repository root> Wavey Studio.iss

#ifndef Version
  #error Pass /DVersion=<version>
#endif

[Setup]
AppId={{39CCCF6D-DAD2-464F-A1AB-97143C3F610D}
AppName=Wavey Studio
AppVersion={#Version}
AppVerName=Wavey Studio {#Version}
AppPublisher=chteau
AppPublisherURL=https://rbxnative.chteau.bzh
AppSupportURL=https://github.com/chteau/rbx-native/issues
AppUpdatesURL=https://github.com/chteau/rbx-native/releases
DefaultDirName={autopf}\Wavey Studio
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir={#Output}
OutputBaseFilename=WaveyStudio-{#Version}-windows-x64-setup
SetupIconFile={#Repo}\crates\wavey_studio\windows\waveystudio.ico
UninstallDisplayIcon={app}\Wavey Studio.exe
UninstallDisplayName=Wavey Studio
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
ChangesAssociations=yes
CloseApplications=yes

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "associate"; Description: "Open .rbxl and .rbxlx places with Wavey Studio"; GroupDescription: "File types:"

[Files]
Source: "{#Source}\Wavey Studio.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Source}\waveyplayer.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Source}\*.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Source}\*.html"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Source}\CREDITS.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Source}\licenses\*"; DestDir: "{app}\licenses"; Flags: ignoreversion
; Play's network simulator. A loaded driver can't be overwritten, and these
; never change between releases.
Source: "{#Source}\WinDivert.dll"; DestDir: "{app}"; Flags: onlyifdoesntexist
Source: "{#Source}\WinDivert64.sys"; DestDir: "{app}"; Flags: onlyifdoesntexist

[Icons]
Name: "{autoprograms}\Wavey Studio"; Filename: "{app}\Wavey Studio.exe"
Name: "{autodesktop}\Wavey Studio"; Filename: "{app}\Wavey Studio.exe"; Tasks: desktopicon

[Registry]
; Lets Win+R and `start Wavey Studio` find it.
Root: HKA; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\Wavey Studio.exe"; ValueType: string; ValueName: ""; ValueData: "{app}\Wavey Studio.exe"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Wavey Studio.Place"; ValueType: string; ValueName: ""; ValueData: "Roblox place"; Flags: uninsdeletekey; Tasks: associate
Root: HKA; Subkey: "Software\Classes\Wavey Studio.Place\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: """{app}\Wavey Studio.exe"",0"; Tasks: associate
Root: HKA; Subkey: "Software\Classes\Wavey Studio.Place\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\Wavey Studio.exe"" ""%1"""; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.rbxl"; ValueType: string; ValueName: ""; ValueData: "Wavey Studio.Place"; Flags: uninsdeletevalue; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.rbxl\OpenWithProgids"; ValueType: string; ValueName: "Wavey Studio.Place"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.rbxlx"; ValueType: string; ValueName: ""; ValueData: "Wavey Studio.Place"; Flags: uninsdeletevalue; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.rbxlx\OpenWithProgids"; ValueType: string; ValueName: "Wavey Studio.Place"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate

[Run]
Filename: "{app}\Wavey Studio.exe"; Description: "{cm:LaunchProgram,Wavey Studio}"; Flags: nowait postinstall skipifsilent

; What the updater leaves between launches.
[UninstallDelete]
Type: files; Name: "{app}\Wavey Studio.old.exe"
Type: filesandordirs; Name: "{app}\.waveystudio-update-*"

[Code]
// Roblox Studio may already own .rbxl and .rbxlx. Taking them over is what
// the "associate" task asks for, but uninstalling hands them back.
const
  PreviousKey = 'Software\Wavey Studio\PreviousAssociation';

procedure CurStepChanged(CurStep: TSetupStep);
var
  Ext, Old: String;
  I: Integer;
begin
  if (CurStep <> ssInstall) or not WizardIsTaskSelected('associate') then
    Exit;
  for I := 0 to 1 do
  begin
    if I = 0 then Ext := '.rbxl' else Ext := '.rbxlx';
    if RegQueryStringValue(HKCU, 'Software\Classes\' + Ext, '', Old)
      and (Old <> '') and (Old <> 'Wavey Studio.Place') then
      RegWriteStringValue(HKCU, PreviousKey, Ext, Old);
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Ext, Old: String;
  I: Integer;
begin
  if CurUninstallStep <> usPostUninstall then
    Exit;
  for I := 0 to 1 do
  begin
    if I = 0 then Ext := '.rbxl' else Ext := '.rbxlx';
    if RegQueryStringValue(HKCU, PreviousKey, Ext, Old) then
      RegWriteStringValue(HKCU, 'Software\Classes\' + Ext, '', Old);
  end;
  RegDeleteKeyIncludingSubkeys(HKCU, 'Software\Wavey Studio');
end;
