# The installer

`installer/wa-glass.iss` describes it, for Inno Setup 6.7. `.github/workflows/installer.yml` builds the app, packs it, tests the
installer on a GitHub Windows runner and keeps it with its checksum as the artifact `WA-Glass-Installer-x64`. Nothing is released.

## What it does

- Installs for the user who runs it, without an administrator: the program to `%LOCALAPPDATA%\Programs\WA Glass`, a shortcut in
  the Start menu, and one on the desktop if ticked. It needs 64-bit Windows 10 version 2004 or newer.
- The app keeps its data in `%LOCALAPPDATA%\WA Glass` as before. The installer never touches it and never writes
  `portable.marker`. It refuses a folder that has one.
- A newer installer replaces the older version, an older one refuses. While the app runs, both installing and removing ask
  to quit it first: right-click the tray icon, Quit. It is not closed by force, it may be in a call.
- Uninstall (Settings, Apps) takes away the program, the shortcuts, starting with Windows if it starts this copy, and the
  app's name for notifications. Chats, settings and logins stay. To remove them too, first log out in the app or under
  Linked devices on the phone, then delete `%LOCALAPPDATA%\WA Glass`.
- Quiet: `WA-Glass-1.0.0-Setup-x64.exe /VERYSILENT /SUPPRESSMSGBOXES`. It ends with a code other than 0 if the app runs.

The terms of everything inside are in the folder `licenses` of the program. Check the download with
`Get-FileHash WA-Glass-1.0.0-Setup-x64.exe` against the `.sha256` file. That finds a broken download, but doesn't say who made it.

## Why not MSIX

| | MSIX | Inno Setup |
|---|---|---|
| Without a certificate | Only an administrator can install it, with a PowerShell command | Works, SmartScreen warns of an unknown publisher |
| Data after uninstall | New files in AppData go into a private place and are deleted with the app, unless the package asks for a restricted capability | Stays in `%LOCALAPPDATA%\WA Glass` |
| Start with Windows, notifications | Need a package manifest and other code than the `Run` key used now | Work as they are |
| Updates, clean removal | Done by Windows, updates can load only what changed | A new installer each time, removal by its own uninstaller |

MSIX becomes worth another look once there is a certificate or a place in the Microsoft Store.

## A new version

See [updates.md](updates.md) for how a release is made.

Change the version in `Cargo.toml` and in `art/exe.rc` (four places), and run `licenses.py` if packages changed. `package.ps1`
stops when they don't fit together. Never change `AppGuid` in the script: Windows would list two apps.

To sign later: sign `wa-glass.exe` before `package.ps1`, and the installer and uninstaller with `SignTool` in the script.
