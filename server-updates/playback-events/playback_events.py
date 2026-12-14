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

from starlette.responses import JSONResponse, StreamingResponse, Response

STATE = "/api/playback/state"
EVENTS = "/api/playback/events"
MAX_BODY = 1024 * 1024
MAX_STREAMS = 128
HEARTBEAT = 10
RECHECK = 60
MODE = b"x-nw-playback-mode"


def compact(scope):
    return dict(scope.get("headers", ())).get(MODE) == b"compact"


def project(value):
    # Explicit allowlist. Metadata (including artwork) is resolved locally by ID.
    result = {k: value[k] for k in ("revision", "track_id", "playing", "device_id",
                                   "device_name", "output_name", "playback_source") if k in value}
    result["compact"] = True
    return result


async def adapt_write(scope, receive):
    """Expand only a small application/json request for the old live_sync handler.
    Authentication, CSRF, revision and device checks still run inside app.py.
    """
    headers = dict(scope["headers"])
    if (b"transfer-encoding" in headers or b"content-encoding" in headers
            or headers.get(b"content-type", b"").split(b";", 1)[0].strip().lower() != b"application/json"):
        raise ValueError
    size = int(headers.get(b"content-length", b"0"))
    if not 0 < size <= 4096:
        raise ValueError
    body = bytearray()
    while True:
        message = await receive()
        if message["type"] != "http.request":
            raise ValueError
        body.extend(message.get("body", b""))
        if len(body) > size:
            raise ValueError
        if not message.get("more_body"):
            break
    if len(body) != size:
        raise ValueError
    payload = json.loads(body)
    if not isinstance(payload, dict) or set(payload) != {"device_id", "track_id", "playing", "revision", "takeover"}:
        raise ValueError
    if (type(payload["playing"]) is not bool or type(payload["takeover"]) is not bool
            or type(payload["revision"]) is not int or payload["revision"] < 0
            or not isinstance(payload["track_id"], str) or not payload["track_id"]
            or not isinstance(payload["device_id"], str) or not payload["device_id"]):
        raise ValueError
    payload.update(queue=[payload["track_id"]], position=0, repeat=0, shuffle=False,
                   wave=False, holiday_wave=False)
    data = json.dumps(payload, separators=(",", ":"), allow_nan=False).encode()
    updated = [(k, v) for k, v in scope["headers"] if k != b"content-length"]
    updated.append((b"content-length", str(len(data)).encode()))
    inner_scope = dict(scope, headers=updated)
    delivered = False

    async def adapted():
        nonlocal delivered
        if not delivered:
            delivered = True
            return {"type":"http.request", "body":data, "more_body":False}
        return await receive()

    return inner_scope, adapted

HEADERS = {"Cache-Control": "private, no-store, no-transform",
           "X-Accel-Buffering": "no"}


def _account(scope):
    # app.py caches the authenticated session here. Never use a query
    # parameter, device ID or caller-provided account header as identity.
    session = (scope.get("state") or {}).get("_nw_session")
    if isinstance(session, dict) and session.get("user_id"):
        return str(session["user_id"])
    return None


def _label(raw, limit=64):
    try:
        text = unquote(raw[:limit * 12].decode("ascii"), errors="strict")
    except UnicodeError:
        return ""
    text = "".join(c for c in text if unicodedata.category(c) != "Cc"
                   and not 0x202A <= ord(c) <= 0x202E and not 0x2066 <= ord(c) <= 0x2069)
    return " ".join(text[:limit].split())


class PlaybackEvents:
    def __init__(self, app):
        self.app = app
        self.listeners = {}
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
        source = _label(headers.get(b"x-nw-playback-source", b""), 80)
        if not name and not source:
            return
        output = _label(headers.get(b"x-nw-playback-output", b""))
        now = time.monotonic()
        while self.labels and (len(self.labels) >= 2048 or next(iter(self.labels.values()))[0] <= now):
            self.labels.popitem(last=False)
        key = (account, device, revision)
        self.labels[key] = (now + 86400, name, output, source)
        self.labels.move_to_end(key)

    def attach_labels(self, scope, value):
        account = _account(scope)
        device = value.get("device_id")
        if not account or not isinstance(device, str) or not value.get("playing"):
            return
        entry = self.labels.get((account, device, value["revision"]))
        if entry and entry[0] > time.monotonic():
            if entry[1]:
                value["device_name"], value["output_name"] = entry[1:3]
            if entry[3] and compact(scope):
                value["playback_source"] = entry[3]

    def notify(self, account):
        # A signal never carries data. A newly connected client may still be
        # inside its first authenticated GET, so allow it to recheck once.
        for signal, owner in self.listeners.items():
            if owner is None or owner == account:
                signal.set()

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
            original["nw.playback.owner"] = _account(scope)
            self.attach_labels(scope, value)
            if compact(original):
                value = project(value)
            return 200, json.dumps(value, ensure_ascii=False, separators=(",", ":"),
                                   allow_nan=False).encode("utf-8")
        except (ValueError, TypeError, UnicodeError, asyncio.TimeoutError):
            return 503, None

    async def events(self, scope, initial, signal):
        def signature(data):
            if not compact(scope):
                return data
            # Ignore legacy players' seek, shuffle, queue and progress writes.
            value = json.loads(data)
            value.pop("revision", None)
            return value

        owner = scope.get("nw.playback.owner")
        self.listeners[signal] = owner
        last = signature(initial)
        check_at = time.monotonic() + RECHECK
        heartbeat_at = time.monotonic() + HEARTBEAT
        try:
            yield b"data: " + initial + b"\n\n"
            while True:
                delay = min(check_at, heartbeat_at) - time.monotonic()
                if delay > 0:
                    try:
                        await asyncio.wait_for(signal.wait(), timeout=delay)
                    except asyncio.TimeoutError:
                        pass
                if signal.is_set() or time.monotonic() >= check_at:
                    if signal.is_set():
                        await asyncio.sleep(0.15)
                    signal.clear()
                    status, state = await self.read_state(scope)
                    if status != 200 or state is None or scope.get("nw.playback.owner") != owner:
                        return
                    check_at = time.monotonic() + RECHECK
                    current = signature(state)
                    if current != last:
                        last = current
                        heartbeat_at = time.monotonic() + HEARTBEAT
                        yield b"data: " + state + b"\n\n"
                if time.monotonic() >= heartbeat_at:
                    heartbeat_at = time.monotonic() + HEARTBEAT
                    yield b": keepalive\n\n"
        finally:
            self.listeners.pop(signal, None)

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
            signal = asyncio.Event()
            self.listeners[signal] = None
            try:
                status, state = await self.read_state(scope)
                if status != 200 or state is None:
                    return await JSONResponse({"error": "Playback stream unavailable"},
                                              status_code=status, headers=HEADERS)(scope, receive, send)
                self.listeners[signal] = scope.get("nw.playback.owner")
                response = StreamingResponse(self.events(scope, state, signal),
                                             media_type="text/event-stream", headers=HEADERS)
                await response(scope, receive, send)
            finally:
                self.listeners.pop(signal, None)
                self.active -= 1
            return
        if path == STATE and method == "GET" and compact(scope):
            status, state = await self.read_state(scope)
            if status != 200 or state is None:
                return await JSONResponse({"error":"Playback state unavailable"},
                                          status_code=status, headers=HEADERS)(scope, receive, send)
            return await Response(state, media_type="application/json",
                                  headers=HEADERS)(scope, receive, send)
        if path in (STATE, "/api/playback/sync") and method == "PUT":
            if compact(scope):
                try:
                    scope, receive = await asyncio.wait_for(adapt_write(scope, receive), timeout=5)
                except (ValueError, RecursionError, asyncio.TimeoutError):
                    return await JSONResponse({"error":"Invalid compact playback state"},
                                              status_code=400, headers=HEADERS)(scope, receive, send)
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
                self.notify(_account(scope))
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
