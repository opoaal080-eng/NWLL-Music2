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
import zlib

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


def swatch(rgb):
    # Minimal PNG input for the real Android decoder and artwork palette.
    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data))

    header = struct.pack(">IIBBBBB", 180, 180, 8, 2, 0, 0, 0)
    pixels = b"".join(b"\0" + bytes(int(v * (0.45 + y / 330)) for v in rgb) * 180
                      for y in range(180))
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) +
            chunk(b"IDAT", zlib.compress(pixels)) + chunk(b"IEND", b""))


def sample_cpu(label):
    pid = shell("pidof", APP)
    def ticks():
        fields = shell("run-as", APP, "cat", f"/proc/{pid}/stat").rsplit(")", 1)[1].split()
        return int(fields[11]) + int(fields[12])

    try:
        # Android /proc reports process CPU in 100 Hz user ticks.
        start = ticks()
        before = time.monotonic()
        time.sleep(5)
        used = ticks() - start
        print(f"CPU sample {label}: {used / (time.monotonic()-before):.2f}% of one core", flush=True)
    except (ValueError, IndexError, subprocess.CalledProcessError) as err:
        print("No process counters on this emulator", err, flush=True)


def queue_frame_sample():
    # NativeActivity posts to a SurfaceView, not the View hierarchy measured
    # by gfxinfo. Use actual presentation timestamps when the emulator has them.
    try:
        layers = shell("dumpsys", "SurfaceFlinger", "--list").splitlines()
        layer = next(s for s in layers if APP in s and "SurfaceView" in s and "BLAST" in s)
        import shlex
        stats = shell("dumpsys", "SurfaceFlinger", "--latency", shlex.quote(layer))
        stamps = [int(row.split()[1]) for row in stats.splitlines()
                  if len(row.split()) == 3 and row.split()[1].isdigit()]
        times = [n for n in stamps if 0 < n < 2**63 - 1]
        gaps = sorted((b - a) / 1e6 for a,b in zip(times, times[1:]) if b > a)
        if len(gaps) >= 10:
            print(f"Queue frame gaps ({len(gaps)}): median {gaps[len(gaps)//2]:.1f} ms, "
                  f"p95 {gaps[int(len(gaps)*0.95)]:.1f} ms", flush=True)
    except (StopIteration, ValueError, subprocess.SubprocessError):
        print("No presentation timestamps available", flush=True)


def shot(name):
    Path("screens", name + ".png").write_bytes(adb("exec-out", "screencap", "-p"))


def check_transition(fade, manual=False):
    shell("am", "force-stop", APP)
    account = f"emulator-{fade}"
    folder = digest("https://music.nightwell.fun|" + account)
    shell("run-as", APP, "mkdir", "-p", "files/native/" + folder)
    put("session.json", json.dumps({"account": account}).encode())
    tracks = {}
    durations = (8, 24, 9) if fade == 3 else (8, 5 if manual else 24)
    for i, duration in enumerate(durations):
        key = f"local_tone{i}"
        tracks[key] = dict(id=key, title=f"Tone {i+1}", artist="Nightwell", duration=duration)
        put(folder + "/" + digest(key) + ".m4a", tone(220 + 110*i, duration))
        put(folder + "/" + digest(key) + ".art", swatch([(237,158,54), (32,196,139), (118,90,234)][i]))
    db = dict(tracks=tracks, queue={"ids": list(tracks), "wave": fade == 3, "recent": ["local_tone0"]}, downloads=list(tracks),
              likes=list(tracks), history=list(tracks),
              lyrics={"local_tone0": {"synced": True, "lines": [
                  {"time": 0, "text": "Текст под обложкой", "words": [
                      {"text": "Текст", "start": 0}, {"text": "под", "start": 2.5},
                      {"text": "обложкой", "start": 4}]},
                  {"time": 5, "text": "В ритме музыки"}]}},
              swipe_up="ShowQueue", settings={"seamless": True, "fade": fade, "lyric_glow": fade == 0})
    put(folder + "/library.json", json.dumps(db).encode())
    if fade == 0:
        shell("am", "start", "-W", "-n", APP + "/.Host")
        time.sleep(1)
        # These are the production 1080 x 2400, 420 dpi hit targets. Verify
        # completion outside the account folder before checking cached audio.
        for step, y in enumerate((953, 953, 1856), 1):
            shot(f"guide-{step}")
            shell("input", "tap", "710", str(y))
            time.sleep(0.7)
        assert shell("run-as", APP, "cat", "files/native/home-gestures-v1") == "1"
        shot("cached-home")
        shell("input", "tap", "438", "2090")
        time.sleep(0.06)
        shot("expanding-player")
        time.sleep(0.7)
        shot("expanded-player")
        shell("input", "swipe", "540", "600", "540", "817", "550")
        time.sleep(0.6)
        shot("cancelled-fold")
        shell("input", "swipe", "540", "600", "540", "2140", "800")
        time.sleep(0.6)
        shot("collapsed-player")
        shell("input", "swipe", "438", "2090", "438", "1500", "360")
        time.sleep(0.06)
        shot("mini-swipe-expanding")
        time.sleep(0.7)
        shot("mini-swipe-up")
        shell("input", "keyevent", "KEYCODE_BACK")
        time.sleep(0.7)
        shot("mini-back")
        sample_cpu("home")
        shot("idle-home")
        shell("input", "swipe", "500", "1650", "500", "520", "420")
        time.sleep(1)
        shot("cached-feed")
        shell("input", "tap", "540", "2260")
        time.sleep(1)
        shot("cached-search")
        shell("input", "tap", "885", "2260")
        time.sleep(1)
        shot("cached-library")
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
            if fade == 0:
                time.sleep(1)
                shot("lyric-playing")
                time.sleep(1.7)
                shot("lyric-next-word")
            if manual:
                time.sleep(1.5)
                shell("input", "tap", "727", "2048")
        if first and "description=Tone 2, Nightwell" in session:
            delay = time.monotonic() - first
            print(f"Android MediaSession switched after {delay:.2f}s with fade={fade}", flush=True)
            shot(f"transition-{fade}")
            expected = 1.5 if manual else 8 - fade
            if abs(delay - expected) > 1.8:
                raise RuntimeError("Unexpected audio transition timing")
            break
        time.sleep(0.25)
    else:
        shot(f"failure-{fade}")
        raise RuntimeError("No second track in MediaSession")
    if manual:
        time.sleep(6)
        assert "state=PAUSED(2)" in shell("dumpsys", "media_session"), "Queue did not stop"
        shell("input", "tap", "540", "2048")
        time.sleep(2)
        session = shell("dumpsys", "media_session")
        assert "state=PLAYING(3)" in session, "Replay failed"
        assert "buffered position=5000" in session, "Missing offline buffer"
        shot("replay")
        shell("input", "tap", "540", "2048")
        time.sleep(1)
        shell("input", "keyevent", "KEYCODE_HOME")
        time.sleep(2)
        sample_cpu("background paused")
    elif fade == 0:
        shell("input", "keyevent", "KEYCODE_HOME")
        time.sleep(2)
        sample_cpu("background playing")
        assert "state=PLAYING(3)" in shell("dumpsys", "media_session"), "Background playback stopped"
        # Previous must page back even after three seconds of playback.
        shell("am", "start", "-W", "-n", APP + "/.Host", "-a", "nw.panel")
        time.sleep(1)
        with subprocess.Popen(["adb", "shell", "input", "swipe", "110", "815", "975", "815", "1400"]) as swipe:
            time.sleep(0.75)
            shot("player-swipe")
            assert swipe.wait(timeout=10) == 0
        time.sleep(1.2)
        assert "description=Tone 1, Nightwell" in shell("dumpsys", "media_session"), "Previous swipe failed"
        shot("player-previous")
        shell("input", "tap", "540", "1344")
        time.sleep(0.6)
        shot("karaoke-words")
        shell("input", "tap", "226", "2240")
        time.sleep(0.6)
        shell("input", "swipe", "860", "815", "120", "815", "320")
        time.sleep(1.2)
        assert "description=Tone 2, Nightwell" in shell("dumpsys", "media_session"), "Next swipe failed"
        shot("player-next")
    elif fade:
        shell("input", "swipe", "500", "1360", "500", "540", "420")
        time.sleep(1)
        shot("swipe-queue")
        shell("input", "tap", "300", "467")
        time.sleep(2)
        assert "description=Tone 1, Nightwell" in shell("dumpsys", "media_session"), "Rhythm history replay failed"
        shot("rhythm-replay")


if __name__ == "__main__":
    if os.getenv("GITHUB_ACTIONS") != "true" or shell("getprop", "ro.kernel.qemu") != "1":
        raise RuntimeError("Requires a clean CI emulator")
    shell("cmd", "connectivity", "airplane-mode", "enable")
    shell("svc", "wifi", "disable")
    check_transition(0)
    check_transition(3)
    check_transition(1, manual=True)

    # Exercise both logged-out and signed-in input on the disposable emulator.
    shell("settings", "put", "secure", "show_ime_with_hard_keyboard", "1")
    shell("am", "force-stop", APP)
    put("session.json", b"{}")
    shell("am", "start", "-W", "-n", APP + "/.Host")
    time.sleep(2)
    shell("input", "tap", "385", "808")
    time.sleep(1)
    shell("input", "text", "demo")
    time.sleep(1)
    shot("inline-login")
    shell("am", "force-stop", APP)
    shell("am", "start", "-W", "-n", APP + "/.Host", "--ez", "preview", "true")
    time.sleep(2)
    shell("input", "tap", "969", "162")
    time.sleep(1)
    shot("profile-67")
    shell("input", "tap", "350", "1100")
    time.sleep(1)
    shot("account-widgets")
    shell("am", "start", "-W", "-n", APP + "/.Host", "-a", "nw.home")
    time.sleep(1)
    shell("input", "swipe", "660", "2090", "120", "2090", "360")
    time.sleep(1)
    shot("mini-next")
    shell("input", "swipe", "120", "2090", "660", "2090", "360")
    time.sleep(1)
    shot("mini-prev")
    shell("input", "tap", "885", "2260")
    time.sleep(0.7)
    shell("input", "tap", "275", "415")
    time.sleep(0.22)
    shot("likes-reveal")
    time.sleep(1)
    shot("likes-before")
    shell("input", "tap", "969", "162")
    time.sleep(0.6)
    shot("likes-panel")
    shell("input", "tap", "500", "380")
    time.sleep(0.6)
    shot("likes-restored")
    shell("input", "swipe", "500", "1580", "500", "1030", "420")
    time.sleep(1.3)
    shot("likes-scroll-before")
    shell("input", "tap", "969", "162")
    time.sleep(0.6)
    shot("likes-scroll-panel")
    shell("input", "swipe", "486", "1255", "486", "1950", "330")
    time.sleep(0.6)
    shot("likes-scroll-restored")
    shell("input", "tap", "969", "162")
    time.sleep(0.6)
    shell("input", "keyevent", "4")
    time.sleep(0.6)
    shot("likes-back")
    shell("am", "start", "-W", "-n", APP + "/.Host", "-a", "nw.search")
    time.sleep(1)
    shell("input", "tap", "427", "480")
    time.sleep(1)
    shell("input", "text", "Nightwell")
    time.sleep(2)
    shot("inline-search")

    # Stress the virtual list with a real local queue, without network traffic.
    shell("am", "force-stop", APP)
    account = "emulator-scroll"
    folder = digest("https://music.nightwell.fun|" + account)
    shell("run-as", APP, "mkdir", "-p", "files/native/" + folder)
    put("session.json", json.dumps({"account": account}).encode())
    tracks = {f"local_scroll_{i}": dict(id=f"local_scroll_{i}", title=f"Track {i+1}",
                                      artist="Nightwell", duration=24) for i in range(2500)}
    put(folder + "/library.json", json.dumps(dict(tracks=tracks, queue={"ids": list(tracks)},
                                                  swipe_up="ShowQueue")).encode())
    shell("am", "start", "-W", "-n", APP + "/.Host", "-a", "nw.panel")
    time.sleep(2)
    shell("input", "swipe", "500", "1360", "500", "540", "420")
    time.sleep(1)
    shot("long-queue")
    shell("dumpsys", "SurfaceFlinger", "--latency-clear")
    for _ in range(4):
        shell("input", "swipe", "500", "1760", "500", "420", "400")
    queue_frame_sample()
    time.sleep(1)
    shot("long-queue-scrolled")
    assert shell("pidof", APP), "App exited during queue scrolling"
    sample_cpu("queue at rest")
