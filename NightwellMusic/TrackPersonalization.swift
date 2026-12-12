import Foundation
#if NW_RUST_CORE
import NightwellCore
#endif

struct TrackSoundProfile: Codable, Equatable {
    var enabled = false
    var bands = [Double](repeating: 0, count: 5)
    var speed = 1.0
    var pitch = 0.0
    var volume = 1.0
    var acousticMix: Double? = 0
    var safe: Self {
        var p = self
        #if NW_RUST_CORE
        var values = (bands.count == 5 ? bands : [0,0,0,0,0]) + [speed, pitch, volume, acousticMix ?? 0]
        if acousticMix == nil && bands == Self.legacyAcousticBands {
            values = [0,0,0,0,0,speed,pitch,volume,Self.defaultAcousticMix]
        }
        values.withUnsafeMutableBufferPointer { nw_sound_sanitize($0.baseAddress, $0.count) }
        p.bands = Array(values.prefix(5))
        p.speed = values[5]; p.pitch = values[6]; p.volume = values[7]; p.acousticMix = values[8]
        #else
        func clamp(_ value: Double, _ minValue: Double, _ maxValue: Double, _ fallback: Double) -> Double {
            value.isFinite ? min(maxValue, max(minValue, value)) : fallback
        }
        p.bands = bands.count == 5 ? bands.map { clamp($0, -6, 6, 0) } : [0,0,0,0,0]
        p.speed = clamp(speed, 0.5, 2, 1)
        p.pitch = clamp(pitch, -12, 12, 0)
        p.volume = clamp(volume, 0, 1, 1)
        if acousticMix == nil && bands == Self.legacyAcousticBands {
            p.bands = [0, 0, 0, 0, 0]
            p.acousticMix = Self.defaultAcousticMix
        } else {
            p.acousticMix = clamp(acousticMix ?? 0, 0, 70, 0)
        }
        #endif
        return p
    }
    private static let legacyAcousticBands: [Double] = [2, -1.5, 1, 2.5, 2]
    static let defaultAcousticMix = 45.0
    var acousticAmount: Double {
        let amount = acousticMix ?? (bands == Self.legacyAcousticBands ? Self.defaultAcousticMix : 0)
        return amount.isFinite ? min(70, max(0, amount)) : 0
    }
    var acousticSelected: Bool { acousticAmount > 0 }
    var needsEngine: Bool { enabled && (pitch != 0 || acousticSelected || bands.contains { $0 != 0 }) }
    mutating func applyAcoustic() {
        if acousticMix == nil && bands == Self.legacyAcousticBands { bands = [0, 0, 0, 0, 0] }
        acousticMix = Self.defaultAcousticMix
        enabled = true
    }
}

struct TrackMoment: Codable, Identifiable, Equatable {
    var id = UUID()
    var name: String
    var start: Double
    var end: Double
    var valid: Bool {
        #if NW_RUST_CORE
        return nw_moment_valid(start, end)
        #else
        return start.isFinite && end.isFinite && start >= 0 && end - start >= 1
        #endif
    }
}

enum TrackPersonalization {
    private static func key(_ kind: String, origin: URL, owner: String, id: String) -> String {
        "nw-track-" + kind + "-v1|" + origin.absoluteString + "|" + owner + "|" + id
    }
    private static let soundLock = NSLock()
    #if NW_RUST_CORE
    private static let soundCache = nw_sound_cache_new()!
    #else
    private static var soundCache: [String: TrackSoundProfile] = [:]
    #endif
    private static func cacheSound(_ value: TrackSoundProfile, key: String) {
        #if NW_RUST_CORE
        let values = value.bands + [value.speed, value.pitch, value.volume, value.acousticAmount]
        key.withCString { k in
            values.withUnsafeBufferPointer { v in nw_sound_cache_set(soundCache, k, value.enabled, v.baseAddress, v.count) }
        }
        #else
        if soundCache.count >= 4096 { soundCache.removeAll(keepingCapacity: true) }
        soundCache[key] = value
        #endif
    }
    static func sound(origin: URL, owner: String, id: String) -> TrackSoundProfile {
        let k = key("sound", origin: origin, owner: owner, id: id)
        soundLock.lock(); defer { soundLock.unlock() }
        #if NW_RUST_CORE
        var enabled = false
        var values = [Double](repeating: 0, count: 9)
        let found = k.withCString { key in
            values.withUnsafeMutableBufferPointer { v in
                nw_sound_cache_get(soundCache, key, &enabled, v.baseAddress, v.count)
            }
        }
        if found {
            return TrackSoundProfile(enabled: enabled, bands: Array(values.prefix(5)),
                speed: values[5], pitch: values[6], volume: values[7], acousticMix: values[8])
        }
        #else
        if let value = soundCache[k] { return value }
        #endif
        let value = UserDefaults.standard.data(forKey: k).flatMap { try? JSONDecoder().decode(TrackSoundProfile.self, from: $0) }?.safe ?? TrackSoundProfile()
        cacheSound(value, key: k)
        return value
    }
    static func save(_ value: TrackSoundProfile, origin: URL, owner: String, id: String) {
        let safe = value.safe, k = key("sound", origin: origin, owner: owner, id: id)
        if let data = try? JSONEncoder().encode(safe) {
            soundLock.lock(); defer { soundLock.unlock() }
            UserDefaults.standard.set(data, forKey: k)
            cacheSound(safe, key: k)
        }
    }
    static func moments(origin: URL, owner: String, id: String) -> [TrackMoment] {
        let k = key("moments", origin: origin, owner: owner, id: id)
        return (UserDefaults.standard.data(forKey: k).flatMap { try? JSONDecoder().decode([TrackMoment].self, from: $0) } ?? []).filter(\.valid)
    }
    static func save(_ values: [TrackMoment], origin: URL, owner: String, id: String) {
        if let data = try? JSONEncoder().encode(Array(values.filter(\.valid).prefix(50))) {
            UserDefaults.standard.set(data, forKey: key("moments", origin: origin, owner: owner, id: id))
        }
    }
    static func replacementScore(_ original: Track, _ candidate: Track) -> Int {
        guard original.id != candidate.id else { return 0 }
        if let code = TransferText.isrc(original.isrc), code == TransferText.isrc(candidate.isrc) { return 100 }
        let title = TransferText.key(TransferText.cleanTitle(original.title))
        let artist = TransferText.key(original.artist)
        guard !title.isEmpty, !artist.isEmpty,
              title == TransferText.key(TransferText.cleanTitle(candidate.title)),
              artist == TransferText.key(candidate.artist) else { return 0 }
        if let a = original.duration, let b = candidate.duration, a > 0, b > 0 {
            return abs(a - b) <= max(5, a * 0.035) ? 90 : 0
        }
        return 65
    }
}

// One daily aggregate per recording. Audible seconds only, including offline.
struct MusicIdentityEntry: Codable, Identifiable {
    var id: String
    var day: Date
    var trackID: String
    var title: String
    var artist: String
    var seconds: Double
    var plays: Int
    // Optional for compatibility with existing daily listening records.
    var lastPlayed: Date? = nil
    var playbackTrack: Track? = nil
}

enum ListeningLibrary {
    static func latest(_ entries: [MusicIdentityEntry]) -> [MusicIdentityEntry] {
        entries.sorted {
            let a = $0.lastPlayed ?? $0.day
            let b = $1.lastPlayed ?? $1.day
            return a == b ? $0.id < $1.id : a > b
        }
    }

    static func ranked(_ entries: [MusicIdentityEntry], days: Int?, now: Date = Date(),
                       calendar: Calendar = .current) -> [MusicIdentityEntry] {
        let start = days.flatMap { calendar.date(byAdding: .day, value: 1 - max(1, $0), to: calendar.startOfDay(for: now)) }
        #if NW_RUST_CORE
        var tokens = RustLogicTokens(Array(Set(entries.map(\.trackID) + entries.map(\.id))).sorted())
        let rows = entries.enumerated().map { entry -> NWListeningRow in
            let item = entry.element
            return NWListeningRow(track: tokens.token(item.trackID), id: tokens.token(item.id),
                day: item.day.timeIntervalSince1970, latest: (item.lastPlayed ?? item.day).timeIntervalSince1970,
                seconds: item.seconds, plays: Int64(item.plays), offset: entry.offset)
        }
        var result = [NWListeningRow](repeating: NWListeningRow(), count: rows.count)
        let count = rows.withUnsafeBufferPointer { input in
            result.withUnsafeMutableBufferPointer { output in
                nw_listening_rank(input.baseAddress, input.count, start?.timeIntervalSince1970 ?? 0,
                    start != nil, now.timeIntervalSince1970, output.baseAddress, output.count)
            }
        }
        return result.prefix(count).map { row in
            var item = entries[row.offset]
            item.seconds = row.seconds
            item.plays = Int(row.plays)
            return item
        }
        #else
        let eligible = entries.filter { entry in
            entry.seconds.isFinite && entry.seconds > 0 &&
            entry.day <= now && (start.map { entry.day >= $0 } ?? true)
        }
        let groups = Dictionary(grouping: latest(eligible), by: \.trackID)
        return groups.values.compactMap { group -> MusicIdentityEntry? in
            guard var item = group.first else { return nil }
            item.seconds = group.reduce(0) { $0 + $1.seconds }
            item.plays = group.reduce(0) { $0 + $1.plays }
            return item
        }.sorted {
            if $0.seconds != $1.seconds { return $0.seconds > $1.seconds }
            if $0.plays != $1.plays { return $0.plays > $1.plays }
            return $0.trackID < $1.trackID
        }
        #endif
    }

    static func matches(_ item: MusicIdentityEntry, query: String) -> Bool {
        let terms = query.split(whereSeparator: { $0.isWhitespace })
        let text = item.title + " " + item.artist
        return terms.allSatisfy {
            text.range(of: String($0), options: [.caseInsensitive, .diacriticInsensitive]) != nil
        }
    }

    static func track(_ item: MusicIdentityEntry, known: [String: Track], downloaded: [String: Track], online: Bool) -> Track? {
        if let local = downloaded[item.trackID] { return local }
        guard online, !item.trackID.hasPrefix("local_") else { return nil }
        var result = known[item.trackID] ?? item.playbackTrack ??
            Track(id: item.trackID, title: item.title, artist: item.artist)
        result._offline = nil
        result._offline_account = nil
        result._offline_lyrics = nil
        return result
    }
}
final class MusicIdentityHistory {
    static let shared = MusicIdentityHistory()
    private var scope = ""
    private var entries: [String: MusicIdentityEntry] = [:]
    private var lastSession = ""
    private var lastWrite = Date.distantPast
    private var dirty = false
    private func select(_ key: String) {
        guard scope != key else { return }
        flush()
        scope = key; lastSession = ""
        let list = UserDefaults.standard.data(forKey: key).flatMap { try? JSONDecoder().decode([MusicIdentityEntry].self, from: $0) } ?? []
        entries = Dictionary(list.map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
    }
    private func key(origin: URL, owner: String) -> String {
        "nw-music-identity-v1|" + origin.absoluteString + "|" + owner
    }
    func record(track: Track, seconds: Double, session: String, origin: URL, owner: String) {
        guard seconds.isFinite, seconds > 0, seconds <= 2 else { return }
        select(key(origin: origin, owner: owner))
        let day = Calendar.current.startOfDay(for: Date())
        let id = String(day.timeIntervalSince1970) + "|" + track.id
        var item = entries[id] ?? MusicIdentityEntry(id: id, day: day, trackID: track.id,
            title: track.title, artist: track.artist, seconds: 0, plays: 0)
        item.seconds += seconds
        if session != lastSession || item.playbackTrack == nil {
            var metadata = track
            metadata._offline_lyrics = nil
            metadata._offline = nil
            metadata._offline_account = nil
            item.playbackTrack = metadata
        }
        item.lastPlayed = Date()
        if session != lastSession { item.plays += 1; lastSession = session }
        entries[id] = item; dirty = true
        if Date().timeIntervalSince(lastWrite) >= 15 { flush() }
    }
    func snapshot(origin: URL, owner: String) -> [MusicIdentityEntry] {
        select(key(origin: origin, owner: owner))
        return Array(entries.values)
    }
    func flush() {
        guard dirty, !scope.isEmpty else { return }
        let retained = Array(entries.values.sorted { $0.day > $1.day }.prefix(12000))
        if entries.count > retained.count {
            entries = Dictionary(retained.map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
        }
        if let data = try? JSONEncoder().encode(retained) {
            UserDefaults.standard.set(data, forKey: scope)
            dirty = false; lastWrite = Date()
        }
    }
}
