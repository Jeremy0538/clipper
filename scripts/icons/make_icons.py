#!/usr/bin/env python3
"""Render every Clipper icon from one template (the outline logo, 2026-12-14).

The logo is line art: at 16-48 px the original 7/512 line disappears, so small
sizes get the same shapes with thicker lines. Needs rsvg-convert and magick.

    python3 scripts/icons/make_icons.py            # write all icon files
    python3 scripts/icons/make_icons.py --preview out.png
"""
import subprocess, sys, tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
ICONS = ROOT / "src-tauri" / "icons"
BLUE, GREY, RED = "#60cdff", "#8a9099", "#e5484d"

ARC = ("M426.771 172.709 A190 190 0 1 0 409.713 367.679 L419 375 Q431 384 432 368 "
       "L434 310 Q434.5 294 419 300 L364 320 Q348 326 361 336 L377.353 344.168 "
       "A150 150 0 1 1 390.819 190.244 A20 20 0 0 0 426.771 172.709 Z")
PLAY = "M195 200 Q195 178 214 189 L307 242 Q327 256 307 270 L214 323 Q195 334 195 312 Z"


def logo(line=7.0, border=6.0, color=BLUE, dot=None):
    """SVG of the logo. `line` = stroke of C and play, `border` = tile outline
    (0 = none), both in units of the 512 box. `dot` = colour of a status dot."""
    inset = max(border, 1) / 2
    tile = (f'<rect x="{inset}" y="{inset}" width="{512 - 2 * inset}" height="{512 - 2 * inset}" rx="86" fill="#000"'
            + (f' stroke="{color}" stroke-width="{border}"' if border else "") + "/>")
    # Thicker lines grow inwards and outwards: scale the drawing down a little so
    # they stay inside the tile.
    k = min(1.0, 1 - (line - 7) / 512 * 1.1)
    g = (f'<g transform="translate({256 * (1 - k)} {256 * (1 - k)}) scale({k})" stroke="{color}" '
         f'stroke-width="{line / k}" stroke-linecap="round" stroke-linejoin="round" fill="none">'
         f'<path d="{ARC}"/><path d="{PLAY}"/></g>')
    d = f'<circle cx="404" cy="108" r="92" fill="{dot}" stroke="#000" stroke-width="24"/>' if dot else ""
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512">{tile}{g}{d}</svg>\n'


# Per pixel size: (line, border). Large = the original drawing.
SIZES = {16: (44, 0), 24: (34, 0), 32: (26, 16), 48: (20, 12), 64: (16, 10), 128: (10, 8), 256: (7, 6)}


def style(px):
    """Line widths for a size: those of the nearest listed size at or above it."""
    return SIZES[min([s for s in SIZES if s >= px] or [256])]


def render(svg, px, out):
    with tempfile.NamedTemporaryFile("w", suffix=".svg", delete=False) as f:
        f.write(svg)
    subprocess.run(["rsvg-convert", "-w", str(px), "-h", str(px), f.name, "-o", str(out)], check=True)
    Path(f.name).unlink()


def main():
    tmp = Path(tempfile.mkdtemp())
    if "--preview" in sys.argv:
        out = sys.argv[sys.argv.index("--preview") + 1]
        parts = []
        for px in (16, 24, 32, 48, 256):
            p = tmp / f"p{px}.png"
            render(logo(*style(px)), px, p)
            parts += ["(", str(p), "-scale", f"{max(1, 128 // px) * 100}%", ")"]
        subprocess.run(["magick", *parts, "-background", "#3a3a3a", "-gravity", "center", "+append", out], check=True)
        return
    (ICONS / "logo.svg").write_text(logo(*SIZES[256]))
    (ICONS / "logo-16.svg").write_text(logo(*SIZES[16]))
    (ICONS / "tray-recording.svg").write_text(logo(*SIZES[32], dot=RED))
    for name, px in (("32x32.png", 32), ("128x128.png", 128), ("128x128@2x.png", 256), ("icon.png", 512)):
        render(logo(*style(px)), px, ICONS / name)
    render(logo(*SIZES[32], dot=RED), 32, ICONS / "tray-recording.png")
    render(logo(*SIZES[32], color=GREY), 32, ICONS / "tray-off.png")
    ico = []
    for px in (16, 24, 32, 48, 64, 256):
        p = tmp / f"i{px}.png"
        render(logo(*style(px)), px, p)
        ico.append(str(p))
    subprocess.run(["magick", *ico, str(ICONS / "icon.ico")], check=True)
    # The page: title bar (about 18 px) and the grey "on but waiting" mark in the dock.
    (ROOT / "ui" / "logo.svg").write_text(logo(*SIZES[24]))
    (ROOT / "ui" / "icons" / "idle.svg").write_text(logo(*SIZES[48], color=GREY))
    print("icons written; update the inline copy in ui/toast.html from ui/logo.svg")


if __name__ == "__main__":
    main()
