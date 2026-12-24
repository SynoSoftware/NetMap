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
MinVersion=10.0.22000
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
DisableProgramGroupPage=yes
OutputBaseFilename=NetMap-setup

[Messages]
; The first line says what happens. What the person can do stands apart from it.
WizardSelectDir=Choose a folder
SelectDirLabel3=Setup installs [name] for everyone who uses this PC.
SelectDirBrowseLabel=Folder:
DiskSpaceMBLabel=Disk space: [mb] MB, and about 125 MB for the city data that NetMap downloads.
BrowseDialogTitle=Browse for folder
BrowseDialogLabel=Select a folder for NetMap.
DirExistsTitle=Folder exists
DirExists=This folder already exists.%n%nInstall NetMap into it anyway?%n%n%1
InvalidPath=This is not a full path.%n%nEnter a path with a drive letter:%nC:\Program Files\NetMap%n%nOr enter a network path:%n\\server\share
InvalidDrive=Setup cannot open this drive or network folder.%n%nChoose another one.
BadDirName32=A folder name cannot contain these characters:%n%n%1
DiskSpaceWarningTitle=Not enough disk space
DiskSpaceWarning=The drive has too little free space.%n%nNeeded: %1 KB%nFree: %2 KB%n%nInstall NetMap anyway?

WizardReady=Ready to install
ReadyLabel1=Setup is ready to install [name].
ReadyLabel2a=Setup uses these settings:
ReadyLabel2b=Your preferences and city data stay as they are.%nIf NetMap is running, Setup closes it.
ReadyMemoDir=Folder:

WizardPreparing=Preparing to install
PreparingDesc=Setup is getting ready to install [name].
ApplicationsFound=These programs use files that Setup must replace:
CloseApplications=&Close the programs
DontCloseApplications=&Leave the programs open
ErrorCloseApplications=Some programs are still open.%n%nClose them, then choose Try again.

InstallingLabel=Setup is installing [name].
StatusClosingApplications=Closing programs...
StatusCreateDirs=Creating folders...
StatusRollback=Undoing the changes...

FinishedHeadingLabel=[name] is installed
FinishedLabel=Start [name] from the Start menu.%n%nThe map appears behind your desktop icons.%nIts menu opens from the icon beside the clock.
ClickFinish=

ExitSetupMessage=Exit Setup?%n%nThis version of NetMap will not be installed.%nTo install it later, run Setup again.
SetupAborted=Setup did not finish.%n%nCorrect the problem, then run Setup again.

; Setup shows this text for an older Windows and for another processor type.
WindowsVersionNotSupported=NetMap does not run on this PC.%n%nIt needs Windows 11 and an Intel or AMD processor.
AdminPrivilegesRequired=Setup needs administrator rights.%n%nSign in as an administrator, then run Setup again.
SetupFileCorrupt=The setup file is damaged.%n%nDownload it again, then run it.
SetupFileCorruptOrWrongVer=The setup file is damaged.%n%nDownload it again, then run it.

; Setup shows the file's path above these texts and the cause below them.
AbortRetryIgnoreSelectAction=Setup found a problem
RetryCancelSelectAction=Setup found a problem
ErrorReplacingExistingFile=This file could not be replaced.%nClose NetMap, then choose Try again.%n
ErrorReadingExistingDest=This file could not be read.%n
ErrorChangingAttr=This file's attributes could not be changed.%n
ErrorCreatingTemp=Setup could not create a file in this folder.%n
ErrorRenamingTemp=Setup could not rename a file in this folder.%n
ErrorReadingSource=Setup could not read its own copy of this file.%n
ErrorCopying=This file could not be copied.%n
ExistingFileReadOnly2=This file is read-only, so Setup cannot replace it.
ErrorCreatingDir=Setup could not create this folder:%n"%1"
LastErrorMessage=%1.%n%n%3%n(Error %2)
ErrorFunctionFailedWithMessage=%3 (%1, code %2)

ConfirmUninstall=Uninstall %1?%n%nIf %1 is running, it closes.%nYour preferences and city data stay on this PC.
WizardUninstalling=Uninstalling
UninstallStatusLabel=Uninstall is removing %1.
StatusUninstalling=Removing files...
UninstalledAll=%1 is uninstalled.%n%nYour preferences and city data are still in this folder:%n%%LOCALAPPDATA%%\NetMap
UninstalledMost=%1 is uninstalled, but some files are left.%n%nIf %1 is running, choose Exit in its menu.%nThen delete the folder it was installed in.
OnlyAdminCanUninstall=Uninstall needs administrator rights.%n%nSign in as an administrator, then try again.
UninstallNotFound=NetMap cannot be uninstalled.%n%nThis file is missing:%n%1
UninstallOpenError=NetMap cannot be uninstalled.%n%nThis file cannot be opened:%n%1
UninstallUnsupportedVer=NetMap cannot be uninstalled.%n%nThis file has an unknown format:%n%1
UninstallDataCorrupted=NetMap cannot be uninstalled.%n%nThis file is damaged:%n%1

[Files]
; Both entry names use one compiled application and the same adjacent assets.
; Inno owns their normal installation and uninstall removal.
Source: "{#PayloadDir}\netmap.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#PayloadDir}\netmap.scr"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#PayloadDir}\*"; DestDir: "{app}"; Excludes: "netmap.exe,netmap.scr"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\NetMap"; Filename: "{app}\netmap.exe"; WorkingDir: "{app}"

[Code]
const
  WM_COMMAND = $0111;
  IDM_EXIT = 101; { resources/ids.h }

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

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Page: TOutputMarqueeProgressWizardPage;
  Tries: Integer;
begin
  Result := '';
  if not ExitNetMap then
    Exit;
  Page := CreateOutputMarqueeProgressPage('Closing NetMap', 'This takes a few seconds.');
  Page.Show;
  try
    for Tries := 1 to 300 do begin
      if not FileInUse(ExpandConstant('{app}\netmap.exe')) then
        Break;
      Page.Animate;
      Sleep(50);
    end;
  finally
    Page.Hide;
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Tries: Integer;
begin
  if (CurUninstallStep <> usUninstall) or not ExitNetMap then
    Exit;
  for Tries := 1 to 300 do begin
    if not FileInUse(ExpandConstant('{app}\netmap.exe')) then
      Break;
    Sleep(50);
  end;
end;
