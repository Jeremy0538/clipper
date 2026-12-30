#!/usr/bin/env bash
# Makes the pictures of the README (docs/images) and of What's new (ui/whatsnew/0.10.0) again, from the page
# as it is now. Run it when the look changes:
#   scripts/ui-preview/demo.sh
# The clips in them: demo.js, with the stills in demo/. Needs chromium, rsvg-convert, imagemagick.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd); here=$root/scripts/ui-preview
art=$(mktemp -d); trap 'rm -rf "$art"' EXIT
cp "$here"/demo/* "$art"
# The timeline's strips: eight pictures next to each other. And a sound wave.
for f in "$here"/demo/*.jpg; do f=$(basename "$f" .jpg)
  magick "$art/$f.jpg" -resize 128x72! "$art/s.png"
  magick $(for k in 0 1 2 3 4 5 6 7; do echo "( $art/s.png -distort SRT $((k % 4 - 2)),$((k % 3 - 1)),1.0$((k % 5)),0 )"; done) +append -quality 88 "$art/$f-strip.jpg"
done
python3 - "$art" <<'P'
import math, random, subprocess, sys
R = random.Random(5)
b = "".join(f'<rect x="{x}" y="{32 - h:.1f}" width="3" height="{2 * h:.1f}"/>' for x in range(0, 3000, 4) for h in [3 + 26 * abs(math.sin(x / 97) * math.sin(x / 31)) * (.4 + .6 * R.random())])
open(sys.argv[1] + "/w.svg", "w").write(f'<svg xmlns="http://www.w3.org/2000/svg" width="3000" height="64" fill="#fff">{b}</svg>')
subprocess.run(["rsvg-convert", "-o", sys.argv[1] + "/wave.png", sys.argv[1] + "/w.svg"], check=True)
P
new=$root/ui/whatsnew/0.10.0; mkdir -p "$root/docs/images" "$new"
shot() {  # name, size, theme, JS
  MOCK="window.DEMO_ART='file://$art';MOCK.get_settings.theme='$3';$(cat "$here/demo.js")" SIZE=$2 SCALE=2 "$here/shot.sh" "$art/$1.png" "$4" >/dev/null
  magick "$art/$1.png" -quality 86 "$root/docs/images/$1.webp"
  magick "$art/$1.png" -resize 1100x720! -quality 82 "$new/$1.jpg"
}
shot library 1200,785 dark "" &
shot editor 1440,943 dark "await demoEditor();" &
shot settings 1200,785 dark "await demoAudio();" &
wait
ls -la "$root/docs/images" "$new"
