# Windows test VM (for agents)

A Windows 11 VM on the dev machine (Prism) on which agents run and test Clipper themselves before a
test build reaches the owner. **The owner never touches it**: no windows, nothing to click; it runs
headless and is only driven through `scripts/vm/vm.sh`.

## What it is

- libvirt `qemu:///session` domain `windows-11`, disk `~/VMs/windows-11/disk.qcow2` (6 cores, 8 GB,
  QXL display 1920x1200, ich9 sound with speakers + microphone, passt user networking).
- User `Quickemu` / `quickemu`, local admin, logs on automatically, no lock screen, screen never off.
  UAC is **on** (like on players' PCs) in both snapshots; SSH sessions still get the admin token.
- SSH on `127.0.0.1:2222` (key `~/VMs/clipper-test/id_ed25519`, default shell PowerShell 5.1); Clipper's
  OBS websocket forwarded to `127.0.0.1:4466`. The QEMU guest agent works too (`ga.py`, as SYSTEM, no
  network needed).
- Fake Steam game **"Test Game"** (appid 480) in `C:\Program Files (x86)\Steam\steamapps\common\TestGame`:
  a Direct3D 11 window (moving square, cycling colour) with a 440/660 Hz tone. Source: `testgame/`
  (`cargo xwin build --release --target x86_64-pc-windows-msvc`). Clipper detects it as a library game, so
  auto-buffer, Game Capture and Game Audio run like with a real game.
- A made-up camera for testing "your camera with your clips": `fakecam/` (build it with
  `CARGO_TARGET_DIR=../../../src-tauri/target/fakecam cargo xwin build --release --target x86_64-pc-windows-msvc`).
  Its DLL sits in `C:\Program Files\fakecam` (registered in HKLM), `cam.exe` in `C:\clipper-test\cam`:
  `cam.exe on 600` makes the camera "Clipper test" exist, `cam.exe use 30` uses it. A copy named
  `Discord.exe` counts as Discord. The brightness follows the clock (40 + 16 × second mod 10), so a frame
  tells when it was made. Start both with `vm.sh desk`. Use a small screen: at 1920x1200 the CPU encoder can't keep up.
- Disk snapshots (`vm.sh snaps`):
  - `clean`: Windows with an **old VC++ runtime (14.38)**, no Test Game. OBS 32.2.2 does not start here
    (it shows "Visual C++ Redistributable" and Clipper logs "could not connect to OBS"). For testing fixes
    for players on such PCs.
  - `base`: VC++ 14.44, Test Game installed. The normal starting point.

## Typical loop

```sh
V=scripts/vm/vm.sh
$V up                                   # boot (about 1 min) and wait for the desktop
hc run --bg --name vm-build --cwd "$PWD" -- scripts/vm/vm.sh build   # Windows debug build, slow: in hc
$V deploy                               # copy it into the VM (stops a running Clipper)
$V start --fresh --skip-setup           # dev run: own data/clips in C:\clipper-test, OBS download kept
$V game 120                             # Test Game for 120 s → buffer starts
$V key f8                               # real key press (raw input / hook), saves a clip
$V log 20; $V clips; $V fetch           # log, clip list, copy here + ffprobe streams and loudness
$V shot /tmp/x.png                      # look at the screen (Read the PNG)
$V down                                 # always shut it down when done (8 GB RAM on the owner's PC)
```

- `start --real` runs the exe like a player (no flags: it installs itself into
  `%LOCALAPPDATA%\Programs\Clipper`, data in `%APPDATA%\Clipper`); with `--fresh` that install and data
  are removed first. Use it for installer, updater and data-folder migration tests.
- `start` without `--skip-setup` on fresh data shows the setup guide; click through it with `click X Y`
  (screen pixels of the 1920x1200 screenshot) and `key`.
- `editor-switch.js`: test of going between Simple and the big editor (run with `--js`, results: `vm.sh log | grep SWITCH`).
- `--js FILE` runs JS in the page after 6 s (debug builds: `CLIPPER_DEV_JS_FILE`, use `invoke()` and
  `uiLog()`); `--view settings` opens a tab. Release builds ignore both.
- `obs GetSceneItemList:'{"sceneName":"Clipper"}'` etc. talks to Clipper's OBS (password read from the VM).
- `desk '<powershell>'` runs anything on the desktop (GUI programs); `ps '<powershell>'` runs in the SSH
  session (session 0: no windows; fine for files, registry, processes).
- Back to a known state: `$V revert base` (VM off, disk restored, boots again).

## What it cannot test

- No real GPU: OBS and ffmpeg use x264 (CPU). NVENC/AMF/QSV, AV1 and HDR stay for the owner's PC.
- Games with anti-cheat, real fullscreen games, performance and timing problems.
- The display is one 1920x1200 monitor at 100 % scaling; multi-monitor and scaling need other settings.
- Discord, Steam itself and other real apps are not installed (they could be).

## Gotchas

- A program started with `desk` must not have its starter exit while it is still loading: the scheduled
  task ends, the program loses its desktop and Windows shows "clipper.exe - Application Error 0xc0000142"
  (a VM-harness problem, not a Clipper bug). `desk` therefore keeps any script that contains
  `Start-Process` alive 4 s longer (and `start`/`game` wait as well); a program started some other
  way (`&`, `cmd /c start`) needs its own `Start-Sleep`.
- Old error dialogs stay on screen after the process is killed; `click` on OK, then `key enter`.
- The UAC prompt (secure desktop) ignores `click`: answer with keys. "No" has focus, so `key enter`
  declines; `key alt y` accepts. `key` takes Linux key names (`enter`, `esc`, `f8`, `tab`; `alt`,
  `ctrl`, `shift`, `win` mean the left ones), pressed together.
- Snapshots need the VM off (UEFI VMs can't take live internal snapshots); `snap`/`revert` shut it down.
- The debug exe opens a console window behind Clipper; harmless.
- The OBS download is cached in `C:\clipper-test\data\obs`; `start --wipe` removes it too.
