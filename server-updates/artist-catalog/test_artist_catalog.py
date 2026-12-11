import importlib.util
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
MODULE = Path(__file__).with_name("artist_catalog.py")
spec = importlib.util.spec_from_file_location("artist_catalog", MODULE)
catalog = importlib.util.module_from_spec(spec)
spec.loader.exec_module(catalog)


class ArtistDirectoryTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.db = Path(self.temp.name) / "catalog.db"
        self.images = Path(self.temp.name) / "images.json"
        self.directory = catalog.ArtistDirectory(
            self.db, image_map=self.images, image_hosts={"cdn.nightwell.test"}
        )
        self.owner = self.directory.owner_key("user-1")
        self.other = self.directory.owner_key("user-2")
        self.tracks = [
            {"id": "a", "title": "Сон", "artist": "Первый feat. Второй",
             "cover_url": "https://example.com/cover.jpg", "duration": 123.2},
            {"id": "b", "title": "Дождь", "artist": "Первый"},
            {"id": "c", "title": "Ночь", "artist": "Третий & Первый"},
        ]

    def test_feat_split_and_exact_membership(self):
        self.assertEqual(catalog.split_artists("Первый feat. Второй"), ["Первый", "Второй"])
        self.assertEqual(catalog.split_artists("Третий & Первый"), ["Третий", "Первый"])
        self.assertEqual(catalog.split_artists("А, а"), ["А"])

    def test_search_profile_and_correct_track_ids(self):
        self.assertEqual(self.directory.record(self.owner, self.tracks), 3)
        self.assertEqual([a["name"] for a in self.directory.search(self.owner, "пер")], ["Первый"])
        p = self.directory.profile(self.owner, "первый")
        self.assertEqual(p["total"], 3)
        self.assertEqual({x["id"] for x in p["tracks"]}, {"a", "b", "c"})

    def test_account_isolation(self):
        self.directory.record(self.owner, self.tracks)
        self.assertEqual(self.directory.search(self.other, "пер"), [])
        self.assertIsNone(self.directory.profile(self.other, "Первый"))

    def test_update_replaces_old_artist_links(self):
        self.directory.record(self.owner, self.tracks)
        self.directory.record(self.owner, [{"id": "a", "title": "Сон", "artist": "Новый"}])
        self.assertIsNone(self.directory.profile(self.owner, "Второй"))
        self.assertEqual(self.directory.profile(self.owner, "Новый")["total"], 1)

    def test_cloud_images_require_https_and_allowed_host(self):
        self.directory.record(self.owner, self.tracks)
        self.images.write_text(json.dumps({
            "Первый": "https://cdn.nightwell.test/artists/first.webp",
            "Второй": "https://evil.example/bad.webp",
        }, ensure_ascii=False), encoding="utf-8")
        self.assertEqual(
            self.directory.profile(self.owner, "Первый")["artist"]["image_url"],
            "https://cdn.nightwell.test/artists/first.webp",
        )
        self.assertIsNone(self.directory.profile(self.owner, "Второй")["artist"]["image_url"])
        self.assertIsNone(catalog.safe_image_url("http://cdn.nightwell.test/a", {"cdn.nightwell.test"}))
        self.assertIsNone(catalog.safe_image_url("https://cdn.nightwell.test.evil.example/a",
                                                  {"cdn.nightwell.test"}))

    def test_dedicated_artist_photo_not_uploader_or_album_art(self):
        self.directory.record(self.owner, [
            {"id": "portrait-1", "title": "Сон", "artist": "Первый",
             "artist_image_url": "https://cdn.nightwell.test/artists/first.webp",
             "artist_image_artist": "Первый",
             "cover_url": "https://other.example/album.jpg"},
            {"id": "portrait-2", "title": "Ночь", "artist": "Второй",
             "artist_image_url": "https://cdn.nightwell.test/uploader.webp",
             "artist_image_artist": "account-who-uploaded"},
        ])
        profile = self.directory.profile(self.owner, "Первый")
        self.assertEqual(profile["artist"]["image_url"],
                         "https://cdn.nightwell.test/artists/first.webp")
        self.assertIsNone(self.directory.profile(self.owner, "Второй")["artist"]["image_url"])
        self.assertNotIn("artist_image_url", profile["tracks"][0])

    def test_explicit_photo_survives_restart_and_host_changes_are_respected(self):
        self.directory.record(self.owner, [{
            "id": "persistent-photo", "title": "Сон", "artist": "Первый",
            "artist_image_url": "https://cdn.nightwell.test/portrait.webp",
            "artist_image_artist": "Первый"
        }])
        reopened = catalog.ArtistDirectory(self.db, self.images, {"cdn.nightwell.test"})
        self.assertEqual(reopened.profile(self.owner, "Первый")["artist"]["image_url"],
                         "https://cdn.nightwell.test/portrait.webp")
        restricted = catalog.ArtistDirectory(self.db, self.images, {"other.example"})
        self.assertIsNone(restricted.profile(self.owner, "Первый")["artist"]["image_url"])

    def test_local_portrait_and_banner_and_explicit_followers(self):
        photos = Path(self.temp.name) / "portraits"
        photos.mkdir()
        directory = catalog.ArtistDirectory(self.db, self.images, {"cdn.nightwell.test"}, photos)
        directory.record(self.owner, self.tracks)
        aid = catalog.artist_id("Первый")
        (photos / (aid + ".jpg")).write_bytes(b"fixture")
        (photos / (aid + "-banner.png")).write_bytes(b"fixture")
        self.images.write_text(json.dumps({"Первый": {"followers_count": 123}}), encoding="utf-8")
        profile = directory.profile(self.owner, "Первый")["artist"]
        self.assertTrue(profile["image_url"].startswith("/api/artists/image/" + aid + "/portrait?v="))
        self.assertTrue(profile["banner_url"].startswith("/api/artists/image/" + aid + "/banner?v="))
        self.assertEqual(profile["followers_count"], 123)
        self.assertIsNone(directory.portrait_file("../private", "portrait"))
        self.assertIsNone(directory.portrait_file(aid, "../private"))
        self.assertIsNone(directory.profile(self.owner, "Второй")["artist"]["followers_count"])

    def test_managed_avatar_priority_and_fallback(self):
        import io
        from PIL import Image
        photos = Path(self.temp.name) / "managed"
        photos.mkdir()
        directory = catalog.ArtistDirectory(self.db, self.images, {"cdn.nightwell.test"}, photos)
        self.images.write_text(json.dumps({"Первый": "https://cdn.nightwell.test/first.jpg"}), encoding="utf-8")
        data = io.BytesIO()
        Image.new("RGB", (1200, 800), "red").save(data, "JPEG")
        directory.save_avatar("Первый", data.getvalue())
        first = directory.avatar(self.owner, "Первый")
        self.assertTrue(first["managed"])
        self.assertTrue(first["image_url"].startswith("/api/artists/image/"))
        self.assertEqual(directory.avatar(self.other, "Первый")["image_url"], first["image_url"])
        with self.assertRaises(ValueError):
            directory.save_avatar("Первый", b"invalid")
        self.assertEqual(directory.avatar(self.owner, "Первый")["image_url"], first["image_url"])
        directory.delete_avatar("Первый")
        self.assertFalse(directory.avatar(self.owner, "Первый")["managed"])
        self.assertEqual(directory.avatar(self.owner, "Первый")["image_url"], "https://cdn.nightwell.test/first.jpg")

    def test_avatar_large_encoded_file_has_no_fixed_weight_limit(self):
        import io
        from PIL import Image
        photos = Path(self.temp.name) / "large"
        photos.mkdir()
        directory = catalog.ArtistDirectory(self.db, self.images, {"cdn.nightwell.test"}, photos)
        data = io.BytesIO()
        Image.new("RGB", (1024, 1024), "blue").save(data, "JPEG")
        raw = data.getvalue() + b"\0" * (9 * 1024 * 1024)
        directory.save_avatar_file("Первый", io.BytesIO(raw))
        result = directory.avatar(self.owner, "Первый")
        self.assertTrue(result["managed"])
        self.assertEqual(result["avatar_api"], 2)
        self.assertLess((photos / (catalog.artist_id("Первый") + "-managed.jpg")).stat().st_size, len(raw))

    def test_insecure_metadata_not_reindexed(self):
        self.directory.record(self.owner, [dict(
            self.tracks[0], email="private@example.com", api_key="super-secret")])
        profile = self.directory.profile(self.owner, "Первый")
        self.assertEqual(len(profile["tracks"]), 1)
        self.assertNotIn("email", profile["tracks"][0])
        self.assertNotIn("api_key", profile["tracks"][0])

    def test_remote_uploader_does_not_become_artist(self):
        uploaded = [
            {"id": "remote-1", "title": "Настоящий артист — Настоящая песня",
             "artist": "unrelated_uploader_189", "source": "soundcloud", "is_remote": True},
            {"id": "remote-2", "title": "Название без автора",
             "artist": "random_poster", "source": "soundcloud", "is_remote": True},
            {"id": "remote-3", "title": "Новая песня",
             "artist": "release-uploader", "source": "soundcloud", "is_remote": True,
             "performer": "Подписанный артист"},
        ]
        self.assertEqual(self.directory.record(self.owner, uploaded), 3)
        self.assertEqual(self.directory.search(self.owner, "unrelated"), [])
        self.assertEqual([x["name"] for x in self.directory.search(self.owner, "random")],
                         ["random_poster"])
        self.assertEqual(self.directory.search(self.owner, "настоящ"), [
            self.directory.profile(self.owner, "Настоящий артист")["artist"]])
        artist_tracks = self.directory.profile(self.owner, "Настоящий артист")["tracks"]
        self.assertEqual(artist_tracks[0]["artist"], "Настоящий артист")
        self.assertEqual(artist_tracks[0]["title"], "Настоящая песня")
        self.assertEqual(artist_tracks[0]["uploader"], "unrelated_uploader_189")
        self.assertEqual(self.directory.profile(self.owner, "Подписанный артист")["total"], 1)

    def test_query_limit_and_missing(self):
        self.directory.record(self.owner, self.tracks)
        self.assertEqual(self.directory.search(self.owner, "not present"), [])
        self.assertIsNone(self.directory.profile(self.owner, "not present"))


class AvatarRouteTests(unittest.IsolatedAsyncioTestCase):
    async def test_existing_artist_routes_do_not_shadow_avatar_api(self):
        import io
        import os
        from unittest.mock import patch
        from PIL import Image
        from fastapi import FastAPI, Request, HTTPException
        import httpx

        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            app = FastAPI()

            @app.get("/api/artists/{name}")
            def legacy_artist(name: str):
                raise HTTPException(404, "Исполнитель не найден")

            @app.get("/api/artists/image/{aid}/{kind}")
            def legacy_image(aid: str, kind: str):
                raise HTTPException(404, "Старый маршрут")

            @app.get("/api/me")
            def me(request: Request):
                return {"user": {"is_admin": request.cookies.get("nw_session") == "admin"}, "csrf": "test-token"}

            @app.get("/api/admin/catalog-cms/tracks")
            def admin_tracks():
                return {"items": []}

            def identity(request):
                return request.cookies.get("nw_session")

            with patch.dict(os.environ, {"NW_ARTIST_PORTRAIT_DIR": str(root / "portraits")}):
                directory = catalog.install(app, identity, root / "index.sqlite")

            data = io.BytesIO()
            Image.new("RGB", (1024, 1024), "red").save(data, "JPEG")
            photo = data.getvalue() + b"\0" * (9 * 1024 * 1024)
            transport = httpx.ASGITransport(app=app)
            async with httpx.AsyncClient(transport=transport, base_url="https://music.nightwell.test") as client:
                headers = {"cookie": "nw_session=admin", "x-csrf-token": "test-token", "content-type": "image/jpeg"}
                url = "/api/admin/catalog-cms/artist-avatar?name=NEXTIME"
                result = await client.put(url, content=photo, headers=headers)
                self.assertEqual(result.status_code, 200, result.text)
                saved = result.json()
                self.assertTrue(saved["managed"])
                self.assertEqual(saved["avatar_route"], 3)
                for path in ("/api/artists/avatar", "/api/artist-avatars/v3"):
                    response = await client.get(path, params={"name": "nextime"}, headers={"cookie": "nw_session=listener"})
                    self.assertEqual(response.status_code, 200, response.text)
                    self.assertEqual(response.json()["image_url"], saved["image_url"])
                image = await client.get(saved["image_url"], headers={"cookie": "nw_session=listener"})
                self.assertEqual(image.status_code, 200)
                self.assertEqual(Image.open(io.BytesIO(image.content)).size, (1024, 1024))
                self.assertEqual((await client.put(url, content=photo, headers={"cookie": "nw_session=listener", "x-csrf-token": "test-token", "content-type": "image/jpeg"})).status_code, 403)
                self.assertEqual((await client.get("/api/artist-avatars/v3?name=NEXTIME")).status_code, 401)
                self.assertEqual((await client.get("/api/artists/unrelated")).status_code, 404)
                self.assertEqual((await client.delete(url, headers=headers)).status_code, 200)
                removed = await client.get("/api/artists/avatar?name=NEXTIME", headers={"cookie": "nw_session=listener"})
                self.assertFalse(removed.json()["managed"])

                # Simulate the transport of a 1000x1000 high-quality photo:
                # the individual HTTP bodies remain below 32 KiB.
                import random
                pixels = random.Random(12).randbytes(1000 * 1000 * 3)
                original = Image.frombytes("RGB", (1000, 1000), pixels)
                encoded = io.BytesIO()
                original.save(encoded, "JPEG", quality=96)
                jpeg = encoded.getvalue()
                self.assertGreater(len(jpeg), 426 * 1024)
                token = "a" * 32
                chunk_url = "/api/admin/catalog-cms/artist-avatar/chunk"
                for offset in range(0, len(jpeg), 24 * 1024):
                    part = jpeg[offset:offset+24*1024]
                    response = await client.post(chunk_url, params={"name":"NEXTIME","upload_id":token,"offset":offset},content=part,headers=headers)
                    self.assertEqual(response.status_code, 200, response.text)
                    self.assertEqual(response.json()["offset"], offset + len(part))
                response = await client.post(chunk_url, params={"name":"NEXTIME","upload_id":token,"offset":len(jpeg),"finish":"true"},content=b"",headers=headers)
                self.assertEqual(response.status_code,200,response.text)
                self.assertTrue(response.json()["managed"])
                self.assertTrue(response.json()["avatar_chunks"])
                published = await client.get(response.json()["image_url"],headers={"cookie":"nw_session=listener"})
                self.assertEqual(published.status_code,200)
                self.assertEqual(Image.open(io.BytesIO(published.content)).size,(1000,1000))


if __name__ == "__main__":
    unittest.main()
