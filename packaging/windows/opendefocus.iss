; Inno Setup 6 script for the OpenDefocus OpenFX bundle.
; Built by `cargo xtask --package-ofx` with /DAppVersion, /DBundlePath, /O and /F.
; Installs the bundle and writes an uninstaller. By default it installs for the current user,
; without administrator rights, into the user's Common Files folder, and adds that folder to the
; user's OFX_PLUGIN_PATH so hosts find it. "Install for all users" (or /ALLUSERS) installs into
; %CommonProgramFiles%\OFX\Plugins, which hosts scan by default, and needs administrator rights.
; The plugin's update button runs this installer silently with /CURRENTUSER for per-user installs.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef BundlePath
  #define BundlePath "..\..\target\ofx\OpenDefocus.ofx.bundle"
#endif

[Setup]
AppId={{7421A0E5-1196-4E26-BF81-05C41EAF85B7}
AppName=OpenDefocus OFX Plugin
AppVersion={#AppVersion}
AppPublisher=OpenDefocus
AppPublisherURL=https://github.com/opendefocus/opendefocus
DefaultDirName={autocf}\OFX\Plugins
DisableDirPage=yes
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog commandline
ChangesEnvironment=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
Uninstallable=yes
UninstallDisplayName=OpenDefocus OFX Plugin
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Files]
Source: "{#BundlePath}\*"; DestDir: "{app}\OpenDefocus.ofx.bundle"; Flags: ignoreversion recursesubdirs createallsubdirs

[UninstallDelete]
; The plugin's update button moves the loaded library aside before a silent update.
Type: files; Name: "{app}\OpenDefocus.ofx.bundle\Contents\Win64\OpenDefocus.ofx.old"

[Code]
const
  EnvironmentKey = 'Environment';
  PluginPathName = 'OFX_PLUGIN_PATH';

{ Returns the position of Dir in the ';'-separated list Paths wrapped in separators, or 0. }
function PathPosition(Paths, Dir: string): Integer;
begin
  Result := Pos(';' + Uppercase(Dir) + ';', ';' + Uppercase(Paths) + ';');
end;

{ Appends Dir to the user's OFX_PLUGIN_PATH, keeping the entries already there. }
procedure AddPluginPath(Dir: string);
var
  Paths: string;
begin
  if not RegQueryStringValue(HKCU, EnvironmentKey, PluginPathName, Paths) then
    Paths := '';
  if PathPosition(Paths, Dir) > 0 then
    exit;
  if Paths <> '' then
    Paths := Paths + ';';
  RegWriteExpandStringValue(HKCU, EnvironmentKey, PluginPathName, Paths + Dir);
end;

{ Removes Dir from the user's OFX_PLUGIN_PATH, and the variable when nothing else is left. }
procedure RemovePluginPath(Dir: string);
var
  Paths: string;
  Position: Integer;
begin
  if not RegQueryStringValue(HKCU, EnvironmentKey, PluginPathName, Paths) then
    exit;
  Position := PathPosition(Paths, Dir);
  if Position = 0 then
    exit;
  Paths := ';' + Paths + ';';
  Delete(Paths, Position, Length(Dir) + 1);
  Paths := Copy(Paths, 2, Length(Paths) - 2);
  if Paths = '' then
    RegDeleteValue(HKCU, EnvironmentKey, PluginPathName)
  else
    RegWriteExpandStringValue(HKCU, EnvironmentKey, PluginPathName, Paths);
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if (CurStep = ssPostInstall) and not IsAdminInstallMode then
    AddPluginPath(ExpandConstant('{app}'));
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if (CurUninstallStep = usPostUninstall) and not IsAdminInstallMode then
    RemovePluginPath(ExpandConstant('{app}'));
end;
