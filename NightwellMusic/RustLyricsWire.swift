#if NW_RUST_CORE
import Foundation
import NightwellCore

/// Converts typed, borrowed Rust lyrics to the existing presentation model.
enum RustLyricsWire {
    static func read(_ core: UnsafeRawPointer) -> Lyrics? {
        func text(_ field: UInt32) -> String? {
            var n = 0
            guard let p = nw_lyrics_wire_string(core, field, &n) else { return nil }
            return String(decoding: UnsafeBufferPointer(start: p, count: n), as: UTF8.self)
        }
        func flag(_ field: UInt32) -> Bool? {
            let v = nw_lyrics_wire_flag(core, field)
            return v < 0 ? nil : v != 0
        }
        var retry = 0.0
        let retryAfter = nw_lyrics_wire_retry(core, &retry) ? retry : nil
        var revision: Int64 = 0
        let catalogRevision = nw_lyrics_wire_revision(core, &revision) ? Int(exactly: revision) : nil
        let count = nw_lyrics_wire_lines(core)
        var lines: [Lyrics.Line]?
        if count >= 0 {
            var result: [Lyrics.Line] = []
            result.reserveCapacity(Int(count))
            for row in 0..<Int(count) {
                var length = 0, time = 0.0
                guard let p = nw_lyrics_wire_line(core, row, &time, &length) else { return nil }
                let lineText = String(decoding: UnsafeBufferPointer(start: p, count: length), as: UTF8.self)
                let wordCount = nw_lyrics_wire_words(core, row)
                var words: [Lyrics.Line.Word]?
                if wordCount >= 0 {
                    var items: [Lyrics.Line.Word] = []
                    items.reserveCapacity(Int(wordCount))
                    for index in 0..<Int(wordCount) {
                        var n = 0
                        guard let raw = nw_lyrics_wire_word(core, row, index, &n) else { return nil }
                        let wordText = String(decoding: UnsafeBufferPointer(start: raw, count: n), as: UTF8.self)
                        func timestamp(_ field: UInt32) -> Double? {
                            var v = 0.0
                            return nw_lyrics_wire_word_time(core, row, index, field, &v) ? v : nil
                        }
                        items.append(.init(text: wordText, start: timestamp(0), time: timestamp(1),
                            start_ms: timestamp(2), end: timestamp(3), end_ms: timestamp(4)))
                    }
                    words = items
                }
                result.append(.init(time: time, text: lineText, words: words))
            }
            lines = result
        }
        return Lyrics(status: text(0), plain: text(1), lines: lines, synced: flag(0),
            source: text(2), retry_after: retryAfter, message: text(3),
            lookup_complete: flag(1), catalog_lyrics_revision: catalogRevision)
    }
}
#endif
