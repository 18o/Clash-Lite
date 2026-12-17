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
  DesktopBox, LaunchBox: TNewCheckBox;

function FinishOption(Row: Integer; Caption: String): TNewCheckBox;
var
  RowHeight: Integer;
begin
  RowHeight := ScaleY(24);
  Result := TNewCheckBox.Create(WizardForm);
  Result.Parent := WizardForm.RunList.Parent;
  Result.SetBounds(WizardForm.RunList.Left, WizardForm.RunList.Top + Row * RowHeight,
    WizardForm.RunList.Width, RowHeight);
  Result.Caption := Caption;
  Result.Checked := True;
end;

procedure CurPageChanged(CurPageID: Integer);
begin
  if (CurPageID <> wpFinished) or WizardSilent or Assigned(DesktopBox) then Exit;
  if not WizardForm.RunList.Visible then Exit;

  { Use identical DPI-aware controls for both rows. Inno still runs the [Run] action. }
  WizardForm.RunList.Visible := False;
  DesktopBox := FinishOption(0, '创建桌面快捷方式');
  LaunchBox := FinishOption(1, WizardForm.RunList.Items[0]);
end;

function NextButtonClick(CurPageID: Integer): Boolean;
var
  Link: String;
begin
  Result := True;
  if CurPageID <> wpFinished then Exit;
  if not Assigned(DesktopBox) then Exit;
  WizardForm.RunList.Checked[0] := LaunchBox.Checked;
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
