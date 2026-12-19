#!/usr/bin/env python3
"""Run a PowerShell command in the Windows test VM through the QEMU guest agent
(runs as SYSTEM, works without network). Used to bootstrap SSH; day to day use ssh.

  scripts/vm/ga.py 'Get-Service sshd'
"""
import base64, json, subprocess, sys, time

DOM = "windows-11"

def agent(cmd):
    out = subprocess.run(["virsh", "-c", "qemu:///session", "qemu-agent-command", DOM,
                          json.dumps(cmd), "--timeout", "30"],
                         check=True, capture_output=True, text=True).stdout
    return json.loads(out)["return"]

def run(ps, timeout=600):
    ps = "$ProgressPreference='SilentlyContinue'\n" + ps
    enc = base64.b64encode(ps.encode("utf-16-le")).decode()
    pid = agent({"execute": "guest-exec", "arguments": {
        "path": "powershell.exe",
        "arg": ["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-EncodedCommand", enc],
        "capture-output": True}})["pid"]
    end = time.time() + timeout
    while time.time() < end:
        st = agent({"execute": "guest-exec-status", "arguments": {"pid": pid}})
        if st.get("exited"):
            for k, f in (("out-data", sys.stdout), ("err-data", sys.stderr)):
                if k in st:
                    f.write(base64.b64decode(st[k]).decode("utf-8", "replace"))
            return st.get("exitcode", 1)
        time.sleep(1)
    print("timeout", file=sys.stderr)
    return 124

def qmp(cmd):
    subprocess.run(["virsh", "-c", "qemu:///session", "qemu-monitor-command", DOM, json.dumps(cmd)],
                   check=True, capture_output=True)

def click(x, y, w=1920, h=1200, button="left"):
    """Click at a screen pixel through the VM's USB tablet (absolute 0..32767)."""
    ev = lambda ax, v: {"type": "abs", "data": {"axis": ax, "value": v}}
    qmp({"execute": "input-send-event", "arguments": {"events": [
        ev("x", int(x * 32767 / (w - 1))), ev("y", int(y * 32767 / (h - 1)))]}})
    time.sleep(0.15)  # Windows drops a click that arrives together with the move
    for down in (True, False):
        qmp({"execute": "input-send-event", "arguments": {"events": [
            {"type": "btn", "data": {"down": down, "button": button}}]}})
        time.sleep(0.05)

if __name__ == "__main__":
    if sys.argv[1:2] == ["--click"]:
        a = sys.argv[2:]
        click(float(a[0]), float(a[1]), *(int(v) for v in a[2:4]))
    else:
        sys.exit(run(" ".join(sys.argv[1:])))
