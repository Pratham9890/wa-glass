<div align="center">

<img src="app/art/icon.png" width="84" alt="">

# WA Glass

An unofficial Windows client for WhatsApp. Keep conversations beside your work, pull two chats together, or tuck everything into the edge of the screen.

[**Download portable**](https://github.com/Pratham9890/wa-glass/releases/download/v1.0.0/WA-Glass-1.0.0-portable-windows-x64.zip) · [**Install for Windows**](https://github.com/Pratham9890/wa-glass/releases/download/v1.0.0/WA-Glass-1.0.0-Setup-x64.exe)

[![WA Glass in use: a chat, a video call, the glass controls and two chats floating over other apps](docs/media/preview.webp)](docs/media/wa-glass.mp4)

[**Watch the full video with sound**](docs/media/wa-glass.mp4) (1:46)

</div>

## Your chats, out of the way

Press **Ctrl + Alt + W** or **Move to the side of the screen** and WA Glass becomes a strip at the edge of the screen. Drag a chat out to float it over another app, then push a second one against it and they stay together. Minimize the strip and it waits as a small notch. Messages that arrive meanwhile stay unread.

| Chats at the side | Two chats together |
| --- | --- |
| ![A chat floating beside the strip of contacts](docs/media/side.jpg) | ![Two chats side by side over a browser and an editor](docs/media/two-chats.jpg) |

## Everyday chatting

Reply, react, edit, star, pin, forward and schedule messages. Send photos, videos, files, voice messages, round videos, stickers and polls. Draw or write on a photo before it goes out.

| | |
| --- | --- |
| ![A chat while the other person types](docs/media/chat.jpg) | ![Reactions above a message](docs/media/reactions.jpg) |
| ![A photo opened from a chat](docs/media/photo.jpg) | ![Messages found by a search](docs/media/search.jpg) |

<details>
<summary>More: three chats at once, polls, stickers, photo editing and forwarding</summary>

![Three chats open in one window](docs/media/app-three-chats.jpg)
![A poll in a group](docs/media/app-poll.jpg)
![A sticker pack](docs/media/app-stickers.jpg)
![Text and lines on a photo before it is sent](docs/media/app-edit-photo.jpg)
![Three messages forwarded to two chats](docs/media/app-forward.jpg)

</details>

## Calls

Voice and video calls, one to one or in a group. The call window takes the shape of the video. Make it small and the call stays at the top of the screen, with mute and hang-up in reach.

| Video call | The same call, out of the way |
| --- | --- |
| ![A video call over a chat](docs/media/video-call.jpg) | ![The call at the top of the screen over other apps](docs/media/call-notch.jpg) |

Turn on HD for up to 720p in one-to-one calls. What you get depends on the camera, the network and the other device.

<details>
<summary>More: group calls and the list of calls</summary>

![A group call with three people](docs/media/app-group-call.jpg)
![Recent calls](docs/media/app-calls.jpg)

</details>

## Send a file to several chats

Drag a file to the edge of the screen and drop it on a contact. Add a caption, more files or more people. **Nothing goes out until you press Send.**

| Drop it on a contact | Add more people |
| --- | --- |
| ![A photo with a field for a caption](docs/media/share.jpg) | ![Choosing more chats to send to](docs/media/send-to.jpg) |

## Status, channels and groups

Watch status posts, answer them or share your own. Follow channels. Manage groups: people, permissions, invite links and requests to join.

![A status post with a field to reply](docs/media/status.jpg)

<details>
<summary>More: a channel and the page of a group</summary>

![A channel with a poll](docs/media/app-channel.jpg)
![The page of a group](docs/media/app-group-info.jpg)

</details>

## Make it yours

| Colors and wallpaper | The glass itself |
| --- | --- |
| ![Choosing a color for your messages](docs/media/colors.jpg) | ![Controls for blur, edges, brightness and shadow](docs/media/glass.jpg) |

<details>
<summary><b>A guide to the settings</b></summary>

![The settings](docs/media/settings.jpg)

**Who sees you** — Drag your picture, last seen, status and more between nobody, your contacts and everyone. The closer to you, the fewer people see it.

![Privacy settings](docs/media/app-privacy.jpg)

**What reaches you** — Push what you don't want to hear about under water. Message previews, staying in the tray and starting with Windows are here too.

![Notification settings](docs/media/app-notifications.jpg)

**App sounds** — Listen to every sound, set its volume or turn it off. Gaming mode quiets the small ones and keeps notifications.

![App sounds](docs/media/app-sounds.jpg)

**How chats look** — Color, wallpaper, text size, and whether Enter sends.

**What this PC keeps** — See how much space your chats take, delete files, and choose what is downloaded by itself. Your messages stay.

**Password** — Lock the app, or only some chats.

![The app while it is locked](docs/media/app-locked.jpg)

**Devices** — Choose and test the microphone, speaker and camera.

**Keys and updates** — All shortcuts, updates, what is new, and going back to an older version.

**Accounts** — Use several accounts and switch between them.

![Two accounts](docs/media/app-accounts.jpg)

</details>

## Shortcuts

| Keys | What they do |
| --- | --- |
| **Ctrl + Alt + W** | Show or hide the strip at the side, from any app |
| **Ctrl + D** | To the side, and back to the window |
| **Ctrl + F** | Search |
| **Ctrl + N** | New chat |
| **Ctrl + ,** | Settings |
| **Ctrl + Tab** | Next open chat |
| **Ctrl + W** | Close the chat |
| **Ctrl + V** | Paste text, pictures or files |
| **Up** | Edit your last message |
| **Left, Right** | The next photo |
| **Esc** | Go back |

All pictures and the video use sample accounts. They show the newest source, so some details differ from version 1.0.0. See [what is new](app/CHANGELOG.md).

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
cargo +stable test --locked --release --workspace --exclude rust-glass --lib --bins --test page
.\portable.ps1 -Exe target\release\wa-glass.exe -Out portable
```

See the [build guide](app/docs/setup.md), [installer notes](app/docs/installer.md) and [third-party notices](app/art/licenses.txt).
