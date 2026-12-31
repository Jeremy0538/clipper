<div align="center">

<img src="src-tauri/icons/128x128@2x.png" width="112" alt="Clipper logo">

# Clipper

**That was amazing. Now press F8.**

Clipper keeps the last minutes of your game ready.<br>
One key saves the moment, and the editor turns your clips into a video.

[![Latest release](https://img.shields.io/github/v/release/Jeremy0538/clipper?label=download&color=4cc2ff&style=for-the-badge)](https://github.com/Jeremy0538/clipper/releases/latest)
[![Windows and Linux](https://img.shields.io/badge/Windows_and_Linux-2b3040?style=for-the-badge)](#install)
[![MIT licence](https://img.shields.io/badge/licence-MIT-2b3040?style=for-the-badge)](LICENSE)

[Install](#install) &nbsp;|&nbsp; [What it does](#what-it-does) &nbsp;|&nbsp; [Keys](#keys) &nbsp;|&nbsp; [Questions](#questions) &nbsp;|&nbsp; [Build it yourself](#build-it-yourself)

<br>

<img src="docs/images/library.webp" alt="The library of Clipper: clips of Rocket League, Spider-Man 2, Minecraft Dungeons II and Minecraft, with the Save clip button below">

</div>

> [!NOTE]
> **Clipper is made with AI.** Nearly all of its code and texts, this page too, are written by an AI (Claude). A person decides what
> Clipper does and tries it out. Do you prefer apps without AI? Then you know it before you install.

## Why Clipper

- **It starts by itself.** Start a game and Clipper is ready. It knows Steam, Epic, GOG, Ubisoft, EA, Battle.net, Riot and Xbox games, and Minecraft with every launcher.
- **Every sound on its own track.** Game, Discord and microphone are recorded apart, so you can turn your friend down afterwards.
- **It stays on your PC.** No account, no upload, no ads. Your clips are normal MP4 files in a folder you choose.
- **It speaks English and Dutch.**

## What it does

### Save the moment

Press **F8** and the last two minutes are a clip. Choose another length, or add extra keys: a short clip on one key, a long one on another. **F9** records a whole session and **F10** takes a screenshot. No game open? Clipper can clip your screen too.

### Make a video of it

<img src="docs/images/editor.webp" alt="The editor of Clipper, with a Rocket League clip in the preview and a timeline with text, clips and music">

Cut a clip in a few seconds in the quick editor, or put many clips together in the big one:

- transitions, zooms, slow motion, freeze frames and effects
- text, photos, your camera, and borders around it
- music that goes down by itself when somebody talks
- a spot that hides a name and moves along with it

You choose how much you see: **Simple** or **Advanced**.

### Get the sound right

<img src="docs/images/settings.webp" alt="The audio settings of Clipper, with a volume and a level for the game and for Discord">

Your microphone gets noise suppression and a boost when you want it. Clipper warns you when the microphone is gone or silent, before you lose the moment.

### Share it

Press **Copy** and paste the clip in Discord, or drag it there. Too big? Clipper makes a smaller copy that fits: 20 MB, 50 MB with Nitro Basic, 1 GB with Nitro.

### Edit for your friends

One of you makes the videos? Friends send their clips straight to the editor's PC, without a website in between. The connection is encrypted, and the editor lets each friend in once, with a six-digit code. The finished video goes back the same way. All of it works on Windows and Linux.

## Install

### Windows 10 and 11 (64-bit)

1. Download **`clipper.exe`** from the [latest release](https://github.com/Jeremy0538/clipper/releases/latest).
2. Open it. Clipper installs itself for your user, without admin rights, and shows you around.

Does Windows say "Windows protected your PC"? That is because the file is not signed. Choose **More info**, then **Run anyway**.

The first time, Clipper downloads OBS Studio (about 190 MB), which does the recording out of sight. The editor downloads FFmpeg when you first need it. Clipper checks both downloads before it uses them.

### Linux (Hyprland)

1. Install `gpu-screen-recorder` and `ffmpeg` with your package manager.
2. Download **`clipper-linux-x86_64`** from the [latest release](https://github.com/Jeremy0538/clipper/releases/latest) and run it:

   ```sh
   chmod +x clipper-linux-x86_64
   ./clipper-linux-x86_64
   ```

3. That is all: Clipper puts its keys in Hyprland by itself, and your games get them too. Want a key of your own? Bind it to `clipper --save`, `--record`, `--screenshot` or `--toggle`.

## Keys

| Key | What it does |
|:---:|---|
| **F8** | Save the last minutes as a clip |
| **F9** | Start or stop a recording |
| **F10** | Take a screenshot |

Your game still gets these keys too. Change them in **Settings, Shortcuts** (Windows).

## Questions

<details>
<summary><b>Does it make my game slower?</b></summary>
<br>
Your graphics card has a separate part for recording video, on NVIDIA, AMD and Intel. Clipper uses that, so your game keeps almost all of its speed. Without one, the processor does the work, and that you can notice.
</details>

<details>
<summary><b>Where are my clips?</b></summary>
<br>
In <code>Videos\Clipper</code>, with a folder for each game. You can choose another folder in Settings. With a storage limit, the oldest clips go first. Clips with a star and clips you used in a video always stay.
</details>

<details>
<summary><b>How do updates work?</b></summary>
<br>
Clipper tells you when there is a new version and installs it when you say so. Want new things earlier? Turn on <b>Include test builds</b> in Settings, Updates.
</details>

<details>
<summary><b>Something is wrong. What now?</b></summary>
<br>
Go to <b>Settings, Help, Report a problem</b>. Write what happened, add pictures or clips if you like, and press <b>Send report</b>. The logs go along by themselves, without your user name, window titles and IP address.
</details>

<details>
<summary><b>How do I remove it?</b></summary>
<br>
Windows Settings, Apps, Clipper, Uninstall. Your clips and the videos you made stay.
</details>

## Build it yourself

Clipper is made with [Tauri](https://tauri.app): Rust, and a page in plain HTML and JavaScript.

```sh
npm install
npx tauri build --no-bundle
```

[CLAUDE.md](CLAUDE.md) explains how everything fits together, how to build for Windows on Linux, and how to run the tests.

## Thanks to

Clipper would not exist without these projects:

| Project | What it does for Clipper | Licence |
|---|---|---|
| [OBS Studio](https://obsproject.com) | Records on Windows | GPL-2.0 or later |
| [FFmpeg](https://ffmpeg.org) | Edits and exports. Windows build by [Gyan Doshi](https://www.gyan.dev/ffmpeg/builds/) | GPL-3.0 |
| [gpu-screen-recorder](https://git.dec05eba.com/gpu-screen-recorder/about/) | Records on Linux | GPL-3.0 |
| [iroh](https://www.iroh.computer) | Connects the PCs of friends | MIT or Apache-2.0 |
| [Tauri](https://tauri.app) | Makes the page an app | MIT or Apache-2.0 |

OBS Studio, FFmpeg and gpu-screen-recorder are separate programs. They are not part of Clipper's own files, Clipper does not change them, and they keep their own licences. Everything that is inside Clipper is in [THIRD-PARTY.txt](THIRD-PARTY.txt), with the licence texts.

## Licence

Clipper itself has the [MIT licence](LICENSE): use it, change it and share it, as long as you keep the notice.

Clipper does not belong to the makers of the games or programs named here. The games in the pictures, with their names and logos, belong to their owners.
