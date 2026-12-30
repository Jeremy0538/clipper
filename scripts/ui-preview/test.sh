#!/usr/bin/env bash
# Tests of the editor's page code (ui/), in headless Chromium with the fake backend of mock.js.
#   scripts/ui-preview/test.sh [rounds] [first seed]     # random edits: more rounds find more
# The checks are in test.js. Needs chromium and node.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
cp -r "$root/ui" "$tmp/ui"; git -C "$root" show HEAD:scripts/ui-preview/mock.js > "$tmp/mock.js"
{ printf 'window.CLIPPER_I18N={lang:"en",nl:'; cat "$root/ui/lang/nl.json"; echo '};'; } > "$tmp/i18n-boot.js"
echo "window.ROUNDS=${1:-60};window.SEED=${2:-1};" >> "$tmp/mock.js"
cat "$root/scripts/ui-preview/test-mock.js" >> "$tmp/mock.js"
cp "$root/scripts/ui-preview/test.js" "$tmp/test.js"
sed -i 's#<link rel="stylesheet" href="style.css">#<link rel="stylesheet" href="style.css"><script src="../i18n-boot.js"></script><script src="../mock.js"></script>#; s#</body>#<script src="../test.js"></script></body>#' "$tmp/ui/index.html"
browser=$(command -v chromium || command -v google-chrome-stable || command -v google-chrome)
timeout 600 "$browser" --headless --disable-gpu --no-sandbox --allow-file-access-from-files --force-prefers-reduced-motion \
  --window-size=1400,900 --user-data-dir="$tmp/profile" --virtual-time-budget=2000000 --dump-dom "file://$tmp/ui/index.html" 2>/dev/null > "$tmp/out.html"
node -e '
const s = require("fs").readFileSync(process.argv[1], "utf8"), m = s.match(/<pre id="test-result">([^]*?)<\/pre>/);
if (!m) { console.error("the page gave no result"); process.exit(1); }
const t = m[1].replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&amp;/g, "&");
console.log(t); process.exit(/^FAIL/m.test(t) ? 1 : 0);' "$tmp/out.html"
