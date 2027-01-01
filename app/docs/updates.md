# Updates

The app looks for a newer version when it starts and once a day, on the page with the releases on GitHub. That request says
nothing about the user. The newer version is fetched in the background, and checked against the key in `art/update-key.txt`.

- **Update automatically on** (Settings, Keys and updates): it is put in place with the button "Update ready", or else when the
  app quits, or the next time it starts if the PC was shut down.
- **Off**: nothing is looked for. "Check now" fetches an update, and a button puts it in place.
- Nothing is cut off: during a call, a recording or while files are sent the button asks to wait.
- **What's new** lists every version, and goes back to older ones from 1.1.0 on. That turns automatic updates off.

## How it is put in place

`src/update.rs` does the work. The app copies itself to `updates\helper.exe` in its data folder and ends. The helper then

1. copies databases, logins and settings to `updates\backup` (no photos or files),
2. runs the new installer without a window, or replaces `wa-glass.exe` of a portable or single copy,
3. runs the new app with `--bring-data`, which brings the data to what it needs and ends,
4. starts it with `--updated` and waits until it has drawn its window. Until then it does not connect: a login that went on
   could not be taken back.

If one of these fails, the old app and the old data are put back, and that version is not offered again by itself. The reason is
in `updates\why.txt`.

The helper is always older than the app it starts. So `--bring-data`, `--updated`, and the files `brought` and `started` must
keep their meaning in every later version.

## When data is kept in another way

- A new column: a line in `ADDED_COLUMNS` in `src/store.rs`. Older versions don't mind it.
- Anything else in `messages.db`: raise `VERSION` in `src/store.rs`, make the change in `SCHEMA`, and add a `Step` with the way `up` and the way `down`. People
  skip versions, so never change or remove a step that was released.
- Files and settings: change them in `bring` in `src/update.rs`, and only so that the old ones stay until the app has started.
- A newer `whatsapp-rust`: a test fails until somebody has looked at whether it changes its tables. If so, raise `LOGIN` in
  `src/link.rs`. Nobody can then go back to a version before that, and the app says so.

`.github/workflows/updates.yml` builds two versions with different data and updates a portable and an installed copy, goes
back again, and tries an update that is broken and one with a wrong signature.

## Making a release

1. Raise the version in `Cargo.toml`, `Cargo.lock` and `art/exe.rc` (four places), and write what is new at the top of
   `CHANGELOG.md`. The app, the update and the page of the release take their words from there.
2. After that is on `main`, run the workflow **Release**. It makes a draft with every file and the signed `update.txt`.
3. Look at the draft and publish it. From then on everybody gets it. It has to be the "latest" release.

To stop an update, delete the release or make another one the latest. Who has it already keeps it, so put it right with a newer
version.

The private key is the secret `UPDATE_KEY` of the repository. Keep a copy somewhere else: without it the apps that are
installed take no update any more.
