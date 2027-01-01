# WA Glass: feature and page plan

Agreed on 27 December 2026. Each stage still needs its own approval before it starts.

## Release to-do list

### First — README and portable Windows build

- [ ] Write a root README explaining what WA Glass does, its unofficial status, supported Windows versions and known limitations.
- [ ] Show the main window, sidebar and floating chats in screenshots and a short demo video. Use sample accounts and check every frame for private information.
- [ ] Document how to download, extract and run `wa-glass.exe`, link a phone, update the app and uninstall it. Explain where account data lives and how to remove it separately.
- [ ] Document both build paths. Show how to download a GitHub Actions artifact without installing Rust and how to build from source locally. Verify the commands against [the setup guide](app/docs/setup.md).
- [ ] Keep all portable app data in a `Data\` folder beside `wa-glass.exe`, including account sessions, chats, media, settings, caches, temporary files and logs. Resolve the folder from the executable location. If it is unwritable, explain how to move the app to a writable folder without falling back to AppData.
- [ ] Build the portable x64 executable in GitHub Actions and test it on a clean Windows machine without Rust or developer tools. Verify that moving the entire folder and replacing only the executable preserve data. Check that the app writes no private data outside `Data\` and that the release ZIP contains no user data.
- [ ] Publish a versioned portable ZIP on GitHub Releases with license notices, a SHA-256 checksum and release notes. Link the stable download from the README.

### Next — quality and reliability

- [ ] Measure CPU, GPU and memory use while idle, minimized, in sidebar mode and during fullscreen gaming.
- [ ] Test notification grouping, replies and reconnects after sleep. Check for duplicate alerts and missed messages.
- [ ] Review the new sound effects before integration. Check volume balance, overlapping sounds and gaming mode.
- [ ] Measure video call resolution, frame rate and bitrate under different network conditions before changing quality settings.

### Much later — optional installer

- [ ] Evaluate MSIX alongside a traditional signed Windows installer after the portable release is stable. Use per-user storage appropriate to the chosen package. Test upgrades, shortcuts and uninstall behavior. Keep the portable download available.

## Decisions

- Everything with a stage number below is wanted. Everything marked Skip stays out.
- Calls: 1 to 1 voice first, then video and group calls. Screen sharing is wanted, but later and not scheduled.
- Cut: community pages, creating events, creating and running channels. Following and reading channels stays.
- Several accounts from the start.
- Testing is done with a spare number.

How to read "Library": what `whatsapp-rust` 0.9.0 offers, from its source and docs. None of it has been tried against a
real account yet.

- **Ready**: it has functions for this, we build the screen.
- **Part**: the connection part is there, we must add something large ourselves.
- **Gap**: no ready function found.

"Verdict": **1** to **6** is the stage, **Later** is wanted but not scheduled, **Skip** is left out.

## Pages

| # | Page | What is on it |
|---|---|---|
| 1 | Link device | QR code, phone number code, syncing progress, logged out, connection lost |
| 2 | Chats | Chat list, search, filters (All, Unread, Favorites, Groups), archived, locked |
| 3 | Conversation | Messages, message box, reply bar, attachment menu, emoji and sticker panel, search in chat |
| 4 | New chat | Contacts, phone number, username, message yourself, new group |
| 5 | Contact info | Photo, about, media, links, documents, starred, mute, disappearing, block, report |
| 6 | Group info | Members, admins, tags, permissions, invite link, join requests, leave |
| 7 | New group | Pick members, name, photo, permissions |
| 8 | Media viewer | Photos, videos, documents, next and previous, save, forward |
| 9 | Media editor | Crop, draw, text, caption, HD, view once |
| 10 | Starred messages | From all chats |
| 11 | Updates: status | A page of its own: everybody is a drop with their picture (option B), a click opens it as a pool, up to three side by side (option A), the others in a row below. Scrolls when there are a lot |
| 12 | Updates: channels | Followed channels, channel feed, channel info, find by link |
| 13 | Calls | A pool at the right with every call, its kind as a small icon, missed in red. Call and video call grow out of the drop the mouse is at (option A with the buttons of B). New call, call link |
| 14 | Active call | Ringing, voice, video, group grid, waiting room, small floating window |
| 15 | Accounts | Switch, add, log out, unread count of each |
| 16 | Settings | See "Settings pages" |

Main tabs: **Chats, Updates, Calls**, in a small bar at the bottom left. Settings sits behind the gear.
Pages 5, 6, 7, 9, 10 and 15 open as panels above a tab, not as tabs.

## Design: Pools

Chosen on 27 December 2026. Moving prototype: `concepts/motion.html`. All 16 pages: `concepts/index.html`, concept Pools.
Where this section and the page table differ, this section counts: there is no chat list, chats are drops.

- **Drops:** each person is a drop, larger when you talked recently, lit in their own colour when unread. Groups are drops run
  together. Older chats are reached through search.
- **Pools:** a clicked or dragged drop spreads into a conversation, its drop stays on top as the handle. Up to three side by
  side, the one being written in is the widest. A fourth sends the oldest back to its drop.
- **Full screen for one chat:** button on every chat, or double-click its name. The other people stay in a small row on top
  and can be switched to. The same button or Esc restores the arrangement from before.
- **Photos (Lift):** the picture rises out of its message and floats above everything. The chats stay where they are, dimmed.
  Same in full screen. A click on the photo makes it fill the window, closing it drops it back into its message. In side mode
  it opens beside its chat, because there is no window to dim.
- **Messages (Liquid, chosen on 28 December 2026):** what one person writes in a row runs together. Yours are milk, or the
  colour of the chat, theirs clear with a lit rim. Reactions grow out of the message. A bead beside your last one tells how far
  it has come: apart when sent, touching when delivered, back inside once read; the word stays beside the time. Typing is
  three beads that part and join and become the message. Switches and sliders are made of the same liquid.
  Voice messages and photos sent together may follow.
- **Side mode (stage 2, approved):** the window drains into a notch in the screen edge (flat in front, curved at its ends), with
  the unread count. Clicking it opens a panel of drops on that side. The button can be dragged to either edge. Chats float
  over other apps, push each other aside, and tuck into an edge as half a drop when dragged there.
- **Motion (Medium bounce):** everything runs on springs, can be interrupted at any moment, and nearby glass merges. The
  values are in `concepts/motion.js`. With Windows' animation setting off, things jump straight to their place.
- **Water (Pull):** opening a chat sucks the water towards its drop, then it swings back and settles.

- **Animations (chosen on 27 December 2026):** moving examples in `concepts/animations.html`. Everything starts in the frame
  after the click, grows out of what was clicked and goes back into it. Closing is faster than opening.
  - Built into the test: closing chats and photos, sending, arriving messages, typing, reply, search, messages in closed
    chats.
  - A message in a closed chat (A): the drop swells once, lights up and slowly comes forward. Nothing moves while the mouse is
    near a drop.
  - Chats to Updates (A): the same drops flow into the new page's arrangement.
  - Panels, the search field, the call window and the Undo bar are sheets of glass of their own. They never run together with
    drops, and the people behind a panel move aside.

How side mode works: the window covers the whole desktop. Everything is drawn on the live picture of the desktop, and
`place.wgsl` cuts out what does not differ from it. `float.rs` gives the mouse only the parts with glass.

## Features

### Messages

| Feature | Library | Verdict |
|---|---|---|
| Text, formatting, emoji, links | Ready | 1 |
| Reply, reply privately, forward, copy | Ready | 1 |
| Sent, delivered and read ticks, typing, online | Ready | 1 |
| Edit, delete for everyone, delete for me | Ready | 2 |
| Reactions | Ready | 2 |
| Star, pin in chat, keep | Ready | 2 |
| Mentions, @all | Part: we build the picker | 2 |
| Link previews when sending | Part: we fetch the page | 3 |
| Disappearing messages | Ready | 2 |
| Polls and quizzes | Ready | 3 |
| Scheduled messages (text, photo, video) | Ready, may be off for an account | 3 |
| Events: show ones we receive | Ready | 3, details only |
| Events: create and answer | Ready | Skip |
| Translate messages | Gap: needs its own service | Skip |

### Media and files

| Feature | Library | Verdict |
|---|---|---|
| Photos: view, send, albums | Ready, we decode and show | 2 |
| Documents: send, open, save | Ready | 2 |
| Voice messages: play, record, speed, waveform | Part: we do microphone, playback and coding | 3 |
| Video: view and send | Part: we do playback, using Windows' own decoder | 3 |
| Stickers: view, send, recent, packs | Part: we draw animated ones. Marking favorites is a gap | 3 |
| GIFs: view | Same as video | 3 |
| GIFs: search | Gap: needs an outside GIF service | Skip |
| Contacts and fixed location: view and send | Part: built as raw messages, map opens in the browser | 3 |
| Photo editor: crop, draw, text | Ours alone | 5 |
| Video messages (round, 60 s) | Part: viewing comes with video, recording needs the camera | View 3, record 5 |
| View once: send | Part | 3 |
| View once: open | WhatsApp allows it only on the phone | Skip, show "Open on your phone" |
| Make own stickers, avatars, AI pictures | Gap | Skip |
| Voice message transcripts | Gap: needs a speech model | Skip |
| Annotate PDFs | Ours alone, very large | Skip, open in the PDF app |

### Chats and contacts

| Feature | Library | Verdict |
|---|---|---|
| Chat list, unread counts, drafts | We store these | 1 |
| History from the phone, load older | Ready | 1 |
| Search in all chats and in one | We build it on our database | 2 |
| Archive, pin, mute, mark unread, clear, delete | Ready | 2 |
| Favorites filter | Part: reads the phone's list, changing it is a gap | 2, read only |
| Lock chat with hidden folder | Ready, the lock on this PC is ours | 4 |
| Chat themes and wallpaper | Ready for themes, the wallpaper is ours | 5 |
| Contacts: add, rename, remove | Ready | 3 |
| Find by phone number or username | Ready | 2 |
| Block, report | Ready | 2 |
| Security code check | Ready | 4 |

### Groups

| Feature | Library | Verdict |
|---|---|---|
| Group chats | Ready | 1 |
| Create, name, photo, description, leave | Ready | 4 |
| Add, remove, make admin | Ready | 4 |
| Permissions, join approval, invite links | Ready | 4 |
| Member tags, share recent history | Ready | 4 |
| Community pages and management | Ready | Skip. Their groups show up as normal groups |

### Status and channels

| Feature | Library | Verdict |
|---|---|---|
| View, reply to and mute status | Ready | 4 |
| Post text, photo, video status | Ready | 4 |
| Who can see my status | Part | 4 |
| Music, layouts, question stickers on status | Gap | Skip |
| Follow, read, react, vote in channels | Ready | 4 |
| Create and run a channel | Ready | Skip |
| Channel search | Not checked. Opening by link is ready | Decide later |
| Channel statistics | Follower lists only | Skip |

### Calls

The library handles ringing, encryption and transport. Microphone, speakers, camera, video coding and screen capture
are ours. Its docs say that not every kind of call is proven against real phones.

| Feature | Library | Verdict |
|---|---|---|
| Incoming call: notification, reject | Ready | 2 |
| Call history | Ready | 4 |
| 1 to 1 voice | Part | 6a |
| 1 to 1 video | Part: camera and H.264 | 6b |
| Group voice and video, up to 32 | Part: many videos at once | 6c |
| Screen sharing | Part: capture and H.264 | Later |
| Call links, waiting room, raise hand, reactions | Ready | 6c |
| Scheduled calls | Part, through events | Skip, events are cut |
| Moving a call between devices, noise removal, backgrounds, filters | Gap | Skip |

### Things only this app or Windows does

| Feature | Verdict |
|---|---|
| Windows notifications, unread badge, tray, start with Windows | 2 |
| Glass look (dark only, no light mode), text size | 1 |
| Keyboard shortcuts, the same as official Windows ones | 2 |
| Drop files, paste pictures | 2 |
| App lock | 4 |
| Several accounts, all connected at once | 1 |

## Settings pages

| Page | Content | Verdict |
|---|---|---|
| Profile | Name, about, photo | 4 |
| Account | Number, username (show only), log out of this PC | 1 log out, 4 rest |
| Privacy | Last seen, online, photo, about, status, groups, read receipts, calls, unknown messages, blocked | 4 |
| App lock and locked chats | Password, time | 4 |
| Chats | Wallpaper, theme, Enter sends, keep archived, link previews, default disappearing time | 4 |
| Notifications | Messages, groups, previews, reactions, status, calls, sounds | 2 |
| Storage | Size of each chat, delete large files, automatic downloads | 4 |
| Audio and video | Microphone, speaker, camera, test | 3 microphone, 6 camera |
| Shortcuts, help, about | List, versions, licenses, "unofficial app" | 2 |
| Glass | Comes with the kit | Done |

## Left out

1. **Needs the phone or not offered to linked devices:** opening view once, viewing live location, broadcast lists, business
   Flows, Scam Alert.
2. **Account control, stays on the phone:** registering, two-step password, passkeys, changing number, deleting the account,
   backups, moving chats.
3. **Payments.**
4. **Meta AI** and everything built on it: writing help, photo touch-ups, generated backgrounds.
5. **Business tools:** catalog, orders, labels, quick replies, customer notes, chat assignment.
6. **Third-party chats in Europe.**
7. **Extras that need outside services or models:** GIF search, translation, transcripts.
8. **Bulk or automatic sending**, because it raises the risk of a ban.
9. **Communities, creating events, running a channel**, as decided.

## Stages

Each one ends with something usable, pictures of the screens, and an approval.

| Stage | Result |
|---|---|
| 0 | Both libraries in one program, then QR login and one message each way |
| 1 | Daily text chat: login, account switcher, chat list, conversation, history, groups |
| 2 | Comfortable: photos, documents, reactions, edit, search, notifications, tray, side mode |
| 3 | All message types: voice, video, stickers, polls, scheduled, contacts, location |
| 4 | Group management, status, channels, full settings, privacy, call history |
| 5 | Photo editor, recording video messages, themes and wallpaper |
| 6a, 6b, 6c | 1 to 1 voice calls, 1 to 1 video calls, group calls |
| Later | Screen sharing |

**Stage 1 was built on 27 December 2026.** Still to be tried with a real phone: linking from the window, history
after linking, messages coming in, two accounts at once, logging out.

**Added after that, on 28 December 2026:** choosing several messages (forward, copy, star, delete), forwarding to up to
five chats, who has seen a message, photos in HD, sticker packs, switches for being told about emoji and status posts,
version and licenses in the settings. A sticker pack comes from a message or from an address; there is no shop to look
through, because the library has none.

**Stages 2 to 6 were built on 28 December 2026.** Left out, and why:

- screen sharing: comes later
- choosing who sees your status: the library only reads that list, so it is changed on the phone

Planned but only partly there (found on 29 December 2026 by going through this list line by line):

- keyboard shortcuts: only new chat, search, close, settings, side mode, next chat, not all of the
  official ones (mute, archive, pin, mark as unread and others are missing)
- a message is always pinned for 7 days, there is no choice

Fixed then: the menu, and so deleting, did not come on photos, videos, stickers and files; video calls could not be started
in side mode. **Small call:** hides as a notch in the upper edge, comes out under the mouse or at a click (a setting).

**Minimized while you are in a call:** the window pours up into the call at the top of the screen, which hides as its notch.
A click makes it a window again, hanging up leaves it minimized. **A file at the edge (side mode):** held over the drop it
brings out the people you wrote with last and a search. Let go on somebody or on the drop, a pool grows out of the edge
(design B of `concepts/send.html`, chosen by the user) with a preview, a caption, "+" and Send. The faces on its rim open
the list to change who gets it, one or several. Nothing is ever sent before Send is clicked.

The settings are drops around your own, and each opens into a pool where things are moved instead of ticked, as in
`concepts/settings.html` (built on 28 December 2026, they replaced a list). To delete files from this PC you open a
chat, choose files, and hold a button until it is full; after that Undo is there for six seconds. The stages were tried with made-up people and
made-up calls, never with a real phone. Still to be tried:

- sending from the window, receiving, and what Windows shows. Sending a text, a document, a photo, a video and a 25 MB
  file to a real phone worked on 28 December through `try_files`, and so did fetching them again.
- everything with a microphone or a camera: voice messages, round videos, calls
- calls against real phones: sound, picture, groups, addresses, the waiting room, and whether a picture from a phone that
  is held sideways is turned the right way

## Rules for the code

- Every account has its own folder with its own session, database and media, so nothing mixes and one account can be
  removed by itself. Notifications say which account they belong to.
- Our own database holds chats, messages, contacts, media state and drafts. The library keeps only its session.
- The connection runs on its own threads and talks to the window through two queues. Nothing in `frame` waits.
- Unknown message types show "Open on your phone", never vanish silently.
- Current builds store messages and sessions in `%LOCALAPPDATA%\WA Glass`. The planned portable build uses `Data\` beside the executable. Keep private data out of the repository, release archives and tasks for workers.
- WhatsApp's name and logo are not used as ours.

## Sources

- Linked device limits: https://faq.whatsapp.com/378279804439436/
- Windows shortcuts: https://faq.whatsapp.com/6204576529560565/
- View once: https://faq.whatsapp.com/578442220724722/
- Chat lock: https://faq.whatsapp.com/764072925284841/
- Notifications: https://faq.whatsapp.com/797069521522888/
- Messaging: https://www.whatsapp.com/expressyourself
- Groups and communities: https://www.whatsapp.com/community
- Calling: https://www.whatsapp.com/calling
- Privacy: https://www.whatsapp.com/privacy
- Web calling: https://about.fb.com/news/2026/07/whatsapp-web-calling-new-features/
- Group upgrades: https://about.fb.com/news/2026/08/were-upgrading-your-whatsapp-group-chats/
- Guest calling: https://about.fb.com/news/2026/10/introducing-whatsapp-guest-calling/
- Events: https://about.fb.com/news/2026/11/whatsapp-events-brings-people-together-beyond-the-group-chat/
- Scam Alert: https://about.fb.com/news/2026/12/introducing-scam-alert-on-whatsapp/
- Scheduled messages (news site, not official): https://thetechlantis.com/news/whatsapp-scheduled-messages-rollout
- Library: https://github.com/oxidezap/whatsapp-rust and https://whatsapp-rust.jlucaso.com
