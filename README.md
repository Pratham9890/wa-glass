<div align="center">

<img src="app/art/icon.png" width="84" alt="">

# WA Glass

An unofficial Windows client for WhatsApp. Keep conversations beside your work, pull two chats together, or tuck everything into the edge of the screen.

[**Download portable**](https://github.com/Pratham9890/wa-glass/releases/download/v1.0.0/WA-Glass-1.0.0-portable-windows-x64.zip) · [**Install for Windows**](https://github.com/Pratham9890/wa-glass/releases/download/v1.0.0/WA-Glass-1.0.0-Setup-x64.exe)

![Maya’s conversation open among contact bubbles in the main window](docs/media/chat.png)

</div>

## Keep a chat within reach

Choose **Move to the side of the screen**. Press **Ctrl + Alt + W** to toggle the strip. Drag a chat out to float it over another app, then snap a second conversation alongside it. Minimize to the notch and bring the chats back where you left them. Messages that arrive while tucked away stay unread.

![Two floating conversations beside the contact strip](docs/media/side.png)

Side mode stays out of the taskbar and Alt+Tab. Use the notch, shortcut or tray icon to get back in. During a call, the top notch keeps mute and hang-up within reach.

## Send a file to more than one chat

Drag a file to the edge and drop it on a contact to open a preview. Select the recipient to search all chats, add people or remove the original selection. Add a caption or another file. **Nothing goes out until you press Send.**

<details>
<summary>See the file preview and photo viewer</summary>

![Two files with a caption and two recipients](docs/media/share.png)
![A photo open next to a floating chat](docs/media/photo.png)

</details>

## Calls and Status

| Calls | Status |
| --- | --- |
| ![Recent calls and contacts](docs/media/calls.png) | ![Status updates from sample contacts](docs/media/status.png) |
| Hover over a contact for voice and video actions. Missed calls appear in red. | Browse updates, reply to a post or share your own. |

One-to-one video calls adapt to the connection. Enable HD for up to 720p the next time the camera starts. Actual quality depends on the camera, network and other device. Group calls use a separate quality policy.

<details>
<summary>See a sample video call with quality details</summary>

![Sample video call with call statistics](docs/media/video.png)

</details>

## Make it yours

- **Appearance** ? Change the chat wallpaper, text size and colors. Adjust the glass blur, brightness and shadows separately.

- **Sound** — Open Settings → What reaches you → App sounds. Preview 43 cues and set the volume or mute each one. Gaming mode can quiet interactions while allowing incoming alerts.
- **Chats** — Search messages, pin conversations, react, edit, star, schedule messages and send voice notes, polls and media.
- **Accounts and privacy** — Switch accounts, lock chats and control notification previews. Saved crash reports redact private message text.

<details>
<summary>See the glass and sound controls</summary>

![Glass controls](docs/media/glass.png)
![Individual previews, switches and volume sliders](docs/media/sounds.png)

</details>

All screenshots use sample accounts.

## Get started

Use **64-bit Windows 10 version 2004 or newer, or Windows 11**. WA Glass is an independent project, unaffiliated with WhatsApp or Meta. The binaries are unsigned, so Windows may show an unknown publisher warning.

| Edition | Start here | Where your data lives |
| --- | --- | --- |
| Portable | Extract the whole ZIP to a writable folder. Keep `portable.marker` beside `wa-glass.exe` and run the EXE. | `Data\` next to the EXE |
| Installer | Run Setup for your Windows account. Open WA Glass from Start or the optional desktop shortcut. | `%LOCALAPPDATA%\WA Glass` |
| Standalone | Run [wa-glass.exe](https://github.com/Pratham9890/wa-glass/releases/download/v1.0.0/wa-glass.exe) without a marker. | Same as the installer |

1. Open WhatsApp on your phone and go to **Linked devices → Link a device**.
2. Scan the QR code on the PC. Alternatively, choose **Use a phone number instead** on the PC and enter the displayed code on your phone.
3. To explore without linking an account, run `.\wa-glass.exe --made-up` from PowerShell in the executable’s folder.

### Updates and removal

From version 1.1.0 on, WA Glass updates itself. It looks for a newer release on GitHub when it starts and once a day, and installs it when you press **Update ready** or quit. Your chats are backed up first and come back if anything goes wrong. In **Settings → Keys and updates** you can turn this off, read what is new and go back to an older version. The check sends nothing about you or your chats.

Version 1.0.0 needs one last update by hand: quit it from the tray, then run the newer installer, or replace the portable program files while keeping your existing `Data\` folder.

To move a portable copy, move the whole folder. It needs write access and will stop if it cannot save there.

Uninstall through **Windows Settings → Apps**. Your chats and login remain on disk. To erase them, unlink the device on your phone first, then remove the corresponding data folder. Installed and standalone copies share that folder. Never share a used portable folder with another person.

[Releases](https://github.com/Pratham9890/wa-glass/releases/latest) include SHA-256 checksums. Compare the output of `Get-FileHash .\wa-glass.exe` with its matching checksum to check the download. Updates are signed, and the app refuses any that are not.

## Build or test

**Without Rust** — Open [Windows build](https://github.com/Pratham9890/wa-glass/actions/workflows/build.yml), choose a successful run and download **WA-Glass-Windows-x64** from Artifacts while signed in. Extract the archive. The [portable](https://github.com/Pratham9890/wa-glass/actions/workflows/portable.yml) and [installer](https://github.com/Pratham9890/wa-glass/actions/workflows/installer.yml) workflows package the same source.

**From source** — Install Git, [Rust stable](https://rustup.rs/) for x64 MSVC and Visual Studio Build Tools with **Desktop development with C++** and the Windows SDK. In PowerShell run

```powershell
git clone https://github.com/Pratham9890/wa-glass.git
cd wa-glass\app
cargo +stable build --locked --release --bin wa-glass
.\target\release\wa-glass.exe --made-up
```

To run the same unit tests as CI and package a portable ZIP in a new directory, use

```powershell
cargo +stable test --locked --release --workspace --exclude rust-glass --lib --bins
.\portable.ps1 -Exe target\release\wa-glass.exe -Out portable
```

See the [build guide](app/docs/setup.md), [installer notes](app/docs/installer.md) and [third-party notices](app/art/licenses.txt).
