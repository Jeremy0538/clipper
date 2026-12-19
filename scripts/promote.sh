#!/usr/bin/env bash
# Make an X.Y.Z that was published as a pre-release the release everyone gets
# (since 2026-12-19 release.sh publishes X.Y.Z for everyone itself; this is for
# one that went out as a pre-release anyway):
#   scripts/promote.sh 0.8.1
# Its notes become the CHANGELOG.md entries since the previous stable
# release (the same text the app shows under "What's new").
set -euo pipefail
cd "$(dirname "$0")/.."
ver="${1:?usage: scripts/promote.sh X.Y.Z}"
# Version rule: X.Y.Z-test.N stay test builds.
[[ $ver =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "only X.Y.Z can be a release for everyone; $ver is a test build" >&2; exit 1; }
# The newest stable release *before* this one (so re-running promote for a
# version that is already stable doesn't end up with empty notes).
prev="$(gh release list --exclude-pre-releases --limit 100 --json tagName -q '.[].tagName' | python3 -c '
import sys
ver = tuple(map(int, sys.argv[1].split(".")))
vs = [tuple(map(int, t.strip().lstrip("v").split("."))) for t in sys.stdin if t.strip()]
older = [v for v in vs if v < ver]
print(".".join(map(str, max(older))) if older else "")
' "$ver")"
# Never move "latest" backwards: stable users only see /releases/latest, so an
# older release there would hide the newer stable from them.
newer="$(gh release list --exclude-pre-releases --limit 100 --json tagName -q '.[].tagName' | python3 -c '
import sys
ver = tuple(map(int, sys.argv[1].split(".")))
vs = [tuple(map(int, t.strip().lstrip("v").split("."))) for t in sys.stdin if t.strip()]
print(".".join(map(str, max(v for v in vs if v > ver))) if any(v > ver for v in vs) else "")
' "$ver")"
[[ -z $newer ]] || { echo "$newer is already a newer stable release; not promoting $ver" >&2; exit 1; }
notes="$(python3 - "$prev" "$ver" <<'PY'
import re, sys
# (X, Y, Z, 1, 0) for a release, (X, Y, Z, 0, N) for X.Y.Z-test.N (comes before X.Y.Z).
key = lambda v: tuple(map(int, v.split("."))) + (1, 0)
prev, ver = (key(v) if v else (0, 0, 0, 1, 0) for v in sys.argv[1:3])
out, keep = [], False
for line in open("CHANGELOG.md", encoding="utf-8"):
    m = re.match(r"## (\d+)\.(\d+)\.(\d+)(?:-test\.(\d+))?\s*$", line)
    if m:
        x, y, z, t = m.groups()
        v = (int(x), int(y), int(z)) + ((0, int(t)) if t else (1, 0))
        keep = prev < v <= ver
        if keep:
            out.append(f"### {line[3:].strip()}\n")
        continue
    if keep and line.startswith("- "):
        out.append(line)
print("## What's new\n\n" + "".join(out).strip() + "\n\n**Install or update:** download `clipper.exe` below, or update inside the app (Settings → Updates).")
PY
)"
echo "$notes"
gh release edit "v$ver" --prerelease=false --latest --notes "$notes"
gh release view "v$ver" --json url,isPrerelease
