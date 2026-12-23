; Builds Freshbos-Utilities-Windows-<version>-Setup.exe, installed for the current user without an administrator.
; windows\build.ps1 runs it. Needs Inno Setup 6.7.x.
#define AppVersion ReadIni(SourcePath + "..\Cargo.toml", "package", "version")
#if AppVersion == ""
  #error No version under [package] in ..\Cargo.toml
#endif

[Setup]
AppId={{5B0E1D0A-7C1F-4B7E-9C57-2E8A6D3F41B6}
AppName=Freshbos Utilities
AppVersion={#AppVersion}
UninstallDisplayName=Freshbos Utilities
UninstallDisplayIcon={app}\app.ico
SetupIconFile=app.ico
WizardStyle=modern
; For the current user, {autopf} is %LOCALAPPDATA%\Programs.
PrivilegesRequired=lowest
; The app that Setup opens at the end inherits this protection, and then pnpm can't follow the folder links it makes
; (error 448). It guards installers that run as administrator, and this one has only the user's own rights.
RedirectionGuard=no
DefaultDirName={autopf}\Freshbos Utilities
DisableDirPage=yes
DisableProgramGroupPage=yes
; Windows 11 on ARM runs it too. Cloudflare's tools for Windows are x64 only.
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; Windows 10 version 22H2: older ones may have a curl without the option that src/os.rs uses.
MinVersion=10.0.19045
OutputDir=..\dist
OutputBaseFilename=Freshbos-Utilities-Windows-{#AppVersion}-Setup
Compression=lzma2
SolidCompression=yes

[InstallDelete]
; An older version's tools must not mix with the new ones.
Type: filesandordirs; Name: "{app}\tools"

[Files]
Source: "..\target\x86_64-pc-windows-msvc\release\freshbos-utilities.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "app.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\tools\windows\*"; DestDir: "{app}\tools"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\Freshbos Utilities"; Filename: "{app}\freshbos-utilities.exe"; IconFilename: "{app}\app.ico"

[Run]
Filename: "{app}\freshbos-utilities.exe"; Description: "{cm:LaunchProgram,Freshbos Utilities}"; Flags: nowait postinstall skipifsilent

[Code]
var
  Relaunch: String;

// Freshbos's build tool and Cloudflare's runtime need Microsoft's Visual C++ runtime, at least as new as the
// compiler that built them (14.52 for Freshbos v0.8.25). Microsoft lets only licensed Visual Studio users pass
// it on, so a PC without it gets it from Microsoft.
const
  RuntimeUrl = 'https://aka.ms/vc14/vc_redist.x64.exe';
  RuntimeKey = 'SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\X64';
  RuntimeMinor = 52;

function HasRuntime: Boolean;
var
  Minor: Cardinal;
begin
  Result := (RegQueryDWordValue(HKLM64, RuntimeKey, 'Minor', Minor) and (Minor >= RuntimeMinor))
    or (RegQueryDWordValue(HKLM32, RuntimeKey, 'Minor', Minor) and (Minor >= RuntimeMinor));
end;

function UpdateReadyMemo(Space, NewLine, MemoUserInfoInfo, MemoDirInfo, MemoTypeInfo, MemoComponentsInfo,
  MemoGroupInfo, MemoTasksInfo: String): String;
begin
  Result := 'Freshbos Utilities will be installed for your account.';
  if not HasRuntime then
    // This box doesn't wrap lines.
    Result := Result + NewLine + NewLine + 'This PC also needs the Microsoft Visual C++ runtime.' + NewLine
      + 'Setup downloads it from Microsoft first and opens its installer,' + NewLine + 'which asks for an administrator.';
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Code: Integer;
begin
  // The app's own updater passes /RELAUNCH=1.
  if ExpandConstant('{param:RELAUNCH|0}') = '1' then
    Relaunch := ExpandConstant('{app}\freshbos-utilities.exe');
  if HasRuntime then exit;
  try
    DownloadTemporaryFile(RuntimeUrl, 'vc_redist.x64.exe', '', nil);
  except
    Result := 'Setup could not download the Microsoft Visual C++ runtime. Check the internet connection, then run Setup again.';
    exit;
  end;
  Exec(ExpandConstant('{tmp}\vc_redist.x64.exe'), '/install /norestart', '', SW_SHOW, ewWaitUntilTerminated, Code);
  if not HasRuntime then
    Result := 'Freshbos Utilities needs the Microsoft Visual C++ runtime. Run Setup again to install it.';
end;

// The app closed itself to be updated, so it opens again, also when the update failed.
procedure DeinitializeSetup;
var
  Code: Integer;
begin
  if (Relaunch <> '') and FileExists(Relaunch) then
    Exec(Relaunch, '', '', SW_SHOWNORMAL, ewNoWait, Code);
end;
