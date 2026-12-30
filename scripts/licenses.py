#!/usr/bin/env python3
"""Writes THIRD-PARTY.txt: the libraries inside Clipper (Windows and Linux) with their licence texts.
Run it after changing dependencies. The app shows the file (Settings, Help, Licences)."""
import collections, json, pathlib, re, subprocess

root = pathlib.Path(__file__).resolve().parent.parent
def cargo(*a): return subprocess.run(["cargo", *a], cwd=root / "src-tauri", check=True, capture_output=True, text=True).stdout

used = set()
for t in ("x86_64-pc-windows-msvc", "x86_64-unknown-linux-gnu"):
    for l in cargo("tree", "--locked", "-e", "normal", "--target", t, "--prefix", "none", "--format", "{p}").splitlines():
        used.add(tuple(l.split()[:2]))
texts, bare = collections.defaultdict(list), []
for p in json.loads(cargo("metadata", "--locked", "--format-version", "1"))["packages"]:
    if (p["name"], "v" + p["version"]) not in used or p["name"] == "clipper": continue
    who = f"{p['name']} {p['version']} ({p['license'] or 'see below'})"
    files = sorted(f for f in pathlib.Path(p["manifest_path"]).parent.iterdir() if f.is_file() and re.match(r"(?i)(licen[cs]e|copying|notice|unlicense)", f.name))
    # Of a choice, MIT is the one Clipper takes.
    mit = [f for f in files if "mit" in f.name.lower()] if re.search(r"\bMIT\b", p["license"] or "") else []
    for f in mit or files: texts[f.read_text("utf-8", "replace").strip()].append(who)
    if not files: bare.append(f"{who}  {p['repository'] or ''}  {', '.join(p['authors'])}")
fonts = sorted((root / "ui/fonts").glob("*.txt"))
out = ["""Clipper is made by Jeremy Klootwijk and has the MIT licence (see LICENSE).

PROGRAMS CLIPPER USES
They are separate programs with their own licences, not part of Clipper. Clipper downloads them, unchanged,
from the addresses below (Windows), or uses the ones you installed (Linux).

OBS Studio, by Lain Bailey and the OBS contributors. GNU GPL, version 2 or later. Records your clips on Windows.
  https://obsproject.com   source: https://github.com/obsproject/obs-studio
FFmpeg, by the FFmpeg developers. GNU GPL, version 3 (this build). Edits and exports your clips.
  https://ffmpeg.org   Windows build by Gyan Doshi: https://www.gyan.dev/ffmpeg/builds/
gpu-screen-recorder, by dec05eba. GNU GPL, version 3. Records your clips on Linux.
  https://git.dec05eba.com/gpu-screen-recorder/about/

INSIDE CLIPPER
Noise suppression model "beguiling-drafter" by Gregor Richards: https://github.com/GregorR/rnnoise-models
Fonts: """ + ", ".join(sorted(f.stem for f in (root / "ui/fonts").glob("*.ttf"))) + """. Their licences are below.
Libraries: below, with their licence texts."""]
for f in fonts: texts[f.read_text("utf-8", "replace").strip()].append("Font: " + re.split(r"-(OFL|LICENSE)", f.name)[0])
if bare: out.append("These come without a licence file; the licence is the one named here:\n" + "\n".join(sorted(bare)))
for t, who in sorted(texts.items(), key=lambda x: x[1][0].lower()): out.append("=" * 100 + "\n" + "\n".join(sorted(who)) + "\n\n" + t)
(root / "THIRD-PARTY.txt").write_text("\n\n".join(out) + "\n", "utf-8")
print(len(used) - 1, "libraries,", len(texts), "texts,", len(bare), "without a file")
