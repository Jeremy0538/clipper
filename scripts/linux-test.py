#!/usr/bin/env python3
"""Runs the real Clipper on Linux and plays a user, without touching the PC: a home, a clips folder, a runtime
folder and a D-Bus of its own, and made-up programs for what Clipper asks (gpu-screen-recorder, hyprctl, pactl...).
No screen, sound, microphone or key of the owner is used.
  (cd src-tauri && cargo build) && scripts/linux-test.py
Its window: Xvfb when that is installed (CI), otherwise a hidden Hyprland workspace. About a minute."""
import atexit, http.server, io, json, os, pathlib, re, shutil, signal, socket, subprocess, sys, tempfile, threading, time, zipfile
ME = pathlib.Path(__file__).resolve()
APP = ME.parent.parent / "src-tauri/target/debug/clipper"

# ---------- the made-up programs: this file under another name ----------
def fake(name, a):
    T = pathlib.Path(os.environ["LT"])
    def note(s):
        with open(T / "calls", "a") as f: f.write(s + "\n")
    if name == "hyprctl":
        if a[:1] == ["eval"]: note("eval " + a[1])
        print({"monitors": json.dumps([{"id": i, "name": f"TEST-{i + 1}", "model": "Test", "x": 640 * i, "y": 0, "width": 640, "height": 360, "focused": i == 0} for i in (0, 1)]),
               "clients": (T / "windows").read_text(), "cursorpos": '{"x":0,"y":0}'}.get(a[-1], "ok"), end="")
    elif name == "pactl":
        mics = (T / "mics").read_text().split()
        if "get-default-source" in a: print(mics[0])
        elif "sources" in a: print("\n".join(f"{i}\t{m}\tPipeWire" for i, m in enumerate(mics)))
        else: print("[]")
    elif name == "pw-dump": print("[]")
    elif name == "busctl": print("b true" if (T / "off").exists() else "b false")
    elif name == "parec":
        while True: sys.stdout.buffer.write(bytes(3200)); sys.stdout.flush(); time.sleep(.1)
    elif name == "gpu-screen-recorder": recorder(T, note, a)
    else: note(name + " " + " ".join(a))

def recorder(T, note, a):
    if (T / "no-recorder").exists(): sys.exit(1)
    if "--version" in a: return print("9.9.9")
    if a[0].startswith("--list"): return
    v = {a[i]: a[i + 1] for i in range(0, len(a) - 1, 2)}
    def ff(*x): subprocess.run(["ffmpeg", "-v", "error", "-y", *x], check=True)
    if "-ipc" not in v: return ff("-f", "lavfi", "-i", "testsrc=s=640x360", "-frames:v", "1", v["-o"])
    sounds = [a[i + 1] for i in range(0, len(a) - 1) if a[i] == "-a"]
    note("recorder " + json.dumps({"screen": v["-w"], "secs": v["-r"], "sounds": sounds}))
    n = 0
    def film(secs):
        nonlocal n; n += 1
        f = f"{v['-o']}/Replay_{os.getpid()}_{n}.mp4"
        tones = [x for i in range(len(sounds)) for x in ("-f", "lavfi", "-i", f"sine={300 * (i + 1)}:r=48000")]
        ff("-f", "lavfi", "-i", "testsrc=s=640x360:r=30", *tones, *[x for i in range(len(sounds) + 1) for x in ("-map", str(i))], "-t", str(secs), "-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p", "-c:a", "aac", f)
        return f
    s = socket.socket(socket.AF_UNIX); s.bind(v["-ipc"]); s.listen()
    signal.signal(signal.SIGINT, lambda *_: sys.exit(0))
    since = 0
    while True:
        c, _ = s.accept()
        line = c.makefile().readline()
        if not line: continue
        m, data = json.loads(line), None
        if m["name"] == "save-replay": data = film(m["data"]["seconds"])
        elif m["name"] == "start-replay-recording": since = time.time()
        elif m["name"] == "stop-replay-recording": data = film(max(1, round(time.time() - since)))
        c.sendall((json.dumps({"id": m["id"], "result": "ok", "data": data}) + "\n").encode()); c.close()
        if m["name"] == "stop": return

# ---------- the test ----------
# What the page does: `state` in the log twice a second, and what the test asks of it.
PAGE = r"""
const did = new Set(), say = (k, v) => invoke("ui_log", { msg: `LT ${k} ` + JSON.stringify(v) });   // uiLog writes the same line once a minute
setInterval(async () => { try {
  const s = await invoke("get_status"), u = await invoke("get_settings"), c = await invoke("list_clips");
  // The test can't click: a picture with this name in the library is its click.
  for (const [, on] of c.map((x) => x.path.match(/click-editor-(on|off)/)).filter(Boolean)) if (!did.has(on)) { did.add(on); await setEditorMode(on === "on", on === "on"); }
  if (c.some((x) => x.path.includes("click-close")) && !did.has("close")) { did.add("close"); $("win-close").click(); }
  if (c.some((x) => x.path.includes("click-report")) && !did.has("report")) { did.add("report"); invoke("send_report", { text: "it broke", files: [c.find((x) => x.path.includes("click-report")).path, "BIG"] }).then(() => say("sent", 1), (e) => say("not sent", String(e))); }
  say("state", { obs: s.obs, game: s.game, buffer: s.buffer, rec: s.recording, on: s.clipping_enabled, editor: u.editor_mode, receive: u.receive_clips, clips: c.reduce((n, x) => { const k = x.folder + "/" + x.kind; n[k] = (n[k] || 0) + 1; return n; }, {}) });   // a line holds 500 characters
} catch (e) { say("error", String(e)); } }, 400);
"""
def main():
    T = pathlib.Path(tempfile.mkdtemp(prefix="clt-", dir="/tmp"))
    procs, socks = [], []
    try:
        ok = test(T, procs, socks)
    finally:
        for p in procs:
            if p.poll() is None: p.kill()
        subprocess.run(["pkill", "-KILL", "-f", f"{T}/"])   # only what runs out of this test's own folder
        for w in range(10):
            shutil.rmtree(T, ignore_errors=True)
            if not T.exists(): break
            time.sleep(.2)
    sys.exit(0 if ok else 1)

def test(T, procs, socks):
    home, run, data, clips, bin_ = (T / n for n in ("home", "run", "data", "clips", "bin"))
    for d in (home, run / "hypr/test", data, clips, bin_): d.mkdir(parents=True)
    run.chmod(0o700)
    for n in ("gpu-screen-recorder", "hyprctl", "pactl", "pw-dump", "parec", "notify-send", "pw-play", "busctl", "xdg-open", "wl-copy"):
        # Clipper knows its recorder by the first word of the command line, so python gets that name.
        (bin_ / n).write_text(f"#!/bin/bash\nexec -a '{bin_ / n}' '{sys.executable}' '{ME}' --fake {n} \"$@\"\n"); (bin_ / n).chmod(0o755)
    (T / "mics").write_text("mic-a mic-b"); (T / "calls").touch(); (T / "windows").write_text("[]")
    def window(pid, screen=0):   # one the size of its screen
        (T / "w").write_text(json.dumps([{"pid": pid, "class": "game", "size": [640, 360], "at": [640 * screen, 0], "monitor": screen}])); (T / "w").rename(T / "windows")
    # A Steam game: a program in a folder that Steam knows.
    apps = home / ".local/share/Steam/steamapps"; (apps / "common/Test Game").mkdir(parents=True)
    (apps / "appmanifest_1.acf").write_text('"AppState"\n{\n\t"appid"\t\t"1"\n\t"name"\t\t"Test Game"\n\t"installdir"\t\t"Test Game"\n}\n')
    game = apps / "common/Test Game/game"; shutil.copy(shutil.which("sleep"), game); game.chmod(0o755)
    (data / "settings.json").write_text(json.dumps({"setup_done": True, "language": "en", "buffer_secs": 10, "clip_mode": "games", "last_version": "0.0.1"}))
    # Problem reports come here, not at Clipper's own server.
    got_reports = []
    class Reports(http.server.BaseHTTPRequestHandler):
        def do_POST(self): got_reports.append(self.rfile.read(int(self.headers["content-length"]))); self.send_response(201); self.end_headers()
        def log_message(self, *a): pass
    web = http.server.HTTPServer(("127.0.0.1", 0), Reports); threading.Thread(target=web.serve_forever, daemon=True).start()
    (T / "page.js").write_text(PAGE.replace("BIG", str(T / "big.mp4")))
    # Hyprland's own socket, where the keys come from.
    keys = socket.socket(socket.AF_UNIX); keys.bind(str(run / "hypr/test/.socket2.sock")); keys.listen(); socks.append(keys)
    heard = []
    threading.Thread(target=lambda: [heard.append(keys.accept()[0]) for _ in range(9)], daemon=True).start()
    def key(name):
        for c in heard:
            try: c.sendall(f"custom>>clipper,{name}\n".encode())
            except OSError: pass
    way = os.environ.get("WAYLAND_DISPLAY", "")
    env = {**{k: v for k, v in os.environ.items() if not k.startswith(("XDG_", "PULSE", "PIPEWIRE", "CLIPPER"))}, "LT": str(T), "HOME": str(home), "XDG_RUNTIME_DIR": str(run), "PATH": f"{bin_}:{os.environ['PATH']}",
           "HYPRLAND_INSTANCE_SIGNATURE": "test", "CLIPPER_DATA_DIR": str(data), "CLIPPER_CLIPS_DIR": str(clips), "CLIPPER_DEV_JS_FILE": str(T / "page.js"), "CLIPPER_DEV_KEYS": "1", "CLIPPER_DEV_REPORTS": f"http://127.0.0.1:{web.server_port}/report", "LANG": "C.UTF-8"}
    if way: env["WAYLAND_DISPLAY"] = way if way.startswith("/") else f"{os.environ['XDG_RUNTIME_DIR']}/{way}"
    log, t0 = data / "logs/clipper.log", time.time()
    def app():
        p = subprocess.Popen([APP], env=env, stdout=open(T / "out", "a"), stderr=subprocess.STDOUT); procs.append(p); return p
    def text(): return log.read_text(errors="replace") if log.exists() else ""
    def state():
        v = re.findall(r"LT state (\{.*\})", text()[mark[0]:]); return json.loads(v[-1]) if v else {}
    mark = [0]
    def until(what, f, secs=20):
        end, s = time.time() + secs, {}
        while time.time() < end:
            s = state()
            try: r = s and f(s)
            except (KeyError, IndexError): r = None
            if r: print(f"ok   {time.time() - t0:5.1f} s  {what}", flush=True); return r
            time.sleep(.2)
        print(f"FAIL {what}\n  state: {s}\n  calls: {(T / 'calls').read_text()[-900:]}\n  log:\n" + "\n".join(l for l in text().splitlines() if "LT state" not in l)[-3500:]); raise SystemExit(1)
    def stays(what, f, secs=3):
        end = time.time() + secs
        while time.time() < end:
            if not f(state()): return until(what, lambda _: False, 0)
            time.sleep(.2)
        print(f"ok   {time.time() - t0:5.1f} s  {what}", flush=True)
    def recorders():   # what the running ones film with
        v = [json.loads(l[9:]) for l in (T / "calls").read_text().splitlines() if l.startswith("recorder ")]
        return v
    def running(): return subprocess.run(["pgrep", "-f", f"^{bin_}/gpu-screen-recorder .*-ipc"], capture_output=True, text=True).stdout.split()
    def tool(*a): subprocess.run([APP, *a], env=env, timeout=15, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    def tracks(f):
        o = json.loads(subprocess.run(["ffprobe", "-v", "error", "-show_entries", "format=duration:stream=codec_type:stream_tags=name,handler_name", "-of", "json", f], capture_output=True, text=True).stdout)
        return round(float(o["format"]["duration"])), [s["tags"].get("name") or s["tags"].get("handler_name") for s in o["streams"] if s["codec_type"] == "audio"]
    def kinds(s, folder, kind): return s["clips"].get(f"{folder}/{kind}", 0)   # how many the library shows

    p = app()
    until("Clipper starts and finds the recorder", lambda s: s["obs"] == "ready" and not s["buffer"], 40)
    until("F8, F9 and F10 are asked of Hyprland", lambda s: all(k in (T / "calls").read_text() for k in ("clipper,Clip", "clipper,Record", "clipper,Screenshot")))
    g = subprocess.Popen([game, "600"], env=env); procs.append(g); window(g.pid)
    until("a game starts: the buffer runs", lambda s: s["game"] == "Test Game" and s["buffer"])
    r = recorders()[-1]
    until("it films the right screen, the microphone and 10 s", lambda s: r["screen"] == "TEST-1" and r["secs"] == "11" and "device:mic-a" in r["sounds"])
    key("Clip")
    until("F8 makes a clip in the folder of the game", lambda s: kinds(s, "Test Game", "video") == 1)
    got = tracks(next((clips / "Test Game").glob("*.mp4")))
    until("with every sound on its own track, the Mix first", lambda s: got[1] == ["Mix", "Game", "Discord", "Mic"] and 9 <= got[0] <= 12 or print(got))
    time.sleep(2.2); tool("--save")
    until("clipper --save makes one too", lambda s: kinds(s, "Test Game", "video") == 2)
    key("Record"); until("F9 starts a recording, the buffer goes on", lambda s: s["rec"] and s["buffer"])
    time.sleep(1.5); key("Record")
    until("F9 again: it is in Recordings", lambda s: not s["rec"] and kinds(s, "Recordings", "video"))
    key("Screenshot"); until("F10 makes a picture", lambda s: kinds(s, "Test Game", "image"))
    window(g.pid, 1)
    until("the game moves to another screen: the buffer follows", lambda s: s["buffer"] and recorders()[-1]["screen"] == "TEST-2", 30)
    (T / "mics").write_text("mic-b")
    until("another microphone: the buffer uses that one", lambda s: s["buffer"] and "device:mic-b" in recorders()[-1]["sounds"], 30)
    n = len(recorders()); os.kill(int(running()[0]), signal.SIGKILL)
    until("the recorder crashes: the buffer comes back", lambda s: s["buffer"] and len(recorders()) > n and len(running()) == 1, 30)

    def click(what): (clips / "Screenshots").mkdir(exist_ok=True); shutil.copy(next((clips / "Test Game").glob("*.png")), clips / f"Screenshots/click-{what}.png")
    subprocess.run(["ffmpeg", "-v", "error", "-f", "lavfi", "-i", "testsrc=s=1280x720:r=30,noise=alls=80:allf=t", "-f", "lavfi", "-i", "sine", "-t", "6", "-c:v", "libx264", "-preset", "ultrafast", "-b:v", "50M", "-pix_fmt", "yuv420p", T / "big.mp4"], check=True)
    big = (T / "big.mp4").stat().st_size / 1e6; assert big > 25, big
    click("report")
    until("a problem report is sent", lambda s: got_reports and "problem report sent" in text(), 60)
    z = zipfile.ZipFile(io.BytesIO(got_reports[0])); (T / "small.mp4").write_bytes(z.read("file-2.mp4"))
    until(f"with a picture and a video of {big:.0f} MB that was made to fit", lambda s: {"report.txt", "status.txt", "clipper.log", "file-1.png"} <= set(z.namelist()) and len(got_reports[0]) < 21e6
          and tracks(T / "small.mp4")[0] == 6 and "1280x720" in z.read("status.txt").decode() and not (data / "report-files").exists())
    click("editor-on")
    until("editor mode: receiving, the buffer stops, no recorder is left", lambda s: s["editor"] and s["receive"] and not s["buffer"] and not running())
    n = state()["clips"]; time.sleep(2.2); tool("--save"); tool("--screenshot"); tool("--record")
    stays("keys and commands do nothing in editor mode", lambda s: s["editor"] and not s["rec"] and s["clips"] == n)
    until("Hyprland has no key of Clipper then", lambda s: "clipper," not in (T / "calls").read_text().split("eval ")[-1].split("recorder ")[0])
    click("editor-off")
    until("editor mode off: the game is clipped again", lambda s: not s["editor"] and s["buffer"], 30)

    for f in (clips / "Screenshots").iterdir(): f.unlink()   # or the next Clipper clicks again

    # Clipper itself crashes with a buffer running; the next one ends the recorder that was left.
    left = running(); p.kill(); p.wait(); mark[0] = len(text()); app()
    until("Clipper crashes: the next one goes on, with one recorder", lambda s: s["buffer"] and len(running()) == 1 and running() != left, 40)
    until("and the log says so", lambda s: "didn't quit normally" in text()[mark[0]:])
    until("and every clip is still there", lambda s: kinds(s, "Test Game", "video") == 2 and kinds(s, "Recordings", "video"))
    # The PC goes off: it asks every program to stop, or first closes every window.
    def off(what, how):
        p = [x for x in procs if x.poll() is None and x is not g][-1]; mark[0] = len(text()); how(p)
        try: p.wait(15)
        except subprocess.TimeoutExpired: pass
        assert p.poll() == 0 and "---- Clipper quit" in text()[mark[0]:] and not running(), what + "\n" + text()[-1500:]
        print(f"ok   {time.time() - t0:5.1f} s  {what}", flush=True)
        mark[0] = len(text()); [f.unlink() for f in (clips / "Screenshots").glob("*")]; app()
        until("  and the next one starts as always", lambda s: s["buffer"] and "didn't quit normally" not in text()[mark[0]:], 40)
    off("asked to stop: Clipper quits as it should", lambda p: p.terminate())
    def shut(_): (T / "off").touch(); click("close")
    off("every window is closed because the PC goes off: Clipper quits", shut)
    assert "runs in the tray" not in (T / "calls").read_text(), "a pop-up about the tray while the PC goes off"
    g.terminate(); g.wait()
    until("the game closes: the buffer stops, no recorder is left", lambda s: not s["buffer"] and not s["game"] and not running())
    return True

if __name__ == "__main__":
    if sys.argv[1:2] == ["--fake"]: fake(sys.argv[2], sys.argv[3:]); sys.exit()
    if "--inside" in sys.argv: main()
    if not APP.is_file(): sys.exit("build it first: (cd src-tauri && cargo build)")
    # A bus without services: nothing of the desktop (portals, keyring) starts along.
    bus = pathlib.Path(tempfile.mkdtemp(prefix="clt-bus-")) / "bus.conf"
    bus.write_text('<busconfig><type>session</type><listen>unix:tmpdir=/tmp</listen><auth>EXTERNAL</auth><policy context="default"><allow send_destination="*" eavesdrop="true"/><allow eavesdrop="true"/><allow own="*"/></policy></busconfig>')
    atexit.register(shutil.rmtree, bus.parent, True)
    inside = ["dbus-run-session", f"--config-file={bus}", "--", sys.executable, str(ME), "--inside"]
    if shutil.which("xvfb-run"):
        env = {k: v for k, v in os.environ.items() if k != "WAYLAND_DISPLAY"}
        sys.exit(subprocess.run(["xvfb-run", "-a", "-s", "-screen 0 1280x800x24", *inside], env={**env, "GDK_BACKEND": "x11"}).returncode)
    out = pathlib.Path(tempfile.mkdtemp(prefix="clt-out-"))
    sh = out / "run.sh"; sh.write_text("#!/bin/sh\n" + " ".join(f"'{x}'" for x in inside) + f" > {out}/log 2>&1; echo $? > {out}/code\n"); sh.chmod(0o755); (out / "log").touch()
    subprocess.run(["hyprctl", "dispatch", f"hl.dsp.exec_cmd('{sh}', {{workspace='special:claude silent', no_initial_focus=true}})"], check=True, stdout=subprocess.DEVNULL)
    at, end = 0, time.time() + 240
    while time.time() < end:
        done, s = (out / "code").exists(), (out / "log").read_text(); print(s[at:], end="", flush=True); at = len(s)
        if done: code = int((out / "code").read_text()); shutil.rmtree(out); print("ALL OK" if code == 0 else "FAILED"); sys.exit(code)
        time.sleep(.3)
    sys.exit("it takes too long; its log: " + str(out / "log"))
