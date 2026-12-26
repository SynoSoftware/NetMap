; Compile through scripts/installer.ps1. Cargo is the version authority.
#ifndef AppVersion
  #error AppVersion is required; use scripts/installer.ps1.
#endif
#ifndef AppFileVersion
  #error AppFileVersion is required; use scripts/installer.ps1.
#endif
#ifndef PayloadDir
  #error PayloadDir is required; use scripts/installer.ps1.
#endif
#ifndef WhatsNewFile
  #error WhatsNewFile is required; use scripts/installer.ps1.
#endif

[Setup]
AppId={{FD9BEE48-5BB4-4EF0-BCE9-1A83362DD084}
AppName=NetMap
AppVersion={#AppVersion}
AppPublisher=SynoSoftware
VersionInfoVersion={#AppFileVersion}
; NetMap starts its own file as administrator to measure speeds. In Program
; Files, no program without administrator rights can replace that file.
DefaultDirName={autopf}\NetMap
DefaultGroupName=NetMap
PrivilegesRequired=admin
SetupArchitecture=x64
ArchitecturesAllowed=x64os
ArchitecturesInstallIn64BitMode=x64compatible
; Windows 10 version 1809.
MinVersion=10.0.17763
; The code below closes the NetMap of the person who runs Setup. This closes one
; that another person left running: it ignores a request, so it needs force.
CloseApplications=force
RestartApplications=no
UninstallDisplayName=NetMap
UninstallDisplayIcon={app}\netmap.exe
Compression=lzma2
SolidCompression=yes
SetupIconFile=..\resources\netmap.ico
WizardStyle=modern dynamic
; The logo from resources/netmap.svg on a transparent ground, for both themes.
WizardImageFile=wizard-large.png
WizardImageFileDynamicDark=wizard-large.png
WizardImageBackColorDynamicDark=window
WizardSmallImageFile=wizard-small.png
WizardSmallImageFileDynamicDark=wizard-small.png
; The pages are Inno's own, set up as in Gozler's Setup.
DisableWelcomePage=yes
DisableProgramGroupPage=yes
DisableDirPage=no
DirExistsWarning=no
; NetMap starts with Windows, when a network folder can still be out of reach.
AllowNetworkDrive=no
AllowUNCPath=no
DisableReadyPage=yes
; [Tasks] opens with the person's own choice, not with that of an earlier Setup.
UsePreviousTasks=no
; The city data that NetMap downloads.
ExtraDiskSpaceRequired=131072000
OutputBaseFilename=NetMap-setup

[Messages]
; The first line says what happens. What the person can do stands apart from it.
; The words follow the Fluent 2 writing guidelines: short, sentence case, "select"
; for every control, contractions, and a period only after a full sentence.
WizardSelectDir=Install location
SelectDirLabel3=Install [name] in this folder.
SelectDirBrowseLabel=To use another folder, select Browse.
DiskSpaceMBLabel=Needs [mb] MB of free disk space.
; Inno's own text, but this page's button is Install.
SelectTasksLabel2=Select the tasks you want Setup to perform while installing [name], then select Install.

InvalidPath=This path isn't complete.%n%nEnter one with a drive letter, such as:%nC:\Program Files\NetMap
InvalidDrive=This drive isn't available.%n%nSelect a different one.
CannotInstallToNetworkDrive=NetMap can't be installed on a network drive.%n%nSelect a folder on this PC.
CannotInstallToUNCPath=NetMap can't be installed on a network drive.%n%nSelect a folder on this PC.
BadDirName32=Folder names can't contain these characters:%n%n%1
DiskSpaceWarningTitle=Not enough disk space
DiskSpaceWarning=This drive doesn't have enough free space.%n%nNeeded: %1 KB%nFree: %2 KB%n%nInstall NetMap anyway?

ApplicationsFound=These apps use files that Setup needs to replace:
CloseApplications=&Close the apps
DontCloseApplications=&Leave the apps open
ErrorCloseApplications=Some apps are still open.%n%nClose them, then select Try again.

ExitSetupMessage=Exit Setup?%n%nThis version of NetMap won't be installed.%nTo install it later, run Setup again.
SetupAborted=Setup didn't finish.%n%nFix the problem, then run Setup again.

; Setup shows this text for an older Windows and for another processor type.
WindowsVersionNotSupported=NetMap doesn't run on this PC.%n%nIt needs Windows 10 version 1809 or later, or Windows 11, and an Intel or AMD processor.
AdminPrivilegesRequired=You need administrator rights to install NetMap.%n%nSign in as an administrator, then run Setup again.
SetupFileCorrupt=The setup file is damaged.%n%nDownload it again, then run it.
SetupFileCorruptOrWrongVer=The setup file is damaged.%n%nDownload it again, then run it.

; Setup shows the file's path above these texts and the cause below them.
AbortRetryIgnoreSelectAction=Setup found a problem
RetryCancelSelectAction=Setup found a problem
ErrorReplacingExistingFile=This file couldn't be replaced.%nClose NetMap, then select Try again.%n
ErrorReadingExistingDest=This file couldn't be read.%n
ErrorChangingAttr=This file's attributes couldn't be changed.%n
ErrorCreatingTemp=Setup couldn't create a file in this folder.%n
ErrorRenamingTemp=Setup couldn't rename a file in this folder.%n
ErrorReadingSource=Setup couldn't read its own copy of this file.%n
ErrorCopying=This file couldn't be copied.%n
ExistingFileReadOnly2=This file is read-only, so Setup can't replace it.
ErrorCreatingDir=Setup couldn't create this folder:%n"%1"
LastErrorMessage=%1.%n%n%3%n(Error %2)
ErrorFunctionFailedWithMessage=%3 (%1, code %2)

ConfirmUninstall=Uninstall %1?%n%nIf %1 is running, it closes.%nYour settings and city data stay on this PC.
UninstalledAll=%1 is uninstalled.%n%nYour settings and city data are still in this folder:%n%%LOCALAPPDATA%%\NetMap
UninstalledMost=%1 is uninstalled, but some files are left.%n%nIf %1 is running, right-click its icon on the taskbar and select Exit.%nThen delete the folder it was installed in.
OnlyAdminCanUninstall=You need administrator rights to uninstall NetMap.%n%nSign in as an administrator, then try again.
UninstallNotFound=NetMap can't be uninstalled.%n%nThis file is missing:%n%1
UninstallOpenError=NetMap can't be uninstalled.%n%nThis file can't be opened:%n%1
UninstallUnsupportedVer=NetMap can't be uninstalled.%n%nThis file has an unknown format:%n%1
UninstallDataCorrupted=NetMap can't be uninstalled.%n%nThis file is damaged:%n%1

[CustomMessages]
Desktop=Use as desktop background
Administrator=Show traffic for each connection (runs as administrator)
DesktopFailed=Your choice for the desktop background couldn't be saved.%n%nTo set it, open the NetMap menu and select Desktop background.
ClosingProgram=Closing NetMap
ClosingDescription=This takes a few seconds.
MoveFailed=NetMap couldn't be removed from its earlier folder.%n%nSelect Back, then this folder:%n%1
WhatsNew=&What's new
WhatsNewTitle=What's new
CloseNotes=Close

[Tasks]
; Two checkboxes. Each opens as the person's saved choice, which only Check can give.
Name: "desktop"; Description: "{cm:Desktop}"; Check: DesktopOn
Name: "nodesktop"; Description: "{cm:Desktop}"; Flags: unchecked; Check: not DesktopOn
Name: "administrator"; Description: "{cm:Administrator}"; Check: InProgramFiles and AdministratorOn
Name: "noadministrator"; Description: "{cm:Administrator}"; Flags: unchecked; Check: InProgramFiles and not AdministratorOn

[Files]
Source: "{#WhatsNewFile}"; DestName: "WhatsNew.rtf"; Flags: dontcopy noencryption
; Both entry names use one compiled application and the same adjacent assets.
; Inno owns their normal installation and uninstall removal.
Source: "{#PayloadDir}\netmap.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#PayloadDir}\netmap.scr"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#PayloadDir}\*"; DestDir: "{app}"; Excludes: "netmap.exe,netmap.scr"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\NetMap"; Filename: "{app}\netmap.exe"; WorkingDir: "{app}"

[Run]
; As the person who started Setup, whose settings and desktop these are.
Filename: "{app}\netmap.exe"; Description: "{cm:LaunchProgram,NetMap}"; Flags: postinstall nowait skipifsilent runasoriginaluser; BeforeInstall: GiveFront

[Code]
const
  WM_COMMAND = $0111;
  IDM_EXIT = 101; { resources/ids.h }
  HWND_TOPMOST = -1;
  HWND_NOTOPMOST = -2;
  SWP_NOSIZE = $0001;
  SWP_NOMOVE = $0002;
  SWP_NOACTIVATE = $0010;
  ASFW_ANY = $FFFFFFFF;
  KeepPlace = SWP_NOMOVE or SWP_NOSIZE or SWP_NOACTIVATE;

function SetTimer(Window: HWND; Id: NativeUInt; Interval: Cardinal; Callback: NativeInt): NativeUInt;
  external 'SetTimer@user32.dll stdcall';
function KillTimer(Window: HWND; Id: NativeUInt): BOOL;
  external 'KillTimer@user32.dll stdcall';
function AllowSetForegroundWindow(ProcessId: DWORD): BOOL;
  external 'AllowSetForegroundWindow@user32.dll stdcall';
function SetForegroundWindow(Window: HWND): BOOL;
  external 'SetForegroundWindow@user32.dll stdcall';
function SetWindowPos(Window, After: HWND; X, Y, Width, Height: Integer; Flags: Cardinal): BOOL;
  external 'SetWindowPos@user32.dll stdcall';

{ After the administrator prompt Windows can refuse to activate the wizard, which
  then opens behind other windows. Making it topmost for a moment puts it above
  them without activation. }
procedure BringWizardToFront(Window: HWND; Message: Cardinal; Id: NativeUInt; Time: DWORD);
begin
  if not WizardForm.Visible then
    Exit;
  KillTimer(0, Id);
  SetWindowPos(WizardForm.Handle, HWND_TOPMOST, 0, 0, 0, 0, KeepPlace);
  SetWindowPos(WizardForm.Handle, HWND_NOTOPMOST, 0, 0, 0, 0, KeepPlace);
  SetForegroundWindow(WizardForm.Handle);
end;

{ Lets the NetMap that the last page starts open its window in front. }
procedure GiveFront;
begin
  AllowSetForegroundWindow(ASFW_ANY);
end;

var
  Update: Boolean;
  DesktopRead, DesktopChoice: Boolean;
  WhatsNewButton: TNewButton;

{ Whether the map is the person's desktop background. }
function ReadDesktop: Boolean;
var
  Code: Integer;
begin
  Result := False;
  try
    ExtractTemporaryFile('netmap.exe');
    { Only the account that approved Setup can use this folder, and the person
      at the PC can be another one. So Users may read and run this copy. }
    Exec(ExpandConstant('{sys}\icacls.exe'),
      ExpandConstant('"{tmp}\netmap.exe" /grant *S-1-5-32-545:(RX)'), '', SW_HIDE,
      ewWaitUntilTerminated, Code);
    if ExecAsOriginalUser(ExpandConstant('{tmp}\netmap.exe'), '--read-desktop',
      ExpandConstant('{sys}'), SW_HIDE, ewWaitUntilTerminated, Code) then
      Result := Code = 10;
  except
    Log(GetExceptionMessage);
  end;
end;

{ Only an update opens with the background on, when the person has it on. }
function DesktopOn: Boolean;
begin
  if not DesktopRead then
    DesktopChoice := Update and ReadDesktop;
  DesktopRead := True;
  Result := DesktopChoice;
end;

procedure SaveDesktop;
var
  Choice: String;
  Code: Integer;
begin
  Choice := 'off';
  if WizardIsTaskSelected('desktop or nodesktop') then
    Choice := 'on';
  if not ExecAsOriginalUser(ExpandConstant('{app}\netmap.exe'), '--save-desktop ' + Choice,
    ExpandConstant('{app}'), SW_HIDE, ewWaitUntilTerminated, Code) or (Code <> 0) then
    SuppressibleMsgBox(CustomMessage('DesktopFailed'), mbError, MB_OK, IDOK);
end;

{ Where only administrators can replace netmap.exe. Elsewhere another program
  could, and would get administrator rights through the task. }
function InProgramFiles: Boolean;
begin
  Result := Pos(Lowercase(ExpandConstant('{commonpf64}\')),
    Lowercase(ExpandFileName(WizardDirValue))) = 1;
end;

{ The choice in the last Setup, and on in the first one. }
function AdministratorOn: Boolean;
begin
  Result := GetPreviousData('Administrator', 'on') = 'on';
end;

{ Whether NetMap measures as administrator. A folder that does not offer the
  choice keeps it for a later update into Program Files. }
function AdministratorChosen: Boolean;
begin
  if InProgramFiles then
    Result := WizardIsTaskSelected('administrator or noadministrator')
  else
    Result := AdministratorOn;
end;

procedure RegisterPreviousData(PreviousDataKey: Integer);
var
  Choice: String;
begin
  Choice := 'off';
  if AdministratorChosen then
    Choice := 'on';
  SetPreviousData(PreviousDataKey, 'Administrator', Choice);
end;

function RunTaskCommand(const Parameters: String): Boolean;
var
  Code: Integer;
begin
  Result := Exec(ExpandConstant('{sys}\schtasks.exe'), Parameters, '', SW_HIDE,
    ewWaitUntilTerminated, Code) and (Code = 0);
end;

procedure DeleteTask;
begin
  RunTaskCommand('/Delete /F /TN NetMap');
end;

{ Lets NetMap measure each connection as administrator without a prompt at each
  start. NetMap starts this task by its name. Without it, NetMap shows only the
  total speeds.
  Windows would not start a task on battery and would end it after three days. }
procedure CreateTask;
var
  Folder, Task, TaskFile: String;
begin
  Folder := ExpandFileName(ExpandConstant('{app}'));
  if not (InProgramFiles and AdministratorChosen) then begin
    DeleteTask;
    Exit;
  end;
  StringChangeEx(Folder, '&', '&amp;', True);
  Task :=
    '<?xml version="1.0"?>' +
    '<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">' +
    '<RegistrationInfo>' +
    '<Description>Measures the network speeds that NetMap shows.</Description>' +
    { Everyone who is signed in may start it. Only administrators change it. }
    '<SecurityDescriptor>D:P(A;;FA;;;BA)(A;;FA;;;SY)(A;;GRGX;;;IU)</SecurityDescriptor>' +
    '</RegistrationInfo>' +
    '<Principals><Principal id="Administrators">' +
    '<GroupId>S-1-5-32-544</GroupId><RunLevel>HighestAvailable</RunLevel>' +
    '</Principal></Principals>' +
    '<Settings>' +
    '<MultipleInstancesPolicy>Parallel</MultipleInstancesPolicy>' +
    '<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>' +
    '<StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>' +
    '<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>' +
    '<Priority>5</Priority>' +
    '</Settings>' +
    '<Actions Context="Administrators"><Exec>' +
    '<Command>' + Folder + '\netmap.exe</Command>' +
    '<Arguments>--collector</Arguments>' +
    '<WorkingDirectory>' + Folder + '</WorkingDirectory>' +
    '</Exec></Actions></Task>';
  TaskFile := ExpandConstant('{tmp}\task.xml');
  if not SaveStringsToUTF8FileWithoutBOM(TaskFile, [Task], False) or
    not RunTaskCommand('/Create /F /TN NetMap /XML "' + TaskFile + '"') then
    Log('NetMap will show only the total speeds until the person selects Show traffic for each connection.');
end;

procedure ShowWhatsNew(Sender: TObject);
var
  Dialog: TSetupForm;
  Notes: TRichEditViewer;
  CloseButton: TNewButton;
  Content: AnsiString;
begin
  ExtractTemporaryFile('WhatsNew.rtf');
  if not LoadStringFromFile(ExpandConstant('{tmp}\WhatsNew.rtf'), Content) then
    Exit;
  Dialog := CreateCustomForm(ScaleX(720), ScaleY(500), True, True);
  try
    Dialog.Caption := CustomMessage('WhatsNewTitle');
    Dialog.BorderStyle := bsSizeable;
    Dialog.BorderIcons := [biSystemMenu, biMaximize];
    Dialog.Constraints.MinWidth := ScaleX(360);
    Dialog.Constraints.MinHeight := ScaleY(240);
    Dialog.Position := poMainFormCenter;
    CloseButton := TNewButton.Create(Dialog);
    CloseButton.Parent := Dialog;
    CloseButton.SetBounds(Dialog.ClientWidth - ScaleX(87), Dialog.ClientHeight - ScaleY(35),
      ScaleX(75), ScaleY(23));
    CloseButton.Anchors := [akRight, akBottom];
    CloseButton.Caption := CustomMessage('CloseNotes');
    CloseButton.ModalResult := mrOk;
    CloseButton.Default := True;
    CloseButton.Cancel := True;
    Notes := TRichEditViewer.Create(Dialog);
    Notes.UseRichEdit := True;
    Notes.Parent := Dialog;
    Notes.SetBounds(ScaleX(12), ScaleY(12), Dialog.ClientWidth - ScaleX(24),
      CloseButton.Top - ScaleY(24));
    Notes.Anchors := [akLeft, akTop, akRight, akBottom];
    Notes.ReadOnly := True;
    Notes.Font.Size := 11;
    Notes.ScrollBars := ssVertical;
    Notes.RTFText := Content;
    Dialog.ActiveControl := Notes;
    Dialog.ShowModal;
  finally
    Dialog.Free;
  end;
end;

procedure InitializeWizard;
begin
  Update := WizardForm.PrevAppDir <> '';
  { Takes a moment, so it runs before the window shows and not at Next. }
  DesktopOn;
  WhatsNewButton := TNewButton.Create(WizardForm);
  WhatsNewButton.Parent := WizardForm;
  WhatsNewButton.SetBounds(ScaleX(12), WizardForm.NextButton.Top, ScaleX(92),
    WizardForm.NextButton.Height);
  WhatsNewButton.Anchors := [akLeft, akBottom];
  WhatsNewButton.Caption := CustomMessage('WhatsNew');
  WhatsNewButton.OnClick := @ShowWhatsNew;
  WhatsNewButton.Visible := False;
  { Inno shows the wizard only after this function returns. }
  if not WizardSilent then
    SetTimer(0, 0, 100, CreateCallback(@BringWizardToFront));
end;

procedure CurPageChanged(CurPageID: Integer);
begin
  WhatsNewButton.Visible := Update and
    ((CurPageID = wpSelectDir) or (CurPageID = wpSelectTasks) or (CurPageID = wpFinished));
  { Without the "ready" page, this page is the last one before the installation. }
  if CurPageID = wpSelectTasks then
    WizardForm.NextButton.Caption := SetupMessage(msgButtonInstall);
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then begin
    CreateTask;
    SaveDesktop;
  end;
end;

function FileInUse(const Name: String): Boolean;
var
  Stream: TFileStream;
begin
  Result := False;
  if FileExists(Name) then
    try
      Stream := TFileStream.Create(Name, fmOpenReadWrite);
      Stream.Free;
    except
      Result := True;
    end;
end;

{ Chooses Exit in a running NetMap. Its administrator process has no window and
  ends by itself about six seconds later, so the file can stay in use that long. }
function ExitNetMap: Boolean;
var
  Window: HWND;
begin
  Window := FindWindowByClassName('NetMap.Window');
  Result := Window <> 0;
  if Result then
    PostMessage(Window, WM_COMMAND, IDM_EXIT, 0);
end;

{ Removes the earlier copy when the person selected another folder for an update.
  Its uninstaller keeps the settings and the city data. }
function RemoveEarlierCopy: Boolean;
var
  Command: String;
  Code, Tries: Integer;
begin
  RegQueryStringValue(HKLM, ExpandConstant(
    'SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{#SetupSetting("AppId")}_is1'),
    'UninstallString', Command);
  Result := Exec(RemoveQuotes(Command), '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART', '', SW_HIDE,
    ewWaitUntilTerminated, Code) and (Code = 0);
  { It ends its work in a second process. }
  for Tries := 1 to 100 do begin
    if not FileExists(AddBackslash(WizardForm.PrevAppDir) + 'netmap.exe') then
      Exit;
    Sleep(50);
  end;
  Result := False;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Page: TOutputMarqueeProgressWizardPage;
  Earlier: String;
  Tries: Integer;
begin
  Result := '';
  Earlier := RemoveBackslashUnlessRoot(WizardForm.PrevAppDir);
  if ExitNetMap then begin
    Page := CreateOutputMarqueeProgressPage(CustomMessage('ClosingProgram'),
      CustomMessage('ClosingDescription'));
    Page.Show;
    try
      for Tries := 1 to 300 do begin
        if not FileInUse(Earlier + '\netmap.exe') then
          Break;
        Page.Animate;
        Sleep(50);
      end;
    finally
      Page.Hide;
    end;
  end;
  if Update and (CompareText(Earlier, RemoveBackslashUnlessRoot(WizardDirValue)) <> 0) and
    FileExists(Earlier + '\netmap.exe') and not RemoveEarlierCopy then
    Result := FmtMessage(CustomMessage('MoveFailed'), [Earlier]);
end;

{ Ends the start with Windows of everyone who is signed in. For the others
  Windows ignores the entry, because its program is gone. }
procedure DeleteStarts;
var
  Users: TArrayOfString;
  Explorer, Command: String;
  I: Integer;
begin
  if not RegGetSubkeyNames(HKEY_USERS, '', Users) then
    Exit;
  for I := 0 to GetArrayLength(Users) - 1 do begin
    Explorer := Users[I] + '\Software\Microsoft\Windows\CurrentVersion\';
    if RegQueryStringValue(HKEY_USERS, Explorer + 'Run', 'NetMap', Command) and
      (Pos(Lowercase(ExpandConstant('"{app}\netmap.exe"')), Lowercase(Command)) = 1) then begin
      RegDeleteValue(HKEY_USERS, Explorer + 'Run', 'NetMap');
      RegDeleteValue(HKEY_USERS, Explorer + 'Explorer\StartupApproved\Run', 'NetMap');
    end;
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Tries: Integer;
begin
  if CurUninstallStep <> usUninstall then
    Exit;
  DeleteStarts;
  DeleteTask;
  if not ExitNetMap then
    Exit;
  for Tries := 1 to 300 do begin
    if not FileInUse(ExpandConstant('{app}\netmap.exe')) then
      Break;
    Sleep(50);
  end;
end;
