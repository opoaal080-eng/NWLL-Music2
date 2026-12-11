"""Nightwell artist directory: private account-scoped index of playable catalogue metadata.

Mount with install(app, identity, db_path). Works with existing /api/tracks endpoints.
Artist photographs come only from the operator's authorized cloud-image mapping.
No SoundCloud scraping, API calls or reuse of track cover art.
"""
import asyncio
import base64
import binascii
import hmac
import io
import tempfile
import hashlib
import inspect
import json
import os
import re
import sqlite3
import time
import unicodedata
from pathlib import Path
from urllib.parse import urlsplit

from fastapi import HTTPException, Request
from fastapi.responses import FileResponse, JSONResponse
from artist_metadata import clean_track, has_performer

MAX_TRACKS_PER_RESPONSE = 3000
MAX_PROFILE_TRACKS = 500
MAX_QUERY_CHARS = 120


def normalized(value):
    value = unicodedata.normalize("NFKC", str(value or "")).casefold().replace("ё", "е")
    return " ".join(re.findall(r"[^\W_]+", value, re.UNICODE))


def split_artists(value):
    if not isinstance(value, str):
        return []
    value = re.sub(r"(?i)[\(\[]\s*(?:feat\.?|ft\.?|featuring)\s+", ", ", value)
    value = re.sub(r"(?i)\s+(?:feat\.?|ft\.?|featuring|&|×|x)\s+", ", ", value)
    value = re.sub(r"[\)\]]", "", value)
    result, seen = [], set()
    for item in value.split(","):
        name = item.strip()
        key = normalized(name)
        if key and len(name) <= 160 and key not in seen:
            result.append(name)
            seen.add(key)
    return result[:10]


def artist_id(name):
    return hashlib.sha256(("nightwell-artist:" + normalized(name)).encode()).hexdigest()[:24]


def safe_image_url(url, allowed_hosts):
    if not isinstance(url, str) or len(url) > 2048:
        return None
    try:
        parts = urlsplit(url)
        host = (parts.hostname or "").lower()
        if (parts.scheme != "https" or not host or host not in allowed_hosts or
                parts.username or parts.password or parts.port not in (None, 443)):
            return None
        return url
    except ValueError:
        return None


class ArtistDirectory:
    def __init__(self, db_path, image_map=None, image_hosts=None, portrait_dir=None):
        self.db_path = Path(db_path)
        self.db_path.parent.mkdir(parents=True, exist_ok=True)
        self.image_map_path = Path(image_map) if image_map else None
        self.portrait_dir = Path(portrait_dir).resolve() if portrait_dir else None
        self.image_hosts = {v.strip().lower() for v in (image_hosts or []) if v.strip()}
        self._images = {}
        self._metadata_images = {}
        self._image_updated = 0
        self._lookups = {}
        self._lookup_lock = asyncio.Lock()
        with self.connect() as db:
            db.executescript("""
                CREATE TABLE IF NOT EXISTS artist_directory_tracks (
                    owner TEXT NOT NULL, track_id TEXT NOT NULL, payload TEXT NOT NULL,
                    updated REAL NOT NULL, PRIMARY KEY(owner, track_id));
                CREATE TABLE IF NOT EXISTS artist_directory_artists (
                    owner TEXT NOT NULL, artist_id TEXT NOT NULL, name TEXT NOT NULL,
                    name_key TEXT NOT NULL, PRIMARY KEY(owner, artist_id));
                CREATE INDEX IF NOT EXISTS idx_directory_artist_search
                    ON artist_directory_artists(owner, name_key);
                CREATE TABLE IF NOT EXISTS artist_directory_artist_tracks (
                    owner TEXT NOT NULL, artist_id TEXT NOT NULL, track_id TEXT NOT NULL,
                    PRIMARY KEY(owner, artist_id, track_id));
                CREATE INDEX IF NOT EXISTS idx_directory_artist_tracks_track
                    ON artist_directory_artist_tracks(owner, track_id);
                CREATE TABLE IF NOT EXISTS artist_directory_photos (
                    owner TEXT NOT NULL, name_key TEXT NOT NULL, image_url TEXT NOT NULL,
                    updated REAL NOT NULL, PRIMARY KEY(owner, name_key));
            """)

    def connect(self):
        db = sqlite3.connect(str(self.db_path), timeout=8)
        db.row_factory = sqlite3.Row
        db.execute("PRAGMA busy_timeout=8000")
        return db

    def owner_key(self, account):
        return hashlib.sha256(("nw-directory:" + str(account)).encode()).hexdigest()

    def record(self, owner, items):
        count = 0
        if not isinstance(items, list):
            return count
        with self.connect() as db:
            for raw_item in items[:MAX_TRACKS_PER_RESPONSE]:
                if not isinstance(raw_item, dict):
                    continue
                item = clean_track(raw_item)
                if not has_performer(item):
                    # Remove legacy uploader associations from an old index as soon
                    # as the corresponding track is observed again.
                    tid = item.get("id")
                    if isinstance(tid, str) and 1 <= len(tid) <= 128:
                        db.execute(
                            "DELETE FROM artist_directory_artist_tracks "
                            "WHERE owner=? AND track_id=?", (owner, tid))
                        db.execute(
                            "DELETE FROM artist_directory_tracks WHERE owner=? AND track_id=?",
                            (owner, tid))
                    continue
                tid, title, artist = item.get("id"), item.get("title"), item.get("artist")
                if (not isinstance(tid, str) or not 1 <= len(tid) <= 128 or
                        not isinstance(title, str) or not 1 <= len(title.strip()) <= 300 or
                        not isinstance(artist, str) or not 1 <= len(artist.strip()) <= 300):
                    continue
                names = split_artists(artist)
                if not names:
                    continue
                public = {k: item[k] for k in
                          ("id", "title", "artist", "album", "duration", "cover_url",
                           "source", "source_url", "is_remote", "uploader",
                           "performer", "artist_credit", "metadata_artist", "_artist_checked")
                          if k in item and isinstance(item[k], (str, int, float, bool, type(None)))}
                if isinstance(public.get("cover_url"), str) and len(public["cover_url"]) > 2048:
                    public.pop("cover_url")
                db.execute(
                    "INSERT INTO artist_directory_tracks(owner,track_id,payload,updated) "
                    "VALUES (?,?,?,?) ON CONFLICT(owner,track_id) DO UPDATE SET "
                    "payload=excluded.payload,updated=excluded.updated",
                    (owner, tid, json.dumps(public, ensure_ascii=False, allow_nan=False), time.time()))
                db.execute("DELETE FROM artist_directory_artist_tracks WHERE owner=? AND track_id=?",
                           (owner, tid))
                # Accept a dedicated ARTIST photo, never track cover art or
                # SoundCloud uploader avatar. The explicit credited artist must
                # match the portrait owner and the host must be operator-approved.
                image_name = item.get("artist_image_artist") or item.get("metadata_artist")
                image = safe_image_url(item.get("artist_image_url"), self.image_hosts)
                if image and isinstance(image_name, str):
                    for artist_name in names:
                        if normalized(image_name) == normalized(artist_name):
                            key = normalized(artist_name)
                            self._metadata_images[(owner, key)] = image
                            db.execute(
                                "INSERT INTO artist_directory_photos(owner,name_key,image_url,updated) "
                                "VALUES (?,?,?,?) ON CONFLICT(owner,name_key) DO UPDATE SET "
                                "image_url=excluded.image_url,updated=excluded.updated",
                                (owner, key, image, time.time()))
                if len(self._metadata_images) > 5000:
                    self._metadata_images.clear()
                for name in names:
                    aid, key = artist_id(name), normalized(name)
                    db.execute(
                        "INSERT INTO artist_directory_artists(owner,artist_id,name,name_key) "
                        "VALUES (?,?,?,?) ON CONFLICT(owner,artist_id) DO UPDATE SET name=excluded.name",
                        (owner, aid, name, key))
                    db.execute("INSERT OR IGNORE INTO artist_directory_artist_tracks VALUES (?,?,?)",
                               (owner, aid, tid))
                count += 1
            # Artist records left orphaned after metadata updates are dropped.
            db.execute(
                "DELETE FROM artist_directory_artists WHERE owner=? AND NOT EXISTS "
                "(SELECT 1 FROM artist_directory_artist_tracks r WHERE "
                "r.owner=artist_directory_artists.owner AND "
                "r.artist_id=artist_directory_artists.artist_id)", (owner,))
        return count

    def refresh_image_map(self):
        if not self.image_map_path or not self.image_map_path.is_file():
            self._images = {}
            return
        try:
            stamp = self.image_map_path.stat().st_mtime_ns
            if stamp == self._image_updated:
                return
            data = json.loads(self.image_map_path.read_text(encoding="utf-8"))
            if not isinstance(data, dict):
                return
            clean = {}
            for name, value in list(data.items())[:50000]:
                key = normalized(name)
                if not key:
                    continue
                if isinstance(value, dict):
                    url = safe_image_url(value.get("image_url") or value.get("avatar_url"), self.image_hosts)
                    banner = safe_image_url(value.get("banner_url"), self.image_hosts)
                    followers = value.get("followers_count")
                    if not isinstance(followers, int) or isinstance(followers, bool) or followers < 0:
                        followers = None
                    if url or banner or followers is not None:
                        clean[key] = {"image_url": url, "banner_url": banner, "followers_count": followers}
                else:
                    url = safe_image_url(value, self.image_hosts)
                    if url:
                        clean[key] = {"image_url": url}
            self._images, self._image_updated = clean, stamp
        except (OSError, ValueError, json.JSONDecodeError):
            # A bad config must never break music playback or artist search.
            pass

    def portrait_file(self, aid, kind="portrait"):
        if (self.portrait_dir is None or not isinstance(aid, str) or
                not re.fullmatch(r"[a-f0-9]{24}", aid) or kind not in ("portrait", "banner")):
            return None
        stem = aid + ("-banner" if kind == "banner" else "")
        names = ([aid + "-managed.jpg"] if kind == "portrait" else []) + [
            stem + suffix for suffix in (".jpg", ".jpeg", ".png", ".webp")]
        for filename in names:
            path = self.portrait_dir / filename
            try:
                if path.is_file() and not path.is_symlink() and 0 < path.stat().st_size <= 8 * 1024 * 1024:
                    return path
            except OSError:
                continue
        return None

    def portrait_url(self, aid, kind):
        path = self.portrait_file(aid, kind)
        if path is None:
            return None
        try:
            return "/api/artists/image/" + aid + "/" + kind + "?v=" + str(path.stat().st_mtime_ns)
        except OSError:
            return None

    def item(self, row, owner=None):
        self.refresh_image_map()
        key = row["name_key"]
        configured = self._images.get(key, {})
        photo = self.portrait_url(row["artist_id"], "portrait") or configured.get("image_url")
        if not photo:
            photo = safe_image_url(self._metadata_images.get((owner, key)), self.image_hosts)
        if not photo and owner:
            with self.connect() as db:
                saved = db.execute(
                    "SELECT image_url FROM artist_directory_photos WHERE owner=? AND name_key=?",
                    (owner, key)).fetchone()
            if saved:
                photo = safe_image_url(saved["image_url"], self.image_hosts)
        return {
            "id": row["artist_id"], "name": row["name"],
            "image_url": photo,
            "banner_url": configured.get("banner_url") or self.portrait_url(row["artist_id"], "banner"),
            "followers_count": configured.get("followers_count"),
            "track_count": int(row["cnt"]), "source": "nightwell"
        }

    def avatar(self, owner, name):
        aid = artist_id(name)
        result = self.item({"artist_id": aid, "name": name, "name_key": normalized(name), "cnt": 0}, owner)
        managed = self.portrait_dir / (aid + "-managed.jpg") if self.portrait_dir else None
        return {"id": aid, "name": name, "image_url": result["image_url"], "avatar_api": 2, "avatar_route": 3, "avatar_chunks": True,
                "managed": bool(managed and managed.is_file() and not managed.is_symlink())}

    def save_avatar(self, name, raw):
        return self.save_avatar_file(name, io.BytesIO(raw))

    def save_avatar_file(self, name, source):
        from PIL import Image, ImageOps, UnidentifiedImageError
        if not self.portrait_dir:
            raise ValueError("Папка портретов не настроена")
        try:
            with Image.open(source) as image:
                if image.format not in ("JPEG", "PNG", "WEBP") or image.width * image.height > 20_000_000:
                    raise ValueError("Неподдерживаемое или слишком большое фото")
                image = ImageOps.exif_transpose(image).convert("RGB")
                image.thumbnail((1024, 1024))
                # Atomic replacement; a failed write preserves the previous portrait.
                with tempfile.NamedTemporaryFile(dir=self.portrait_dir, suffix=".tmp", delete=False) as out:
                    temporary = Path(out.name)
                    try:
                        image.save(out, format="JPEG", quality=90, optimize=True)
                        out.flush()
                        os.fsync(out.fileno())
                    except Exception:
                        out.close()
                        temporary.unlink(missing_ok=True)
                        raise
                try:
                    os.replace(temporary, self.portrait_dir / (artist_id(name) + "-managed.jpg"))
                finally:
                    temporary.unlink(missing_ok=True)
        except (UnidentifiedImageError, OSError, Image.DecompressionBombError) as error:
            raise ValueError("Не удалось обработать фото") from error

    def delete_avatar(self, name):
        if self.portrait_dir:
            (self.portrait_dir / (artist_id(name) + "-managed.jpg")).unlink(missing_ok=True)

    def search(self, owner, q, limit=16):
        key = normalized(q)
        if len(key) < 2:
            return []
        with self.connect() as db:
            rows = db.execute("""
                SELECT a.artist_id, a.name, a.name_key, COUNT(r.track_id) AS cnt
                FROM artist_directory_artists a
                JOIN artist_directory_artist_tracks r
                    ON r.owner=a.owner AND r.artist_id=a.artist_id
                WHERE a.owner=? AND a.name_key LIKE ? ESCAPE '!'
                GROUP BY a.artist_id, a.name, a.name_key
                ORDER BY CASE WHEN a.name_key=? THEN 0
                              WHEN a.name_key LIKE ? ESCAPE '!' THEN 1 ELSE 2 END,
                         cnt DESC, a.name_key
                LIMIT ?
            """, (owner, "%" + key.replace("!", "!!").replace("%", "!%").replace("_", "!_") + "%",
                   key, key.replace("!", "!!").replace("%", "!%").replace("_", "!_") + "%", min(50, max(1, int(limit))))).fetchall()
        return [self.item(row, owner) for row in rows]

    def profile(self, owner, name):
        key = normalized(name)
        if not key:
            return None
        with self.connect() as db:
            row = db.execute("""
                SELECT a.artist_id, a.name, a.name_key, COUNT(r.track_id) AS cnt
                FROM artist_directory_artists a
                JOIN artist_directory_artist_tracks r
                    ON r.owner=a.owner AND r.artist_id=a.artist_id
                WHERE a.owner=? AND a.artist_id=?
                GROUP BY a.artist_id, a.name, a.name_key
            """, (owner, artist_id(name))).fetchone()
            if not row:
                return None
            tracks = db.execute("""
                SELECT t.payload FROM artist_directory_artist_tracks r
                JOIN artist_directory_tracks t ON t.owner=r.owner AND t.track_id=r.track_id
                WHERE r.owner=? AND r.artist_id=?
                ORDER BY t.updated DESC LIMIT ?
            """, (owner, row["artist_id"], MAX_PROFILE_TRACKS)).fetchall()
        return {"artist": self.item(row, owner), "tracks": [json.loads(x["payload"]) for x in tracks],
                "total": int(row["cnt"])}

    def should_refresh(self, owner, q, ttl=60):
        marker = (owner, normalized(q))
        now = time.monotonic()
        if self._lookups.get(marker, 0) > now:
            return False
        if len(self._lookups) > 3000:
            self._lookups = {k: v for k, v in self._lookups.items() if v > now}
        self._lookups[marker] = now + ttl
        return True


def install(app, identity, db_path, image_map=None, image_hosts=None):
    """Mount GET /api/artists and /api/artists/profile onto an existing FastAPI app.

    identity(request) must return the current account ID or None. No data is shared
    across accounts. The existing /api/tracks remains the only playable-track source.
    """
    if image_hosts is None:
        image_hosts = os.environ.get("NW_ARTIST_IMAGE_HOSTS", "music.nightwell.fun").split(",")
    if image_map is None:
        image_map = os.environ.get("NW_ARTIST_IMAGE_MAP") or str(
            Path(__file__).resolve().with_name("artist_images.json"))
    portrait_dir = os.environ.get("NW_ARTIST_PORTRAIT_DIR") or str(
        Path(__file__).resolve().with_name("artist_portraits"))
    Path(portrait_dir).mkdir(parents=True, exist_ok=True)
    directory = ArtistDirectory(db_path, image_map=image_map, image_hosts=image_hosts,
                                portrait_dir=portrait_dir)

    avatar_upload_lock = asyncio.Lock()
    # Temporary files are anonymous and disappear on restart. Only a few
    # administrator uploads can coexist; the original photo is resized on
    # the device, so the staging budget does not constrain original file size.
    avatar_staging = {}
    def discard_upload(token):
        entry = avatar_staging.pop(token, None)
        if entry:
            entry["file"].close()
    def expire_uploads():
        now = time.monotonic()
        for token, entry in list(avatar_staging.items()):
            if now - entry["updated"] > 300:
                discard_upload(token)
    existing_routes = {id(route) for route in app.router.routes}

    async def account_for(request):
        account = identity(request)
        if inspect.isawaitable(account):
            account = await account
        if not account:
            raise HTTPException(status_code=401, detail="Войди в Nightwell Music")
        return directory.owner_key(account)

    async def ingest(request, owner, q):
        if not directory.should_refresh(owner, q):
            return
        # Call the existing API through ASGI, forwarding only session headers,
        # never fetching an arbitrary remote URL or touching private files.
        import httpx
        headers = {k: v for k, v in request.headers.items()
                   if k.lower() in ("cookie", "x-csrf-token", "origin", "x-nw-device-token", "x-nw-device-id", "x-nw-device-platform")}
        try:
            async with httpx.AsyncClient(
                transport=httpx.ASGITransport(app=app), base_url=str(request.base_url),
                headers=headers, timeout=10
            ) as client:
                response = await client.get("/api/tracks", params={"q": q} if q else None)
            if response.status_code != 200:
                return
            tracks = response.json().get("tracks", [])
            await asyncio.to_thread(directory.record, owner, tracks)
        except (httpx.HTTPError, ValueError, TypeError):
            return

    @app.get("/api/artists")
    async def artists(request: Request, q: str = "", limit: int = 16):
        owner = await account_for(request)
        q = q.strip()
        if not 2 <= len(q) <= MAX_QUERY_CHARS:
            return {"artists": []}
        # First request also indexes the user's visible catalogue. Cached later.
        if directory.should_refresh(owner, "__initial_catalog__", ttl=600):
            await asyncio.gather(ingest(request, owner, ""), ingest(request, owner, q))
        else:
            await ingest(request, owner, q)
        return {"artists": await asyncio.to_thread(directory.search, owner, q, limit)}

    def valid_name(name):
        name = name.strip()
        if not 1 <= len(name) <= 160 or not normalized(name):
            raise HTTPException(status_code=400, detail="Укажи исполнителя")
        return name

    async def require_admin(request, write=False):
        owner = await account_for(request)
        # Reuse the deployed CMS authorization and device checks, not a client-supplied role.
        import httpx
        headers = {k: v for k, v in request.headers.items()
                   if k.lower() in ("cookie", "x-csrf-token", "origin", "x-nw-device-token", "x-nw-device-id", "x-nw-device-platform")}
        async with httpx.AsyncClient(transport=httpx.ASGITransport(app=app),
                                    base_url=str(request.base_url), headers=headers) as client:
            response = await client.get("/api/me")
            if response.status_code != 200:
                raise HTTPException(status_code=401, detail="Войди в Nightwell Music")
            identity_json = response.json()
            user = identity_json.get("user") or {}
            if user.get("is_admin") is not True:
                raise HTTPException(status_code=403, detail="Нужны права администратора")
            gate = await client.get("/api/admin/catalog-cms/tracks", params={"limit": 1})
            if gate.status_code != 200:
                raise HTTPException(status_code=403, detail="Доступ к каталогу не подтверждён")
            if write:
                expected = identity_json.get("csrf")
                actual = request.headers.get("x-csrf-token", "")
                if not isinstance(expected, str) or not expected or not hmac.compare_digest(expected.encode(), actual.encode()):
                    raise HTTPException(status_code=403, detail="Недействительный CSRF-токен")
        return owner

    @app.get("/api/artist-avatars/v3")
    @app.get("/api/artists/avatar")
    async def artist_avatar(request: Request, name: str):
        owner = await account_for(request)
        result = await asyncio.to_thread(directory.avatar, owner, valid_name(name))
        return JSONResponse(result, headers={"Cache-Control": "private, no-store"})

    @app.get("/api/admin/catalog-cms/artist-avatar")
    async def admin_avatar(request: Request, name: str):
        owner = await require_admin(request)
        return await asyncio.to_thread(directory.avatar, owner, valid_name(name))

    @app.put("/api/admin/catalog-cms/artist-avatar")
    async def update_avatar(request: Request, name: str):
        owner = await require_admin(request, write=True)
        name = valid_name(name)
        content_type = request.headers.get("content-type", "").split(";")[0].strip().lower()
        try:
            async with avatar_upload_lock:
                if content_type in ("image/jpeg", "image/png", "image/webp", "application/octet-stream"):
                    with tempfile.TemporaryFile(dir=directory.portrait_dir) as temporary:
                        async for part in request.stream():
                            await asyncio.to_thread(temporary.write, part)
                        await asyncio.to_thread(temporary.seek, 0)
                        await asyncio.to_thread(directory.save_avatar_file, name, temporary)
                else:
                    # Legacy base64 transport; modern clients stream raw images.
                    data = bytearray()
                    async for part in request.stream():
                        if len(data) + len(part) > 7_000_000:
                            raise HTTPException(status_code=413, detail="Обнови Nightwell Catalog для загрузки больших фотографий")
                        data.extend(part)
                    payload = json.loads(data)
                    raw = base64.b64decode(payload["jpeg"], validate=True)
                    await asyncio.to_thread(directory.save_avatar, name, raw)
        except (ValueError, KeyError, TypeError, binascii.Error) as error:
            raise HTTPException(status_code=422, detail=str(error) if isinstance(error, ValueError) else "Не удалось сохранить фото") from error
        except ImportError as error:
            raise HTTPException(status_code=503, detail="На сервере требуется Pillow") from error
        except OSError as error:
            raise HTTPException(status_code=507, detail="Не удалось записать фото на диск сервера") from error
        return await asyncio.to_thread(directory.avatar, owner, name)

    @app.post("/api/admin/catalog-cms/artist-avatar/chunk")
    async def avatar_chunk(request: Request, name: str, upload_id: str, offset: int = 0, finish: bool = False):
        owner = await require_admin(request, write=True)
        name = valid_name(name)
        if not re.fullmatch(r"[a-f0-9]{32}", upload_id) or offset < 0:
            raise HTTPException(400, "Некорректный идентификатор или позиция загрузки")
        aid = artist_id(name)
        # Bound each incoming request, not the original photograph.
        part = bytearray()
        async for piece in request.stream():
            if len(part) + len(piece) > 65536:
                raise HTTPException(413, "Уменьши размер части загрузки")
            part.extend(piece)
        async with avatar_upload_lock:
            expire_uploads()
            entry = avatar_staging.get(upload_id)
            if entry is None:
                if offset != 0 or finish or not part:
                    raise HTTPException(409, "Загрузка не начата или истекла")
                if len(avatar_staging) >= 4:
                    raise HTTPException(429, "Слишком много загрузок, повтори позже")
                entry = {"owner": owner, "artist": aid, "file": tempfile.TemporaryFile(dir=directory.portrait_dir),
                         "offset": 0, "updated": time.monotonic()}
                avatar_staging[upload_id] = entry
            if entry["owner"] != owner or entry["artist"] != aid:
                raise HTTPException(403, "Загрузка принадлежит другому исполнителю или аккаунту")
            if offset != entry["offset"]:
                raise HTTPException(409, "Неверная позиция части загрузки")
            # Resource protection for staged, already resized 1024px JPEGs.
            # Not a limit on the weight of the user's selected original.
            if offset + len(part) > 16 * 1024 * 1024:
                discard_upload(upload_id)
                raise HTTPException(422, "Некорректный размер подготовленного изображения")
            try:
                if part:
                    await asyncio.to_thread(entry["file"].write, part)
                    entry["offset"] += len(part)
                entry["updated"] = time.monotonic()
                if not finish:
                    return {"offset": entry["offset"]}
                await asyncio.to_thread(entry["file"].seek, 0)
                await asyncio.to_thread(directory.save_avatar_file, name, entry["file"])
            except (OSError, ValueError, ImportError) as error:
                discard_upload(upload_id)
                raise HTTPException(422, "Не удалось записать или обработать аватарку: " + str(error)) from error
            discard_upload(upload_id)
        return await asyncio.to_thread(directory.avatar, owner, name)

    @app.delete("/api/admin/catalog-cms/artist-avatar/chunk")
    async def cancel_avatar_chunk(request: Request, upload_id: str):
        owner = await require_admin(request, write=True)
        async with avatar_upload_lock:
            expire_uploads()
            entry = avatar_staging.get(upload_id)
            if entry is not None:
                if entry["owner"] != owner:
                    raise HTTPException(403, "Чужая загрузка")
                discard_upload(upload_id)
        return {"ok": True}

    @app.delete("/api/admin/catalog-cms/artist-avatar")
    async def remove_avatar(request: Request, name: str):
        owner = await require_admin(request, write=True)
        name = valid_name(name)
        await asyncio.to_thread(directory.delete_avatar, name)
        return await asyncio.to_thread(directory.avatar, owner, name)

    @app.get("/api/artist-avatars/v3/image/{aid}/{kind}")
    @app.get("/api/artists/image/{aid}/{kind}")
    async def artist_image(request: Request, aid: str, kind: str):
        await account_for(request)
        path = directory.portrait_file(aid, kind)
        if path is None:
            raise HTTPException(status_code=404, detail="Фото не найдено")
        media = {".jpg": "image/jpeg", ".jpeg": "image/jpeg", ".png": "image/png",
                 ".webp": "image/webp"}[path.suffix.lower()]
        return FileResponse(path, media_type=media,
                            headers={"Cache-Control": "private, no-cache",
                                     "X-Content-Type-Options": "nosniff"})

    @app.get("/api/artists/profile")
    async def artist_profile(request: Request, name: str = ""):
        owner = await account_for(request)
        name = name.strip()
        if not 1 <= len(name) <= MAX_QUERY_CHARS:
            raise HTTPException(status_code=400, detail="Укажи исполнителя")
        await ingest(request, owner, name)
        profile = await asyncio.to_thread(directory.profile, owner, name)
        if not profile:
            raise HTTPException(status_code=404, detail="Исполнитель не найден")
        return profile

    # Starlette matches in order. Prioritize only new dedicated avatar routes.
    avatar_paths = {
        "/api/artists/avatar", "/api/artists/image/{aid}/{kind}",
        "/api/artist-avatars/v3", "/api/artist-avatars/v3/image/{aid}/{kind}",
        "/api/admin/catalog-cms/artist-avatar",
        "/api/admin/catalog-cms/artist-avatar/chunk",
    }
    priority = [route for route in app.router.routes
                if id(route) not in existing_routes and getattr(route, "path", "") in avatar_paths]
    app.router.routes[:] = priority + [route for route in app.router.routes if route not in priority]
    return directory
