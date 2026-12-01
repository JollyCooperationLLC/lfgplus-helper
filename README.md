# LFG+ Helper

Uploads your [LFG+](https://lfg.plus) endorsements for you. It's a small app in your tray, so you never copy records
out of the game and paste them on lfg.plus/upload again.

## Overview

The helper sits in the notification area on Windows, the menu bar on macOS, or the tray on Linux. Click its icon and
the first line says where things stand:

```
Sent 12 endorsements 5 minutes ago
```

Whenever you log out of World of Warcraft or type `/reload`, the game saves what LFG+ holds. Within a minute the
helper uploads everything still waiting: the endorsements you gave and received, and the copies you carry for others
in your groups. The next time you log in, LFG+ shows them as uploaded, just as if you had pressed
**I uploaded these** yourself.

A few things to know:

- **Nothing to log in to.** The helper uses the same upload as lfg.plus/upload, which needs no account.
- **It never touches the game's saved data.** It only reads it. To tell LFG+ what went up, it keeps a tiny add-on of
  its own, **LFG+ Helper** (`LFGPlus_Helper`), next to LFG+ in `Interface/AddOns`. The game only ever reads that one,
  so nothing gets overwritten.
- **Your setup code stays put.** It's in the same saved data. The helper reads past it and never keeps, logs or
  sends it.
- **Every endorsement goes up the same way.** The helper sends each waiting line exactly as LFG+ wrote it, and can't
  tell one from another.
- **It catches up on its own.** If lfg.plus can't be reached, it tries again a minute later, then less often, up to
  every half hour. If lfg.plus turns down one account's upload, the others still go up, and that one is tried again
  after you next play.
- **Every game version and account.** It finds each game version installed (Retail, Classic, WoW Forever…) and every
  account in each.
- **It keeps your data add-ons current.** LFG+ shows endorsements in tooltips from a data add-on for each game version
  and region, such as `LFGPlus_Data_Forever_US`, rebuilt every night. About once a day the helper downloads the newest
  copy of each one you installed and swaps it in. It never adds one you didn't install. The game picks it up the next time
  you log in or type /reload. To stop that, untick **Keep LFG+ data up to date** in its menu.

## Getting started

1. **Set up LFG+.** Install the addon and link your account with your setup code (see the addon's
   [Getting started](https://github.com/JollyCooperationLLC/lfgplus-addon#getting-started)).
2. **Get the helper** from the [Releases](https://github.com/JollyCooperationLLC/lfgplus-helper/releases) page:
   - Windows: `lfgplus-helper-windows.exe`.
   - macOS: `lfgplus-helper-macos.dmg`. Open it and drag **LFG+ Helper** onto the Applications folder beside it.
   - Linux: `lfgplus-helper-linux`. Make it runnable with `chmod +x lfgplus-helper-linux`. It needs GTK 3 and an
     AppIndicator library, which most desktops have. If it doesn't start, on Debian and Ubuntu run
     `sudo apt install libgtk-3-0 libxdo3 libayatana-appindicator3-1`. GNOME shows tray icons only with the
     AppIndicator extension.

   You can also build it yourself (see Development).
3. **Run it.** A window asks for your World of Warcraft folder, the one that holds `_retail_` or `_classic_`. Click
   **Choose folder…** and pick it; the picker opens where the game usually is. On Windows and Linux it copies itself to your own programs folder and runs from there, so you
   can delete the file you downloaded. It starts with your computer from then on, and its icon sits in the
   notification area (the menu bar on a Mac, the tray on Linux). If you click **Not now**, it asks again the next
   time it starts, or choose **Choose WoW folder…** in its menu.
4. **Play as usual.** After you log out or `/reload`, your endorsements go up on their own. LFG+'s Endorsements tab
   then lists only what you've given or received since.

The first time you log in after installing it, the game may list **LFG+ Helper** as a new add-on. Leave it on: it's
how LFG+ learns what the helper uploaded.

### Opening it on Windows

The helper isn't signed with a code-signing certificate, so the first time you open it Windows may say "Windows
protected your PC". Click **More info**, then **Run anyway**. Windows asks only once.

### Opening it on a Mac

The Mac app isn't notarized by Apple, so the first time you open it macOS stops it with "Apple could not verify
'LFG+ Helper' is free of malware". To open it anyway:

1. Open **LFG+ Helper** from Applications once, and close the warning.
2. Open **System Settings → Privacy & Security**, scroll down to the line about LFG+ Helper, and click **Open Anyway**.
3. Confirm with your password or Touch ID.

From then on it opens normally and lives in the menu bar, with no Dock icon. Run it from Applications, not from the
disk image or your Downloads folder: the app can't start with your Mac from there, so the menu shows **Move to
Applications to start with your Mac** until you do. Once it's in Applications, you can eject the disk image and
delete it.

### Updating

The helper looks once a day for a newer release. When there is one, the version line at the bottom of its menu turns
into **Get the new version…** and opens the download. On Windows and Linux, open the new download: if the old helper is
still running it tells you to choose **Quit** in its menu first, then open the download again. It replaces the old
copy. On a Mac, quit the helper and drag the new app over the old one in Applications.

### Uninstalling

Untick **Start with my computer**, choose **Quit**, then delete the program: on Windows
`%LOCALAPPDATA%\Programs\LFG+ Helper`, on Linux `~/.local/bin/lfgplus-helper`, on a Mac **LFG+ Helper** in
Applications. Its settings are in the folder under Configuring. In each game folder, `Interface/AddOns/LFGPlus_Helper`
can go too.

## Menu

| Item | What it does |
|---|---|
| *(the first line)* | Where things stand: what was sent and when, or what's wrong ("Can't reach lfg.plus. Trying again soon.") |
| **Upload now** | Look at the saved data right away and upload anything waiting |
| **Choose WoW folder…** | Pick another World of Warcraft folder |
| **Start with my computer** | On from the first run; untick it and that choice sticks |
| **Keep LFG+ data up to date** | On from the first run: about once a day, replace each data add-on you installed with the newest |
| **Open lfg.plus** | Open the site in your browser |
| *(the version)* | Which version this is; **Get the new version…** when there's a newer one |
| **Quit** | Close the helper until you start it again |

## Command line

| Option | What it does |
|---|---|
| `--once` | Look once, upload what's waiting, update the data add-ons (unless that's off), print where things stand, then exit (no tray icon) |
| `--list` | Print the folder it searches and the saved data it finds, then exit |
| `--wow PATH` | Use this World of Warcraft folder |
| `--interval SECONDS` | How often to look at the saved data (default 60) |
| `--state FILE` | Use this settings file instead of the usual one |
| `--api URL` | Where lfg.plus answers (default `https://lfg.plus`, or the `LFGPLUS_API` environment variable) |
| `--version` | Print the version, then exit |

Started with any option, the helper doesn't copy itself to your programs folder or change what starts with your
computer.

## Configuring

There's nothing to set up beyond the menu. The helper keeps its settings and a short log in:

- Windows: `%APPDATA%\LFGPlusHelper`
- macOS: `~/Library/Application Support/LFGPlusHelper`
- Linux: `~/.config/LFGPlusHelper`

The settings file (`state.txt`) is plain text: the folder you chose, whether it starts with your computer, how far each account's endorsements were uploaded, and which download each data add-on
came from, whether to keep doing that and when it last looked. The log (`helper.log`) holds counts
and file paths only. Past 256 KB it starts over, keeping the one before as `helper.old.log`. `helper.lock` and `running.txt` keep a second helper from starting and tell it which version is
running.

## Privacy

The helper reads each account's `WTF/Account/<ACCOUNT>/SavedVariables/LFGPlus.lua` and sends lfg.plus nothing but
the upload lines in it. It sends no cookies and no account details. Endorsed characters are public on lfg.plus until
their owner hides them, as with uploads you paste yourself.

Once a day it asks the [Releases](https://github.com/JollyCooperationLLC/lfgplus-helper/releases) page which version
is the latest, and, unless you turned it off, asks `data.lfg.plus` for the newest copy of each data add-on you
installed. When it asks drifts by up to a few hours from day to day, so helpers don't all ask at once.

Every request names the helper in its User-Agent, `LFG+/<version> (helper; <commit>)`, with the version and the
commit it was built from, and nothing else about you or your computer.

## Support

Questions or bugs? Write to [support@lfg.plus](mailto:support@lfg.plus). Short answers are in the
[FAQ](https://lfg.plus/faq).

## Development

The helper is written in Rust. It reads SavedVariables with its own small parser (no Lua runs), uploads with `ureq`,
and draws the tray with `tray-icon`. This repository is checked out as the `helper/` submodule of the lfg.plus
repository.

### Layout

```
src/
  main.rs           the tray icon, its menu and windows, start-at-login; passes everything else to the modules below
  cli.rs            command-line options
  instance.rs       one helper at a time, the running version, and the log
  install.rs        on Windows and Linux, copies itself to the user's programs folder
  update.rs         whether a newer release is out
  notice.rs         what its windows say: a folder with no game, moving the Mac app, already running
  engine.rs         one pass: find the saved data, upload what waits, remember it, tell LFG+; retries
  wow.rs            where World of Warcraft usually is, its game folders and every account's saved data
  saved.rs          the upload lines and their numbers in LFG+'s saved data, and which still wait
  lua.rs            reads and writes the part of Lua that SavedVariables files use (pure)
  upload.rs         POST /api/v1/uploads
  data.rs           keeps the data add-ons you installed (LFGPlus_Data_…) current
  acks.rs           the LFGPlus_Helper add-on that tells LFG+ what went up
  state.rs          the helper's settings file
  startup.rs        when and how it starts with the computer; on macOS, whether it must be moved to Applications first
  icon.rs           reads the tray icon (an uncompressed TGA)
assets/icon.tga     the tray icon: the LFG+ icon the addon shows, drawn a quarter larger
assets/app.ico      the .exe's icon: the LFG+ wordmark from 48 px up, the bubble alone below that
assets/app.icns     the Mac app's icon: the same drawing, sized for macOS
build.rs            sets the version, and puts app.ico, the name and the publisher into the Windows .exe
tools/make-icon.py  draws app.ico and app.icns (Pillow and Inter's variable font; both are committed)
tools/package-macos.sh  builds LFG+ Helper.app around a macOS build, signs it ad hoc and puts it in a disk image
tests/              the whole pass on a fake World of Warcraft folder, and uploads, data downloads and the update
                    check against a local server
tests/vectors/      Acks.lua, the helper's acks file for known acks; tests/lua/check-acks.lua loads it in Lua 5.1
.github/workflows/  build.yml: format, lint, tests and builds on Windows, macOS and Linux; a release on every push to main
```

### Tests

You need [Rust](https://rustup.rs) 1.89 or newer.

```bash
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
cargo llvm-cov --summary-only --ignore-filename-regex 'main\.rs'   # line coverage, with cargo-llvm-cov
lua5.1 tests/lua/check-acks.lua tests/vectors/Acks.lua             # the acks file loads as the game loads it
```

The SavedVariables parser also has property tests (fuzzed input never panics, strings and numbers round-trip). CI
also starts every build once (`--version`, `--list`), and opens the Mac disk image to check the app inside.

On Linux the tray needs GTK 3 and an AppIndicator library to build and run. On Debian and Ubuntu:

```bash
sudo apt install libgtk-3-dev libxdo-dev libayatana-appindicator3-dev
```

GNOME shows tray icons only with the AppIndicator extension, which most distributions include.

### Releases

Every push runs `.github/workflows/build.yml` on Windows, macOS and Linux: format, lint, tests and a release build.
When all three pass on `main`, the builds are published on the
[Releases](https://github.com/JollyCooperationLLC/lfgplus-helper/releases) page. The version is the commit's UTC
time, `year.month.day.hourminutesecond` (for example `2026.11.20.083242`), built into the program from
`LFGPLUS_HELPER_VERSION`. The Mac app is one program for Apple Silicon and Intel, signed ad hoc (no Apple account), so
macOS asks once before opening it. To build one locally:

```bash
cargo build --release   # target/release/lfgplus-helper(.exe)
```

A build without `LFGPLUS_HELPER_VERSION` is a development build: it never copies itself, changes what starts
with your computer, or looks for updates.

### Development and testing methodology

- `main.rs` stays thin: the tray only shows what the engine reports and passes clicks back. Everything else is plain
  functions over files and values, so tests can call them.
- Never write the game's own saved data. Anything LFG+ needs to know goes in the helper's add-on, written beside its
  place and renamed over it.
- Read the saved data as untrusted: limit nesting, refuse anything that isn't SavedVariables, and fuzz the parser.

## License

All rights reserved - Jolly Cooperation LLC.
