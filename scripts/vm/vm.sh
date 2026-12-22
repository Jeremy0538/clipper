#!/usr/bin/env bash
# Windows 11 test VM for Clipper, for agents. The owner never has to touch it.
# Headless libvirt (qemu:///session) domain "windows-11" in ~/VMs/windows-11, user
# Quickemu / quickemu (local admin, logs on automatically). SSH on 127.0.0.1:2222,
# Clipper's OBS websocket forwarded to 127.0.0.1:4466. See scripts/vm/README.md.
#
# The machine
#   vm.sh up | down | state
#   vm.sh ps '<powershell>'          run in the SSH session (no desktop, admin)
#   vm.sh desk '<powershell>'        run on the logged-in desktop (GUI apps; output returned)
#   vm.sh put <local> <remote> | get <remote> <local>
#   vm.sh shot [out.png]             screenshot of the VM screen (1920x1200)
#   vm.sh key f8 | key alt f4        press keys together on the VM keyboard (real input)
#   vm.sh click X Y                  left click at a screen pixel
#   vm.sh snap <name> | revert <name> | snaps     disk snapshots (clean, base)
# Clipper
#   vm.sh build [debug|release]      Windows build on Linux (slow: run it in hc)
#   vm.sh deploy [exe]               copy the build (default: debug) into the VM
#   vm.sh start [--fresh|--wipe] [--skip-setup] [--js FILE] [--view V] [--real]
#   vm.sh stop | log [N] | obslog [N] | clips | fetch [dir]
#   vm.sh game [seconds] [--silent]  start the fake Steam game "Test Game"
#   vm.sh obs Request[:json] ...     obs-websocket requests to Clipper's OBS
set -euo pipefail
DOM=windows-11
V="virsh -c qemu:///session"
KEYDIR=$HOME/VMs/clipper-test
DISK=$HOME/VMs/windows-11/disk.qcow2
SSH=(ssh -q -i "$KEYDIR/id_ed25519" -p 2222 -o UserKnownHostsFile="$KEYDIR/known_hosts"
     -o StrictHostKeyChecking=accept-new -o LogLevel=ERROR -o ConnectTimeout=5 Quickemu@127.0.0.1)
SCP=(scp -q -i "$KEYDIR/id_ed25519" -P 2222 -o UserKnownHostsFile="$KEYDIR/known_hosts" -o LogLevel=ERROR)
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
T='C:\clipper-test'
GAME='C:\Program Files (x86)\Steam\steamapps\common\TestGame\TestGame.exe'
# The data folder of the last `start` (dev: C:\clipper-test\data, --real: %APPDATA%\Clipper).
DATA="\$d = if (Test-Path $T\\datadir) { (Get-Content $T\\datadir).Trim() } else { '$T\\data' }"

ps_enc() { printf '%s' "\$ProgressPreference='SilentlyContinue'; \$ErrorActionPreference='Continue'; $1" | iconv -t UTF-16LE | base64 -w0; }
ps() { "${SSH[@]}" "powershell -NoProfile -EncodedCommand $(ps_enc "$1")"; }
psq() { ps "$1; exit 0"; }  # housekeeping: a missing file is not a failure

wait_ssh() {
  for _ in $(seq 120); do "${SSH[@]}" 'exit 0' 2>/dev/null && return 0; sleep 3; done
  echo "VM: no SSH after 6 minutes" >&2; return 1
}
wait_desktop() {
  for _ in $(seq 60); do
    [ "$(ps '[int][bool](Get-Process explorer -EA SilentlyContinue | ? SessionId -gt 0)' 2>/dev/null | tr -d '\r')" = 1 ] && return 0
    sleep 3
  done
  echo "VM: desktop did not appear" >&2; return 1
}
desk() {
  # Interactive scheduled task: runs as Quickemu in the desktop session, so windows,
  # WebView2, hotkeys and audio work like for a player. Waits up to 2 minutes for the
  # script (start long-running programs with Start-Process) and prints its output.
  # Keep the script alive a few seconds after Start-Process: when the task ends while
  # the new program is still loading, it loses its desktop and dies with 0xc0000142.
  ps "\$o='$T\\desk.out'; New-Item -ItemType Directory -Force $T | Out-Null
\$s=@'
$1
'@
# A program started here dies with 0xc0000142 when the task ends while it is still
# loading: give anything started with Start-Process a few seconds.
if (\$s -match 'Start-Process') { \$s += \"\`nStart-Sleep 4\" }
Set-Content $T\\desk.ps1 \$s
Remove-Item \$o -EA SilentlyContinue
\$a=New-ScheduledTaskAction -Execute powershell.exe -Argument \"-NoProfile -WindowStyle Hidden -ExecutionPolicy Bypass -Command & { & $T\\desk.ps1 *> \$o }\"
\$p=New-ScheduledTaskPrincipal -UserId Quickemu -LogonType Interactive -RunLevel Limited
\$st=New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit 0
Register-ScheduledTask -TaskName clipper-desk -Action \$a -Principal \$p -Settings \$st -Force | Out-Null
Start-ScheduledTask clipper-desk
\$t=0; while ((Get-ScheduledTask clipper-desk).State -eq 'Running' -and \$t -lt 120) { Start-Sleep 1; \$t++ }
if (Test-Path \$o) { Get-Content \$o }"
}
stop_clipper() {
  psq "Get-Process clipper*,clipper-recorder,obs64,ffmpeg -EA SilentlyContinue | ? { \$_.Path -notlike '*TestGame*' } | Stop-Process -Force; Remove-ItemProperty HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Run -Name Clipper -EA SilentlyContinue; Start-Sleep 1"
}

cmd=${1:-help}; shift || true
case $cmd in
  up)
    [ "$($V domstate $DOM)" = running ] || $V start $DOM >/dev/null
    wait_ssh && wait_desktop && echo "VM ready" ;;
  down)
    [ "$($V domstate $DOM)" = running ] || { echo "VM off"; exit 0; }
    $V shutdown $DOM >/dev/null
    for _ in $(seq 60); do [ "$($V domstate $DOM)" = running ] || { echo "VM off"; exit 0; }; sleep 2; done
    $V destroy $DOM >/dev/null; echo "VM forced off" ;;
  state) $V domstate $DOM ;;
  ssh) exec "${SSH[@]}" "$@" ;;
  ps) ps "$*" ;;
  desk) desk "$*" ;;
  put) "${SCP[@]}" -r "$1" "Quickemu@127.0.0.1:$2" ;;
  get) "${SCP[@]}" -r "Quickemu@127.0.0.1:$1" "$2" ;;
  shot)
    out=${1:-/tmp/clipper-vm-shot.png}; tmp=$(mktemp --suffix .ppm)
    $V screenshot $DOM "$tmp" >/dev/null && magick "$tmp" "$out"; rm -f "$tmp"; echo "$out" ;;
  key)
    keys=()
    for k in "$@"; do
      case ${k,,} in alt) k=leftalt ;; ctrl) k=leftctrl ;; shift) k=leftshift ;; win) k=leftmeta ;; esac
      keys+=("KEY_${k^^}")
    done
    $V send-key $DOM --codeset linux "${keys[@]}" >/dev/null ;;
  click)
    tmp=$(mktemp --suffix .png); "$0" shot "$tmp" >/dev/null
    read -r w h < <(identify -format "%w %h" "$tmp"); rm -f "$tmp"
    python3 "$here/ga.py" --click "$1" "$2" "$w" "$h" ;;
  # Disk snapshots, taken and restored with the VM off (UEFI VMs can't snapshot live).
  snap)
    [ -n "${1:-}" ] || { echo "usage: snap <name>" >&2; exit 2; }
    "$0" down >/dev/null
    # Create under a new name first: a failed create must not lose the old snapshot.
    qemu-img snapshot -c "$1.new" "$DISK"
    qemu-img snapshot -d "$1" "$DISK" 2>/dev/null || true
    qemu-img snapshot -c "$1" "$DISK" && qemu-img snapshot -d "$1.new" "$DISK" \
      && echo "snapshot $1 (VM is off; vm.sh up to start)" ;;
  revert)
    [ -n "${1:-}" ] || { echo "usage: revert <name>" >&2; exit 2; }
    qemu-img snapshot -l -U "$DISK" | awk 'NR>2 {print $2}' | grep -qx "$1" || { echo "no snapshot $1" >&2; exit 1; }
    "$0" down >/dev/null
    qemu-img snapshot -a "$1" "$DISK" && echo "disk back at $1" && "$0" up ;;
  snaps) qemu-img snapshot -l -U "$DISK" ;;

  build)
    [ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
    export PATH="$HOME/.cargo/bin:$PATH"
    flag=--debug; [ "${1:-debug}" = release ] && flag=
    cd "$root" && npx tauri build $flag --runner cargo-xwin --target x86_64-pc-windows-msvc --no-bundle ;;
  deploy)
    exe=${1:-$root/src-tauri/target/x86_64-pc-windows-msvc/debug/clipper.exe}
    stop_clipper
    ps "New-Item -ItemType Directory -Force $T\\bin | Out-Null"
    "${SCP[@]}" "$exe" "Quickemu@127.0.0.1:C:/clipper-test/bin/clipper.exe"
    echo "deployed $(basename "$(dirname "$exe")") build ($(stat -c %y "$exe" | cut -d. -f1))" ;;
  start)
    fresh= wipe= skip= js= view= real=
    while [ $# -gt 0 ]; do case $1 in
      --fresh) fresh=1 ;; --wipe) wipe=1 ;; --skip-setup) skip=1 ;; --real) real=1 ;;
      --js) js=$2; shift ;; --view) view=$2; shift ;;
      *) echo "start: unknown $1" >&2; exit 2 ;; esac; shift; done
    stop_clipper
    if [ -n "$real" ]; then
      # Like a player: no flags, installs itself to %LOCALAPPDATA%\Programs\Clipper,
      # data in %APPDATA%\Clipper. --fresh/--wipe remove the player's install and data.
      [ -n "$fresh$wipe" ] && psq "Remove-Item -Recurse -Force \"\$env:SystemDrive\\Users\\Quickemu\\AppData\\Roaming\\Clipper\",C:\\Users\\Quickemu\\AppData\\Local\\Clipper,C:\\Users\\Quickemu\\AppData\\Local\\Programs\\Clipper,C:\\Users\\Quickemu\\Videos\\Clipper -EA SilentlyContinue"
      ps "Set-Content $T\\datadir 'C:\\Users\\Quickemu\\AppData\\Roaming\\Clipper'"
      desk "Start-Process $T\\bin\\clipper.exe; Start-Sleep 5; 'started (real install)'"
      exit 0
    fi
    # Dev: runs from C:\clipper-test\bin with its own data and clips folders.
    # --fresh keeps the downloaded OBS/ffmpeg (first start without the download);
    # --wipe removes them too.
    if [ -n "$wipe" ]; then psq "Remove-Item -Recurse -Force $T\\data,$T\\clips -EA SilentlyContinue"
    elif [ -n "$fresh" ]; then psq "Get-ChildItem $T\\data -EA SilentlyContinue | ? { \$_.Name -notin 'obs','ffmpeg' } | Remove-Item -Recurse -Force; Remove-Item -Recurse -Force $T\\clips -EA SilentlyContinue"; fi
    ps "New-Item -ItemType Directory -Force $T\\data | Out-Null; Set-Content $T\\datadir '$T\\data'"
    if [ -n "$skip" ]; then
      # As if the setup guide was done on this version: no guide, no "What's new",
      # and no Windows autostart (it would start an installing Clipper at logon).
      ver=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/src-tauri/Cargo.toml" | head -1)
      ps "\$f='$T\\data\\settings.json'; \$j = if (Test-Path \$f) { Get-Content \$f -Raw | ConvertFrom-Json } else { [pscustomobject]@{} }; \$j | Add-Member -Force setup_done \$true; \$j | Add-Member -Force autostart \$false; \$j | Add-Member -Force last_version '$ver'; [IO.File]::WriteAllText(\$f, (\$j | ConvertTo-Json -Depth 20))"
    fi
    env="\$env:CLIPPER_DATA_DIR='$T\\data'; \$env:CLIPPER_CLIPS_DIR='$T\\clips';"
    if [ -n "$js" ]; then "${SCP[@]}" "$js" "Quickemu@127.0.0.1:C:/clipper-test/dev.js"; env+=" \$env:CLIPPER_DEV_JS_FILE='$T\\dev.js';"
    else psq "Remove-Item $T\\dev.js -EA SilentlyContinue"; fi
    # e.g. BROWSER_ARGS="--use-fake-device-for-media-stream" = a camera and microphone that aren't there
    [ -n "${BROWSER_ARGS:-}" ] && env+=" \$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS='$BROWSER_ARGS';"
    [ -n "$view" ] && env+=" \$env:CLIPPER_DEV_VIEW='$view';"
    desk "$env Start-Process $T\\bin\\clipper.exe -ArgumentList '--no-install' -WorkingDirectory $T\\bin; Start-Sleep 5; 'started (dev)'" ;;
  stop) stop_clipper; echo stopped ;;
  log) ps "$DATA; Get-Content -Encoding UTF8 \$d\\logs\\clipper.log -Tail ${1:-40}" ;;
  obslog) ps "$DATA; \$l = Get-ChildItem \$d\\obs\\config\\obs-studio\\logs -EA SilentlyContinue | sort LastWriteTime | select -Last 1; if (\$l) { Get-Content \$l.FullName -Tail ${1:-60} } else { 'no OBS log yet' }" ;;
  clips) ps "$DATA; \$c = if (\$d -like '$T*') { '$T\\clips' } else { 'C:\\Users\\Quickemu\\Videos\\Clipper' }; Get-ChildItem -Recurse -File \$c -EA SilentlyContinue | ? Name -ne '.clipper-clips' | Select @{n='File';e={\$_.FullName.Substring(\$c.Length+1)}},@{n='MB';e={[math]::Round(\$_.Length/1MB,1)}},LastWriteTime | Format-Table -AutoSize | Out-String -Width 200" ;;
  fetch)
    # Copies the clips folder here and prints duration, streams and loudness per file.
    out=${1:-$KEYDIR/clips}
    src=$(psq "$DATA; \$c = if (\$d -like '$T*') { '$T\\clips' } else { 'C:\\Users\\Quickemu\\Videos\\Clipper' }; if (Get-ChildItem -Recurse -File \$c -EA SilentlyContinue | ? Name -ne '.clipper-clips') { \$c }" | tr -d '\r')
    [ -n "$src" ] || { echo "no clips"; exit 0; }
    # Copy into a new folder first; the previous copy is replaced only when this worked.
    tmp=$(mktemp -d "$out.XXXX")
    "${SCP[@]}" -r "Quickemu@127.0.0.1:${src//\\//}/*" "$tmp/" || { rm -rf "$tmp"; echo "copying the clips failed" >&2; exit 1; }
    rm -rf "$out"; mv "$tmp" "$out"
    find "$out" -type f \( -name '*.mp4' -o -name '*.mkv' -o -name '*.mov' \) -print0 | while IFS= read -r -d '' f; do
      echo "== ${f#$out/}"
      ffprobe -v error -show_entries format=duration:stream=index,codec_type,codec_name,width,height,r_frame_rate:stream_tags=name,title \
        -of compact=p=0:nk=0 "$f" </dev/null
      for a in $(ffprobe -v error -select_streams a -show_entries stream=index -of csv=p=0 "$f"); do
        printf 'stream %s loudness: ' "$a"
        ffmpeg -nostdin -v info -nostats -i "$f" -map "0:$a" -af volumedetect -f null - 2>&1 | grep -oE 'mean_volume: [-0-9.]+ dB' || echo '?'
      done
    done
    echo "copied to $out" ;;
  game)
    args=${1:-0}; shift || true; [ "${1:-}" = --silent ] && args+=" --silent"
    [ "${args%% *}" = 0 ] && args=${args#0}
    desk "Start-Process '$GAME' $( [ -n "${args// }" ] && echo "-ArgumentList '${args# }'" ); Start-Sleep 3; 'game started'" ;;
  obs)
    mkdir -p "$KEYDIR/obs-ws"
    ps "$DATA; Get-Content \$d\\obs-ws-password" | tr -d '\r' > "$KEYDIR/obs-ws/obs-ws-password"
    node "$root/scripts/obsctl.mjs" "$KEYDIR/obs-ws" "$@" ;;
  *) sed -n '2,24p' "$0"; [ "$cmd" = help ] || exit 2 ;;
esac
