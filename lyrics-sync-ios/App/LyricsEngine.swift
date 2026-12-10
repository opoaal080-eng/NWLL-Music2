import Foundation

struct TimedWord: Codable, Identifiable, Equatable, Sendable {
    var id = UUID()
    var line: Int
    var text: String
    var start: Double?
    var end: Double?
    var confidence: Double?
}
struct HeardWord: Sendable {
    let text: String
    let start: Double
    let end: Double
    let confidence: Double
}
enum SyncError: LocalizedError {
    case message(String)
    var errorDescription: String? { if case let .message(s) = self { return s }; return nil }
}
enum LyricsEngine {
    static func tokens(_ text: String) -> [TimedWord] {
        text.components(separatedBy: .newlines).enumerated().flatMap { row, line in
            line.split(whereSeparator: { $0.isWhitespace }).map { TimedWord(line: row, text: String($0)) }
        }
    }
    static func normalize(_ s: String) -> String {
        String(s.lowercased().replacingOccurrences(of: "ё", with: "е").filter { $0.isLetter || $0.isNumber })
    }
    // Ordered edit-distance alignment, retaining supplied spelling and line breaks.
    // Missing words remain untimed; we never fabricate timestamps.
    static func align(_ words: [TimedWord], _ heard: [HeardWord]) throws -> [TimedWord] {
        let n = words.count, m = heard.count
        guard n > 0, m > 0 else { throw SyncError.message("Нет распознанных слов или исходного текста.") }
        guard n <= 3000, m <= 5000 else { throw SyncError.message("Слишком длинная запись. Раздели её на части.") }
        let a = words.map { normalize($0.text) }, b = heard.map { normalize($0.text) }
        let width = m + 1
        var route = [UInt8](repeating: 0, count: (n + 1) * width)
        var previous = Array(0...m), current = previous
        for j in 1...m { route[j] = 2 }
        for i in 1...n {
            if Task.isCancelled { throw CancellationError() }
            current[0] = i; route[i*width] = 1
            for j in 1...m {
                let matches = !a[i-1].isEmpty && a[i-1] == b[j-1]
                let diagonal = previous[j-1] + (matches ? 0 : 3)
                let up = previous[j]+1, left = current[j-1]+1
                let best = min(diagonal, min(up,left))
                current[j] = best
                route[i*width+j] = matches && diagonal == best ? 3 : (up == best ? 1 : 2)
            }
            swap(&previous,&current)
        }
        var result = words, i = n, j = m
        while i > 0 || j > 0 {
            let r = route[i*width+j]
            if r == 3 && i > 0 && j > 0 {
                let h = heard[j-1]
                if h.start.isFinite, h.end.isFinite, h.start >= 0, h.end >= h.start {
                    result[i-1].start = h.start; result[i-1].end = h.end; result[i-1].confidence = h.confidence
                }
                i -= 1; j -= 1
            } else if r == 1 && i > 0 { i -= 1 }
            else if j > 0 { j -= 1 } else { i -= 1 }
        }
        return result
    }
    static func stamp(_ ms: Int) -> String {
        String(format:"%02d:%02d.%03d",ms/60000,(ms/1000)%60,ms%1000)
    }
    static func export(_ words: [TimedWord], duration: Double) throws -> String {
        guard !words.isEmpty else { throw SyncError.message("Нет текста для экспорта.") }
        guard duration.isFinite, duration > 0, duration <= 86400 else { throw SyncError.message("Неверная длительность аудио.") }
        var starts: [Int] = [], last = -1
        for word in words {
            guard let t = word.start, t.isFinite, t >= 0, t < duration else { throw SyncError.message("Назначь время слову: \(word.text)") }
            let ms = Int((t*1000).rounded())
            guard ms >= last-1 else { throw SyncError.message("Нарушен порядок слов: \(word.text)") }
            let fixed = max(last+1, ms)
            guard fixed < Int(duration*1000) else { throw SyncError.message("Таймкод за пределами трека.") }
            starts.append(fixed); last = fixed
        }
        var lines: [String] = [], current = "", row = -1
        for (i,w) in words.enumerated() {
            if w.line != row {
                if !current.isEmpty { lines.append(current) }
                row = w.line; current = "[\(stamp(starts[i]))]"
            } else { current += " " }
            current += "<\(stamp(starts[i]))>\(w.text)"
        }
        if !current.isEmpty { lines.append(current) }
        return lines.joined(separator:"\n")+"\n"
    }
}
