import Foundation
#if NW_RUST_CORE
import NightwellCore
#endif

/// Search is permissive about typography, but ranks literal recording identities
/// ahead of ownership, partial words and approximate matches.
enum NightwellSearch {
    struct Query: Sendable {
        let text: String
        let compact: String
        let tokens: [String]
        let title: TransferText.Title
        let phonetic: String
        let hasCyrillic: Bool
        let correctedLayout: String
        private let phoneticTokens: [String]
        private let relaxed: String
        private let wantedCore: String
        init(_ raw: String) {
            text = TransferText.key(raw)
            compact = TransferText.compact(text)
            tokens = text.split(separator: " ").map(String.init)
            title = TransferText.title(raw)
            phonetic = NightwellSearch.latinKey(raw)
            hasCyrillic = NightwellSearch.cyrillic(raw)
            correctedLayout = raw.count >= 4 ? TransferText.compact(TransferText.key(NightwellSearch.layoutVariant(raw))) : ""
            phoneticTokens = tokens.map(TransferText.phonetic)
            relaxed = compact.replacingOccurrences(of:"э",with:"е").replacingOccurrences(of:"ё",with:"е")
            wantedCore = TransferText.compact(title.core)
        }
        private static func completeWords(_ query: [String], in fields: [String]) -> Bool {
        #if NW_RUST_CORE
            return RustTextLogic.completeWords(query, fields: fields)
        #else
            guard let last = query.last, !fields.isEmpty else { return false }
            let available = Set(fields)
            if query.allSatisfy(available.contains) { return true }
            return last.count >= 2 && query.dropLast().allSatisfy(available.contains)
                && fields.contains { $0.hasPrefix(last) }
        #endif
        }
        func score(title rawTitle: String, artist rawArtist: String) -> Int {
        #if NW_RUST_CORE
            guard !compact.isEmpty else { return 0 }
            let name = TransferText.key(rawTitle), artist = TransferText.key(rawArtist)
            let n = TransferText.compact(name), a = TransferText.compact(artist)
            let fields = (name + " " + artist).split(separator: " ").map(String.init)
            let literalCoverage = Self.completeWords(tokens, in: fields)
            let phoneticCoverage = literalCoverage || Self.completeWords(phoneticTokens, in: fields.map(TransferText.phonetic))
            let layoutMatch = !correctedLayout.isEmpty && (correctedLayout == n || correctedLayout == a || correctedLayout == n+a || correctedLayout == a+n)
            guard phoneticCoverage || layoutMatch else { return 0 }
            if compact == n || compact == a+n || compact == n+a { return 10_000 }
            let relaxedName = n.replacingOccurrences(of: "э", with: "е").replacingOccurrences(of: "ё", with: "е")
            if relaxed == relaxedName { return 9600 }
            let cleaned = TransferText.title(rawTitle)
            let core = TransferText.compact(cleaned.core)
            let mismatch = !cleaned.versions.symmetricDifference(title.versions).subtracting(["remaster"]).isEmpty
            let detailMismatch = !title.detail.isEmpty && (cleaned.detail.isEmpty || TransferText.similarity(title.detail, cleaned.detail) < 0.92)
            var transliterated = false
            if compact.count >= 4, hasCyrillic != NightwellSearch.cyrillic(rawTitle) {
                let t = NightwellSearch.latinKey(rawTitle), p = NightwellSearch.latinKey(rawArtist)
                transliterated = !phonetic.isEmpty && (phonetic == t || phonetic == p+t || phonetic == t+p)
            }
            // Normalization/credit parsing stays with Foundation for identical
            // Unicode behavior. Rust evaluates the ordered scoring rules.
            let combined = name + " " + artist
            return Int(nw_search_score(
                wantedCore == core || wantedCore == a+core || wantedCore == core+a,
                !correctedLayout.isEmpty && correctedLayout == n,
                compact == a, !tokens.isEmpty && tokens.allSatisfy { combined.contains($0) },
                n.hasPrefix(compact), n.contains(compact) || a.contains(compact),
                transliterated, mismatch, detailMismatch))
        #else
            guard !compact.isEmpty else { return 0 }
            let name = TransferText.key(rawTitle), artist = TransferText.key(rawArtist)
            let n = TransferText.compact(name), a = TransferText.compact(artist)
            let fields = (name + " " + artist).split(separator:" ").map(String.init)
            let literalCoverage = Self.completeWords(tokens, in:fields)
            let phoneticCoverage = literalCoverage || Self.completeWords(phoneticTokens, in:fields.map(TransferText.phonetic))
            let layoutMatch = !correctedLayout.isEmpty && (correctedLayout == n || correctedLayout == a || correctedLayout == n+a || correctedLayout == a+n)
            // A whole-field typo/layout match is acceptable only if it actually
            // identifies the requested title/artist, never an artist-only fallback.
            guard phoneticCoverage || layoutMatch else { return 0 }
            if compact == n || compact == a + n || compact == n + a { return 10_000 }
            // Treat common Cyrillic spelling variants as near-exact, but keep the literal title first.
            let relaxedName = n.replacingOccurrences(of:"э",with:"е").replacingOccurrences(of:"ё",with:"е")
            if relaxed == relaxedName { return 9600 }
            let cleaned = TransferText.title(rawTitle)
            let core = TransferText.compact(cleaned.core)
            let wanted = wantedCore
            // A requested live/remix version must also outrank a studio recording.
            // Only penalizing extra tags lets an owned studio track win this tie.
            let versionMismatch = cleaned.versions.symmetricDifference(title.versions).subtracting(["remaster"])
            var versionPenalty = versionMismatch.isEmpty ? 0 : 2200
            if !title.detail.isEmpty && (cleaned.detail.isEmpty || TransferText.similarity(title.detail,cleaned.detail) < 0.92) {
                versionPenalty += 1200
            }
            if wanted == core || wanted == a + core || wanted == core + a {
                // Featured credits and promotional suffixes do not make an
                // otherwise exact recording title a weaker search result.
                return 10_000 - versionPenalty
            }
            if !correctedLayout.isEmpty && correctedLayout == n { return 9200 - versionPenalty }
            if compact == a { return 8500 }
            let combined = name + " " + artist
            if !tokens.isEmpty && tokens.allSatisfy({ combined.contains($0) }) {
                return 7500 - versionPenalty
            }
            if n.hasPrefix(compact) { return 6800 - versionPenalty }
            if n.contains(compact) || a.contains(compact) { return 6000 - versionPenalty }
            // Only transliterate across scripts, never let a phonetic match outrank the literal recording.
            if compact.count >= 4, hasCyrillic != NightwellSearch.cyrillic(rawTitle) {
                let latinTitle = NightwellSearch.latinKey(rawTitle)
                let latinArtist = NightwellSearch.latinKey(rawArtist)
                if !phonetic.isEmpty && (phonetic == latinTitle || phonetic == latinArtist + latinTitle || phonetic == latinTitle + latinArtist) {
                    return 9400 - versionPenalty
                }
            }
            // No approximate similarity against a single field: every word
            // must match. Allow only the unfinished last word as a prefix.
            return max(1, 6200 - versionPenalty)
        #endif
        }
    }

    // The Rust ABI receives only fixed-width numeric keys. Swift remains responsible
    // for Unicode normalization, recording identity and provider behavior.
    struct RankingKey: Equatable {
        let score: Int
        let provider: Int
        let owned: Bool
        let offset: Int
    }

    static var rustRankingAvailable: Bool {
        #if NW_RUST_CORE
        return nw_core_abi_version() == 1
        #else
        return false
        #endif
    }

    static func rankedOffsets(_ keys: [RankingKey], limit: Int, preferRust: Bool = true) -> [Int] {
        let count = min(max(0, limit), keys.count)
        guard count > 0 else { return [] }
        #if NW_RUST_CORE
        if preferRust && rustRankingAvailable {
            var rows = keys.map {
                NWSearchRank(score: Int64($0.score), provider: Int64($0.provider),
                             owned: $0.owned ? 1 : 0, offset: UInt64($0.offset))
            }
            let written = rows.withUnsafeMutableBufferPointer {
                nw_search_top_k($0.baseAddress, $0.count, count)
            }
            if written == count {
                return rows.prefix(count).map { Int($0.offset) }
            }
        }
        #endif
        return keys.sorted {
            if $0.score != $1.score { return $0.score > $1.score }
            if $0.provider != $1.provider { return $0.provider < $1.provider }
            if $0.owned != $1.owned { return $0.owned }
            return $0.offset < $1.offset
        }.prefix(count).map(\.offset)
    }

    static func ordered<T>(_ values: [T], query: String, priorityIDs: Set<String> = [],
                           providerRanks: [String: Int] = [:],
                           limit: Int = 140, localOnly: Bool = false,
                           id: (T) -> String, title: (T) -> String, artist: (T) -> String) -> [T] {
        let wanted = Query(query)
        var seen = Set<String>()
        // Compute each expensive score once, never inside the sort comparator.
        var ranked: [RankingKey] = []
        for (offset,value) in values.enumerated() {
            if offset % 64 == 0 && Task.isCancelled { return [] }
            let identity = id(value)
            guard seen.insert(identity).inserted else { continue }
            let score = wanted.score(title:title(value),artist:artist(value))
            // A broad secondary query must not display unrelated tracks.
            if score > 0 {
                ranked.append(RankingKey(score: score, provider: providerRanks[identity] ?? Int.max,
                                         owned: priorityIDs.contains(identity), offset: offset))
            }
        }
        guard !Task.isCancelled else { return [] }
        let offsets = rankedOffsets(ranked, limit: limit)
        guard !Task.isCancelled else { return [] }
        return offsets.map { values[$0] }
    }

    /// Keep source snapshots and spelling variants in one result pool.
    /// New metadata replaces old metadata without moving an existing identity.
    struct Pool<T> {
        private var values: [String:T] = [:]
        private var ids: [String] = []
        private var providerSnapshots: [Int:[String]] = [:]
        private(set) var providerRanks: [String:Int] = [:]
        var all: [T] { ids.compactMap { values[$0] } }
        mutating func merge(_ incoming: [T], id: (T) -> String) {
            for value in incoming {
                let key = id(value)
                if values[key] == nil { ids.append(key) }
                values[key] = value
            }
        }
        // A late local scan may add matches but must never replace fresher remote metadata.
        mutating func mergeLocal(_ incoming: [T], id: (T) -> String) {
            for value in incoming {
                let key = id(value)
                guard values[key] == nil else { continue }
                ids.append(key)
                values[key] = value
            }
        }
        /// Provider relevance resolves equal title matches before cached/local
        /// positions. The literal query takes precedence over broader variants.
        mutating func mergeProvider(_ incoming: [T], queryPriority: Int, id: (T) -> String) {
            merge(incoming,id:id)
            var seen = Set<String>()
            let fresh = incoming.map(id).filter { seen.insert($0).inserted }
            let previous = providerSnapshots[queryPriority] ?? []
            providerSnapshots[queryPriority] = fresh + previous.filter { !seen.contains($0) }
            providerRanks = [:]
            var rank = 0
            for priority in providerSnapshots.keys.sorted() {
                for key in providerSnapshots[priority] ?? [] where providerRanks[key] == nil {
                    providerRanks[key] = rank
                    rank += 1
                }
            }
        }
    }

    /// Search SoundCloud first. Audius is queried only after the primary
    /// variants finish without relevant hits, fail, or exhaust their budget.
    /// Each variant gets one request before another variant is polled again.
    struct RequestPlan {
        struct Request {
            let query: String
            let provider: String
            var path: String {
                let allowed = CharacterSet.urlQueryAllowed.subtracting(CharacterSet(charactersIn:"&+=?#"))
                return "/api/tracks?q=" + (query.addingPercentEncoding(withAllowedCharacters:allowed) ?? "")
                    + "&provider=" + provider
            }
            let priority: Int
            let delay: Double
        }
        private let queries: [String]
        private let maxCalls: Int
        private let primaryBudget: Int
        private var queue: [Int]
        private var calls = 0
        private var primaryCalls = 0
        private var fallback = false
        private var hasPrimaryMatch = false
        private var completedStrong = Set<Int>()
        private var attempts: [Int:Int] = [:]
        private var failures: [Int:Int] = [:]
        private var readyAt: [Int:Double] = [:]
        private var completed = Set<Int>()
        var isComplete: Bool {
            if completed.contains(0) && !completedStrong.isEmpty { return true }
            return !queries.isEmpty && fallback && queries.indices.allSatisfy { completed.contains($0) && completed.contains(queries.count + $0) }
        }

        init(queries: [String], maxCalls: Int = 12) {
            self.queries = queries
            self.maxCalls = maxCalls
            // Keep at least one request per backup variant if the primary
            // remains pending. Both stages share the same total request cap.
            self.primaryBudget = max(queries.count, maxCalls - queries.count)
            queue = Array(queries.indices)
        }
        mutating func next(now: Double) -> Request? {
            guard !queries.isEmpty else { return nil }
            if completed.contains(0) && !completedStrong.isEmpty { return nil }
            if !fallback, queue.isEmpty || primaryCalls >= primaryBudget {
                guard !hasPrimaryMatch || !queries.indices.allSatisfy({ completed.contains($0) }) else { return nil }
                fallback = true
                queue = queries.indices.map { queries.count + $0 }
            }
            guard calls < maxCalls, !queue.isEmpty else { return nil }
            let choice = queue.firstIndex { (readyAt[$0] ?? now) <= now }
                ?? queue.indices.min { (readyAt[queue[$0]] ?? now) < (readyAt[queue[$1]] ?? now) } ?? 0
            let priority = queue.remove(at: choice)
            calls += 1
            if !fallback { primaryCalls += 1 }
            attempts[priority,default:0] += 1
            return Request(query:queries[priority % queries.count],provider:fallback ? "audius" : "soundcloud",
                           priority:priority,delay:max(0,(readyAt[priority] ?? now)-now))
        }
        mutating func received(_ request: Request, pending: Bool, retryAfter: Double?,
                               relevant: Bool = false, now: Double) {
            if request.provider == "soundcloud", relevant { hasPrimaryMatch = true }
            if !pending {
                completed.insert(request.priority)
                if relevant { completedStrong.insert(request.priority) }
                return
            }
            if attempts[request.priority,default:0] < 5 {
                let delay = retryAfter.flatMap { $0.isFinite ? max(1,min(4,$0)) : nil } ?? 1.5
                readyAt[request.priority] = now + delay
                queue.append(request.priority)
            }
        }
        mutating func failed(_ request: Request, now: Double) {
            failures[request.priority,default:0] += 1
            if failures[request.priority] == 1, attempts[request.priority,default:0] < 5 {
                readyAt[request.priority] = now + 1.5
                queue.append(request.priority)
            }
        }
    }

    static func cyrillic(_ value: String) -> Bool {
        value.unicodeScalars.contains { (0x0400...0x052F).contains(Int($0.value)) }
    }

    static func latinKey(_ value: String) -> String {
        let lower = value.lowercased().replacingOccurrences(of:"э",with:"е").replacingOccurrences(of:"ё",with:"е")
        let latin = (lower.applyingTransform(.toLatin, reverse:false) ?? lower)
            .folding(options:[.diacriticInsensitive],locale:Locale(identifier:"en_US_POSIX"))
        return TransferText.compact(latin.replacingOccurrences(of:"j",with:"y")
            .replacingOccurrences(of:"yy",with:"y").replacingOccurrences(of:"iy",with:"y"))
    }

    static func layoutVariant(_ raw: String) -> String {
        let lower = raw.lowercased()
        let en = Array("qwertyuiop[]asdfghjkl;'zxcvbnm,.")
        let ru = Array("йцукенгшщзхъфывапролджэячсмитьбю")
        let from = cyrillic(lower) ? ru : en
        let to = cyrillic(lower) ? en : ru
        let layout = Dictionary(uniqueKeysWithValues: zip(from,to))
        return String(lower.map { layout[$0] ?? $0 })
    }

    static func queries(_ raw: String) -> [String] {
        let literal = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        let plain = literal.precomposedStringWithCompatibilityMapping
            .split(whereSeparator: { !$0.isLetter && !$0.isNumber }).joined(separator: " ")
        let lower = plain.lowercased()
        var candidates = [literal]
        // The v2 server already expands spellings and scans upstream pages.
        // Use a few complementary alternatives only when the literal search fails.
        candidates.append(lower.replacingOccurrences(of:"э",with:"е").replacingOccurrences(of:"ё",with:"е"))
        if cyrillic(lower), let latin = lower.applyingTransform(.toLatin, reverse:false) {
            candidates.append(latin.folding(options:[.diacriticInsensitive],locale:Locale(identifier:"en_US_POSIX")))
        }
        if lower.count >= 4 { candidates.append(layoutVariant(literal)) }
        candidates.append(plain)
        var seen = Set<String>()
        return candidates.map { $0.trimmingCharacters(in:.whitespacesAndNewlines) }.filter {
            $0.count >= 2 && seen.insert($0.lowercased()).inserted
        }.prefix(4).map { $0 }
    }
}
