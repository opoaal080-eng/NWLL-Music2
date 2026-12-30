"""Integration test against a loopback-only fake Nightwell service, never real accounts."""
import json
import os
import re
import shutil
import subprocess
import tempfile
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from threading import Event, Thread
from urllib.parse import urlsplit
from emulator_audio import APP, adb, shell, put, digest, shot, tone, swatch

ORIGIN = "http://127.0.0.1:8137"
TRACK = "fixture01"
ACCOUNT = "emulator"
COOKIE = "nw_session=fixture"
AUDIO = tone(440, 24)
IDENTITY = {"user": {"id": ACCOUNT}, "csrf": "fixture-csrf"}


def exported_audio():
    # Exercise the actual M4A container when the runner has FFmpeg.
    if not shutil.which("ffmpeg"):
        return AUDIO, "audio/wav"
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory) / "track.m4a"
        subprocess.run(["ffmpeg", "-v", "error", "-i", "pipe:0", "-c:a", "aac",
                        "-movflags", "+faststart", str(path)], input=AUDIO, check=True, timeout=30)
        return path.read_bytes(), "audio/mp4"


EXPORT, EXPORT_TYPE = exported_audio()


class Fixture(BaseHTTPRequestHandler):
    guest = 0
    background = Event()
    profile_requested = Event()
    verified = 0
    lookups = set()
    retry_routes = []
    preload_requests = []
    recovery = []
    cloud = []
    parts = []
    fragment_requests = []
    listening = []
    malformed_report = None
    exports = 0
    device = None
    registrations = 0
    rejected_key = False
    streams = []
    errors = []

    def log_message(self, *_):
        pass

    def send(self, code, body, **headers):
        if not isinstance(body, bytes):
            body = json.dumps(body).encode()
            headers["Content-Type"] = "application/json"
        self.send_response(code)
        for key, value in headers.items():
            self.send_header(key, value)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        try:
            self.wfile.write(body)
        except (BrokenPipeError, ConnectionResetError):
            pass

    def check(self, condition, name):
        if not condition:
            Fixture.errors.append(name)
            self.send(400, {"detail": name})
        return condition

    def do_GET(self):
        path = urlsplit(self.path).path
        if path == "/api/me" and not self.headers.get("Cookie"):
            Fixture.guest += 1
            if Fixture.guest == 1:
                return self.send(503, {})
            return self.send(200, {"user": None})
        if not self.check(self.headers.get("Cookie") == COOKIE, "session missing"):
            return
        if path == "/api/me":
            if not self.check("X-NW-Device-Token" not in self.headers, "key leaked to session check"):
                return
            Fixture.verified += 1
            return self.send(200, IDENTITY)
        if path == "/api/profile/me" and Fixture.registrations == 1:
            Fixture.profile_requested.set()
            Fixture.background.wait(timeout=8)
            return self.send(401, {"detail": "profile unavailable"})
        if path in ("/api/search/fast","/api/tracks") and "q=Nightwell" in self.path:
            if not self.check("X-NW-Playback-Mode" not in self.headers and
                              self.headers.get("X-NW-Device-Platform") == "android","search headers"):
                return
            if path == "/api/search/fast":
                Fixture.lookups.add("fast")
                return self.send(200, {"tracks":[]})
            if "provider=soundcloud" in self.path:
                Fixture.lookups.add("soundcloud")
                return self.send(200, {"tracks":[{"id":"result","artist":"Nightwell","title":"Provider result"}]})
        if path == "/api/stream/fragment":
            if "format=file" not in self.path:
                return self.send(502, {})
            # Both responses are decodable, with correct Content-Length.
            # Only the second response matches the 50-second queue item.
            seconds = 17 if self.headers.get("Range") else 50
            Fixture.fragment_requests.append(seconds)
            return self.send(200, tone(523, seconds), **{"Content-Type": "audio/wav"})
        if path == "/api/stream/segments":
            if "format=hls" in self.path and "application/vnd.apple.mpegurl" in self.headers.get("Accept", ""):
                master = b"#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=64000\n/media/index.m3u8\n"
                return self.send(200, master, **{"Content-Type": "application/vnd.apple.mpegurl"})
            # Simulate the primary route returning a non-decodable body.
            if "format=file" in self.path:
                return self.send(200, b"bad stream" * 100, **{"Content-Type": "audio/mpeg"})
            return self.send(502, {})
        if path == "/media/index.m3u8":
            playlist = (b"#EXTM3U\n#EXT-X-VERSION:4\n#EXT-X-TARGETDURATION:7\n"
                        b"#EXTINF:6.4,\n#EXT-X-BYTERANGE:3300@0\nsong.aac?sig=ok\n"
                        b"#EXTINF:6.4,\n#EXT-X-BYTERANGE:3300\nsong.aac?sig=ok\n#EXT-X-ENDLIST\n")
            return self.send(200, playlist, **{"Content-Type": "application/vnd.apple.mpegurl"})
        if path == "/media/song.aac":
            # 300 silent AAC-LC ADTS frames, mono at 48 kHz, per segment.
            body = bytes.fromhex("ff f1 4c 40 01 7f fc 01 18 20 07") * 300
            span = self.headers.get("Range", "")
            if not self.check(span in ("bytes=0-3299", "bytes=3300-6599") and self.path.endswith("?sig=ok")
                              and self.headers.get("X-NW-Device-Token") == f"test-token-{Fixture.registrations}",
                              "segment request headers or URL"):
                return
            Fixture.parts.append(span)
            return self.send(206, body, **{"Content-Type": "audio/aac",
                                          "Content-Range": "bytes " + span[6:] + "/6600"})
        if path == "/api/stream/bridge":
            return self.send(200, tone(235, 7), **{"Content-Type": "audio/wav"})
        if path in ("/api/stream/cloud", "/api/stream/repair"):
            if "format=file" not in self.path:
                return self.send(502, {})
            requested = self.headers.get("Range")
            Fixture.cloud.append((path, requested))
            if requested is None and path.endswith("repair"):
                return self.send(200, EXPORT, **{"Content-Type": EXPORT_TYPE})
            if not self.check(requested == "bytes=0-", "SoundCloud GET opened twice or truncated"):
                return
            body = EXPORT if path.endswith("cloud") else b"not audio" * 512
            return self.send(206, body, **{"Content-Type": EXPORT_TYPE,
                                         "Content-Range": f"bytes 0-{len(body)-1}/{len(body)}"})
        if path in ("/api/stream/slow", "/api/stream/warm"):
            Fixture.preload_requests.append(path)
            if path.endswith("/slow"):
                # The swipe must promote this exact in-flight GET.
                time.sleep(4)
            return self.send(200, AUDIO, **{"Content-Type": "audio/wav"})
        if path in ("/api/stream/retry","/api/offline-export/retry"):
            Fixture.retry_routes.append(self.path)
            if len(Fixture.retry_routes)<=5:
                return self.send(502, {})
            return self.send(200, AUDIO, **{"Content-Type": "audio/wav"})
        if path.endswith("/gateway") or path.endswith("/single"):
            if not self.check(self.headers.get("X-NW-Device-Token") == f"test-token-{Fixture.registrations}",
                              "missing device credentials on fallback"):
                return
            if path == "/api/stream/single":
                # A non-seekable response must not be discarded and fetched again.
                Fixture.recovery.append("single")
                if Fixture.recovery.count("single") > 1:
                    return self.send(502, {})
                return self.send(200, AUDIO, **{"Content-Type": "audio/wav"})
            if path == "/api/offline-export/gateway":
                if not self.check(self.headers.get("Range") is None and "wait=true" in self.path,
                                  "invalid full export request"):
                    return
                Fixture.exports += 1
                if Fixture.exports == 1:
                    return self.send(200, {"status": "preparing"})
                return self.send(200, EXPORT, **{"Content-Type": EXPORT_TYPE})
            if path in ("/api/stream/gateway", "/api/audio-quality/stream/gateway"):
                if "format=hls" in self.path and not self.check("Range" not in self.headers, "Range on HLS"):
                    return
                Fixture.recovery.append(self.path)
                return self.send(502, {})
            if path.startswith("/api/covers/"):
                return self.send(200, swatch((120, 60, 170)), **{"Content-Type": "image/png"})
            return self.send(200, {"ok": True})
        if path == "/api/stream/" + TRACK:
            if not self.check(self.headers.get("X-NW-Device-ID") == Fixture.device and
                              self.headers.get("X-NW-Device-Token") == f"test-token-{Fixture.registrations}" and
                              self.headers.get("X-NW-Device-Platform") == "android", "stream identity"):
                return
            if not Fixture.streams:
                Fixture.streams.append("expired")
                return self.send(401, {})
            if not self.check(self.path.endswith("?cache=1&format=file") and
                              "X-NW-Playback-Mode" not in self.headers, "file route or headers"):
                return
            Fixture.streams.append("file")
            headers = {"Content-Type": "audio/wav", "Accept-Ranges": "bytes"}
            span = self.headers.get("Range")
            if span:
                start, end = span.removeprefix("bytes=").split("-")
                lo, hi = int(start), min(int(end or len(AUDIO)-1), len(AUDIO)-1)
                if lo > hi:
                    return self.send(416, {})
                headers["Content-Range"] = f"bytes {lo}-{hi}/{len(AUDIO)}"
                return self.send(206, AUDIO[lo:hi+1], **headers)
            return self.send(200, AUDIO, **headers)
        if path.startswith("/api/covers/"):
            return self.send(200, swatch((31, 94, 135)), **{"Content-Type": "image/png"})
        self.send(200, {"ok": True})

    def do_POST(self):
        data = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        if self.path == "/api/listening":
            if not self.check(self.headers.get("Cookie") == COOKIE and
                              self.headers.get("X-CSRF-Token") == "fixture-csrf" and
                              data.get("session_id") and data.get("track_id") and
                              data["seconds"] > 0 and isinstance(data.get("skipped"), bool),
                              "invalid listening report"):
                return
            Fixture.listening.append(data)
            if len(Fixture.listening) == 1:
                return self.send(502, {})
            # Test a malformed ACK on the final paused snapshot. Waiting for
            # a second backoff on the first track expires the 15s preload
            # failure cache before the manual skip, changing its route order.
            if (data["track_id"] == "fragment" and Fixture.malformed_report is None
                    and any(r["session_id"] == data["session_id"] and r["seconds"] < data["seconds"]
                            for r in Fixture.listening)):
                Fixture.malformed_report = data
                return self.send(200, b"<html>gateway</html>")
            return self.send(200, {"ok": True})
        if self.path == "/api/login":
            return self.send(200, IDENTITY, **{"Set-Cookie": COOKIE + "; Path=/; HttpOnly"})
        if self.path == "/api/devices/register":
            device = self.headers.get("X-NW-Device-ID", "")
            if not self.check(self.headers.get("Cookie") == COOKIE and
                              self.headers.get("X-CSRF-Token") == "fixture-csrf", "login headers"):
                return
            if not self.check(re.fullmatch("android_[0-9a-f]{32}", device) and
                              device == data["device_id"] and
                              data["platform"] == self.headers.get("X-NW-Device-Platform") == "android" and
                              Fixture.device in (None, device), "registration identity"):
                return
            if Fixture.registrations == 2 and not Fixture.rejected_key:
                if not self.check(data.get("device_token") == self.headers.get("X-NW-Device-Token")
                                  == "test-token-2", "missing original key"):
                    return
                Fixture.rejected_key = True
                return self.send(401, {"error": "Недействительный ключ устройства."})
            if Fixture.registrations == 2 and not self.check(
                    "device_token" not in data and "X-NW-Device-Token" not in self.headers,
                    "replayed rejected key"):
                return
            Fixture.device = device
            Fixture.registrations += 1
            return self.send(200, {"ok": True, "device_token": f"test-token-{Fixture.registrations}"})
        self.send(200, {"ok": True})


def wait_for(predicate, message):
    until = time.monotonic() + 24
    while time.monotonic() < until:
        if predicate():
            print(message, flush=True)
            return
        time.sleep(0.3)
    raise RuntimeError(f"Failed: {message}, errors={Fixture.errors}, routes={Fixture.streams}")


def test_playback():
    shell("am", "start", "-W", "-n", APP + "/.Host")
    wait_for(lambda: Fixture.guest >= 2, "Recovered from initial HTTP 503")
    time.sleep(1)
    for y, value in [(720, "demo@example.org"), (875, "demopassword")]:
        shell("input", "tap", "350", str(y))
        time.sleep(0.6)
        shell("input", "text", value)
        time.sleep(0.6)
        name = "email" if y == 720 else "masked"
        shot("caret-" + name)
        shell("input", "keyevent", "KEYCODE_DPAD_LEFT", "KEYCODE_DPAD_LEFT")
        time.sleep(0.45)
        shot("caret-" + name + "-inside")
    shell("input", "tap", "520", "1060")
    wait_for(lambda: Fixture.registrations == 1, "Login, cookie, CSRF and Android ID accepted")
    wait_for(Fixture.profile_requested.is_set, "Fetching profile after login")
    shell("input", "keyevent", "KEYCODE_HOME")
    Fixture.background.set()
    for _ in range(3):
        time.sleep(0.6)
        shell("am", "start", "-W", "-n", APP + "/.Host")
        wait_for(lambda: Fixture.verified == 1, "Session revalidated after secondary 401")
        time.sleep(0.7)
        persisted = json.loads(shell("run-as", APP, "cat", "files/native/session.json"))
        assert persisted["cookie"] == COOKIE and persisted["account"] == ACCOUNT
        assert Fixture.registrations == 1 and Fixture.verified == 1
        shell("input", "keyevent", "KEYCODE_HOME")
    shell("am", "start", "-W", "-n", APP + "/.Host")
    time.sleep(1)
    shot("session-resumed")
    shell("am", "force-stop", APP)
    # Simulate persisted #67 state. No local audio file exists.
    put("session.json", json.dumps({"account": ACCOUNT, "cookie": COOKIE,
                                    "device": Fixture.device.removeprefix("android_")}).encode())
    folder = digest(ORIGIN + "|" + ACCOUNT)
    row = dict(id=TRACK, title="Network test", artist="Nightwell", duration=24)
    tracks = {TRACK: row, "gateway": dict(row, id="gateway", title="Gateway test"),
              "single": dict(row, id="single", title="Single response"),
              "retry": dict(row, id="retry", title="Retry test"),
              "slow": dict(row, id="slow", title="Slow test"),
              "warm": dict(row, id="warm", title="Warm test"),
              "bridge": dict(row, id="bridge", title="Short track", duration=7),
              "cloud": dict(row, id="cloud", title="Cloud test", source="soundcloud"),
              "repair": dict(row, id="repair", title="Repair test", source="SoundCloud"),
              "segments": dict(row, id="segments", title="Segment test", source="soundcloud", duration=12.8),
              "fragment": dict(row, id="fragment", title="Full length", source="soundcloud", duration=50)}
    put(folder + "/library.json", json.dumps({"tracks": tracks, "queue": {"ids": list(tracks)}}).encode())
    shell("am", "start", "-W", "-n", APP + "/.Host", "-a", "nw.panel")
    wait_for(lambda: Fixture.registrations == 2, "Restored migrated session")
    time.sleep(1)
    shell("input", "tap", "540", "2048")
    def playing():
        state = shell("dumpsys", "media_session")
        return "description=Network test, Nightwell" in state and "state=PLAYING(3)" in state
    wait_for(playing, "Network playback started")
    time.sleep(3)
    assert playing() and Fixture.registrations == 3 and Fixture.streams[:2] == ["expired","file"] and not Fixture.errors, (Fixture.errors, Fixture.streams)
    assert Fixture.rejected_key
    saved = json.loads(shell("run-as", APP, "cat", "files/native/session.json"))
    assert saved["cookie"] == COOKIE and saved["device"] == Fixture.device and saved["token"] == "test-token-3"
    print("Network playback after 401 and rejected device key verified", flush=True)
    shot("network-player")
    wait_for(lambda: len(Fixture.listening) >= 2, "Retried listening snapshot after 502")
    original, retry = Fixture.listening[:2]
    assert original == retry and original["track_id"] == TRACK and 5 <= original["seconds"] < 8

    for title in ("Gateway test", "Single response", "Retry test", "Slow test", "Warm test"):
        if title=="Slow test":
            assert Fixture.preload_requests==["/api/stream/slow"], Fixture.preload_requests
            shell("input", "swipe", "860", "815", "120", "815", "260")
        else:
            if title=="Single response":
                assert Fixture.recovery.count("single")==1, "Early preparation missing"
            if title=="Warm test":
                assert Fixture.preload_requests==["/api/stream/slow","/api/stream/warm"], Fixture.preload_requests
            shell("input", "tap", "727", "2048")
        def switched():
            state = shell("dumpsys", "media_session")
            return (f"description={title}, Nightwell" in state and "state=PLAYING(3)" in state
                    and re.search(r"buffered position=2[34]\d{3}", state))
        wait_for(switched, title + " started")
        time.sleep(2)
        assert switched(), "Playback stopped after initial buffering"
        shot("network-" + title.split()[0].lower())
        assert not Fixture.errors, Fixture.errors
        assert "listen-" not in shell("run-as", APP, "ls", "files/native/" + folder)
        if title == "Gateway test":
            base = "/api/stream/gateway?cache=1"
            assert Fixture.exports == 2 and [u for u in Fixture.recovery if u!="single"] == [
                base + "&format=file", base + "&format=hls", base, base + "&format=file"
            ], Fixture.recovery
            print("Playback after HTTP 502 on all streams verified", EXPORT_TYPE, flush=True)
        elif title == "Retry test":
            assert len(Fixture.retry_routes) == 6 and Fixture.retry_routes[-1].endswith("?cache=1&format=file"), Fixture.retry_routes
            print("Recovery after HTTP 502 on streams and export verified",flush=True)
        elif title in ("Slow test", "Warm test"):
            assert Fixture.preload_requests==["/api/stream/slow","/api/stream/warm"], Fixture.preload_requests
            print("Manual skip reused one request:", title, flush=True)
        else:
            assert Fixture.recovery.count("single") == 1
            print("Playback from a single response verified", flush=True)

    def expect_track(title):
        def started():
            state = shell("dumpsys", "media_session")
            return f"description={title}, Nightwell" in state and "state=PLAYING(3)" in state
        wait_for(started, title + " started")
        time.sleep(1.5)
        assert started(), "Lost playback after prepare"

    shell("input", "swipe", "860", "815", "120", "815", "260")
    expect_track("Short track")
    expect_track("Cloud test")
    assert Fixture.cloud.count(("/api/stream/cloud", "bytes=0-")) == 1, Fixture.cloud
    print("SoundCloud auto transition with single 206 response verified", flush=True)
    time.sleep(1.5)
    shell("input", "tap", "727", "2048")
    expect_track("Repair test")
    assert ("/api/stream/repair", None) in Fixture.cloud, Fixture.cloud
    print("SoundCloud recovery after invalid audio verified", Fixture.cloud, flush=True)
    assert "listen-" not in shell("run-as", APP, "ls", "files/native/" + folder)
    shot("network-repaired")
    shell("input", "swipe", "110", "815", "975", "815", "330")
    expect_track("Cloud test")
    print("SoundCloud manual swipe verified", flush=True)
    shell("input", "tap", "727", "2048")
    expect_track("Repair test")
    shell("input", "tap", "727", "2048")
    expect_track("Segment test")
    assert Fixture.parts == ["bytes=0-3299", "bytes=3300-6599"], Fixture.parts
    assert "listen-" not in shell("run-as", APP, "ls", "files/native/" + folder)
    print("HLS fallback verified with master, relative URIs and two AAC byte ranges", flush=True)
    shot("network-segments")
    shell("input", "tap", "727", "2048")
    expect_track("Full length")
    state = shell("dumpsys", "media_session")
    first = re.search(r"state=PLAYING\(3\)[^\n]*?\bposition=(\d+)", state)
    assert first and int(first[1]) < 5000, "Incorrect initial playback position"
    shot("timeline-start")
    assert Fixture.fragment_requests == [17, 50], Fixture.fragment_requests
    assert "buffered position=50000" in shell("dumpsys", "media_session")
    # Seek the actual player to about 16 seconds and play past the bad boundary.
    shell("input", "tap", "375", "1838")
    time.sleep(1.25)
    shot("timeline-17")
    time.sleep(2)
    expect_track("Full length")
    shot("timeline-after")
    wait_for(lambda: any(r["track_id"] == "fragment" for r in Fixture.listening),
             "Received listening report after seek")
    # Pause the last track so Android's normal cancellation of speculative
    # downloads does not invalidate the earlier uninterrupted preload test.
    first_report = next(r for r in Fixture.listening if r["track_id"] == "fragment")
    assert first_report["seconds"] < 10
    time.sleep(0.7)
    shell("input", "tap", "540", "2048")
    wait_for(lambda: any(r["session_id"] == first_report["session_id"] and
                         r["seconds"] > first_report["seconds"] for r in Fixture.listening),
             "Flushed cumulative listening total on pause")
    wait_for(lambda: Fixture.malformed_report is not None
             and Fixture.listening.count(Fixture.malformed_report) == 2,
             "Retried malformed HTTP 200 without losing listening session")
    shell("input", "tap", "540", "2048")
    expect_track("Full length")
    print("Rejected 17-second fragment, verified full 50-second track and seek", flush=True)
    shell("am", "start", "-W", "-n", APP + "/.Host", "-a", "nw.search")
    time.sleep(1)
    shell("input", "tap", "427", "480")
    time.sleep(1)
    shell("input", "text", "Nightwell")
    wait_for(lambda: Fixture.lookups == {"fast","soundcloud"}, "Fast and provider search verified")
    time.sleep(1)
    assert not Fixture.errors, Fixture.errors
    shot("network-search")


if __name__ == "__main__":
    if os.getenv("GITHUB_ACTIONS") != "true" or shell("getprop", "ro.kernel.qemu") != "1":
        raise RuntimeError("Requires a clean CI emulator")
    Path("screens").mkdir(exist_ok=True)
    with ThreadingHTTPServer(("127.0.0.1", 8137), Fixture) as server:
        Thread(target=server.serve_forever, daemon=True).start()
        adb("reverse", "tcp:8137", "tcp:8137")
        try:
            test_playback()
        except Exception:
            shot("network-failure")
            raise
        finally:
            server.shutdown()
