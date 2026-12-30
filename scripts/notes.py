#!/usr/bin/env python3
"""Release notes from CHANGELOG.md, with what is only for Windows or Linux under its own line.
  scripts/notes.py 0.10.0          that version
  scripts/notes.py 0.10.0 0.9.1    everything after 0.9.1, up to and including 0.10.0
A line that starts with "Windows: " or "Linux: " is for that system. The app's What's new does the same
(whatsNewParts in ui/main.js)."""
import pathlib, re, sys

def key(v):
    """X.Y.Z-test.N comes before X.Y.Z."""
    m = re.fullmatch(r"(\d+)\.(\d+)\.(\d+)(?:-test\.(\d+))?", v)
    return m and (int(m[1]), int(m[2]), int(m[3]), 0 if m[4] else 1, int(m[4] or 0))

def parts(items):
    out = {"": [], "Windows": [], "Linux": []}
    for i in items:
        m = re.match(r"(Windows|Linux): (.)(.*)", i, re.S)
        out[m[1] if m else ""].append(m[2].upper() + m[3] if m else i)
    return out

def notes(text, ver, prev=None):
    top, found = key(ver), []
    for block in re.split(r"^## ", text, flags=re.M)[1:]:
        head, *lines = block.splitlines()
        k = key(head.strip())
        if k and (key(prev) < k <= top if prev else k == top):
            found.append((head.strip(), parts([l[2:].strip() for l in lines if l.startswith("- ")])))
    out = []
    for head, p in found:
        if prev: out.append(f"## {head}")
        for name, items in p.items():
            if not items: continue
            if name: out.append(f"---\n\n### Only on {name}" if any(out) or p[""] else f"### Only on {name}")
            out.append("\n".join("- " + i for i in items))
    return "\n\n".join(out)

if __name__ == "__main__":
    text = "# x\n\n## 1.1.0\n- both\n- Linux: penguin\n- Windows: pane\n- Library: select like in Windows\n\n## 1.1.0-test.2\n- Linux: test\n\n## 1.0.0\n- old\n"
    assert notes(text, "1.1.0") == "- both\n- Library: select like in Windows\n\n---\n\n### Only on Windows\n\n- Pane\n\n---\n\n### Only on Linux\n\n- Penguin"
    assert notes(text, "1.1.0-test.2") == "### Only on Linux\n\n- Test"
    assert "old" not in notes(text, "1.1.0", "1.0.0") and "## 1.1.0-test.2" in notes(text, "1.1.0", "1.0.0")
    if len(sys.argv) > 1:
        print(notes((pathlib.Path(__file__).resolve().parent.parent / "CHANGELOG.md").read_text("utf-8"), *sys.argv[1:3]))
