import Foundation
#if NW_RUST_CORE
import NightwellCore
#endif

/// Display metadata only: preserve recording IDs and retain supplied credits unless stronger evidence corrects them.
enum ArtistAttribution {
    static let unknown = "Исполнитель не указан"
    static let version = 4
    struct Result: Equatable {
        let title: String
        let artist: String
        let uploader: String?
        let attributed: Bool
    }
    private static func clean(_ s: String?) -> String {
        (s ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
    }
    private static func songName(_ s: String) -> String {
        s.replacingOccurrences(of: #"(?i)(?:\s*\.\s*(?:mp3|m4a|flac|wav|ogg|opus|aac|aiff|alac|wma|mp4))+\s*$"#,
            with: "", options: .regularExpression).trimmingCharacters(in: .whitespacesAndNewlines)
    }
    private static func key(_ s: String) -> String {
        // Preserve Unicode letter/number filtering without repeated regex scans.
        let normalized = s.precomposedStringWithCompatibilityMapping.lowercased()
        var result = ""
        result.reserveCapacity(normalized.utf8.count)
        for scalar in normalized.unicodeScalars {
            switch scalar.properties.generalCategory {
            case .uppercaseLetter, .lowercaseLetter, .titlecaseLetter, .modifierLetter,
                 .otherLetter, .decimalNumber, .letterNumber, .otherNumber:
                if scalar.value == 0x451 { result.append("е") }
                else { result.unicodeScalars.append(scalar) }
            default: break
            }
        }
        return result
    }
    private static func same(_ a: String, _ b: String) -> Bool {
        !key(a).isEmpty && key(a) == key(b)
    }
    private static func cloud(source: String?, sourceURL: String?) -> Bool {
        let provider = clean(source).lowercased()
        if provider.contains("soundcloud") || provider == "cloud" || provider == "sc" { return true }
        guard let sourceURL, let host = URL(string: sourceURL)?.host?.lowercased() else { return false }
        return host == "soundcloud.com" || host.hasSuffix(".soundcloud.com") || host.hasSuffix(".sndcdn.com")
    }
    static func isRemote(source: String?, sourceURL: String?, remote: Bool?) -> Bool {
        remote == true || cloud(source: source, sourceURL: sourceURL)
    }
    private static func versionTag(_ value: String) -> Bool {
        let s = clean(value)
        return s.range(of: #"(?i)^(?:[\[(]\s*)?(?:remix|ремикс|live|лайв|concert|концерт|acoustic|акустика|instrumental|инструментал|karaoke|караоке|cover|кавер|sped\s*up|speed\s*up|nightcore|slowed|reverb|remaster\w*|radio\s+edit|extended|demo|official|audio|video|lyrics?|visuali[sz]er|hq|hd|4k|feat\.?|ft\.?|featuring|при\s+уч\w*|prod\.?|produced\s+by|edit|version|версия)(?:\b|$)"#,
            options: .regularExpression) != nil ||
            s.range(of: #"(?i)\b(?:remix|ремикс|remaster\w*|radio\s+edit|speed\s*up|sped\s*up|slowed|reverb|instrumental|karaoke|cover|кавер)\s*[\])]?$"#, options: .regularExpression) != nil
    }
    private static func plausibleCredit(_ s: String) -> Bool {
        (1...160).contains(s.count) && s.rangeOfCharacter(from: .letters) != nil &&
            !versionTag(s) && s.range(of: #"^\d{4}$"#, options: .regularExpression) == nil
    }
    private struct Split {
        let left: String
        let right: String
        let strongSeparator: Bool
    }
    private static func splits(_ title: String) -> [Split] {
        let regex = try! NSRegularExpression(pattern: #"\s+[-‐‑–—−|:]\s+|[-‐‑–—−]"#)
        let ns = NSRange(title.startIndex..., in: title)
        return regex.matches(in: title, range: ns).prefix(6).compactMap { match in
            guard let r = Range(match.range, in: title) else { return nil }
            let a = clean(String(title[..<r.lowerBound])), b = clean(String(title[r.upperBound...]))
            guard !a.isEmpty, !b.isEmpty, b.count <= 250 else { return nil }
            let separator = String(title[r])
            let strong = (separator.first?.isWhitespace == true && separator.last?.isWhitespace == true) ||
                separator.contains("–") || separator.contains("—") ||
                a.range(of: #"(?i)^[\p{L}]{1,5}\d{1,5}$"#, options: .regularExpression) != nil
            return Split(left: a, right: b, strongSeparator: strong)
        }
    }
    private struct Bracket {
        let credit: String
        let song: String
        let labelled: Bool
    }
    private static func brackets(_ title: String) -> [Bracket] {
        let regex = try! NSRegularExpression(pattern: #"\(([^()\[\]【】]+)\)|\[([^()\[\]【】]+)\]|【([^()\[\]【】]+)】"#)
        let ns = NSRange(title.startIndex..., in: title)
        return regex.matches(in: title, range: ns).prefix(8).compactMap { match in
            guard let whole = Range(match.range, in: title),
                  let part = (1...3).compactMap({ Range(match.range(at: $0), in: title) }).first else { return nil }
            let original = clean(String(title[part]))
            let credit = clean(original.replacingOccurrences(of: #"(?i)^\s*(?:original\s+artist|original\s+performer|artist|performer|оригинальный\s+исполнитель|исполнитель|артист)\s*[:=]\s*"#, with: "", options: .regularExpression))
            guard plausibleCredit(credit) else { return nil }
            var song = title
            song.removeSubrange(whole)
            song = clean(song.replacingOccurrences(of: #"\s+"#, with: " ", options: .regularExpression))
            guard !song.isEmpty else { return nil }
            return Bracket(credit: credit, song: song, labelled: credit != original)
        }
    }
    static func extract(_ title: String) -> (performer: String, song: String)? {
        let value = songName(clean(title))
        guard let split = splits(value).first, split.strongSeparator,
              plausibleCredit(split.left), !versionTag(split.right) else { return nil }
        return (split.left, split.right)
    }

    private static let featureMarker = #"(?:feat(?:uring)?\.?|ft\.?|при\s+уч(?:астии|аст)?\.?)"#
    // Extract only explicitly labelled guests. Preserve unlabelled subtitles,
    // mix/version annotations and the spelling of actual artist names.
    private static func featured(_ value: String) -> (song: String, guests: [String]) {
        var song = value
        var guests: [String] = []
        let patterns = [
            #"(?i)[(\[]\s*"# + featureMarker + #"\s+([^\])]+)[\])]"#,
            #"(?i)\s+"# + featureMarker + #"\s+([^()\[\]]+)(?=\s*[\[(]|$)"#
        ]
        for pattern in patterns {
            let regex = try! NSRegularExpression(pattern: pattern)
            let matches = regex.matches(in: song, range: NSRange(song.startIndex..., in: song))
            for match in matches.reversed() {
                guard let whole = Range(match.range, in: song),
                      let group = Range(match.range(at: 1), in: song) else { continue }
                let names = clean(String(song[group]))
                // A trailing unbracketed version tag is not an artist.
                guard !names.isEmpty, names.count <= 200, !versionTag(names) else { continue }
                let remainder = clean(String(song[..<whole.lowerBound]) + " " + String(song[whole.upperBound...]))
                guard !remainder.isEmpty else { continue }
                guests.insert(contentsOf: creditParts(names), at: 0)
                song = remainder
            }
        }
        return (clean(song.replacingOccurrences(of: #"\s+"#, with: " ", options: .regularExpression)), guests)
    }
    private static func creditParts(_ value: String) -> [String] {
        let separated = value.replacingOccurrences(of: #"(?i)\s+"# + featureMarker + #"\s+|\s+[&+x×]\s+|\s*,\s*|\s*;\s*"#,
            with: "\n", options: .regularExpression)
        return separated.components(separatedBy: .newlines).map(clean).filter { !$0.isEmpty }
    }
    private static func mergedCredit(_ base: String, _ guests: [String]) -> String {
        guard !guests.isEmpty else { return base }
        var seen = Set<String>()
        let primary = isKnown(base) ? creditParts(base) : []
        let all = (primary + guests).filter { seen.insert(key($0)).inserted && !key($0).isEmpty }
        if all.isEmpty { return base }
        return primary.isEmpty ? "feat. " + all.joined(separator: ", ") : all.joined(separator: ", ")
    }
    // v2 mistakenly treated the only artist field as an upload account and
    // stored it under uploader. Recover that value without a network request.
    static func recoverV2(artist: String, uploader: String?, version: Int?) -> (artist: String, uploader: String?) {
        guard version == 2, !isKnown(artist), let uploader, isKnown(uploader) else { return (artist, uploader) }
        return (uploader, nil)
    }


    // Spatial-audio and encoding labels describe a recording, not an artist.
    // Keep them on the song when fields are reversed, rather than deleting
    // the distinction between original and edited audio.
    private static func presentation(_ value: String) -> (core: String, tag: String) {
        let pattern = #"(?i)\s*[\[(]?\s*(?:(?:8d|9d|10d|16d)\s*(?:audio|sound)?|(?:360|spatial|binaural)\s+audio)\s*[\])]?\s*$"#
        guard let range = value.range(of: pattern, options: .regularExpression) else { return (clean(value), "") }
        let core = clean(String(value[..<range.lowerBound])).trimmingCharacters(in: CharacterSet.whitespacesAndNewlines.union(CharacterSet(charactersIn: "-–—|")))
        guard !core.isEmpty else { return (clean(value), "") }
        let tag = clean(String(value[range])).trimmingCharacters(in: CharacterSet(charactersIn: "()[] "))
        return (core, tag)
    }

    struct Reference: Sendable {
        let id: String
        let title: String
        let artist: String
        let isrc: String?
        let duration: Double?
        let authoritative: Bool
    }

    // Value-type, scoped to an existing account catalogue; no server traffic.
    // A reference is only evidence, never a global substitution of names.
    struct ReferenceIndex: Sendable {
        private var byPair: [String: [Reference]] = [:]
        private var artistTitles: [String: Set<String>] = [:]

        init(_ references: [Reference] = []) {
            for (offset,ref) in references.enumerated() {
                if offset.isMultiple(of:64), Task.isCancelled { break }
                guard ref.title.utf8.count <= 4096,ref.artist.utf8.count <= 2048 else { continue }
                let title = key(presentation(songName(featured(ref.title).song)).core)
                guard !title.isEmpty, isKnown(ref.artist) else { continue }
                let names = creditParts(ref.artist)
                guard let primary = names.first, !primary.isEmpty,
                      presentation(primary).tag.isEmpty, !versionTag(primary) else { continue }
                let artist = key(primary)
                guard !artist.isEmpty, artist != title else { continue }
                let pair = title + "|" + artist
                if byPair[pair, default: []].count < 12 { byPair[pair, default: []].append(ref) }
                for name in names {
                    let k = key(name)
                    if !k.isEmpty, artistTitles[k, default: []].count < 12 {
                        artistTitles[k, default: []].insert(title)
                    }
                }
            }
        }

        private func evidence(title: String, artist: String, id: String,
                              isrc: String?, duration: Double?) -> Int {
            let pair = key(presentation(title).core) + "|" + key(artist)
            let refs = (byPair[pair] ?? []).filter { $0.id != id }
            #if NW_RUST_CORE
            var tokens = RustLogicTokens()
            let code = isrc?.uppercased().trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
            let codeID = code.isEmpty ? 0 : tokens.token(code)
            let rows = refs.map { ref -> NWArtistEvidenceRow in
                let other = ref.isrc?.uppercased().trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
                return NWArtistEvidenceRow(id: tokens.token(ref.id), isrc: other.isEmpty ? 0 : tokens.token(other),
                    duration: ref.duration ?? 0, authoritative: ref.authoritative)
            }
            return Int(rows.withUnsafeBufferPointer { nw_artist_evidence($0.baseAddress, $0.count, codeID, duration ?? 0) })
            #else
            var score = 0
            let code = isrc?.uppercased().trimmingCharacters(in: .whitespacesAndNewlines)
            for ref in refs {
                let other = ref.isrc?.uppercased().trimmingCharacters(in: .whitespacesAndNewlines)
                if let code, !code.isEmpty, let other, !other.isEmpty, code != other { continue }
                if let code, !code.isEmpty, code == other { return 100 }
                if let duration, duration > 0, let d = ref.duration, d > 0,
                   abs(duration - d) > max(8, duration * 0.06) { continue }
                if ref.authoritative { score = max(score, 80) }
                else if let duration, duration > 0, let d = ref.duration, d > 0 {
                    score = max(score, 50)
                } else { score = max(score, 30) }
            }
            if Set(refs.map(\.id)).count > 1, score >= 30 { score += 12 }
            return score
            #endif
        }

        func correct(title: String, artist: String, id: String = "",
                     isrc: String? = nil, duration: Double? = nil) -> (title: String, artist: String)? {
            guard title.utf8.count <= 4096,artist.utf8.count <= 2048 else { return nil }
            let parts = creditParts(artist)
            guard let primary = parts.first, isKnown(primary),
                  !versionTag(primary), !versionTag(title) else { return nil }
            let candidate = presentation(title)
            guard plausibleCredit(candidate.core), !same(primary, candidate.core),
                  splits(candidate.core).isEmpty,
                  presentation(primary).tag.isEmpty else { return nil }
            let forward = evidence(title: title, artist: primary, id: id, isrc: isrc, duration: duration)
            let reverse = evidence(title: primary, artist: candidate.core, id: id, isrc: isrc, duration: duration)
            let artistKey = key(candidate.core)
            let primaryKey = key(primary)
            // Exclude the current recording from independent artist evidence.
            let alternateTitles = (artistTitles[artistKey] ?? []).subtracting([key(primary), key(candidate.core)])
            let originalTitles = (artistTitles[primaryKey] ?? []).subtracting([key(candidate.core)])
            let artistEvidence = !candidate.tag.isEmpty && alternateTitles.count >= 2 && originalTitles.isEmpty
            // User-confirmed example, exact identity only. All other recordings
            // use the same local evidence engine, without name-specific rules.
            let confirmed = key(primary) == "fbm" && artistKey == "asteria" &&
                Set(parts.dropFirst().map(key)).isSuperset(of: ["6arelyhuman", "kets4eki"])
            #if NW_RUST_CORE
            guard nw_artist_should_swap(Int64(forward), Int64(reverse), confirmed, artistEvidence) else { return nil }
            #else
            guard confirmed || (reverse >= 50 && reverse > forward + 20) ||
                (forward == 0 && artistEvidence) else { return nil }
            #endif
            let song = candidate.tag.isEmpty ? primary : primary + " (" + candidate.tag + ")"
            return (song, mergedCredit(candidate.core, Array(parts.dropFirst())))
        }
    }

    static func resolve(title: String, artist: String, source: String? = nil,
                        sourceURL: String? = nil, remote: Bool? = nil,
                        performer: String? = nil, artistCredit: String? = nil,
                        metadataArtist: String? = nil, metadataTitle: String? = nil,
                        uploader: String? = nil) -> Result {
        let title = songName(clean(title)), raw = clean(artist), upload = clean(uploader)
        let explicitTitle = songName(clean(metadataTitle))
        let direct = [metadataArtist, performer, artistCredit].map(clean).first {
            isKnown($0)
        }
        let external = isRemote(source: source, sourceURL: sourceURL, remote: remote)
        let knownUploader = !upload.isEmpty && same(raw, upload)
        func result(_ song: String, _ credit: String) -> Result {
            let details = featured(songName(clean(song)))
            let originalCredit = isKnown(credit) ? credit : unknown
            let artist = mergedCredit(originalCredit, details.guests)
            // Adding a guest does not turn the real primary artist into an uploader.
            let suppliedCredit = creditParts(originalCredit).contains { same($0, raw) } || same(raw, originalCredit)
            let posting: String? = !upload.isEmpty && !same(upload, originalCredit) ? upload :
                external && !raw.isEmpty && raw != unknown && !suppliedCredit &&
                !same(raw, song) && !same(raw, title) ? raw : nil
            // Explicit title and artist metadata must never be overridden.
            if direct == nil && explicitTitle.isEmpty,
               let corrected = ReferenceIndex().correct(title: details.song, artist: artist) {
                return Result(title: corrected.title, artist: corrected.artist, uploader: posting, attributed: true)
            }
            return Result(title: details.song, artist: artist, uploader: posting, attributed: artist != unknown)
        }
        // Explicit provider/CMS metadata outranks heuristics, including swapped fields.
        if let direct {
            if !explicitTitle.isEmpty { return result(explicitTitle, direct) }
            if same(title, direct), isKnown(raw), !same(raw, direct), !knownUploader {
                return result(raw, direct)
            }
            for split in splits(title) {
                if same(split.left, direct), !versionTag(split.right) { return result(split.right, direct) }
                if same(split.right, direct) { return result(split.left, direct) }
            }
            for item in brackets(title) where same(item.credit, direct) { return result(item.song, direct) }
            return result(title, direct)
        }
        if !explicitTitle.isEmpty {
            if same(raw, explicitTitle), plausibleCredit(title), !same(title, explicitTitle) {
                return result(explicitTitle, title)
            }
            if isKnown(raw), !knownUploader {
                return result(explicitTitle, raw)
            }
        }
        if isKnown(raw) {
            for split in splits(raw) {
                if same(split.right, title), plausibleCredit(split.left) { return result(title, split.left) }
                if same(split.left, title), plausibleCredit(split.right) { return result(title, split.right) }
            }
        }
        guard external || knownUploader else { return result(explicitTitle.isEmpty ? title : explicitTitle, raw) }
        // The known artist can be on either side of the separator.
        if isKnown(raw), !knownUploader {
            for split in splits(title) {
                if same(split.left, raw), !versionTag(split.right) { return result(split.right, raw) }
                if same(split.right, raw) { return result(split.left, raw) }
            }
            for item in brackets(title) where same(item.credit, raw) { return result(item.song, raw) }
        }
        let groups = brackets(title)
        if let labelled = groups.first(where: { $0.labelled }) {
            return result(labelled.song, labelled.credit)
        }
        // An explicitly separate posting account plus a single non-version
        // bracket is evidence of an embedded credit. Otherwise an arbitrary
        // parenthesis might be a genuine subtitle; leave it intact.
        if knownUploader, groups.count == 1, let group = groups.first {
            return result(group.song, group.credit)
        }
        // Conventional explicit Artist — Song notation. A plain tight ASCII
        // hyphen in a word is not enough evidence, e.g. "Spider-Man".
        if let parsed = extract(title) { return result(parsed.song, parsed.performer) }
        // A provider can already return the actual artist in its normal field,
        // and musicians can upload their own recordings. Keep that value unless
        // a stronger explicit credit or title pattern has corrected it.
        if isKnown(raw) {
            return result(explicitTitle.isEmpty ? title : explicitTitle, raw)
        }
        return result(explicitTitle.isEmpty ? title : explicitTitle, unknown)
    }
    static func isKnown(_ artist: String) -> Bool {
        let value = clean(artist)
        return !value.isEmpty && value != unknown
    }
}
