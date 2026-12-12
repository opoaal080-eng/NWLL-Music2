#if NW_RUST_CORE
import Foundation
import NightwellCore

/// Typed wire decoding in Rust for small, frequently requested API models.
/// Swift retains the view-facing Codable models and compatibility fallback.
final class RustAPIResponse {
    private let core: UnsafeMutableRawPointer
    init?(_ data: Data, kind: UInt32) {
        guard let pointer = data.withUnsafeBytes({ bytes in
            nw_wire_parse(kind, bytes.bindMemory(to: UInt8.self).baseAddress, bytes.count)
        }) else { return nil }
        core = pointer
    }
    deinit { nw_wire_free(core) }
    func string(_ field: Int) -> String? {
        var length = 0
        guard let p = nw_wire_string(core, field, &length) else { return nil }
        return String(decoding: UnsafeBufferPointer(start: p, count: length), as: UTF8.self)
    }
    private func row(_ index: Int, _ column: Int) -> String? {
        var length = 0
        guard let p = nw_wire_row(core, index, column, &length) else { return nil }
        return String(decoding: UnsafeBufferPointer(start: p, count: length), as: UTF8.self)
    }
    private func flag(_ field: Int) -> Bool? {
        let v = nw_wire_flag(core, field)
        return v < 0 ? nil : v != 0
    }
    private func integer(_ field: Int) -> Int? {
        var v: Int64 = 0
        return nw_wire_integer(core, field, &v) ? Int(exactly: v) : nil
    }
    private func number(_ field: Int) -> Double? {
        var v = 0.0
        return nw_wire_number(core, field, &v) ? v : nil
    }
    private var account: Account? {
        guard flag(0) == true, let id = string(0), let email = string(1) else { return nil }
        return Account(id: id, email: email, is_admin: flag(1))
    }
    private func track(_ row: Int) -> Track? {
        func text(_ field: UInt32) -> String? {
            var n = 0
            guard let p = nw_wire_track_string(core, row, field, &n) else { return nil }
            return String(decoding: UnsafeBufferPointer(start: p, count: n), as: UTF8.self)
        }
        func bool(_ field: UInt32) -> Bool? {
            let v = nw_wire_track_flag(core, row, field)
            return v < 0 ? nil : v != 0
        }
        func int(_ field: UInt32) -> Int? {
            var value: Int64 = 0
            return nw_wire_track_integer(core, row, field, &value) ? Int(exactly: value) : nil
        }
        guard let id = text(0), let title = text(1), let artist = text(2) else { return nil }
        var seconds = 0.0
        let duration = nw_wire_track_duration(core, row, &seconds) ? seconds : nil
        return Track(decodedID: id, title: title, artist: artist, album: text(3), isrc: text(4),
            duration: duration, cover: text(5), source: text(6), sourceURL: text(7),
            isRemote: bool(0), offline: bool(1), offlineAccount: text(8), lyrics: lyrics(track: Int64(row)),
            storedUploader: text(9), performer: text(10), credit: text(11), metadataArtist: text(12),
            metadataTitle: text(13), attributionVersion: int(0), originalTitle: text(14),
            originalArtist: text(15), explicit: bool(2), revision: int(1))
    }
    private func tracks() -> [Track]? {
        let count = nw_wire_track_count(core)
        var tracks: [Track] = []
        tracks.reserveCapacity(count)
        for i in 0..<count {
            guard let track = track(i) else { return nil }
            tracks.append(track)
        }
        return tracks
    }
    private func lyrics(track: Int64 = -1) -> Lyrics? {
        guard let p = nw_wire_lyrics(core, track) else { return nil }
        return withExtendedLifetime(self) { RustLyricsWire.read(p) }
    }
    static func decode<T: Decodable>(_ type: T.Type, data: Data) -> T? {
        if type == Lyrics.self, let r = Self(data, kind: 10) { return r.lyrics() as? T }
        if type == TrackResult.self, let r = Self(data, kind: 6), let tracks = r.tracks() {
            return TrackResult(tracks: tracks, message: r.string(0), search_pending: r.flag(0),
                search_limited: r.flag(1), search_retry_after: r.number(0), search_message: r.string(1),
                fast_index_ready: r.flag(2), fast_index_sufficient: r.flag(3),
                playlist_order_version: r.integer(0)) as? T
        }
        if type == Track.self, let r = Self(data, kind: 7) { return r.track(0) as? T }
        if type == PlaylistMutationResult.self, let r = Self(data, kind: 8), let ok = r.flag(0) {
            let hasTracks = r.flag(1) == true
            let tracks = hasTracks ? r.tracks() : nil
            if hasTracks && tracks == nil { return nil }
            return PlaylistMutationResult(ok: ok, tracks: tracks, playlist_order_version: r.integer(0)) as? T
        }
        if type == [Track].self, let r = Self(data, kind: 9) { return r.tracks() as? T }
        if type == LikeResult.self, let r = Self(data, kind: 1) {
            var ids: [String] = []
            for i in 0..<nw_wire_rows(r.core) {
                guard let id = r.row(i, 0) else { return nil }; ids.append(id)
            }
            return LikeResult(ids: ids) as? T
        }
        if type == PlaylistResult.self, let r = Self(data, kind: 2) {
            var playlists: [Playlist] = []
            for i in 0..<nw_wire_rows(r.core) {
                guard let id = r.row(i, 0), let name = r.row(i, 1) else { return nil }
                playlists.append(Playlist(id: id, name: name))
            }
            return PlaylistResult(playlists: playlists) as? T
        }
        if type == OK.self, let r = Self(data, kind: 3) {
            return OK(ok: r.flag(0)) as? T
        }
        if type == Identity.self, let r = Self(data, kind: 4) {
            return Identity(user: r.account, csrf: r.string(2), catalog_revision: r.integer(0)) as? T
        }
        if type == EmailAuthResponse.self, let r = Self(data, kind: 5) {
            var challenge: EmailChallenge?
            if r.flag(2) == true {
                guard let id = r.string(3), let action = r.string(4), let email = r.string(5),
                      let expires = r.number(0), let resend = r.number(1) else { return nil }
                challenge = EmailChallenge(id: id, action: action, email_hint: email, expires_at: expires, resend_at: resend)
            }
            return EmailAuthResponse(user: r.account, csrf: r.string(2), challenge: challenge) as? T
        }
        return nil
    }
}
#endif
