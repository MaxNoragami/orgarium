; The Windows installer, for Inno Setup 6 or 7. dist.ps1 builds it:
;
;   iscc /DAppVersion=X.Y.Z /DStage=DIR /O<output dir> /F<output name> orgarium.iss
;
; DIR holds Orgarium.exe (the GUI build), bin\orgarium.exe (the console build)
; and LICENSE. It installs for the current user with no administrator rights,
; and adds bin to the user's PATH.

#ifndef AppVersion
  #error Pass /DAppVersion=X.Y.Z
#endif
#ifndef Stage
  #error Pass /DStage=DIR
#endif

[Setup]
AppId={{910C335D-7FDF-4956-A18E-7D201A173A91}
AppName=Orgarium
AppVersion={#AppVersion}
AppVerName=Orgarium {#AppVersion}
AppPublisher=Orgarium
AppPublisherURL=https://github.com/andyp1xe1/orgarium
DefaultDirName={autopf}\Orgarium
DefaultGroupName=Orgarium
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
ChangesEnvironment=yes
ChangesAssociations=yes
CloseApplications=yes
SetupIconFile=orgarium.ico
UninstallDisplayIcon={app}\Orgarium.exe
UninstallDisplayName=Orgarium
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes

[Tasks]
Name: desktopicon; Description: "Create a &desktop shortcut"; Flags: unchecked
Name: assoc; Description: "Open .&org files with Orgarium"

[Files]
Source: "{#Stage}\Orgarium.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Stage}\bin\orgarium.exe"; DestDir: "{app}\bin"; Flags: ignoreversion
Source: "{#Stage}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Orgarium"; Filename: "{app}\Orgarium.exe"
Name: "{autodesktop}\Orgarium"; Filename: "{app}\Orgarium.exe"; Tasks: desktopicon

[Registry]
; Orgarium in the "Open with" list for .org files, and as their default if the
; user has not picked one.
Root: HKA; Subkey: "Software\Classes\.org\OpenWithProgids"; ValueType: string; ValueName: "Orgarium.org"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assoc
Root: HKA; Subkey: "Software\Classes\.org"; ValueType: string; ValueName: ""; ValueData: "Orgarium.org"; Flags: uninsdeletevalue; Tasks: assoc
Root: HKA; Subkey: "Software\Classes\Orgarium.org"; ValueType: string; ValueName: ""; ValueData: "Org note"; Flags: uninsdeletekey; Tasks: assoc
Root: HKA; Subkey: "Software\Classes\Orgarium.org\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\Orgarium.exe,0"; Tasks: assoc
Root: HKA; Subkey: "Software\Classes\Orgarium.org\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\Orgarium.exe"" ""%1"""; Tasks: assoc
Root: HKA; Subkey: "Software\Classes\Applications\Orgarium.exe\SupportedTypes"; ValueType: string; ValueName: ".org"; ValueData: ""; Flags: uninsdeletekey

[Code]
const
  EnvKey = 'Environment';

function BinDir: String;
begin
  Result := ExpandConstant('{app}\bin');
end;

{ Where Dir sits in the ';'-separated Paths, wrapped in ';', or 0. }
function PathPos(Paths, Dir: String): Integer;
begin
  Result := Pos(';' + Uppercase(Dir) + ';', ';' + Uppercase(Paths) + ';');
end;

procedure AddToPath(Dir: String);
var
  Paths: String;
begin
  if not RegQueryStringValue(HKCU, EnvKey, 'Path', Paths) then
    Paths := '';
  if PathPos(Paths, Dir) > 0 then
    exit;
  if (Paths <> '') and (Paths[Length(Paths)] <> ';') then
    Paths := Paths + ';';
  RegWriteExpandStringValue(HKCU, EnvKey, 'Path', Paths + Dir);
end;

procedure RemoveFromPath(Dir: String);
var
  Paths: String;
  P: Integer;
begin
  if not RegQueryStringValue(HKCU, EnvKey, 'Path', Paths) then
    exit;
  P := PathPos(Paths, Dir);
  if P = 0 then
    exit;
  Paths := ';' + Paths + ';';
  Delete(Paths, P, Length(Dir) + 1);
  RegWriteExpandStringValue(HKCU, EnvKey, 'Path', Copy(Paths, 2, Length(Paths) - 2));
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
    AddToPath(BinDir);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
    RemoveFromPath(BinDir);
end;
