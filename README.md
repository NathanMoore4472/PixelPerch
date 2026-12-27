<div align="center">

<img src="package/content/Assets/logo.png" width="88" alt="PixelPerch's logo">

# PixelPerch

**A Dynamic Island and a glass dock for Windows 11. One small file, written in Rust.**

[![Latest release](https://img.shields.io/github/v/release/Rover1218/PixelPerch)](https://github.com/Rover1218/PixelPerch/releases/latest)
[![Licence: MIT](https://img.shields.io/badge/licence-MIT-blue)](LICENSE)
![Windows 11](https://img.shields.io/badge/Windows-11-0078D4)

<a href="https://apps.microsoft.com/detail/9P2959VB9726"><img src="https://get.microsoft.com/images/en-us%20dark.svg" width="220" alt="Get it from Microsoft"></a>

### [⬇ Download PixelPerch-Setup.exe](https://github.com/Rover1218/PixelPerch/releases/latest/download/PixelPerch-Setup.exe)

![The island opens with music, a reminder is typed, a file is dropped on the shelf, and the pointer goes along the dock](docs/pictures/film.webp)

</div>

PixelPerch sits at the top of your screen as a small pill with the time. Point
at it and it opens: music, search, clipboard history, notes, reminders, quick
settings and more. If you like, it also replaces the taskbar with a glass dock.

- **Light.** The download is about 5 MB. It usually takes 15 to 40 MB of memory
  and next to no processor time.
- **Private.** No account and no tracking. What it keeps stays in one folder on
  your PC.
- **Out of the way.** It hides for games and fullscreen videos, and shrinks to
  a thin line over maximised windows.

![The closed island](docs/pictures/closed.png)

## Contents

[Install](#install) · [The island](#the-island) · [The dock](#the-dock) ·
[File preview](#file-preview) · [Updates](#updates) · [Uninstall](#uninstall) ·
[What goes online](#what-goes-online) · [Your data](#your-data) ·
[Questions](#questions) · [Build it yourself](#build-it-yourself) · [Licence](#licence)

## Install

You need Windows 11, or Windows 10 version 2004 or later. There are two ways, and both are free. Pick one, not both:
only one copy runs at a time, and each has its own settings.

### From the Microsoft Store

Open [PixelPerch in the Microsoft Store](https://apps.microsoft.com/detail/9P2959VB9726)
and click **Get** or **Install**. Windows shows no warning, and the Store keeps
it up to date.

### With the setup file

1. Download
   [PixelPerch-Setup.exe](https://github.com/Rover1218/PixelPerch/releases/latest/download/PixelPerch-Setup.exe)
   and open it.
2. Windows may say "Windows protected your PC", because the file isn't signed
   with a paid certificate. Click **More info**, then **Run anyway**.
3. Choose a folder if you want another one, and click **Install**.
4. Windows asks for permission once. Say **Yes** if you want notifications in
   the island. With **No**, everything else still works, and you can allow it
   later in the Notifications tab.

That's all. PixelPerch starts right away, and again each time you sign in. You
can switch that off in Settings.

<img src="docs/pictures/setup.png" width="520" alt="The setup window">

<details>
<summary><b>What is that one permission for?</b></summary>

Windows lets an app read notifications only if the app belongs to a *package*,
and takes a package only if it trusts the certificate that signed it.
PixelPerch carries a tiny package with its own certificate. Adding the
certificate to this PC's "Trusted People" needs an administrator's Yes. The key
behind the certificate signed this one package and was then destroyed, so
nothing else can be signed with it. Uninstalling takes both away again.

</details>

On PCs with **Smart App Control** switched on, Windows may block the setup
altogether, as it does with most small unsigned apps.

### Portable, without installing

Download
[PixelPerch-portable-x64.zip](https://github.com/Rover1218/PixelPerch/releases/latest/download/PixelPerch-portable-x64.zip),
unzip it anywhere and open `pixelperch.exe` inside. It is the same app: its
settings stay in a `data` folder beside it, and updates replace it where it is.

## The island

Point at the pill to open it. Right-click PixelPerch's icon near the clock for
Settings. Every tab can be switched on or off there. PixelPerch speaks 11
languages: English, Deutsch, Español, Français, हिन्दी, 日本語, 한국어, Português
(Brasil), Русский, Türkçe, Tiếng Việt and 简体中文. It follows Windows, or pick one
in **Settings, General**.

| | |
|---|---|
| **Music**: whatever plays on your PC, with a seek bar, volume and, if you like, synced lyrics. With two players open (Spotify and a video, say), pick the one to show and control under the seek bar. The closed island can show the time beside the music.<br>![Music](docs/pictures/music.png) | **Search** (Alt+Space): apps, settings and files. With nothing typed, the last 10 things you opened.<br>![Search](docs/pictures/search.png) |
| **AI**: ChatGPT, Claude, Gemini and others, one click away in your browser.<br>![AI](docs/pictures/ai.png) | **Calendar**: the month, and reminders. Write "call mum 6pm", and the island tells you then.<br>![Calendar](docs/pictures/calendar.png) |
| **Notes**: write something down. It is saved by itself.<br>![Notes](docs/pictures/notes.png) | **File shelf**: drop files on the island, go to another folder or app, and drag them out again.<br>![File shelf](docs/pictures/shelf.png) |
| **Widgets**: weather, your drives and a timer.<br>![Widgets](docs/pictures/widgets.png) | **Wallpapers**: sections such as Calm, Nature and Space, cut to your screen. "Daily" brings a new one every day.<br>![Wallpapers](docs/pictures/wallpapers.png) |
| **Tools**: screenshots, and files into other formats.<br>![Tools](docs/pictures/tools.png) | **Task Manager**: what your PC is doing, and an ✕ to end an app.<br>![Task Manager](docs/pictures/taskmgr.png) |
| **Screen time**: how long you used each app, today and in the last 7 days.<br>![Screen time](docs/pictures/screentime.png) | **Clipboard**: what you copied, to paste, pin, search or drag out.<br>![Clipboard](docs/pictures/clipboard.png) |
| **Notifications**: the same ones as in Windows' notification centre. A small count on the closed island says how many are new; click one to open its app, or swipe it aside.<br>![Notifications](docs/pictures/notifications.png) | **Quick Controls**: volume, brightness, Wi-Fi, Bluetooth, night light and more.<br>![Quick Controls](docs/pictures/controls.png) |

**Todo**: tasks to tick off. Write "pay rent friday" and it gets that day; overdue ones turn red, and done ones fold away under "3 done".

**Popups**: volume, brightness, microphone, Caps Lock, Bluetooth devices,
reminders, new notifications and each new song (with its cover) show in the
island for a moment. A Wi-Fi network joined or left, and a Bluetooth device
going away, can too: both are off at first, in **Settings, Popups**.

**Colours**: in **Settings, Appearance** there are several sets. "Wallpaper"
takes its colour from your desktop picture and changes with it.

*The pictures are drawn by the app itself with made-up content.*

### Keys

| Key | What it does |
|---|---|
| Alt+Space | Search. Enter opens, Ctrl+Enter shows the file's folder, Esc closes |
| Ctrl+Print Screen | Screenshot: drag over an area or click a window; Enter takes the whole screen, Esc nothing |
| Space on a file in Explorer | Preview |
| Win+1 to Win+9 | The dock's apps, while the dock is on |

Search and screenshots can have other keys, or none, in Settings. Alt+Space
normally opens a window's menu; that comes back when you pick another key.

### Reminders

Type what and when into the box in the Calendar tab, and press Enter. While you
type, the line above says what was understood.

| You write | You are told |
|---|---|
| call mum 6pm | today at 18:00, or on the day you picked in the calendar |
| dentist tomorrow 9:30 | tomorrow at 9:30 |
| report friday 10am | next Friday at 10:00 |
| tea in 5 min | five minutes from now |

Days with a reminder have a dot. If the island is hidden at that time, for
example behind a game, you hear the sound and see the reminder afterwards. If
the PC was off, you see it at the next start.

### Your calendars

The Calendar tab can show the events of Google Calendar, Outlook or Todoist
too, each calendar with a colour of its own. In **Settings, Calendar**, pick
where your calendar is, follow the three steps to copy its secret link, and
press **Paste link**: PixelPerch checks it at once and says how many events it
found. There is no sign-in, and PixelPerch only reads the calendar, every half
hour. Ten minutes before an event, the island says so; that can be switched
off on the same page.

### The file shelf

Hold the files over the pill until it opens, and drop them on "Keep on the
shelf". They stay where they are; the shelf only remembers them. The switch at
the top says what dragging out does:

- **Copy**: like copy and paste. The original stays, and the file stays on the
  shelf for the next place.
- **Move**: like cut and paste. The file goes to the new folder and leaves the
  shelf.

### Convert files

Open the Tools tab and choose files, or drag files onto the island and drop them
on "Convert". The new file goes next
to the original, which is never changed or overwritten.

| From | Into |
| --- | --- |
| Pictures | PNG, JPG, TIFF, BMP, or one PDF of several |
| Sound | MP3, M4A, WAV, FLAC |
| Video | MP4, a smaller MP4, or just the sound |
| PDF | Word, text, a picture of each page |
| Word, RTF, ODT, text | PDF, Word, text, RTF, pictures |
| Excel, ODS, CSV | PDF, Excel, CSV (a file for each sheet) |
| PowerPoint, ODP | PDF, PowerPoint, pictures |

Documents need Microsoft Office or LibreOffice (free) on the PC. Pictures,
sound, video and PDF pages need nothing. Everything happens on your PC. Files
with a password, and videos Windows can't play, can't be converted.

### Quick Controls

A click on a tile switches it. The **›** opens a page inside the island: Wi-Fi
networks, Bluetooth devices, accessibility, projecting and casting. Scroll over
the tiles for the second page. What your PC doesn't have, such as Wi-Fi on a
desktop with a cable, is grey and comes last. Beside the sound output, the
equaliser button opens Windows' classic Sound dialog.

### My tools

Your own tools, each with its status, its choices and its buttons. A tool is
a small JSON file in a `widgets` folder, and its status is either written by
the tool into a `status` folder or fetched by the tab while it is open (by
running a command, or by seeing whether a program runs). A status that asks
for it, or a change the widget watches, drops down from the island.

The folder is `[mytools] folder` in config.toml. Without it, the tab uses the
standalone Island app's folder when it has one, else `data\mytools`.

```json
{
  "id": "q20i", "title": "Q20i", "icon": "headphones",
  "status": { "provider": "command", "run": "powershell.exe", "args": "-File status.ps1", "intervalSeconds": 60 },
  "choices": { "options": [ { "label": "Music", "value": "Music", "run": "..." } ] },
  "actions": [ { "label": "Sound settings", "icon": "settings", "run": "mmsys.cpl" } ],
  "toolbar": [ { "label": "Next", "icon": "next", "key": "media_next" } ],
  "announce": { "on": "value" }
}
```

A tool can also appear by itself, with no widget file: it writes
`status\<id>.json`, such as `{"title": "Backup", "text": "Done", "level": "ok", "announce": true}`.
Levels are `ok`, `info`, `warn`, `error` and `idle`.

### Ignition

A hub for [Ignition](https://inductiveautomation.com/) development, in three
views.

**Overview**: on the left, the gateway's trial time counts down (green, then
amber under 30 minutes, red under 5), or says that it is licensed or has
expired. On the right:

- **Designer**: switches to the open Designer. With none open it switches to
  the Designer Launcher, or starts it.
- **Gateway**: opens the gateway's page, where an expired trial is reset.
- **Live project**: opens the project's Perspective session.

Starred gateways sit along the bottom, so switching to one is a single click.
The one in use is filled in, and a green dot shows where a Designer is open.
Those that don't fit are counted in one "+3" that opens **Starred**.

**Gateways**: every gateway this PC knows, so you don't type addresses.
They come from the Designer Launcher (the gateways you added there), from open
Designers (whose title names the gateway and project: those come first, marked
"Designer open"), and from addresses you paste. Click one to use it in the
overview; its project comes along when one is known. The star keeps it in
**Starred**; the globe opens its page; a pasted one can be taken out again with
its ✕.

**Paste URL** reads an address from the clipboard, any page of a gateway or
just `host:port`, and uses that gateway. From a Perspective session's address
(`…/data/perspective/client/MyProject/…`) or a WebDev one
(`…/system/webdev/MyProject/…`) it takes the project too.

Picking a gateway writes `[ignition]` in config.toml for you. It can still be
written by hand:

```toml
[ignition]
gateway = "http://localhost:8088"   # the default
project = "MyProject"               # for Live project, and to tell its Designer apart
api_key = ""                        # name:secret, if the gateway wants one for its trial
launcher = ""                       # designerlauncher.exe, when it isn't found by itself
```

The trial comes from the gateway's REST API (`/data/api/v1/trial`), so it
needs Ignition 8.3 or later; it is asked every 30 seconds while the tab is
open, and never otherwise. An API key needs no more than read access, and is
kept in config.toml as it is. The Designer Launcher's list is only read, never
changed.

### Claude

**Usage** on the left: how much of your Claude plan's current session (the
five-hour limit) and of this week is used, with bars that turn amber at 75 %
and red at 90 %, and when each starts again. Claude has no public way to read
these. The tab does what Claude Code's `/usage` does: it reads the sign-in that
Claude Code keeps in `.claude\.credentials.json` in your user folder (or in
`CLAUDE_CONFIG_DIR`) and asks Anthropic, once a minute while the tab is open
and never otherwise. That sign-in lasts a few hours, and only Claude Code in a
terminal renews it, so if you use Claude Code in the desktop app it is usually
out of date. Then the tab renews it the way Claude Code does, and writes the
new one back into that file straight away, because the old one stops working.
The sign-in goes only to Anthropic and is never logged or shown. If it can't be
renewed any more, the tab asks you to sign in to Claude Code again
(`claude`, then `/login`). Anthropic can change all this at any time; then the
tab says the answer changed.

**Needs you** on the right: the Claude app's notifications, newest first, for
chats that finished or wait for you. A click opens Claude. Chats you haven't
seen in the tab are counted on the closed island. They come from the list the
Notifications tab reads, so they need that tab on, and Claude's notifications
allowed in Windows' settings.

## The dock

![The dock](docs/pictures/dock.png)

Off at first. Switch it on in **Settings, Taskbar**, and it takes the place of
Windows' taskbar:

- your pinned apps, running apps, and live previews of their windows
- tray icons, battery, microphone, and a clock if you want one; choose how
  many tray icons sit on the dock (the rest wait under the arrow), and keep
  OneDrive's sync icon only if you want it
- unread notifications counted on the apps
- at the bottom, top, left or right, on one screen or all
- hanging from the edge like the island, or floating
- hidden while a window is maximised, always, or never

Drag apps to reorder them. Drop a file on an app to open it there. Drag a
tray icon from under the arrow onto the dock to keep it there, or from the
dock onto the arrow (or well away from the dock) to put it back under it; the
number of icons on the dock follows. To see what is under the dock, click an
empty part of it with the middle button, or right-click it and choose **Hide
away**. It tucks into the edge of the screen and stays there until you push the
pointer against that edge, as when a window is maximised.
Right-click the Start button for Windows' quick links menu (as Win+X), and an
app for **End task** when it is on in Windows' settings. To get
Windows' own taskbar back, right-click the dock or PixelPerch's tray icon.
Right-clicking the dock also gives Windows' Task Manager, Settings, Pause
notch, Restart and Quit,
so the tray icon can be switched off in **Settings, General** while the dock
is on; with the dock off the icon stays, since it is then the way to Settings
and Quit. If PixelPerch
ever stops unexpectedly, Windows' taskbar comes back by itself.

## File preview

Select a file in Explorer or on the desktop and press **Space**. The arrow keys
go on to the next file; Space or Esc closes it.

## Updates

**From the Microsoft Store:** the Store updates it.

**With the setup file:** PixelPerch looks for a new version here on GitHub
every ten minutes. When there is one, an **Update** button shows in the island.
One click puts it in place, and your settings stay. Nothing is installed without that click, and only
updates signed with this project's own key are accepted.

To look right now: **Settings, Data & about**. To switch it off: **Settings,
General**. In this fork, **Dev builds** there also offers builds of the `dev`
branch when they are newer.

## Uninstall

**Windows Settings, Apps, Installed apps, PixelPerch, Uninstall.** You can keep
your settings and history, or delete them too. The copy from the Store always
takes them with it, screenshots too, so copy the ones you want to keep first.

## What goes online

Only this. There is no account and no tracking, and nothing about you or your
files is sent.

| Service | When | What it gets |
|---|---|---|
| GitHub | only with the setup file's copy: every ten minutes, with "Look for updates" on | a request for the newest version |
| Open-Meteo | in the Widgets tab, once you typed a place | that place |
| Wallhaven, Picsum, Bing | in the Wallpapers tab, and once a day with "Daily" on | the section you look at |
| LRCLIB | while music plays, with "Synced lyrics" on (off at first) | the song's title and artist |
| Your calendar's service (Google Calendar, Outlook, Todoist) | every half hour, once you pasted its link in Settings, Calendar | a request for that calendar, by its link |
| Google | only when you pick "Search the web for …" | the words you typed |
| Your Ignition gateway | every 30 seconds while the Ignition tab is open | a request for its trial time, with your API key if you set one |
| Anthropic | once a minute while the Claude tab is open, if Claude Code is signed in | a request for your plan's usage with Claude Code's sign-in, and a request to renew that sign-in when it has run out |

As with any website, these services see your internet address. The whole
[privacy page](PRIVACY.md) is short, too.

## Your data

Everything is in the `data` folder next to `pixelperch.exe`. Unless you chose
another folder, that is `%LOCALAPPDATA%\Programs\PixelPerch\data`. The copy from
the Store has a folder of its own, which **Settings, Data & about** opens.

| What | Where |
|---|---|
| Settings | `config.toml` |
| Clipboard history (at most 200 items; pictures at most 200 MB) | `clipboard\` |
| Screenshots, until you delete them | `screenshots\` |
| Wallpapers you picked, and a copy of your own one | `wallpapers\` |
| The last things opened from Search | `search.json` |
| Notes | `notes.json` |
| Reminders, until a week after their time | `reminders.json` |
| The links of the calendars you follow, always encrypted (their events are not kept) | `calendars.json` |
| Where the files on the shelf are, not the files themselves | `shelf.json` |
| How long each app was in front and in the background, for at most 14 days | `screentime.json` |
| Ignition gateways you starred or pasted, and the project last open on each | `ignition.json` |

Copies from password managers are encrypted, so only your Windows account can
read them. You can also leave them out, in Settings. The copy from the Store
leaves them out at first, and encrypts everything in this table except settings
and pictures.

**Screen time** never leaves your PC. It counts only names of apps and minutes,
not what you do in them. "Background" is how long an app ran behind another one,
also in the tray, while you were at the PC; it counts for apps you have opened in
the last days, and isn't part of the total. To stop it, switch the tab off in **Settings, Tabs**; the
bin in the tab deletes what was counted.

## Questions

**I see every notification twice.** Windows still shows its own banner. Turn
off "Show notification banners" in Windows Settings, System, Notifications.

**A song doesn't show up.** The app that plays it must appear in Windows' own
media controls. Browsers, Spotify and most players do.

**It shows the wrong player.** With more than one open, pick the one you want
under the seek bar. It stays until you pick again, close it, or start music
in another.

**Something is wrong.**
[Open an issue](https://github.com/Rover1218/PixelPerch/issues) and say what
you did, what happened, and your Windows version.

## Build it yourself

You need [Rust](https://rustup.rs) with the Visual Studio C++ build tools.

```powershell
git clone https://github.com/Rover1218/PixelPerch
cd PixelPerch
cargo test
cargo build --release
```

`target\release\pixelperch.exe` is the app. Renamed to `PixelPerch-Setup.exe`
it is the setup. How the code is put together and how releases are made is in
[CLAUDE.md](CLAUDE.md), for people as well as for coding agents.

## Licence

[MIT](LICENSE). The logos in `res/brands` belong to their owners and are only
used to point to their services; see
[res/brands/LICENSE.txt](res/brands/LICENSE.txt). PixelPerch has nothing to do
with Microsoft, Apple or any of the services it links to.
