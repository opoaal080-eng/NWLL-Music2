import Foundation

enum WavePreparationPolicy {
    static func exclusions(recent: [String], queued: [String], hidden: Set<String>,
                           starters: [String], current: String) -> [String] {
        var seen = Set<String>()
        let priority = [current] + Array(starters.reversed()) + queued + Array(recent.reversed()) + hidden.sorted()
        return Array(priority.filter { !$0.isEmpty && seen.insert($0).inserted }.prefix(200))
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
