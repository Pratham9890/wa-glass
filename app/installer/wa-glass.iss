; The installer of WA Glass, for Inno Setup 6.7. Made by package.ps1, see docs/installer.md.
; Everything goes to the user who runs it, so Windows never asks for an administrator.

#ifndef AppVersion
  #error Run package.ps1, it says which version this is.
#endif

; Never change this: Windows knows by it that a newer version replaces an older one.
#define AppGuid "F03FC122-0971-417A-8E29-07324DB2FF37"

[Setup]
AppId={{{#AppGuid}}
AppName=WA Glass
AppVersion={#AppVersion}
AppVerName=WA Glass {#AppVersion}
AppPublisher=WA Glass contributors
AppPublisherURL=https://github.com/Pratham9890/wa-glass
VersionInfoVersion={#AppVersion}
VersionInfoDescription=WA Glass installer
PrivilegesRequired=lowest
; Not %LOCALAPPDATA%\WA Glass: that folder holds the chats and logins.
DefaultDirName={userpf}\WA Glass
DisableDirPage=yes
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.19041
; The app holds this while it runs (`only_one` in kit/src/win.rs). It is never closed by force: it
; may be in a call or saving messages. Closing its window only hides it, so the user has to quit it.
AppMutex=glass-kit WA Glass
CloseApplications=no
SetupMutex=WA Glass installer
SetupIconFile=..\art\icon.ico
UninstallDisplayIcon={app}\wa-glass.exe
UninstallDisplayName=WA Glass
WizardStyle=modern
Compression=lzma2
SolidCompression=yes
OutputDir={#OutputDir}
OutputBaseFilename=WA-Glass-{#AppVersion}-Setup-x64

[Messages]
SetupAppRunningError=WA Glass is still running.%n%nRight-click its icon beside the clock, choose Quit, then click OK here. Or click Cancel to stop.
UninstallAppRunningError=WA Glass is still running.%n%nRight-click its icon beside the clock, choose Quit, then click OK here. Or click Cancel to stop.
ConfirmUninstall=Remove %1 from this PC?%n%nYour chats, settings and linked accounts are kept, in the folder "WA Glass" of your local app data.

[Tasks]
Name: desktopicon; Description: "Put a shortcut on the desktop"; Flags: unchecked

[Files]
Source: "{#ExeFile}"; DestDir: "{app}"; DestName: "wa-glass.exe"; Flags: ignoreversion
Source: "..\art\licenses.txt"; DestDir: "{app}\licenses"; DestName: "WA Glass and its packages.txt"; Flags: ignoreversion
Source: "{#RustNotices}"; DestDir: "{app}\licenses"; DestName: "Rust standard library.html"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\WA Glass"; Filename: "{app}\wa-glass.exe"
Name: "{userdesktop}\WA Glass"; Filename: "{app}\wa-glass.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\wa-glass.exe"; Description: "Open WA Glass"; Flags: nowait postinstall skipifsilent

[Code]
const
  Installed = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{{#AppGuid}}_is1';
  Autostart = 'Software\Microsoft\Windows\CurrentVersion\Run';
  Notifications = 'Software\Classes\AppUserModelId\WA Glass';

// An older version may not understand the database of a newer one.
function InitializeSetup: Boolean;
var
  Text: String;
  Before, Now: Int64;
begin
  Result := True;
  // The app itself goes back to this version, and has changed the database for it.
  if ExpandConstant('{param:GOBACK|0}') = '1' then
    Exit;
  if RegQueryStringValue(HKCU, Installed, 'DisplayVersion', Text) and StrToVersion(Text, Before) and
     StrToVersion('{#AppVersion}', Now) and (ComparePackedVersion(Before, Now) > 0) then
  begin
    SuppressibleMsgBox('A newer version of WA Glass (' + Text + ') is installed. This installer has {#AppVersion}, so nothing was changed.',
      mbError, MB_OK, IDOK);
    Result := False;
  end;
end;

// The marker makes a copy portable. Such a copy is never turned into an installed one.
function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  if FileExists(ExpandConstant('{app}\portable.marker')) then
    Result := 'There is a portable copy of WA Glass in ' + ExpandConstant('{app}') + '. Move it to another folder, then try again.'
  else
    Result := '';
end;

// What the app itself wrote about where it is. Its data stays.
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Order: String;
begin
  if CurUninstallStep <> usPostUninstall then
    Exit;
  // Another copy may be the one that starts with Windows.
  if RegQueryStringValue(HKCU, Autostart, 'WA Glass', Order) and
     (CompareText(Order, '"' + ExpandConstant('{app}\wa-glass.exe') + '" --hidden') = 0) then
    RegDeleteValue(HKCU, Autostart, 'WA Glass');
  // Any other copy writes this anew when it starts.
  RegDeleteKeyIncludingSubkeys(HKCU, Notifications);
end;
