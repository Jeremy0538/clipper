#!/usr/bin/env python3
"""Tests sending clips from PC to PC over the real internet, without anyone clicking.
  scripts/p2p-test.py                 an editor and a friend on this PC
  scripts/p2p-test.py --vm            the friend is Windows in the test VM (scripts/vm/vm.sh up first)
  scripts/p2p-test.py --relay         no direct way: everything through iroh's slow server
Asks to connect, tries wrong digits, sends clips with a camera, kills the friend halfway a clip and starts
it again, sends the finished video back, and lets a stranger try. The sides are src-tauri/src/p2p_live.rs."""
import argparse, json, pathlib, queue, subprocess, sys, tempfile, threading, time

ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
ap.add_argument("--vm", action="store_true"); ap.add_argument("--relay", action="store_true")
arg = ap.parse_args()
root = pathlib.Path(__file__).resolve().parent.parent
keys = pathlib.Path.home() / "VMs/clipper-test"
SSH = ["-i", str(keys / "id_ed25519"), "-o", f"UserKnownHostsFile={keys / 'known_hosts'}", "-o", "LogLevel=ERROR"]
WIN = r"C:\clipper-test\p2p"
TEST = ["p2p_live::side", "--exact", "--ignored", "--nocapture"]
running = []

def build(*how):
    out = subprocess.run(["cargo", *how, "--no-run", "--lib", "--message-format=json"], cwd=root / "src-tauri", stdout=subprocess.PIPE, check=True, text=True).stdout
    return [m["executable"] for m in map(json.loads, (l for l in out.splitlines() if l.startswith("{"))) if m.get("executable")][-1]

def vm(cmd, **k): return subprocess.run(["ssh", *SSH, "-p", "2222", "Quickemu@127.0.0.1", cmd], text=True, **k)

class Side:
    def __init__(self, role, where, code=""):
        self.name, self.where, self.lines, self.new = role, where, [], queue.Queue()
        env = {"P2P_ROLE": role, "P2P_CODE": code, **({"P2P_RELAY": "1"} if arg.relay else {})}
        if where == "vm":
            env["P2P_DIR"] = rf"{WIN}\{role}"
            cmd = ["ssh", *SSH, "-p", "2222", "Quickemu@127.0.0.1", "; ".join(f"$env:{k}='{v}'" for k, v in env.items()) + rf"; & {WIN}\side.exe " + " ".join(TEST)]
            self.p = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, bufsize=1)
        else:
            import os
            env["P2P_DIR"] = str(tmp / role)
            self.p = subprocess.Popen([exe, *TEST], env={**os.environ, **env}, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, bufsize=1)
        running.append(self)
        threading.Thread(target=self.read, daemon=True).start()
    def read(self):
        for l in self.p.stdout: self.new.put(l.strip())
        self.new.put(None)
    def say(self, l): self.p.stdin.write(l + "\n"); self.p.stdin.flush()
    def wait(self, *start, secs=60):
        """The words after `start` of the first line that begins with it, also when it came already."""
        want, end = ["P2P", *start], time.time() + secs
        while True:
            for l in self.lines:
                w = l[l.find("P2P "):].split() if "P2P " in l else []
                if w[:len(want)] == want: return w[len(want):]
            try: l = self.new.get(timeout=max(0.01, end - time.time()))
            except queue.Empty: l = None
            if l is None: raise SystemExit(f"FAIL {self.name} ({self.where}): never said {' '.join(start)}\n  " + "\n  ".join(self.lines[-15:]))
            self.lines.append(l)
    def kill(self):
        if self.where == "vm": vm("Stop-Process -Name side -Force -EA SilentlyContinue")
        self.p.kill(); self.p.wait()

t0 = time.time()
def ok(s): print(f"ok   {time.time() - t0:5.1f} s  {s}", flush=True)

exe = build("test")
friend_at = "vm" if arg.vm else "here"
if arg.vm:
    win = build("xwin", "test", "--target", "x86_64-pc-windows-msvc")
    vm(f"Stop-Process -Name side -Force -EA SilentlyContinue; Remove-Item -Recurse -Force {WIN} -EA SilentlyContinue; New-Item -ItemType Directory -Force {WIN} | Out-Null; exit 0", check=True)
    subprocess.run(["scp", "-q", *SSH, "-P", "2222", win, "Quickemu@127.0.0.1:C:/clipper-test/p2p/side.exe"], check=True)
small = 300 if arg.relay else 5000   # KB; that server does about 50 KB a second
t0 = time.time()
with tempfile.TemporaryDirectory(prefix="clipper-p2p-") as d:
    tmp = pathlib.Path(d)
    try:
        editor = Side("editor", "here"); code = editor.wait("ME")[0]
        friend = Side("friend", friend_at, code); me = friend.wait("ME")[0]
        editor.wait("FRIEND", me, "Asking"); digits = friend.wait("GATE", "Waiting")[0]
        ok("the friend finds the editor by the code")
        editor.say(f"allow {me} {(int(digits) + 1) % 10**6:06}"); editor.wait("ANSWER", "WrongCode")
        editor.say(f"allow {me} {digits}"); editor.wait("ANSWER", "Done"); friend.say("poke"); friend.wait("GATE", "Allowed")
        ok("wrong digits are refused, the right ones work")
        friend.say(f"clip small {small}"); clip, cam = friend.wait("MADE", "small")
        editor.wait("CLIP", clip, secs=120); editor.wait("CAMERA", cam); friend.wait("SENT", clip)
        ok(f"a clip and its camera arrive whole ({'direct' if any('ROUTE direct' in l for l in friend.lines) else 'through the server'})")
        if arg.relay and any("ROUTE direct" in l for l in friend.lines): raise SystemExit("FAIL: went direct")
        # Big enough to be killed halfway, and small enough for the slow server.
        big = 3000 if arg.relay else 150_000
        editor.lines.clear(); friend.say(f"clip big {big}"); clip, cam = friend.wait("MADE", "big", secs=90)
        editor.wait("COMING", str(big), secs=120); friend.kill(); running.remove(friend)
        part = next((tmp / "editor/in/.incoming").glob("*.part")).stat().st_size >> 10
        friend = Side("friend", friend_at, code)
        editor.wait("CLIP", clip, secs=300); editor.wait("CAMERA", cam); friend.wait("SENT", clip)
        ok(f"killed at {part} of {big} KB: goes on by itself and arrives whole")
        Side("stranger", "here", code).wait("REFUSED")
        ok("a stranger with the code gets nothing in")
        editor.say(f"video {me}"); sha = editor.wait("MADE", "video")[0]
        friend.wait("VIDEO", sha, secs=120); editor.wait("VIDEO-IS", "Sent")
        friend.say(f"uploaded {sha}"); editor.wait("VIDEO-IS", "Sent", "uploaded")
        ok("the finished video goes back, and the editor hears it is on YouTube")
        n = len(list((tmp / "editor/in").glob("20*/*.mp4")))
        if n != 4: raise SystemExit(f"FAIL: {n} files at the editor instead of 2 clips and 2 cameras")
        editor.say(f"refuse {me}"); friend.say("clip late 100"); friend.wait("GATE", "Refused")
        ok("a friend who is sent away can't send any more")
        print("ALL OK")
    finally:
        for s in running: s.kill()
        if arg.vm: vm(f"Remove-Item -Recurse -Force {WIN} -EA SilentlyContinue; exit 0")
