#!/usr/bin/env bash
# A hidden Hyprland inside the real one, to test the real Clipper window without
# touching the owner's screen. It opens on the special workspace "claude".
#
#   scripts/ui-preview/hidden-desktop.sh start
#   eval "$(scripts/ui-preview/hidden-desktop.sh env)"   # hyprctl, grim and apps now use it
#   grim -o T1 out.png                                   # always -o T1 (1600x900), or grim hangs
#   scripts/ui-preview/hidden-desktop.sh stop            # always stop it with this
#
# Its D-Bus session can't start any services. Otherwise an app there starts a second
# xdg-desktop-portal-hyprland, which crashes when the hidden Hyprland closes and gives
# the owner a crash notification each time. So portals (file picker, screen capture)
# don't work in here.
set -euo pipefail
dir=/run/user/$UID/clipper-test   # short: socket paths have a length limit
self=$(realpath "$0")

running() { [ -s "$dir/pid" ] && [ "$(cat "/proc/$(cat "$dir/pid")/comm" 2>/dev/null)" = Hyprland ]; }
sig() { ls "$dir/hypr" 2>/dev/null | head -1; }
sock() { ls "$dir" 2>/dev/null | grep -m1 '^wayland-[0-9]*$'; }

ready() {  # it answers and has a screen
  running && [ -n "$(sock)" ] && [ -n "$(sig)" ] &&
    XDG_RUNTIME_DIR=$dir HYPRLAND_INSTANCE_SIGNATURE=$(sig) hyprctl monitors -j 2>/dev/null | grep -q '"name"'
}

stop() {
  running || return 0
  local pid; pid=$(cat "$dir/pid"); kill "$pid"
  for _ in $(seq 50); do running || { rm -rf "$dir"; return 0; }; sleep .1; done
  echo "Hyprland $pid did not stop" >&2; return 1
}

launch() {
  rm -rf "$dir"; mkdir -m 700 "$dir"
  echo 'hl.config({ misc = { disable_hyprland_logo = true }, animations = { enabled = false } })' > "$dir/hyprland.lua"
  cat > "$dir/bus.conf" <<X
<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN" "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig>
  <type>session</type>
  <listen>unix:dir=$dir</listen>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow eavesdrop="true"/>
    <allow own="*"/>
  </policy>
</busconfig>
X
  hyprctl dispatch "hl.dsp.exec_cmd(\"$self _run\", { workspace = \"special:claude silent\", no_initial_focus = true })" >/dev/null
  for _ in $(seq 20); do ready && return 0; sleep .1; done
  return 1
}

# Its own window is hidden, so that screen never refreshes and grim would hang on it.
add_screen() (
  export XDG_RUNTIME_DIR=$dir HYPRLAND_INSTANCE_SIGNATURE=$(sig)
  hyprctl output create headless T1 >/dev/null
  hyprctl eval 'hl.monitor({output="T1",mode="1600x900@60",position="0x0",scale=1}) hl.config({general={gaps_out=0,gaps_in=0,border_size=0},decoration={rounding=0}})' >/dev/null
  hyprctl dispatch 'hl.dsp.focus({monitor="T1"})' >/dev/null
  for _ in $(seq 30); do
    hyprctl monitors -j | tr -d ' \n' | grep -q '"name":"T1".*"width":1600,' && return 0; sleep .1
  done
  return 1
)

case ${1:-} in
start)
  running && { echo "already running"; exit 0; }
  # A nested Hyprland often hangs while starting (normal: 0.4 s), so try again.
  for _ in $(seq 8); do
    launch && add_screen && { echo started; exit 0; }
    stop
  done
  echo "the hidden desktop did not start in 8 tries" >&2; exit 1 ;;
_run)  # started by the real Hyprland
  export WAYLAND_DISPLAY=$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY XDG_RUNTIME_DIR=$dir
  # Leave the owner's systemd session alone.
  export HYPRLAND_NO_SD_VARS=1 HYPRLAND_NO_SD_NOTIFY=1 HYPRLAND_NO_SD_TARGET=1 HYPRLAND_NO_CRASHREPORTER=1
  unset DISPLAY HYPRLAND_INSTANCE_SIGNATURE DBUS_SESSION_BUS_ADDRESS
  exec dbus-run-session --config-file="$dir/bus.conf" -- \
    sh -c 'echo "$DBUS_SESSION_BUS_ADDRESS" > "$1/bus" && echo $$ > "$1/pid" && exec Hyprland -c "$1/hyprland.lua"' sh "$dir" > "$dir/log" 2>&1 ;;
env)
  running || { echo 'echo "hidden desktop is not running" >&2; false'; exit 1; }
  echo "unset DISPLAY; export XDG_RUNTIME_DIR='$dir' WAYLAND_DISPLAY='$(sock)' HYPRLAND_INSTANCE_SIGNATURE='$(sig)' DBUS_SESSION_BUS_ADDRESS='$(cat "$dir/bus")'" ;;
stop)
  running || { echo "not running"; exit 0; }
  stop && echo stopped ;;
*) sed -n '2,13s/^# \{0,1\}//p' "$self"; exit 2 ;;
esac
