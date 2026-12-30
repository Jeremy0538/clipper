#!/usr/bin/env bash
# Build the Windows and Linux programs and publish them as a release on the test branch.
# usage: scripts/release.sh 0.8.2 "What changed"          (a release for everyone)
#        scripts/release.sh 0.8.2-test.1 "What to test"   (a test build)
# Version rule (owner, 2026-12-19): every X.Y.Z is a normal release that everyone
# gets, also a patch with small fixes. Test builds carry "-test.N" and are
# published as pre-releases; by semver 0.8.2-test.1 comes before 0.8.2, so a
# tester moves on to the real 0.8.2 by itself.
# The in-app updater offers any release tagged vX.Y.Z(-test.N) newer than the
# running build (pre-releases only when "Include test builds" is on).
set -euo pipefail
# rustup (Windows target) may live in ~/.cargo instead of the system Rust.
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
# cargo-xwin is installed by `cargo install` into ~/.cargo/bin. `cargo xwin` finds it
# there by itself, but `tauri build --runner cargo-xwin` looks it up on PATH.
case ":$PATH:" in *":$HOME/.cargo/bin:"*) ;; *) export PATH="$HOME/.cargo/bin:$PATH" ;; esac
cd "$(dirname "$0")/.."
ver=${1:?version}; notes=${2:?notes}
# What changed comes from CHANGELOG.md, split in everyone, Windows and Linux: "notes" is only the introduction (and what to test).
[[ $ver =~ ^[0-9]+\.[0-9]+\.[0-9]+(-test\.[0-9]+)?$ ]] || { echo "version must be X.Y.Z or X.Y.Z-test.N" >&2; exit 1; }
[[ -z ${3:-} ]] || { echo "no flags: X.Y.Z is a release, X.Y.Z-test.N a test build" >&2; exit 1; }
if [[ $ver == *-test.* ]]; then flag=--prerelease; else flag=--latest; fi
# The release commit goes on main and main is what gets pushed: from any other
# branch, `test` and the release would point at a commit that isn't on main.
[[ $(git branch --show-current) == main ]] || { echo "run this on main (merge the batch PR first)" >&2; exit 1; }
# Every release needs its "What's new" entry (the app shows it after updating).
grep -qx "## $ver" CHANGELOG.md || { echo "CHANGELOG.md has no '## $ver' entry" >&2; exit 1; }
notes+=$'\n\n## What\'s new\n\n'"$(python3 scripts/notes.py "$ver")"
sed -i "0,/^version = \".*\"/s//version = \"$ver\"/" src-tauri/Cargo.toml
sed -i "s/\"version\": \"[^\"]*\"/\"version\": \"$ver\"/" src-tauri/tauri.conf.json
# Unit tests first (one of them checks the CHANGELOG entry for this version).
# Windows-only tests (#[cfg(windows)]) are skipped by the Linux run, so at least compile them;
# CI runs them on Windows and failed for 0.6.7-0.6.13 because only this was missing.
(cd src-tauri && cargo test -q && cargo xwin check -q --tests --target x86_64-pc-windows-msvc) || { git checkout -- src-tauri/Cargo.toml src-tauri/tauri.conf.json src-tauri/Cargo.lock; exit 1; }
log=src-tauri/target/release-build.log
if ! npx tauri build --runner cargo-xwin --target x86_64-pc-windows-msvc --no-bundle >"$log" 2>&1; then
  grep -E "^error" "$log" | head -20 || tail -30 "$log"
  git checkout -- src-tauri/Cargo.toml src-tauri/tauri.conf.json src-tauri/Cargo.lock
  exit 1
fi
grep "Built application" "$log" || true
exe=src-tauri/target/x86_64-pc-windows-msvc/release/clipper.exe
# The Linux program (gpu-screen-recorder instead of OBS): the updater there looks for this name.
if ! npx tauri build --no-bundle >"$log" 2>&1; then
  grep -E "^error" "$log" | head -20 || tail -30 "$log"
  git checkout -- src-tauri/Cargo.toml src-tauri/tauri.conf.json src-tauri/Cargo.lock
  exit 1
fi
[[ $(src-tauri/target/release/clipper --version) == "clipper $ver" ]] || { echo "the Linux build doesn't say it is $ver" >&2; exit 1; }
# Only the version bump: other edits in progress stay out of the release commit.
vfiles=(src-tauri/Cargo.toml src-tauri/tauri.conf.json src-tauri/Cargo.lock)
# Commit only these paths, also when other changes are staged.
# Unchanged = the version was already set (a re-run): no commit needed.
git diff --quiet HEAD -- "${vfiles[@]}" || git commit -qm "Release $ver" -- "${vfiles[@]}"
git branch -f test HEAD
git push -q origin main test
# The updater reads this checksum from github.com instead of GitHub's rate-limited API.
sumdir=$(mktemp -d)
(cd "$(dirname "$exe")" && sha256sum clipper.exe) > "$sumdir/clipper.exe.sha256"
cp src-tauri/target/release/clipper "$sumdir/clipper-linux-x86_64"
(cd "$sumdir" && sha256sum clipper-linux-x86_64 > clipper-linux-x86_64.sha256)
gh release create "v$ver" "$exe" "$sumdir/clipper.exe.sha256" "$sumdir/clipper-linux-x86_64" "$sumdir/clipper-linux-x86_64.sha256" --target test $flag --title "Clipper $ver" --notes "$notes"
rm -rf "$sumdir"
