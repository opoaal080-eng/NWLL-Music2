"""Authenticated playback SSE adapter for the existing Nightwell FastAPI API.

No playback database, new identity scheme, or write endpoint is introduced.
Every snapshot is read through the existing GET /api/playback/state handler
and its middleware, with the subscriber's own credentials.
"""
import asyncio
import json
import time
import unicodedata
from collections import OrderedDict
from urllib.parse import unquote

from starlette.responses import JSONResponse, StreamingResponse

STATE = "/api/playback/state"
EVENTS = "/api/playback/events"
MAX_BODY = 1024 * 1024
MAX_STREAMS = 128
HEADERS = {"Cache-Control": "private, no-store, no-transform",
           "X-Accel-Buffering": "no"}


def _account(scope):
    # app.py caches the authenticated session here. Never use a query
    # parameter, device ID or caller-provided account header as identity.
    session = (scope.get("state") or {}).get("_nw_session")
    if isinstance(session, dict) and session.get("user_id"):
        return str(session["user_id"])
    return None


def _label(raw):
    try:
        text = unquote(raw[:768].decode("ascii"), errors="strict")
    except UnicodeError:
        return ""
    text = "".join(c for c in text if unicodedata.category(c) != "Cc"
                   and not 0x202A <= ord(c) <= 0x202E and not 0x2066 <= ord(c) <= 0x2069)
    return " ".join(text[:64].split())


class PlaybackEvents:
    def __init__(self, app):
        self.app = app
        self.changed = asyncio.Event()
        self.active = 0
        # Bounded, process-local, short-lived metadata only. Never cache
        # credentials, audio, queue contents or an authenticated response.
        self.labels = OrderedDict()

    def remember(self, scope, reply):
        account = _account(scope)
        if not account:
            return
        try:
            result = json.loads(reply)
            headers = dict(scope.get("headers", ()))
            device = headers.get(b"x-nw-device-id", b"").decode("ascii")
        except (ValueError, RecursionError):
            return
        if not isinstance(result, dict) or result.get("ok") is False:
            return
        revision = result.get("revision")
        if type(revision) is not int or revision < 0 or not 1 <= len(device) <= 100:
            return
        name = _label(headers.get(b"x-nw-playback-name", b""))
        if not name:
            return
        output = _label(headers.get(b"x-nw-playback-output", b""))
        now = time.monotonic()
        while self.labels and (len(self.labels) >= 2048 or next(iter(self.labels.values()))[0] <= now):
            self.labels.popitem(last=False)
        key = (account, device, revision)
        self.labels[key] = (now + 90, name, output)
        self.labels.move_to_end(key)

    def attach_labels(self, scope, value):
        account = _account(scope)
        device = value.get("device_id")
        if not account or not isinstance(device, str) or not value.get("playing"):
            return
        entry = self.labels.get((account, device, value["revision"]))
        if entry and entry[0] > time.monotonic():
            value["device_name"], value["output_name"] = entry[1:]

    def notify(self):
        previous = self.changed
        self.changed = asyncio.Event()
        previous.set()

    async def read_state(self, original):
        # Dispatch an ordinary authenticated GET, not a direct route call.
        # No client-supplied account ID is accepted.
        scope = dict(original)
        scope.update(path=STATE, raw_path=STATE.encode(), method="GET",
                     query_string=b"", state={})
        headers = [(key, value) for key, value in original.get("headers", [])
                   if key.lower() not in (b"accept", b"if-none-match",
                                          b"if-modified-since", b"content-length")]
        headers.append((b"accept", b"application/json"))
        scope["headers"] = headers
        body = bytearray()
        status = 503
        received = False

        async def receive():
            nonlocal received
            if not received:
                received = True
                return {"type": "http.request", "body": b"", "more_body": False}
            await asyncio.Future()

        async def send(message):
            nonlocal status
            if message["type"] == "http.response.start":
                status = message["status"]
            elif message["type"] == "http.response.body":
                chunk = message.get("body", b"")
                if len(body) + len(chunk) > MAX_BODY:
                    raise ValueError("state exceeds SSE limit")
                body.extend(chunk)

        try:
            await asyncio.wait_for(self.app(scope, receive, send), timeout=10)
            if status != 200:
                return status, None
            value = json.loads(body)
            if (not isinstance(value, dict) or type(value.get("revision")) is not int
                    or value["revision"] < 0 or value.get("ok") is False):
                return 502, None
            self.attach_labels(scope, value)
            return 200, json.dumps(value, ensure_ascii=False, separators=(",", ":"),
                                   allow_nan=False).encode("utf-8")
        except (ValueError, TypeError, UnicodeError, asyncio.TimeoutError):
            return 503, None

    async def events(self, scope, initial, signal):
        last = initial
        heartbeat = time.monotonic()
        yield b"data: " + initial + b"\n\n"
        while True:
            try:
                await asyncio.wait_for(signal.wait(), timeout=2)
                # Coalesce simultaneous writes and bound wakeups across accounts.
                await asyncio.sleep(0.20)
            except asyncio.TimeoutError:
                pass
            signal = self.changed
            status, state = await self.read_state(scope)
            if status != 200 or state is None:
                # A revoked session, disabled device or server outage must end
                # the stream; the client reconnects or falls back to normal GET.
                return
            if state != last:
                last = state
                heartbeat = time.monotonic()
                yield b"data: " + state + b"\n\n"
            elif time.monotonic() - heartbeat >= 10:
                heartbeat = time.monotonic()
                yield b": keepalive\n\n"

    async def __call__(self, scope, receive, send):
        if scope.get("type") != "http":
            return await self.app(scope, receive, send)
        path = scope.get("path")
        method = scope.get("method")
        if path == EVENTS and method == "GET":
            if self.active >= MAX_STREAMS:
                return await JSONResponse({"error": "Playback stream busy"}, status_code=429,
                                          headers=HEADERS)(scope, receive, send)
            self.active += 1
            try:
                signal = self.changed
                status, state = await self.read_state(scope)
                if status != 200 or state is None:
                    return await JSONResponse({"error": "Playback stream unavailable"},
                                              status_code=status, headers=HEADERS)(scope, receive, send)
                response = StreamingResponse(self.events(scope, state, signal),
                                             media_type="text/event-stream", headers=HEADERS)
                await response(scope, receive, send)
            finally:
                self.active -= 1
            return
        if path == STATE and method == "PUT":
            status = 0
            reply = bytearray()

            async def wrapped(message):
                nonlocal status
                if message["type"] == "http.response.start":
                    status = message["status"]
                elif message["type"] == "http.response.body" and 200 <= status < 300:
                    # Only inspect the small acknowledgement after the original
                    # handler accepts this write. Forward all ASGI frames intact.
                    reply.extend(message.get("body", b"")[:max(0, MAX_BODY + 1 - len(reply))])
                    if not message.get("more_body") and len(reply) <= MAX_BODY:
                        self.remember(scope, reply)
                await send(message)

            await self.app(scope, receive, wrapped)
            if 200 <= status < 300:
                # Notification contains NO account data. Each subscriber must
                # re-read their own authenticated state. Timeout also handles
                # writes made by other workers.
                self.notify()
            return
        return await self.app(scope, receive, send)


def install(app):
    if getattr(app.state, "nw_playback_events_installed", False):
        return
    methods = set()
    for route in app.routes:
        if getattr(route, "path", None) == EVENTS:
            raise RuntimeError("Playback SSE route already exists")
        if getattr(route, "path", None) == STATE:
            methods.update(getattr(route, "methods", ()) or ())
    if not {"GET", "PUT"}.issubset(methods):
        raise RuntimeError("Expected existing GET/PUT /api/playback/state; app.py requires review")
    app.add_middleware(PlaybackEvents)
    app.state.nw_playback_events_installed = True
