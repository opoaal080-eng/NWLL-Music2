import Foundation
#if NW_RUST_CORE
import NightwellCore
#endif
import CryptoKit
import AVFoundation
import Security
import UIKit

/// A random per-install identity retained in Keychain across normal app reinstalls.
enum NightwellClientDevice {
    static let id: String = {
        let service = "fun.nightwell.music.account-device"
        let account = "registration-id"
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account
        ]
        var search = query
        search[kSecReturnData as String] = true
        search[kSecMatchLimit as String] = kSecMatchLimitOne
        var item: CFTypeRef?
        if SecItemCopyMatching(search as CFDictionary, &item) == errSecSuccess,
           let data = item as? Data,
           let saved = String(data: data, encoding: .utf8),
           saved.hasPrefix("ios_"), saved.count < 100 {
            return saved
        }
        let created = "ios_" + UUID().uuidString.replacingOccurrences(of: "-", with: "")
        var insert = query
        insert[kSecValueData as String] = Data(created.utf8)
        insert[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        SecItemDelete(query as CFDictionary)
        SecItemAdd(insert as CFDictionary, nil)
        return created
    }()
    static var label: String {
        String(UIDevice.current.name.prefix(80))
    }
}


struct Track: Identifiable, Codable, Equatable {
    let id: String
    var title: String
    var artist: String
    var album: String?
    var explicit: Bool?
    var catalog_revision: Int? = nil
    var displayTitle: String { explicit == true ? title + " 🅴" : title }
    var isrc: String?
    var duration: Double?
    var cover_url: String?
    var source: String?
    var source_url: String?
    var is_remote: Bool?
    var _offline: Bool?
    var _offline_account: String?
    var _offline_lyrics: Lyrics?

    // The original posting account is kept separately for diagnostics; it is not an artist.
    var uploader: String?
    var performer: String?
    var artist_credit: String?
    var metadata_artist: String?
    var _artist_checked: Bool?
    var _artist_attribution_version: Int?
    var metadata_title: String?
    var _raw_title: String?
    var _raw_artist: String?

    init(id: String, title: String, artist: String, album: String? = nil,
         isrc: String? = nil, duration: Double? = nil, cover_url: String? = nil, source: String? = nil,
         source_url: String? = nil, is_remote: Bool? = nil, _offline: Bool? = nil,
         _offline_account: String? = nil, _offline_lyrics: Lyrics? = nil,
         uploader: String? = nil, performer: String? = nil, artist_credit: String? = nil,
         metadata_artist: String? = nil,
         _artist_checked: Bool? = nil, explicit: Bool? = nil,
         _artist_attribution_version: Int? = nil, metadata_title: String? = nil) {
        self.id = id; self.title = title; self.artist = artist
        self.album = album; self.isrc = isrc; self.duration = duration; self.cover_url = cover_url
        self.source = source; self.source_url = source_url; self.is_remote = is_remote
        self._offline = _offline; self._offline_account = _offline_account
        self._offline_lyrics = _offline_lyrics
        self.uploader = uploader; self.performer = performer
        self.artist_credit = artist_credit; self.metadata_artist = metadata_artist
        self._artist_checked = _artist_checked
        self._artist_attribution_version = _artist_attribution_version
        self.metadata_title = metadata_title
        self.explicit = explicit
    }

    private enum CodingKeys: String, CodingKey {
        case id, title, artist, album, isrc, duration, cover_url, source, source_url, is_remote, explicit, catalog_revision
        case _offline, _offline_account, _offline_lyrics, uploader, performer, artist_credit, metadata_artist, _artist_checked, _artist_attribution_version, metadata_title, _raw_title, _raw_artist
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        let id = try c.decode(String.self, forKey: .id)
        let title = try c.decode(String.self, forKey: .title)
        let artist = try c.decode(String.self, forKey: .artist)
        let album = try c.decodeIfPresent(String.self, forKey: .album)
        let isrc = try c.decodeIfPresent(String.self, forKey: .isrc)
        let duration = try c.decodeIfPresent(Double.self, forKey: .duration)
        let cover = try c.decodeIfPresent(String.self, forKey: .cover_url)
        let source = try c.decodeIfPresent(String.self, forKey: .source)
        let sourceURL = try c.decodeIfPresent(String.self, forKey: .source_url)
        let isRemote = try c.decodeIfPresent(Bool.self, forKey: .is_remote)
        let offline = try c.decodeIfPresent(Bool.self, forKey: ._offline)
        let offlineAccount = try c.decodeIfPresent(String.self, forKey: ._offline_account)
        let lyrics = try c.decodeIfPresent(Lyrics.self, forKey: ._offline_lyrics)
        let storedUploader = try c.decodeIfPresent(String.self, forKey: .uploader)
        let performer = try c.decodeIfPresent(String.self, forKey: .performer)
        let credit = try c.decodeIfPresent(String.self, forKey: .artist_credit)
        let metadataArtist = try c.decodeIfPresent(String.self, forKey: .metadata_artist)
        let metadataTitle = try c.decodeIfPresent(String.self, forKey: .metadata_title)
        let attributionVersion = try c.decodeIfPresent(Int.self, forKey: ._artist_attribution_version)
        let originalTitle = try c.decodeIfPresent(String.self, forKey: ._raw_title)
        let originalArtist = try c.decodeIfPresent(String.self, forKey: ._raw_artist)
        let explicit = try c.decodeIfPresent(Bool.self, forKey: .explicit)
        let revision = try c.decodeIfPresent(Int.self, forKey: .catalog_revision)
        self.init(decodedID: id, title: title, artist: artist, album: album, isrc: isrc,
            duration: duration, cover: cover, source: source, sourceURL: sourceURL,
            isRemote: isRemote, offline: offline, offlineAccount: offlineAccount, lyrics: lyrics,
            storedUploader: storedUploader, performer: performer, credit: credit,
            metadataArtist: metadataArtist, metadataTitle: metadataTitle,
            attributionVersion: attributionVersion, originalTitle: originalTitle,
            originalArtist: originalArtist, explicit: explicit, revision: revision)
    }

    // One attribution path for Codable snapshots and typed Rust API rows.
    init(decodedID id: String, title: String, artist: String, album: String?, isrc: String?,
         duration: Double?, cover: String?, source: String?, sourceURL: String?,
         isRemote: Bool?, offline: Bool?, offlineAccount: String?, lyrics: Lyrics?,
         storedUploader: String?, performer: String?, credit: String?, metadataArtist: String?,
         metadataTitle: String?, attributionVersion: Int?, originalTitle: String?,
         originalArtist: String?, explicit: Bool?, revision: Int?) {
        let recovered = ArtistAttribution.recoverV2(artist: artist, uploader: storedUploader, version: attributionVersion)
        let previouslyChecked = attributionVersion == ArtistAttribution.version
        let parsed = previouslyChecked ? nil : ArtistAttribution.resolve(
            title: originalTitle ?? title, artist: originalArtist ?? recovered.artist, source: source, sourceURL: sourceURL,
            remote: isRemote, performer: performer, artistCredit: credit,
            metadataArtist: metadataArtist, metadataTitle: metadataTitle, uploader: recovered.uploader
        )
        self.init(
            id: id, title: parsed?.title ?? title,
            artist: parsed?.artist ?? artist,
            album: album, isrc: isrc, duration: duration, cover_url: cover,
            source: source, source_url: sourceURL, is_remote: isRemote,
            _offline: offline, _offline_account: offlineAccount, _offline_lyrics: lyrics,
            uploader: recovered.uploader ?? parsed?.uploader,
            performer: performer, artist_credit: credit,
            metadata_artist: metadataArtist, _artist_checked: true,
            explicit: explicit,
            _artist_attribution_version: ArtistAttribution.version, metadata_title: metadataTitle
        )
        _raw_title = originalTitle ?? title
        _raw_artist = originalArtist ?? recovered.artist
        catalog_revision = revision
    }

    var dictionary: [String: Any] {
        guard let data = try? JSONEncoder().encode(self),
              let value = try? JSONSerialization.jsonObject(with: data) as? [String: Any]
        else { return [:] }
        return value
    }
}
struct Playlist: Identifiable, Codable { let id: String; let name: String }
struct Account: Codable { let id: String; let email: String; let is_admin: Bool? }
struct Identity: Codable { let user: Account?; let csrf: String?; var catalog_revision: Int? = nil }
struct TrackResult: Codable {
    var tracks: [Track]
    var message: String?
    var search_pending: Bool?
    var search_limited: Bool? = nil
    var search_retry_after: Double?
    var search_message: String?
    var fast_index_ready: Bool? = nil
    var fast_index_sufficient: Bool? = nil
    var playlist_order_version: Int? = nil
}
struct PlaylistMutationResult: Codable {
    var ok: Bool
    var tracks: [Track]?
    var playlist_order_version: Int?
}
struct ArtistDirectoryItem: Identifiable, Codable, Equatable {
    let id: String
    let name: String
    var image_url: String?
    var track_count: Int?
    var source: String?
    var banner_url: String? = nil
    var followers_count: Int? = nil
}
struct ArtistDirectoryResults: Codable { let artists: [ArtistDirectoryItem] }
struct ArtistDirectoryProfile: Codable {
    let artist: ArtistDirectoryItem
    let tracks: [Track]
    let total: Int?
}
struct NASArtist: Codable { let id: String; let name: String; let added_at: Int64 }
struct NASArtistResult: Codable { let artists: [NASArtist]; let account_id: String }
struct NASLibraryState: Codable {
    var favorites: [String]
    var favorite_artists: [NASArtist]
    var playlists: [Playlist]
    var schema: Int
}
struct NASLibraryDelta: Codable {
    let mode: String
    let revision: String
    let account_id: String
    var state: NASLibraryState?
    var base_revision: String?
    var favorites_added: [String]?
    var favorites_removed: [String]?
    var favorites_order: [String]?
    var playlists_upserted: [Playlist]?
    var playlists_removed: [String]?
    var favorite_artists_upserted: [NASArtist]?
    var favorite_artists_removed: [String]?
    func applying(to old: NASLibraryState?, revision expected: String) -> NASLibraryState? {
        if mode == "snapshot" { return state }
        guard mode == "delta", base_revision == expected, var next = old else { return nil }
        if let order = favorites_order { next.favorites = order }
        else {
            #if NW_RUST_CORE
            next.favorites = RustCollectionLogic.edit(4, next.favorites, favorites_added ?? [], favorites_removed ?? [])
            #else
            let removed = Set(favorites_removed ?? [])
            var ids = next.favorites.filter { !removed.contains($0) }
            for id in (favorites_added ?? []).reversed() where !ids.contains(id) { ids.insert(id, at: 0) }
            next.favorites = ids
            #endif
        }
        #if NW_RUST_CORE
        next.playlists = RustSyncLogic.merge(next.playlists, updates: playlists_upserted ?? [],
            removed: playlists_removed ?? [], id: { $0.id })
        next.playlists.sort { $0.id < $1.id }
        next.favorite_artists = RustSyncLogic.merge(next.favorite_artists, updates: favorite_artists_upserted ?? [],
            removed: favorite_artists_removed ?? [], id: { $0.id })
        next.favorite_artists.sort { $0.added_at == $1.added_at ? $0.id < $1.id : $0.added_at > $1.added_at }
        #else
        let removedPlaylists = Set(playlists_removed ?? [])
        let updates = playlists_upserted ?? []
        let updatedIDs = Set(updates.map(\.id))
        next.playlists.removeAll { removedPlaylists.contains($0.id) || updatedIDs.contains($0.id) }
        next.playlists.append(contentsOf: updates)
        next.playlists.sort { $0.id < $1.id }
        let removedArtists = Set(favorite_artists_removed ?? [])
        let artists = favorite_artists_upserted ?? []
        let updatedArtistIDs = Set(artists.map(\.id))
        next.favorite_artists.removeAll { removedArtists.contains($0.id) || updatedArtistIDs.contains($0.id) }
        next.favorite_artists.append(contentsOf: artists)
        next.favorite_artists.sort { $0.added_at == $1.added_at ? $0.id < $1.id : $0.added_at > $1.added_at }
        #endif
        return next
    }
}
struct LikeResult: Codable { let ids: [String] }
struct PlaylistResult: Codable { let playlists: [Playlist] }
struct Lyrics: Codable, Equatable {
    struct Line: Codable, Equatable {
        // Optional word-level timestamps are forward-compatible with the
        // richer server payload. Legacy {time,text} lines still decode.
        struct Word: Codable, Equatable {
            let text: String
            var start: Double?
            var time: Double?
            var start_ms: Double?
            var end: Double?
            var end_ms: Double?
            var seconds: Double? { start ?? time ?? start_ms.map { $0 / 1000 } }
        }
        let time: Double
        let text: String
        var words: [Word]? = nil
    }
    var status: String?
    var plain: String?
    var lines: [Line]?
    var synced: Bool?
    var source: String?
    var retry_after: Double?
    var message: String?
    var lookup_complete: Bool?
    var catalog_lyrics_revision: Int? = nil
    var searching: Bool { status == "loading" || status == "pending" }
}
struct ShareResult: Codable { let path: String }
struct OK: Codable { var ok: Bool? }
// Provider identifiers are internal routing metadata, not presentation labels.
enum NightwellProviderPresentation {
    static func containsMusicProvider(_ value: String) -> Bool {
        let text = value.lowercased()
        return ["soundcloud", "sound cloud", "audius", "sndcdn", "саундклауд", "саунд клауд"].contains { text.contains($0) }
            || text == "cloud" || text == "клауд"
    }
    static func errorMessage(_ value: String) -> String {
        containsMusicProvider(value) ? "Музыкальный каталог временно недоступен. Повтори попытку." : value
    }
}
struct APIError: LocalizedError {
    let message: String
    var errorDescription: String? { NightwellProviderPresentation.errorMessage(message) }
}

protocol LyricsService: Sendable {
    func fetchLyrics(_ id: String) async throws -> Lyrics
}

actor MusicAPI: LyricsService {
    let origin: URL
    private let session: URLSession
    #if NW_RUST_CORE
    private let authCore = RustAuthState()
    private var csrf: String {
        get { authCore.string(0) }
        set { authCore.set(0, newValue) }
    }
    private var deviceToken: String {
        get { authCore.string(1) }
        set { authCore.set(1, newValue) }
    }
    private var audioCacheOwner: String {
        get { authCore.string(2) }
        set { authCore.set(2, newValue) }
    }
    #else
    private var csrf = ""
    private var deviceToken = ""
    private var audioCacheOwner = ""
    #endif
    private var waveAudioCache: [WaveStartupAudio] = []
    private var audioCacheGeneration = UUID()
    struct AvatarReply: Decodable, Sendable { let image_url: String? }
    private var avatarGeneration = UUID()
    private var avatarLookupCache: [String: (value: AvatarReply, expiry: Date)] = [:]
    private var avatarLookups: [String: Task<AvatarReply, Error>] = [:]
    private var portraitDownloads: [URL: Task<Data, Error>] = [:]
    private let portraitBytes = NSCache<NSURL, NSData>()

    private func resetArtistImages() {
        avatarGeneration = UUID()
        for task in avatarLookups.values { task.cancel() }
        for task in portraitDownloads.values { task.cancel() }
        avatarLookups.removeAll()
        portraitDownloads.removeAll()
        avatarLookupCache.removeAll()
        portraitBytes.removeAllObjects()
    }

    init(origin: URL) {
        self.origin = origin
        let config = URLSessionConfiguration.default
        config.httpCookieStorage = .shared
        config.httpShouldSetCookies = true
        config.timeoutIntervalForRequest = 25
        config.urlCache = URLCache(memoryCapacity: 16 * 1024 * 1024, diskCapacity: 40 * 1024 * 1024, diskPath: "native-api")
        session = URLSession(configuration: config)
        portraitBytes.totalCostLimit = 12 * 1024 * 1024
        portraitBytes.countLimit = 32
    }
    func setCSRF(_ value: String?) { csrf = value ?? "" }
    func clearDeviceSession() {
        resetArtistImages()
        #if NW_RUST_CORE
        nw_auth_clear_device(authCore.handle)
        #else
        deviceToken = ""; audioCacheOwner = ""
        #endif
        audioCacheGeneration = UUID(); waveAudioCache.removeAll()
    }

    func bindDevice(account: String) async throws {
        #if NW_RUST_CORE
        let changed = account.withCString { nw_auth_bind(authCore.handle, $0) }
        if changed {
            resetArtistImages()
            audioCacheGeneration = UUID(); waveAudioCache.removeAll()
        }
        #else
        if audioCacheOwner != account {
            resetArtistImages()
            audioCacheOwner = account; audioCacheGeneration = UUID(); waveAudioCache.removeAll()
        }
        deviceToken = ""
        #endif
        let saved = try AccountDeviceVault.read(origin: origin, account: account)
        var parameters: [String: Any] = [
            "platform": "ios",
            "name": NightwellClientDevice.label,
            "device_id": NightwellClientDevice.id
        ]
        if let saved, saved.device_id == NightwellClientDevice.id {
            parameters["device_token"] = saved.device_token
            deviceToken = saved.device_token
        }
        do {
            let response: DeviceRegistration = try await request("/api/devices/register",
                                                             method: "POST", body: parameters, timeout: 12)
            guard response.ok else { throw APIError(message: "Сервер не подтвердил устройство.") }
            if let identifier = response.device_id, let secret = response.device_token {
                let credential = AccountDeviceCredential(device_id: identifier, device_token: secret)
                try AccountDeviceVault.save(credential, origin: origin, account: account)
                deviceToken = secret
            } else {
                // The legacy device module responds with {"ok":true} only.
                deviceToken = ""
            }
        } catch let error as RequestRetry.HTTPFailure where error.status == 404 {
            // Servers without a device module still accept ordinary requests.
            deviceToken = ""
        }
    }
    func request<T: Decodable>(_ path: String, method: String = "GET", body: [String: Any]? = nil, timeout: TimeInterval? = nil, retry: Bool = true) async throws -> T {
        guard let url = URL(string: path, relativeTo: origin), url.host == origin.host, url.scheme == "https" else { throw URLError(.badURL) }
        #if NW_RUST_CORE
        let bodyData = method == "GET" ? nil : try JSONSerialization.data(withJSONObject: body ?? [:])
        let request = try RustNetworkRequest.make(url: url, method: method, body: bodyData,
            device: NightwellClientDevice.id, token: deviceToken, csrf: csrf, timeout: timeout)
        #else
        var request = URLRequest(url: url)
        request.httpMethod = method
        request.setValue(NightwellClientDevice.id, forHTTPHeaderField: "X-NW-Device-ID")
        request.setValue("ios", forHTTPHeaderField: "X-NW-Device-Platform")
        if !deviceToken.isEmpty { request.setValue(deviceToken, forHTTPHeaderField: "X-NW-Device-Token") }
        if method == "GET", (url.path == "/api/likes" || url.path == "/api/me" || url.path == "/api/search/fast" || url.path.hasPrefix("/api/artists") || url.path.hasPrefix("/api/catalog-cms/") || url.path.hasPrefix("/api/v2/transfer/") || url.path.hasPrefix("/api/lyrics/") || (url.path == "/api/tracks" && url.query != nil)) {
            request.cachePolicy = .reloadIgnoringLocalCacheData
            request.setValue("no-cache, no-store", forHTTPHeaderField: "Cache-Control")
            request.setValue("no-cache", forHTTPHeaderField: "Pragma")
        }
        if let timeout { request.timeoutInterval = timeout }
        if method != "GET" {
            request.setValue("application/json", forHTTPHeaderField: "Content-Type")
            request.setValue(csrf, forHTTPHeaderField: "X-CSRF-Token")
            request.httpBody = try JSONSerialization.data(withJSONObject: body ?? [:])
        }
        #endif
        return try await RequestRetry.run(readOnly: method == "GET" && retry) {
            let (data, response) = try await self.session.data(for: request)
            try Task.checkCancellation()
            guard let http = response as? HTTPURLResponse else { throw URLError(.badServerResponse) }
            #if NW_RUST_CORE
            let success = nw_api_success(Int64(http.statusCode))
            #else
            let success = (200..<300).contains(http.statusCode)
            #endif
            guard success else {
                #if NW_RUST_CORE
                let payload = RustAPIResponse(data, kind: 0)
                let message = payload?.string(0)
                let code = payload?.string(1)
                #else
                let payload = try? JSONSerialization.jsonObject(with: data) as? [String: Any]
                let message = payload?["error"] as? String ?? payload?["detail"] as? String
                let code = payload?["code"] as? String
                #endif
                throw RequestRetry.HTTPFailure(status: http.statusCode,
                    message: message ?? "Сервер недоступен. Повтори попытку.", code: code)
            }
            if data.isEmpty, method != "GET", let empty = OK(ok: true) as? T { return empty }
            #if NW_RUST_CORE
            if let decoded: T = RustAPIResponse.decode(T.self, data: data) { return decoded }
            #endif
            return try JSONDecoder().decode(T.self, from: data)
        }
    }
    func artistAvatar(_ name: String) async throws -> AvatarReply {
        try Task.checkCancellation()
        let key = name.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        if let cached = avatarLookupCache[key], cached.expiry > Date() { return cached.value }
        if let pending = avatarLookups[key] { return try await pending.value }
        // Avoid unbounded requests when scrolling a large artist directory.
        guard avatarLookups.count < 8 else { throw URLError(.resourceUnavailable) }
        let generation = avatarGeneration
        let encoded = name.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed.subtracting(CharacterSet(charactersIn:"&+=?#"))) ?? ""
        guard !encoded.isEmpty else { throw URLError(.badURL) }
        let task = Task<AvatarReply, Error> {
            try await self.request("/api/artists/avatar?name=" + encoded, timeout: 6, retry: false)
        }
        avatarLookups[key] = task
        defer { if generation == avatarGeneration { avatarLookups[key] = nil } }
        let value = try await task.value
        guard generation == avatarGeneration else { throw CancellationError() }
        if avatarLookupCache.count >= 128 { avatarLookupCache.removeAll() }
        avatarLookupCache[key] = (value, Date().addingTimeInterval(10))
        return value
    }

    func artistPortraitData(_ url: URL) async throws -> Data {
        try Task.checkCancellation()
        guard url.scheme == "https", url.host == origin.host, url.port == origin.port,
              url.user == nil, url.password == nil else { throw URLError(.badURL) }
        // Only versioned portrait URLs are stable enough to cache across lookups.
        let versioned = URLComponents(url:url,resolvingAgainstBaseURL:false)?.queryItems?.contains(where: { $0.name == "v" }) == true
        if versioned, let cached = portraitBytes.object(forKey:url as NSURL) { return cached as Data }
        if let pending = portraitDownloads[url] { return try await pending.value }
        guard portraitDownloads.count < 6 else { throw URLError(.resourceUnavailable) }
        let generation = avatarGeneration
        let task = Task<Data, Error> { try await self.downloadArtistPortrait(url) }
        portraitDownloads[url] = task
        defer { if generation == avatarGeneration { portraitDownloads[url] = nil } }
        let data = try await task.value
        guard generation == avatarGeneration else { throw CancellationError() }
        if versioned { portraitBytes.setObject(data as NSData,forKey:url as NSURL,cost:data.count) }
        return data
    }

    private func downloadArtistPortrait(_ url: URL) async throws -> Data {
        guard url.scheme == "https", url.host == origin.host, url.port == origin.port,
              url.user == nil, url.password == nil else { throw URLError(.badURL) }
        var request = URLRequest(url:url)
        request.timeoutInterval = 10
        request.cachePolicy = .reloadIgnoringLocalCacheData
        request.setValue("no-cache",forHTTPHeaderField:"Cache-Control")
        request.setValue(NightwellClientDevice.id, forHTTPHeaderField:"X-NW-Device-ID")
        request.setValue("ios",forHTTPHeaderField:"X-NW-Device-Platform")
        if !deviceToken.isEmpty { request.setValue(deviceToken,forHTTPHeaderField:"X-NW-Device-Token") }
        let (file,response) = try await session.download(for:request)
        defer { try? FileManager.default.removeItem(at:file) }
        try Task.checkCancellation()
        guard let http = response as? HTTPURLResponse, http.statusCode == 200,
              let length = try file.resourceValues(forKeys:[.fileSizeKey]).fileSize,
              length > 0, length <= 8 * 1024 * 1024 else { throw URLError(.badServerResponse) }
        return try await Task.detached(priority: .utility) { try Data(contentsOf:file) }.value
    }
    func downloadSupportAttachment(ticketID: String, attachmentID: String) async throws -> URL {
        guard let url = URL(string: "api/support/tickets/" + ticketID + "/attachments/" + attachmentID, relativeTo: origin) else { throw URLError(.badURL) }
        var request = URLRequest(url: url)
        request.setValue(NightwellClientDevice.id, forHTTPHeaderField: "X-NW-Device-ID")
        request.setValue("ios", forHTTPHeaderField: "X-NW-Device-Platform")
        if !deviceToken.isEmpty { request.setValue(deviceToken, forHTTPHeaderField: "X-NW-Device-Token") }
        let (data, response) = try await session.data(for: request)
        guard let http = response as? HTTPURLResponse, http.statusCode == 200 else {
            throw APIError(message: "Не удалось открыть вложение")
        }
        guard data.count <= 10 * 1024 * 1024 else { throw APIError(message: "Файл слишком большой") }
        let destination = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try data.write(to: destination, options: .atomic)
        return destination
    }
    func uploadSupportAttachment(ticketID: String, name: String, data: Data) async throws {
        guard !data.isEmpty, data.count <= 10 * 1024 * 1024 else { throw APIError(message: "Максимум 10 МБ") }
        guard let url = URL(string: "api/support/tickets/" + ticketID + "/attachments", relativeTo: origin) else { throw URLError(.badURL) }
        let boundary = "Nightwell" + UUID().uuidString
        var body = Data()
        body.append(Data(("--" + boundary + "\r\nContent-Disposition: form-data; name=\"file\"; filename=\"" + name.replacingOccurrences(of: "\"", with: "_") + "\"\r\nContent-Type: application/octet-stream\r\n\r\n").utf8))
        body.append(data)
        body.append(Data(("\r\n--" + boundary + "--\r\n").utf8))
        var request = URLRequest(url: url)
        request.httpMethod = "POST"
        request.setValue(NightwellClientDevice.id, forHTTPHeaderField: "X-NW-Device-ID")
        request.setValue("ios", forHTTPHeaderField: "X-NW-Device-Platform")
        if !deviceToken.isEmpty { request.setValue(deviceToken, forHTTPHeaderField: "X-NW-Device-Token") }
        request.setValue(csrf, forHTTPHeaderField: "X-CSRF-Token")
        request.setValue("multipart/form-data; boundary=" + boundary, forHTTPHeaderField: "Content-Type")
        request.httpBody = body
        let (responseData, response) = try await session.data(for: request)
        guard let http = response as? HTTPURLResponse, (200..<300).contains(http.statusCode) else {
            let obj = (try? JSONSerialization.jsonObject(with: responseData) as? [String: Any])
            throw APIError(message: obj?["error"] as? String ?? "Не удалось прикрепить файл")
        }
    }
    func fetchLyrics(_ id: String) async throws -> Lyrics { try await request("/api/lyrics/" + id) }
    // The same complete M4A endpoint used by offline playback, but held
    // only in a temporary file. Never copy the track into memory.
    func prepareWaveAudio(_ id: String, owner: String, quality: String) async -> WaveStartupAudio? {
        guard WaveStartupAudio.permitsExport(quality: quality),
              !id.isEmpty, id.range(of: "^[A-Za-z0-9_-]+$", options: .regularExpression) != nil,
              let url = URL(string: "api/offline-export/" + id + "?download=true&wait=true", relativeTo: origin)?.absoluteURL
        else { return nil }
        // Reuse only complete audio already fetched by this account in the same quality.
        // This cache never initiates additional downloads and is intentionally bounded.
        waveAudioCache.removeAll { Date().timeIntervalSince($0.created) > 1800 || $0.owner != owner }
        if let index = waveAudioCache.firstIndex(where: { $0.matches(id: id, origin: origin, owner: owner, quality: quality) }) {
            let saved = waveAudioCache.remove(at: index); waveAudioCache.append(saved); return saved
        }
        let generation = audioCacheGeneration
        let config = URLSessionConfiguration.ephemeral
        config.httpCookieStorage = .shared
        config.httpShouldSetCookies = true
        config.timeoutIntervalForRequest = 12
        config.timeoutIntervalForResource = 25
        let transfer = URLSession(configuration: config)
        defer { transfer.finishTasksAndInvalidate() }
        var request = URLRequest(url: url)
        if !deviceToken.isEmpty { request.setValue(deviceToken, forHTTPHeaderField: "X-NW-Device-Token") }
        request.setValue(NightwellClientDevice.id, forHTTPHeaderField: "X-NW-Device-ID")
        request.setValue("ios", forHTTPHeaderField: "X-NW-Device-Platform")
        var destination: URL?
        do {
            let (file, response) = try await transfer.download(for: request)
            try Task.checkCancellation()
            guard let http = response as? HTTPURLResponse, http.statusCode == 200,
                  let bytes = try file.resourceValues(forKeys: [.fileSizeKey]).fileSize,
                  WaveStartupAudio.validSize(bytes) else { return nil }
            let target = FileManager.default.temporaryDirectory
                .appendingPathComponent("nw-wave-" + UUID().uuidString + ".m4a")
            try FileManager.default.moveItem(at: file, to: target)
            destination = target
            defer { if let destination { try? FileManager.default.removeItem(at: destination) } }
            let asset = AVURLAsset(url: target)
            let playable = try await asset.load(.isPlayable)
            let duration = try await asset.load(.duration)
            try Task.checkCancellation()
            guard playable, duration.seconds.isFinite, duration.seconds > 0 else { return nil }
            let result = WaveStartupAudio(id: id, origin: origin, owner: owner,
                                          quality: quality, url: target, asset: asset)
            destination = nil
            if generation == audioCacheGeneration, audioCacheOwner == owner {
                waveAudioCache.append(result)
                if waveAudioCache.count > 3 { waveAudioCache.removeFirst(waveAudioCache.count - 3) }
            }
            return result
        } catch {
            if let destination { try? FileManager.default.removeItem(at: destination) }
            return nil
        }
    }

    func export(_ id: String) async throws -> Data {
        let url = URL(string: "api/offline-export/" + id + "?download=true&wait=true", relativeTo: origin)!
        var request = URLRequest(url: url); request.timeoutInterval = 300
        if !deviceToken.isEmpty { request.setValue(deviceToken, forHTTPHeaderField: "X-NW-Device-Token") }
        request.setValue(NightwellClientDevice.id, forHTTPHeaderField: "X-NW-Device-ID")
        request.setValue("ios", forHTTPHeaderField: "X-NW-Device-Platform")
        let (file, response) = try await session.download(for: request)
        guard let http = response as? HTTPURLResponse, http.statusCode == 200 else { throw APIError(message: "Трек пока нельзя скачать") }
        let size = try file.resourceValues(forKeys: [.fileSizeKey]).fileSize ?? 0
        guard size <= OfflineStore.limit else { throw APIError(message: "Слишком большой файл") }
        return try Data(contentsOf: file)
    }
}



struct EmailChallenge: Decodable {
    let id: String
    let action: String
    let email_hint: String
    let expires_at: Double
    let resend_at: Double
}

struct EmailAuthResponse: Decodable {
    let user: Account?
    let csrf: String?
    let challenge: EmailChallenge?
}



// Apply published display metadata without changing a downloaded file or queue identity.
extension Track {
    var attributionReference: ArtistAttribution.Reference? {
        let explicitArtist = [metadata_artist, performer, artist_credit].compactMap { $0 }.first { ArtistAttribution.isKnown($0) }
        let explicitTitle = metadata_title?.trimmingCharacters(in: .whitespacesAndNewlines)
        let authoritative = explicitArtist != nil && explicitTitle?.isEmpty == false
        // Do not train the index on a guessed uploader/title split or a
        // previously reversed spatial-audio label.
        guard authoritative || (ArtistAttribution.isKnown(artist) &&
            (uploader == nil || uploader != artist) &&
            !title.lowercased().contains(" feat.") && !title.lowercased().contains(" ft.") &&
            (_raw_artist == nil || _raw_artist == artist)) else { return nil }
        return .init(id: id, title: authoritative ? explicitTitle! : title,
            artist: authoritative ? explicitArtist! : artist, isrc: isrc,
            duration: duration, authoritative: authoritative)
    }

    func reconciled(using index: ArtistAttribution.ReferenceIndex) -> Track {
        guard metadata_title?.isEmpty != false ||
              [metadata_artist, performer, artist_credit].compactMap({ $0 }).allSatisfy({ !ArtistAttribution.isKnown($0) }),
              ArtistAttribution.isRemote(source: source, sourceURL: source_url, remote: is_remote) || uploader != nil,
              let corrected = index.correct(title: title, artist: artist, id: id, isrc: isrc, duration: duration) else { return self }
        var result = self
        result.title = corrected.title
        result.artist = corrected.artist
        return result
    }

    func catalogUpdated(_ fresh: Track) -> Track {
        guard id == fresh.id, (catalog_revision ?? 0) <= (fresh.catalog_revision ?? 0) else { return self }
        var result = self
        result.title = fresh.title; result.artist = fresh.artist; result.album = fresh.album
        result.cover_url = fresh.cover_url; result.explicit = fresh.explicit
        result.metadata_artist = fresh.metadata_artist; result.artist_credit = fresh.artist_credit
        result.performer = fresh.performer; result._artist_checked = fresh._artist_checked
        result.uploader = fresh.uploader; result.metadata_title = fresh.metadata_title
        result._artist_attribution_version = fresh._artist_attribution_version
        result._raw_title = fresh._raw_title; result._raw_artist = fresh._raw_artist
        result.catalog_revision = fresh.catalog_revision
        return result
    }
}


private struct TransferCatalogRecord: Codable {
    let id: String
    let title: String
    let artist: String
    let album: String?
    let duration: Double?
    let isrc: String?
    let source: String?
    let version: String?
    let metadata_title: String?
    let metadata_artist: String?
    let performer: String?
    let artist_credit: String?
}
private struct TransferCatalogDelta: Codable {
    let schema: Int
    let revision: String
    let full: Bool
    let tracks: [TransferCatalogRecord]
    let removed: [String]
}
private struct TransferCatalogCache: Codable {
    let revision: String
    let tracks: [TransferCatalogRecord]
}
struct TransferCommitV2: Decodable {
    let id: String
    let name: String
    let saved: Int
    let track_ids: [String]
    let rejected: [String]
}
extension MusicAPI {
    func transferCatalogV2(owner: String) async throws -> Data {
        let scope = origin.absoluteString + "|" + owner
        let key = SHA256.hash(data: Data(scope.utf8)).map { String(format: "%02x", $0) }.joined()
        let folder = try FileManager.default.url(for: .cachesDirectory, in: .userDomainMask, appropriateFor: nil, create: true).appendingPathComponent("TransferCatalogV2", isDirectory: true)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let file = folder.appendingPathComponent(key + ".json")
        let cached = (try? Data(contentsOf: file)).flatMap { try? JSONDecoder().decode(TransferCatalogCache.self, from: $0) }
        let allowed = CharacterSet.urlQueryAllowed.subtracting(CharacterSet(charactersIn: "&+=?#"))
        let revision = cached?.revision.addingPercentEncoding(withAllowedCharacters: allowed) ?? ""
        let suffix = revision.isEmpty ? "" : "?since=" + revision
        let page: TransferCatalogDelta
        do {
            page = try await request("/api/v2/transfer/catalog" + suffix, timeout: 60)
        } catch let error as RequestRetry.HTTPFailure where error.status == 404 {
            throw APIError(message: "Установи серверное обновление Local-First Transfer 2.0.")
        }
        try Task.checkCancellation()
        guard page.schema == 2, !page.revision.isEmpty, page.full || cached != nil else {
            throw APIError(message: "Некорректная версия каталога. Повтори перенос.")
        }
        var records: [String: TransferCatalogRecord] = [:]
        if !page.full {
            for row in cached?.tracks ?? [] { records[row.id] = row }
        }
        for id in page.removed { records.removeValue(forKey: id) }
        for row in page.tracks { records[row.id] = row }
        let rows = records.values.sorted { $0.id < $1.id }
        if page.full || page.revision != cached?.revision {
            let state = TransferCatalogCache(revision: page.revision, tracks: rows)
            try? JSONEncoder().encode(state).write(to: file, options: .atomic)
        }
        return try JSONEncoder().encode(rows)
    }
}
