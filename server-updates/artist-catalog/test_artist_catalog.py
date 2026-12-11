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


if __name__ == "__main__":
    unittest.main()
