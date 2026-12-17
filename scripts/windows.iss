[Setup]
AppId=app.clashlite.desktop
AppName=Clash Lite
AppVersion={#AppVersion}
DefaultDirName={localappdata}\Programs\Clash Lite
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
DisableProgramGroupPage=yes
SetupIconFile=..\assets\icon.ico
UninstallDisplayIcon={app}\clashlite.exe
Compression=lzma2
SolidCompression=yes
CloseApplications=no
RestartApplications=no
WizardStyle=modern

[Files]
Source: "{#Payload}\*"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Clash Lite"; Filename: "{app}\clashlite.exe"; WorkingDir: "{app}"

[Run]
Filename: "{app}\clashlite.exe"; WorkingDir: "{app}"; Description: "安装完成后启动 Clash Lite"; Flags: postinstall nowait skipifsilent

[Code]
var
  DesktopBox: TNewCheckBox;

procedure CurPageChanged(CurPageID: Integer);
var
  RowHeight: Integer;
begin
  if (CurPageID <> wpFinished) or WizardSilent or Assigned(DesktopBox) then Exit;
  if not WizardForm.RunList.Visible then Exit;

  { Keep the native launch action, inserting the shortcut choice just above it. }
  RowHeight := ScaleY(24);
  DesktopBox := TNewCheckBox.Create(WizardForm);
  DesktopBox.Parent := WizardForm.RunList.Parent;
  DesktopBox.SetBounds(WizardForm.RunList.Left, WizardForm.RunList.Top,
    WizardForm.RunList.Width, RowHeight);
  DesktopBox.Caption := '创建桌面快捷方式';
  DesktopBox.Checked := True;
  WizardForm.RunList.Height := WizardForm.RunList.Height - RowHeight;
  WizardForm.RunList.Top := WizardForm.RunList.Top + RowHeight;
end;

function NextButtonClick(CurPageID: Integer): Boolean;
var
  Link: String;
begin
  Result := True;
  if CurPageID <> wpFinished then Exit;
  if not Assigned(DesktopBox) then Exit;
  if not DesktopBox.Checked then Exit;
  Link := ExpandConstant('{userdesktop}\Clash Lite.lnk');
  if FileExists(Link) then Exit;
  if not FileCopy(ExpandConstant('{autoprograms}\Clash Lite.lnk'), Link, True) then
    MsgBox('无法创建桌面快捷方式，请从开始菜单打开 Clash Lite。', mbInformation, MB_OK);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Link: String;
  Shell, Shortcut: Variant;
begin
  if CurUninstallStep <> usUninstall then Exit;
  Link := ExpandConstant('{userdesktop}\Clash Lite.lnk');
  if not FileExists(Link) then Exit;
  try
    Shell := CreateOleObject('WScript.Shell');
    Shortcut := Shell.CreateShortcut(Link);
    if CompareText(Shortcut.TargetPath, ExpandConstant('{app}\clashlite.exe')) = 0 then
      DeleteFile(Link);
  except
    Log('Could not verify desktop shortcut. Leaving it in place.');
  end;
end;
