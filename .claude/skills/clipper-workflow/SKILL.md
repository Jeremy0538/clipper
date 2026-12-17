---
name: clipper-workflow
description: How work on Clipper is done, from tester feedback to a published test build. Use when picking up feedback or a bug report (screenshots, Discord messages, Todoist/GitHub reports), planning a batch of changes, checking a UI change, writing the changelog, or releasing a test build. Read CLAUDE.md first; this adds the working method on top of it.
---

# Working on Clipper

CLAUDE.md describes the app, the build and the gotchas. This is the loop we
work in, learned over many test builds. Follow it unless the owner says otherwise.

## 1. Feedback comes in

- The owner relays tester feedback, mostly as **screenshots of Discord
  messages, in Dutch**, often several in a row while you work. Each one is a
  request: handle all of them, also the ones sent mid-task. Keep a short list
  and say which ones are done.
- Bug reports with logs come via Todoist (owner) or GitHub issues (others):
  read the log comments first (`gh issue list`).
- A screenshot shows a symptom, not always the cause. Find the code first
  (`grep` for the UI text) before deciding what to change.
- Product decisions are the owner's. When feedback conflicts with "Product
  decisions" in CLAUDE.md, or several designs are possible, **ask before
  building**. For a long proposal (a markdown with many points), ask one
  question at a time with the question tool, with a recommended option first,
  then write a plan split into test builds, then build.
- When the owner decides something lasting, record it in CLAUDE.md under
  "Product decisions" with the date, in the same commit.

## 2. Build a batch, don't commit yet

- The owner often says "wait with committing": collect several changes
  locally and commit only when told. "Release X" means commit + release.
- Keep one test build testable in one sitting; split big work (e.g. a new
  capture model) into separate builds and say what comes in which.
- UI text, code, comments and commits are English; talk to the owner in Dutch.
- Follow the design rules already in `ui/style.css`: one accent colour, press
  feedback (every click gets the `tap` animation from the listener in main.js:
  buttons to 96 %, thumbnails/cards in `SOFT_TAP` to 98.5 %, ease-out, no bounce or
  overshoot (owner, 2026-12-16); rows with a switch don't dip), entrances from 97 %, no thin small text, focus ring
  kept, button text on one line, own menus instead of `<select>` where icons
  or styling matter (Windows draws `<select>` lists itself).

## 3. Check before saying it works

Run all of these after a batch (long ones in the background):

```sh
cd src-tauri
cargo xwin check --tests --target x86_64-pc-windows-msvc   # Windows code + Windows-only tests (Linux `cargo check` skips them)
cargo test                                          # unit tests (+ changelog entry check)
cd .. && node --check ui/main.js ui/setup.js ui/editor.js ui/toast.js
```

- **UI changes: look at them.** `scripts/ui-preview/shot.sh out.png ['js']`
  renders `ui/` in headless Chromium with a fake backend
  (`scripts/ui-preview/mock.js`; change state with `MOCK='MOCK.get_status.buffer=true'`).
  Also check at the smallest size the page gets with Windows display scaling:
  `SIZE=960,626 scripts/ui-preview/shot.sh …` (nothing may be cut off there; long
  lists may scroll).
  Open a menu or a view with the JS argument (`'openSettings()'`,
  `'setupOpen(); su.step=1; suShow()'`). Crop/zoom with `magick` and read the image.
- Be honest about what was not verified: OBS, hotkeys, the tray, icons from
  exes, WebView2 rendering only run on Windows. Say so, and put those in the
  test points.
- Add a unit test for new pure logic (settings migration, parsing, layout math).

## 4. Release a test build

1. `CHANGELOG.md`: lines under `## X.Y.Z` for players (what they notice, not
   how). The next patch number is a test build; `X.Y.0` is stable (see CLAUDE.md).
2. Commit with a message that lists the changes.
3. `scripts/release.sh X.Y.Z "notes"`. The notes say what changed **and a
   numbered list of what to test**, including risky parts and known limits.
   release.sh builds the exe, commits "Release X.Y.Z", moves `test`, pushes
   and creates the GitHub pre-release with `clipper.exe`.
   Note: it pushes the local `main` branch as it is, not your current branch;
   push your work branch yourself (`git push`).
4. Check: `gh release view vX.Y.Z --json isPrerelease,assets`.
5. Tell the owner: link, what is in it, and the test points. The owner updates
   in the app (Settings → Updates, "Include test builds" on) and reports back.

## 5. After a release

- Don't start the next big planned build until the owner has tested the
  previous one, unless they ask for it.
- Don't add test checklists to Todoist (owner, 2026-11-07).
- Bugs found in testing go out as the next patch number.

## Mistakes made before (avoid them)

- `sed -i 'Ns/.*/…/'` on a line number that moved replaced the wrong line;
  check with `git diff` after scripted edits, and prefer exact-text edits.
- A UI that closed menus on `resize` looked broken only in the headless
  preview (mock.js ignores resize listeners for that reason).
- Saying "works" from a mock screenshot when the real path (OBS, Windows API)
  was never run. Separate "compiles + looks right" from "tested on Windows".
