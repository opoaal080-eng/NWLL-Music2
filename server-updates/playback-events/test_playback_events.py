import asyncio
import json
import unittest

from fastapi import FastAPI
from playback_events import PlaybackEvents, install, STATE, EVENTS
from install_playback_events import patch

def scope(token=b"one"):
    return {"type":"http","method":"GET","path":EVENTS,"raw_path":EVENTS.encode(),
            "headers":[(b"authorization",token)],"query_string":b"account=other"}

class PlaybackTests(unittest.IsolatedAsyncioTestCase):
    async def asyncSetUp(self):
        self.states = {b"one":{"revision":1,"track_id":"a"}, b"two":{"revision":7,"track_id":"b"}}
        async def host(scope, receive, send):
            self.assertEqual(scope["path"], STATE)
            self.assertEqual(scope["query_string"], b"")
            token = dict(scope["headers"]).get(b"authorization")
            state = self.states.get(token)
            await send({"type":"http.response.start","status":200 if state else 401,"headers":[]})
            await send({"type":"http.response.body","body":json.dumps(state).encode()})
        self.middleware = PlaybackEvents(host)

    async def test_authenticated_isolation_and_revocation(self):
        a, b = await asyncio.gather(self.middleware.read_state(scope()), self.middleware.read_state(scope(b"two")))
        self.assertEqual(json.loads(a[1])["track_id"],"a")
        self.assertEqual(json.loads(b[1])["track_id"],"b")
        self.assertEqual(await self.middleware.read_state(scope(b"bad")), (401,None))
        del self.states[b"one"]
        self.assertEqual(await self.middleware.read_state(scope()), (401,None))

    async def test_stream_delivers_changed_state_on_write_signal(self):
        m = self.middleware
        _, initial = await m.read_state(scope())
        signal = m.changed
        events = m.events(scope(),initial,signal)
        self.assertIn(b'"track_id":"a"',await anext(events))
        self.states[b"one"] = {"revision":2,"track_id":"c"}
        m.notify()
        self.assertIn(b'"track_id":"c"',await asyncio.wait_for(anext(events),1))
        await events.aclose()

    async def test_device_labels_from_accepted_write_reach_only_matching_stream(self):
        # Same device/revision for two accounts. Only the authenticated
        # account of the accepted PUT should see the output name.
        from fastapi import Request
        app = FastAPI()
        state = dict(revision=1, device_id="ios_12345678", playing=True,
                     track_id="song", queue=["song"])

        @app.middleware("http")
        async def guard(request, call_next):
            request.state._nw_session = {"user_id": request.headers["authorization"]}
            return await call_next(request)

        @app.get(STATE)
        async def read():
            return state

        @app.put(STATE)
        async def write(request: Request):
            state["revision"] += 1
            return {"ok": True, "revision": state["revision"]}

        adapter = PlaybackEvents(app)
        def request(token):
            return dict(scope(token), http_version="1.1", scheme="https",
                        server=("localhost", 443), client=("localhost", 1),
                        asgi={"version":"3.0","spec_version":"2.4"})

        async def publish(output):
            put = dict(request(b"one"), path=STATE, method="PUT")
            put["headers"] += [(b"x-nw-device-id", b"ios_12345678"),
                               (b"x-nw-playback-name", b"iPhone%20%D0%98%D1%80%D1%8B"),
                               (b"x-nw-playback-output", output)]
            async def receive():
                await asyncio.Future()
            async def send(message):
                if message["type"] == "http.response.start":
                    self.assertEqual(message["status"], 200)
            await asyncio.wait_for(adapter(put, receive, send), 2)

        sub = request(b"one")
        _, first = await adapter.read_state(sub)
        stream = adapter.events(sub, first, adapter.changed)
        self.assertNotIn(b"device_name", await anext(stream))
        await publish(b"AirPods%20Pro")
        event = json.loads((await asyncio.wait_for(anext(stream), 1))[6:])
        self.assertEqual(event["device_name"], "iPhone Иры")
        self.assertEqual(event["output_name"], "AirPods Pro")
        _, other = await adapter.read_state(request(b"two"))
        self.assertNotIn(b"device_name", other)
        await publish(b"")
        event = json.loads((await asyncio.wait_for(anext(stream), 1))[6:])
        self.assertEqual(event["output_name"], "")
        self.assertEqual(event["revision"], 3)
        await stream.aclose()
        state["revision"] += 1
        self.assertNotIn(b"device_name", (await adapter.read_state(sub))[1])

    async def test_rejected_writes_never_set_labels(self):
        async def rejected(scope, receive, send):
            scope["state"] = {"_nw_session": {"user_id": "one"}}
            await send({"type":"http.response.start", "status":409, "headers":[]})
            await send({"type":"http.response.body", "body":b'{"revision":7}'})
        async def send(message):
            pass
        m = PlaybackEvents(rejected)
        put = dict(scope(), path=STATE, method="PUT")
        put["headers"].extend([(b"x-nw-device-id", b"ios_12345678"),
                               (b"x-nw-playback-name", b"Fake")])
        await m(put, None, send)
        self.assertFalse(m.labels)

    def test_install_checks_routes_and_idempotence(self):
        app = FastAPI()
        with self.assertRaises(RuntimeError):
            install(app)
        @app.get(STATE)
        def read(): return {}
        @app.put(STATE)
        def write(): return {}
        install(app)
        install(app)
        self.assertEqual(len(app.user_middleware),1)
        source = 'app = FastAPI()\n@app.get("/api/playback/state")\ndef state(): pass\n'
        revised = patch(source)
        self.assertEqual(patch(revised),revised)
        self.assertIn("_nw_install_playback_events(app)",revised)

if __name__ == "__main__":
    unittest.main()
