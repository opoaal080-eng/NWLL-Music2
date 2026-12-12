import Foundation
#if NW_RUST_CORE
import NightwellCore
#endif
import AVFoundation

enum WavePreparationPolicy {
    static func exclusions(recent: [String], queued: [String], hidden: Set<String>,
                           starters: [String], current: String) -> [String] {
        let priority = [current] + Array(starters.reversed()) + queued + Array(recent.reversed()) + hidden.sorted()
        #if NW_RUST_CORE
        return RustCollectionLogic.edit(6, priority, [], [], original: "")
        #else
        var seen = Set<String>()
        return Array(priority.filter { !$0.isEmpty && seen.insert($0).inserted }.prefix(200))
        #endif
    }

    static func candidates(_ tracks: [Track], current: String, previousStarter: String?,
                           hidden: Set<String>, blockedArtists: Set<String>) -> [Track] {
        var seen = Set<String>()
        return tracks.filter {
            !$0.id.isEmpty && $0.id != current && $0.id != previousStarter &&
            !hidden.contains($0.id) && !blockedArtists.contains(RecommendationOrder.key($0.artist)) &&
            seen.insert($0.id).inserted
        }
    }
}


// One transient file, owned by the prepared selection or the current player.
// Not part of OfflineStore, not visible in downloads, and never used by a
// different account, server, track or audio-quality setting.
final class WaveStartupAudio {
    let id: String
    let origin: URL
    let owner: String
    let quality: String
    let url: URL
    let asset: AVURLAsset
    let created = Date()

    init(id: String, origin: URL, owner: String, quality: String, url: URL, asset: AVURLAsset) {
        self.id = id; self.origin = origin; self.owner = owner
        self.quality = quality; self.url = url; self.asset = asset
    }

    func matches(id: String, origin: URL, owner: String, quality: String) -> Bool {
        self.id == id && self.origin == origin && self.owner == owner && self.quality == quality &&
            FileManager.default.fileExists(atPath: url.path)
    }

    deinit { try? FileManager.default.removeItem(at: url) }

    static let byteLimit = 24 * 1024 * 1024
    static func validSize(_ size: Int) -> Bool { size > 256 && size <= byteLimit }
    static func permitsExport(quality: String) -> Bool { quality == "auto" }
}
