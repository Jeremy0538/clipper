#!/usr/bin/env bash
# Render every Clipper icon from the logo source.
#   src-tauri/icons/source/clipper.svg   the logo (blue tile, white replay arrow + play)
# Needs rsvg-convert and ImageMagick 7 (magick). Run from anywhere: scripts/icons.sh
set -euo pipefail
cd "$(dirname "$0")/.."
src=src-tauri/icons/source/clipper.svg
out=src-tauri/icons
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT

big() { rsvg-convert -w "$1" -h "$1" "$src" -o "$2"; }
# Small sizes: the same logo, drawn big and scaled down (sharper than drawing it at 16 px).
# No simplified small logo (owner, 2026-12-20): Windows picks 16/24 px on a 100 % screen and
# 32+ on a scaled one, so a different small design made the logo change between screens.
little() { rsvg-convert -w 256 -h 256 "$src" -o "$2.big.png"; magick "$2.big.png" -filter Lanczos -resize "$1x$1" "$2"; }
# Grey copy (clipping off / waiting): no colour, a little darker so it reads as "off".
grey() { magick "$1" -modulate 85,0,100 "$2"; }

# App icons (window, taskbar, exe).
big 512 "$out/icon.png"
big 256 "$out/128x128@2x.png"
big 128 "$out/128x128.png"
big 32 "$out/32x32.png"
for s in 16 24; do little $s "$tmp/$s.png"; done
for s in 32 48 64 256; do big $s "$tmp/$s.png"; done
magick "$tmp"/{16,24,32,48,64,256}.png "$out/icon.ico"

# Tray: normal = 32x32.png; recording = the logo with a red dot; off = grey.
big 512 "$tmp/rec.png"
magick "$tmp/rec.png" -fill '#e5484d' -stroke white -strokewidth 28 -draw 'circle 404,404 404,312' \
  -resize 32x32 "$out/tray-recording.png"
grey "$out/32x32.png" "$out/tray-off.png"

# The page: title bar (16 px), pop-ups (34 px), dock while idle (40 px); big enough for 200 % scaling.
big 128 ui/logo.png
big 128 "$tmp/idle.png"; grey "$tmp/idle.png" ui/icons/idle.png

echo "icons rendered from $src"
