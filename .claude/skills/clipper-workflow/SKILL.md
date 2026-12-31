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
- Bug reports with logs come in through the app: list and open them with the `clipper` MCP server
  (`reports`, `report`), delete one with `report_done` when it is solved. Older ones: `gh issue list`.
- The owner often **dictates by voice**: expect speech-to-text slips and read
  them in context ("testpult" = test build, "EV 1" = AV1, "Blip transfer" = the
  Blip app, "Watts Nieuw" = What's new). Ask only when two readings lead to
  different work.
- "Everything is broken after the update": get the log before guessing. The
  symptom the owner names (here: the data-folder rename) may not be the cause
  (it was a deadlock in `get_settings`); `ui: error:` lines show page crashes.
  A log may come from a tester's PC (user name in the paths); the owner can copy
  it from the laptop with `scp`.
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
- **Nothing may shift** when state changes (owner, repeatedly): filters,
  counts and toolbars keep their size (`zero` chips instead of removing them,
  tabular numbers, fixed widths, `scrollbar-gutter:stable`, six calendar rows).
  Things that appear or change size **animate** (grow in, fade out, width
  transitions; skipped with reduced motion). Dates in en-GB, durations as m:ss.

## 3. Check before saying it works

Run all of these after a batch (long ones in the background):

```sh
cd src-tauri
cargo xwin check --tests --target x86_64-pc-windows-msvc   # Windows code + Windows-only tests (Linux `cargo check` skips them)
cargo test                                          # unit tests (+ changelog entry check)
../scripts/p2p-test.py [--vm | --relay]             # sending clips between two PCs, after changes there
cd .. && node --check ui/main.js ui/setup.js ui/editor.js ui/toast.js
scripts/ui-preview/test.sh   # the big editor: known bugs + random edits, preview against export
```

- **UI changes: look at them.** `scripts/ui-preview/shot.sh out.png ['js']`
  renders `ui/` in headless Chromium with a fake backend
  (`scripts/ui-preview/mock.js`; change state with `MOCK='MOCK.get_status.buffer=true'`).
  Also check at the smallest size the page gets with Windows display scaling:
  `SIZE=640,626 scripts/ui-preview/shot.sh …` (nothing may be cut off there; long
  lists may scroll).
  Open a menu or a view with the JS argument (`'openSettings()'`,
  `'setupOpen(); su.step=1; suShow()'`). Crop/zoom with `magick` and read the image.
  Preview traps: headless Chromium has `prefers-reduced-motion` on (override
  `matchMedia` to see an animation); rAF-driven code doesn't run under virtual
  time; `MOCK.get_settings` is one shared object, so a "did it change" check needs
  `MOCK.get_settings=()=>JSON.parse(JSON.stringify(base))`. Never commit the
  owner's own `scripts/ui-preview/mock.js` edits or `open.sh`.
- **The real window on Linux** (drag, scrubbing, theme): run it in a hidden Hyprland
  with `scripts/ui-preview/hidden-desktop.sh start`, `env` and `stop` (usage at the top
  of the file). Don't write your own launcher with a plain `dbus-run-session`: each
  time that closes, a second portal crashes and the owner gets a crash notification.
- Network code (updater): probe the real service with a temporary `#[ignore]`
  test (`cargo test --lib <name> -- --ignored --nocapture`), then remove it
  (`git checkout -- file`). Count GitHub API quota with
  `curl -s https://api.github.com/rate_limit`.
- **Windows behaviour: test it in the Windows VM** (`scripts/vm/README.md`).
  It is the agents' own machine on Prism; the owner never touches it. For any
  change to OBS, hotkeys, capture, audio, the tray, the installer/updater, data
  folders or WebView2 rendering: `vm.sh up`, build (`vm.sh build`, in hc),
  `vm.sh deploy`, `vm.sh start --fresh --skip-setup`, `vm.sh game 120`,
  `vm.sh key f8`, then `vm.sh log`, `vm.sh fetch` (streams + loudness per track)
  and `vm.sh shot` to look. `vm.sh down` when done. Before a test build, run at
  least that clip path once on the new build.
  VM traps: start programs through `vm.sh start`/`desk` (a starter that exits
  at once makes Windows kill the new program with 0xc0000142); the UAC prompt
  only takes keys (`key enter` = No, `key alt y` = Yes); snapshot `clean`
  has the too-old VC++ runtime 14.38, `base` the current one, UAC on in both.
- Be honest about what was not verified. The VM has no real GPU (x264 only: no
  NVENC/AMF/AV1/HDR), no anti-cheat games, one 100 % monitor. Say so, and put
  those in the test points.
- Add a unit test for new pure logic (settings migration, parsing, layout math).

## 4. Review on a pull request (Mergestorm Vortex)

Since 2026-12-18 (owner) every batch reaches `main` through a pull request, so
it gets the Windows CI run **and** a Mergestorm Vortex review before a release.

1. Work on a branch per batch (`batch/X.Y.Z`), not on `main`. On "release X",
   write the `CHANGELOG.md` entry (`## X.Y.Z`, for players) and commit on that
   branch with a message that lists the changes, push it, and open a PR to `main`
   (`gh pr create`, English title and body; the body lists the changes).
2. Vortex reviews the PR by itself (auto review). Read it with the mergestorm
   MCP: `review_wait_pr` (owner `Jeremy0538`, repo `clipper`, `after_sha` = the
   head you pushed; call again while it is in progress). CI: `gh pr checks`.
3. Every finding, one by one:
   - **Real bug:** fix it locally, run the checks of step 3 again, push, and
     wait for the new pass (`after_sha` = the new head).
   - **Wrong or not actionable** (verified in the code, e.g. it misses a gotcha
     from CLAUDE.md): `review_dismiss` at the live `head_sha` with a reason
     that says why.
   - **Clashes with a product decision in CLAUDE.md, or needs a design choice,
     or is a "Decision required" finding:** leave it open and ask the owner.
     Decline or defer a finding only when the owner said so; quote them in the
     dismiss reason. Never decline on your own judgment.
   - Vortex can't judge Windows behaviour (OBS, hotkeys, tray): a fix for such a
     finding goes into the release notes' test points.
   - Findings are **carried** to later heads (`offDiff` with `carriedFromSha`)
     even when the code is gone: check each at the live head, and dismiss a
     stale or already-fixed one with a reason that says where it was fixed.
   - Re-read your own fix for new failure modes after every review round (an
     AV1 fallback once nearly made OBS restart forever); Vortex reviews each push.
4. When CI is green and no finding is open, merge (`gh pr merge --merge
   --delete-branch`), then `git switch main && git pull` before releasing.
   Merge only for a batch the owner asked to release.
- Cyclone (Mergestorm's agent that pushes fixes) stays off: it can't test on
  Windows. Auto patch, auto land, stacks and Surge are off too (Surge would move
  CI off the Windows runner). Start Cyclone by hand only when the owner asks.
- A **full-repo review**: push an orphan commit with an empty tree as
  `review/empty` and the code (no lock files/images) as `review/all`, open a PR
  `review/all` → `review/empty`, read the review, then close it and delete both
  branches. CI only runs on PRs into `main`, so this PR gets no failing run.
- Waiting: `review_wait_pr` returns after ≤45 s; call it again while
  `in_progress` (a pass takes ~1–5 min). CI: `gh run watch <id> --exit-status`
  for the run of the pushed head (`gh run list --branch <b> --json databaseId,headSha`).
- The free plan has 40 review credits a month (`credits` shows what's left).
  Tiny fixes may go straight to `main` without a PR when the owner says so;
  mention it when credits run low.
- Review settings are pinned on the repo (`repo_settings_get Jeremy0538/clipper`:
  auto review on, auto patch/land and issue review off); the rest comes from the
  account (`settings_get`). The findings check is `neutral`, so open findings
  don't block the merge button: you do.

## 5. Release (test build or for everyone)

1. On `main`, after the PR from step 4 is merged (CHANGELOG entry and the
   commit with the changes are already in it).
2. Check `git log -1` is the merge and `git status` is clean.
3. `scripts/release.sh X.Y.Z-test.N "notes"` for a test build (pre-release),
   `scripts/release.sh X.Y.Z "notes"` for a release everyone gets (owner,
   2026-12-19: every X.Y.Z, also a patch, goes to everyone; test builds have
   `-test.N`). Untested Windows work goes out as a test build first. The CHANGELOG
   needs a `## <that version>` heading. The notes say what changed **and, for a
   test build, a numbered list of what to test**, including risky parts and known
   limits. release.sh builds the exe, commits "Release …", moves `test`, pushes
   and creates the GitHub release with `clipper.exe`.
   Note: it commits the version bump on the current branch but pushes the local
   `main` branch, so run it on `main` (step 4 ends there).
   Run it in Herdr (`hc run --bg --name clipper-releaseN --cwd "$PWD" --
   scripts/release.sh … "$(cat notes.md)"`, then `hc wait`, `hc read`, `hc rm`):
   the build takes minutes.
4. Check: `gh release view v<version> --json isPrerelease,assets` (pre-release
   only for `-test.N`; assets `clipper.exe` **and** `clipper.exe.sha256`, which
   the updater reads instead of GitHub's rate-limited API) and
   `git ls-remote origin main test` (both on the release commit).
5. Tell the owner: link, what is in it, and the test points. The owner updates
   in the app (Settings → Updates, "Include test builds" on) and reports back.

## 6. After a release

- Don't start the next big planned build until the owner has tested the
  previous one, unless they ask for it.
- Don't add test checklists to Todoist (owner, 2026-11-07).
- A test build that breaks the app (settings don't load, recorder hangs) gets a
  hotfix test build right away, before anything else in the queue.
- Bugs found in testing go out as the next test build (`-test.N+1`); once the
  owner is happy, the same version without the suffix goes to everyone.

## Mistakes made before (avoid them)

- `sed -i 'Ns/.*/…/'` on a line number that moved replaced the wrong line;
  check with `git diff` after scripted edits, and prefer exact-text edits.
- A UI that closed menus on `resize` looked broken only in the headless
  preview (mock.js ignores resize listeners for that reason).
- Saying "works" from a mock screenshot when the real path (OBS, Windows API)
  was never run. Separate "compiles + looks right" from "tested on Windows".
- **Two locks of the same `std::sync::Mutex` in one statement** (e.g. two
  struct fields that each call `.lock()`, or a field plus a helper that locks)
  deadlock: a temporary guard lives to the end of the statement. 0.8.3-test.2
  froze Settings and the recorder this way. Read locked values into locals first.
- An encoder/feature OBS may not have must never reach its profile (a hidden
  OBS error dialog can hang it): check OBS's log ("Available Encoders") first.
