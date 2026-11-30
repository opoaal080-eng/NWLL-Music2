import Foundation

struct TrackSoundProfile: Codable, Equatable {
    var enabled = false
    var bands = [Double](repeating: 0, count: 5)
    var speed = 1.0
    var pitch = 0.0
    var volume = 1.0
    var safe: Self {
        var p = self
        func clamp(_ value: Double, _ minValue: Double, _ maxValue: Double, _ fallback: Double) -> Double {
            value.isFinite ? min(maxValue, max(minValue, value)) : fallback
        }
        p.bands = bands.count == 5 ? bands.map { clamp($0, -6, 6, 0) } : [0,0,0,0,0]
        p.speed = clamp(speed, 0.5, 2, 1)
        p.pitch = clamp(pitch, -12, 12, 0)
        p.volume = clamp(volume, 0, 1, 1)
        return p
    }
    var needsEngine: Bool { enabled && (pitch != 0 || bands.contains { $0 != 0 }) }
}

struct TrackMoment: Codable, Identifiable, Equatable {
    var id = UUID()
    var name: String
    var start: Double
    var end: Double
    var valid: Bool { start.isFinite && end.isFinite && start >= 0 && end - start >= 1 }
}

enum TrackPersonalization {
    private static func key(_ kind: String, origin: URL, owner: String, id: String) -> String {
        "nw-track-" + kind + "-v1|" + origin.absoluteString + "|" + owner + "|" + id
    }
    static func sound(origin: URL, owner: String, id: String) -> TrackSoundProfile {
        let k = key("sound", origin: origin, owner: owner, id: id)
        return UserDefaults.standard.data(forKey: k).flatMap { try? JSONDecoder().decode(TrackSoundProfile.self, from: $0) }?.safe ?? TrackSoundProfile()
    }
    static func save(_ value: TrackSoundProfile, origin: URL, owner: String, id: String) {
        if let data = try? JSONEncoder().encode(value.safe) {
            UserDefaults.standard.set(data, forKey: key("sound", origin: origin, owner: owner, id: id))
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
