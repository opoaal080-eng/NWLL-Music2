"""Exercise the actual Android audio backend on an isolated CI emulator."""
import hashlib
import io
import json
import math
import os
from pathlib import Path
import struct
import subprocess
import time
import wave

APP = "fun.nightwell.music"


def adb(*args, data=None):
    return subprocess.check_output(["adb", *args], input=data, timeout=30)


def shell(*args):
    return adb("shell", *args).decode().strip()


def put(name, data):
    adb("shell", "-T", f"run-as {APP} sh -c 'cat > files/native/{name}'", data=data)


def digest(value):
    return hashlib.sha256(value.encode()).hexdigest()


def tone(hz, seconds):
    output = io.BytesIO()
    with wave.open(output, "wb") as stream:
        stream.setparams((1, 2, 16000, 0, "NONE", ""))
        stream.writeframes(b"".join(struct.pack("<h", round(800 * math.sin(2 * math.pi * hz * i / 16000)))
                                    for i in range(16000 * seconds)))
    return output.getvalue()


def shot(name):
    Path("screens", name + ".png").write_bytes(adb("exec-out", "screencap", "-p"))


def check_transition(fade):
    shell("am", "force-stop", APP)
    account = f"emulator-{fade}"
    folder = digest("https://music.nightwell.fun|" + account)
    shell("run-as", APP, "mkdir", "-p", "files/native/" + folder)
    put("session.json", json.dumps({"account": account}).encode())
    tracks = {}
    for i, duration in enumerate((8, 24)):
        key = f"local_tone{i}"
        tracks[key] = dict(id=key, title=f"Tone {i+1}", artist="Nightwell", duration=duration)
        put(folder + "/" + digest(key) + ".m4a", tone(220 + 110*i, duration))
    db = dict(tracks=tracks, queue={"ids": list(tracks)}, downloads=list(tracks),
              swipe_up="ShowQueue", settings={"seamless": True, "fade": fade})
    put(folder + "/library.json", json.dumps(db).encode())
    shell("am", "start", "-W", "-n", APP + "/.Host", "-a", "nw.panel")
    time.sleep(2)
    shot(f"offline-{fade}")
    shell("input", "tap", "540", "2048")
    start = time.monotonic()
    first = None
    while time.monotonic() - start < 17:
        session = shell("dumpsys", "media_session")
        if "description=Tone 1, Nightwell" in session and first is None:
            first = time.monotonic()
        if first and "description=Tone 2, Nightwell" in session:
            delay = time.monotonic() - first
            print(f"Android MediaSession switched after {delay:.2f}s with fade={fade}", flush=True)
            shot(f"transition-{fade}")
            if not 8 - fade - 1.8 < delay < 8 - fade + 1.8:
                raise RuntimeError("Unexpected audio transition timing")
            break
        time.sleep(0.25)
    else:
        shot(f"failure-{fade}")
        raise RuntimeError("No second track in MediaSession")
    if fade:
        shell("input", "swipe", "500", "1360", "500", "540", "420")
        time.sleep(1)
        shot("swipe-queue")


if __name__ == "__main__":
    if os.getenv("GITHUB_ACTIONS") != "true" or shell("getprop", "ro.kernel.qemu") != "1":
        raise RuntimeError("Requires a clean CI emulator")
    shell("cmd", "connectivity", "airplane-mode", "enable")
    shell("svc", "wifi", "disable")
    check_transition(0)
    check_transition(3)
