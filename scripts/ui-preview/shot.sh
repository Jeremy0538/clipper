#!/usr/bin/env bash
# Screenshot of the Clipper UI with a fake backend, in headless Chromium.
# WebKitGTK windows can't be grabbed on Linux, so this is how UI changes are checked.
#
#   scripts/ui-preview/shot.sh out.png                         # the clip library
#   scripts/ui-preview/shot.sh out.png 'openSettings()'        # run JS first (after 2.5 s)
#   MOCK='MOCK.get_status.buffer=true' scripts/ui-preview/shot.sh out.png   # other state
#   UI_LANG=nl scripts/ui-preview/shot.sh out.png              # in Dutch (ui/lang/nl.json)
#
# Notes: animations are off (--force-prefers-reduced-motion) so nothing is caught
# half-way. "resize" listeners are ignored (mock.js): headless Chromium resizes
# once while taking the screenshot, which would close open menus.
set -euo pipefail
out=$(realpath -m "$1"); js=${2:-}; size=${SIZE:-1100,720}
root=$(cd "$(dirname "$0")/../.." && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
cp -r "$root/ui" "$tmp/ui"; cp "$root/scripts/ui-preview/mock.js" "$tmp/mock.js"
lang=${UI_LANG:-en}
# What Rust injects before the page loads (i18n::init_script), and the language get_settings reports.
{ printf 'window.CLIPPER_I18N={lang:"%s",nl:' "$lang"; cat "$root/ui/lang/nl.json"; echo '};'; } > "$tmp/i18n-boot.js"
echo "MOCK.get_settings.language=\"$lang\";MOCK.get_settings.language_now=\"$lang\";" >> "$tmp/mock.js"
echo 'localStorage.setItem("clipper-editor", 1);' >> "$tmp/mock.js"   # no question about the editor; MOCK="localStorage.clear()" shows it
[ -n "${MOCK:-}" ] && echo "$MOCK;" >> "$tmp/mock.js"
sed -i 's#<link rel="stylesheet" href="style.css">#<link rel="stylesheet" href="style.css"><script src="../i18n-boot.js"></script><script src="../mock.js"></script>#' "$tmp/ui/index.html"
[ -n "$js" ] && echo "setTimeout(async () => { $js }, 2500);" >> "$tmp/ui/main.js"
browser=$(command -v chromium || command -v google-chrome-stable || command -v google-chrome)
"$browser" --headless --disable-gpu --no-sandbox --force-prefers-reduced-motion --window-size="$size" --force-device-scale-factor="${SCALE:-1}" --allow-file-access-from-files \
  --virtual-time-budget=4000 --screenshot="$out" "file://$tmp/ui/index.html" 2>/dev/null
echo "$out"
