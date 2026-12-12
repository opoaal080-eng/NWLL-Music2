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
