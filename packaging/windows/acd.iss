; Setup .exe installer (Inno Setup 6). Built by packaging/windows/build-exe.ps1.
; Same layout and options as the MSI: Start menu, optional desktop shortcut, optional taskbar pin,
; .avides file association and PATH. Defines passed with /D: Version, Source, Icon, OutDir, OutName.
[Setup]
AppId={{6b0b1f3e-4c1d-4f3a-9a52-3f0f7d1e8c22}
AppName=AVIDES
AppVersion={#Version}
AppPublisher=Benny Godwin M
AppPublisherURL=https://github.com/BennyGodwinM/AVIDES
DefaultDirName={autopf}\AVIDES
DefaultGroupName=AVIDES
UninstallDisplayIcon={app}\acd-ui.exe
SetupIconFile={#Icon}
LicenseFile={#Source}\LICENSE
OutputDir={#OutDir}
OutputBaseFilename={#OutName}
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=admin
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ChangesAssociations=yes
ChangesEnvironment=yes
CloseApplications=yes

[Tasks]
Name: "desktopicon"; Description: "Create a &desktop shortcut"; GroupDescription: "Shortcuts:"
Name: "taskbarpin"; Description: "Pin AVIDES to the &taskbar (if Windows ignores it, right-click AVIDES in the Start menu and choose Pin to taskbar)"; GroupDescription: "Shortcuts:"
Name: "fileassoc"; Description: "Open .avides project files with AVIDES"; GroupDescription: "Integration:"
Name: "addpath"; Description: "Add the acd command-line tools to PATH (open a new terminal afterwards)"; GroupDescription: "Integration:"

[Files]
Source: "{#Source}\*"; DestDir: "{app}"; Flags: recursesubdirs createallsubdirs ignoreversion
Source: "{#Icon}"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\AVIDES"; Filename: "{app}\acd-ui.exe"; WorkingDir: "{app}"; IconFilename: "{app}\acd.ico"
Name: "{group}\ACD command prompt"; Filename: "{sys}\cmd.exe"; Parameters: "/k set ""PATH={app};%PATH%"" && acd --help"
Name: "{group}\Example projects"; Filename: "{app}\examples"
Name: "{group}\Uninstall AVIDES"; Filename: "{uninstallexe}"
Name: "{commondesktop}\AVIDES"; Filename: "{app}\acd-ui.exe"; WorkingDir: "{app}"; IconFilename: "{app}\acd.ico"; Tasks: desktopicon
Name: "{userappdata}\Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar\AVIDES"; Filename: "{app}\acd-ui.exe"; WorkingDir: "{app}"; IconFilename: "{app}\acd.ico"; Tasks: taskbarpin

[Registry]
Root: HKCR; Subkey: ".avides"; ValueType: string; ValueData: "AVIDES.Project"; Flags: uninsdeletevalue; Tasks: fileassoc
Root: HKCR; Subkey: ".acdx"; ValueType: string; ValueData: "AVIDES.Project"; Flags: uninsdeletevalue; Tasks: fileassoc
Root: HKCR; Subkey: "AVIDES.Project"; ValueType: string; ValueData: "AVIDES project"; Flags: uninsdeletekey; Tasks: fileassoc
Root: HKCR; Subkey: "AVIDES.Project\DefaultIcon"; ValueType: string; ValueData: "{app}\acd.ico"; Tasks: fileassoc
Root: HKCR; Subkey: "AVIDES.Project\shell\open\command"; ValueType: string; ValueData: """{app}\acd-ui.exe"" ""%1"""; Tasks: fileassoc
Root: HKLM; Subkey: "SYSTEM\CurrentControlSet\Control\Session Manager\Environment"; ValueType: expandsz; ValueName: "Path"; ValueData: "{olddata};{app}"; Check: NeedsPath; Tasks: addpath

[Code]
function NeedsPath(): Boolean;
var P: string;
begin
  if not RegQueryStringValue(HKLM, 'SYSTEM\CurrentControlSet\Control\Session Manager\Environment', 'Path', P) then P := '';
  Result := Pos(';' + Uppercase(ExpandConstant('{app}')) + ';', ';' + Uppercase(P) + ';') = 0;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var P: string; A: string; I: Integer;
begin
  if CurUninstallStep = usPostUninstall then begin
    if RegQueryStringValue(HKLM, 'SYSTEM\CurrentControlSet\Control\Session Manager\Environment', 'Path', P) then begin
      A := ';' + ExpandConstant('{app}');
      I := Pos(Uppercase(A), Uppercase(P));
      if I > 0 then begin
        Delete(P, I, Length(A));
        RegWriteExpandStringValue(HKLM, 'SYSTEM\CurrentControlSet\Control\Session Manager\Environment', 'Path', P);
      end;
    end;
  end;
end;
