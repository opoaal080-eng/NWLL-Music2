import Foundation

enum CatalogLyricsInput {
    struct InputError: LocalizedError {
        let message:String
        var errorDescription:String? { message }
    }
    static let wordTag = try! NSRegularExpression(pattern: #"<(\d+):(\d{1,2}(?:[.,]\d{1,3})?)>"#)
    static func wordData(_ raw:String, start:Double) throws -> [String:Any] {
        let matches=wordTag.matches(in:raw,range:NSRange(raw.startIndex...,in:raw))
        guard !matches.isEmpty else { return ["time":start,"text":raw] }
        let ranges=matches.compactMap{Range($0.range,in:raw)}
        guard ranges.count==matches.count,raw[..<ranges[0].lowerBound].trimmingCharacters(in:.whitespaces).isEmpty else {
            throw InputError(message:"Некорректный Enhanced LRC.")
        }
        var words:[[String:Any]]=[]
        var previous:Double?=nil
        for (i,match) in matches.enumerated() {
            guard let m=Range(match.range(at:1),in:raw),let s=Range(match.range(at:2),in:raw),
                  let minutes=Double(raw[m]),let seconds=Double(raw[s].replacingOccurrences(of:",",with:".")),seconds<60 else {
                throw InputError(message:"Некорректное время слова.")
            }
            let t=minutes*60+seconds
            guard t.isFinite,t>=start,t<=86400,previous.map({t > $0}) ?? true else {
                throw InputError(message:"Таймкоды слов должны возрастать и находиться внутри строки.")
            }
            previous=t
            let end=i+1<ranges.count ? ranges[i+1].lowerBound : raw.endIndex
            let chunk=String(raw[ranges[i].upperBound..<end])
            if chunk.trimmingCharacters(in:.whitespaces).isEmpty {
                guard i==matches.count-1,!words.isEmpty else { throw InputError(message:"Пустое слово Enhanced LRC.") }
                words[words.count-1]["end"]=t
            } else {
                words.append(["time":t,"text":chunk])
            }
        }
        let clean=words.compactMap{$0["text"] as? String}.joined()
        guard !words.isEmpty,words.count<=300,clean.count<=1000 else { throw InputError(message:"Некорректная длина строки.") }
        return ["time":start,"text":clean,"words":words]
    }
    static func timestamp(_ seconds:Double)->String {
        let ms=Int((seconds*1000).rounded())
        return String(format:"%02d:%02d.%03d",ms/60000,(ms/1000)%60,ms%1000)
    }
    static func editorText(_ lines:[[String:Any]])->String {
        lines.map { line in
            let start=(line["time"] as? Double) ?? 0
            let text=(line["text"] as? String) ?? ""
            guard let words=line["words"] as? [[String:Any]],!words.isEmpty,
                  words.allSatisfy({$0["time"] is Double && $0["text"] is String}),
                  words.compactMap({$0["text"] as? String}).joined()==text else {
                return "[\(timestamp(start))]"+text
            }
            let tagged=words.map{"<\(timestamp($0["time"] as? Double ?? start))>"+($0["text"] as? String ?? "")}.joined()
            let end=(words.last?["end"] as? Double).map{"<\(timestamp($0))>"} ?? ""
            return "[\(timestamp(start))]"+tagged+end
        }.joined(separator:"\n")
    }
    static func matchesPublished(_ submitted:[[String:Any]],_ actual:[[String:Any]])->Bool {
        guard submitted.count==actual.count else { return false }
        for (a,b) in zip(submitted,actual) {
            guard a["time"] as? Double == b["time"] as? Double,a["text"] as? String == b["text"] as? String else { return false }
            let x=a["words"] as? [[String:Any]] ?? [],y=b["words"] as? [[String:Any]] ?? []
            guard x.count==y.count else { return false }
            for (u,v) in zip(x,y) {
                guard u["time"] as? Double == v["time"] as? Double,u["text"] as? String == v["text"] as? String else { return false }
                if let end=u["end"] as? Double, v["end"] as? Double != end { return false }
            }
        }
        return true
    }
    static func payload(plain:String,timed:String) throws -> Any {
        func normalize(_ value:String)->String {
            value.replacingOccurrences(of:"\r\n",with:"\n").replacingOccurrences(of:"\r",with:"\n")
        }
        var text=normalize(plain)
        let sync=normalize(timed)
        let rows=sync.components(separatedBy:"\n")
        let lrc=try NSRegularExpression(pattern:#"^\[(\d+):(\d{1,2}(?:[.,]\d+)?)\](.*)$"#)
        let metadata=try NSRegularExpression(pattern:#"^\[(?:ar|ti|al|by|re|ve|length):.*\]$"#,options:.caseInsensitive)
        let nonblank=rows.filter{ !$0.trimmingCharacters(in:.whitespacesAndNewlines).isEmpty }
        let looksTimed=nonblank.contains{ $0.contains("|") || $0.trimmingCharacters(in:.whitespaces).range(of:#"^\[\d+:"#,options:.regularExpression) != nil }
        if !looksTimed && !nonblank.isEmpty {
            guard text.trimmingCharacters(in:.whitespacesAndNewlines).isEmpty else {
                throw InputError(message:"В поле синхронизации нет таймкодов. Очисти его или перенеси текст в обычное поле.")
            }
            text=sync
        }
        var lines:[(Double,String)]=[]
        if looksTimed {
            for (index,raw) in rows.enumerated() {
                let row=raw.trimmingCharacters(in:.whitespacesAndNewlines)
                if row.isEmpty { continue }
                if metadata.firstMatch(in:row,range:NSRange(row.startIndex...,in:row)) != nil { continue }
                var time:Double?; var lyric=""
                if let match=lrc.firstMatch(in:row,range:NSRange(row.startIndex...,in:row)),
                   let m=Range(match.range(at:1),in:row),let sec=Range(match.range(at:2),in:row),let rest=Range(match.range(at:3),in:row),
                   let minutes=Double(row[m]),let seconds=Double(row[sec].replacingOccurrences(of:",",with:".")),seconds<60 {
                    time=minutes*60+seconds; lyric=String(row[rest]).trimmingCharacters(in:.whitespaces)
                } else if let bar=row.firstIndex(of:"|") {
                    time=Double(row[..<bar].trimmingCharacters(in:.whitespaces).replacingOccurrences(of:",",with:"."))
                    lyric=String(row[row.index(after:bar)...])
                }
                guard let time,time.isFinite,time>=0,time<=86400,lyric.count<=16000 else {
                    throw InputError(message:"Строка синхронизации \(index+1): проверь время и текст.")
                }
                lines.append((time,lyric))
            }
        }
        let plainText=text.trimmingCharacters(in:.whitespacesAndNewlines).isEmpty ? "" : text
        guard plainText.unicodeScalars.count<=40000,lines.count<=1500 else { throw InputError(message:"Текст слишком большой: до 40 000 символов и 1 500 строк с временем.") }
        if plainText.isEmpty && lines.isEmpty { return NSNull() }
        // Preserve the order of lyrics with identical timestamps.
        let sorted=lines.enumerated().sorted { a,b in a.element.0==b.element.0 ? a.offset<b.offset : a.element.0<b.element.0 }.map(\.element)
        let data:[[String:Any]]=try sorted.map{try wordData($0.1,start:$0.0)}
        for (i,line) in data.enumerated() {
            let time=sorted[i].0
            if let words=line["words"] as? [[String:Any]],let next=sorted.dropFirst(i+1).first(where:{$0.0>time})?.0 {
                guard words.allSatisfy({($0["time"] as? Double ?? next)<next && ($0["end"] as? Double ?? next)<=next}) else {
                    throw InputError(message:"Таймкод слова выходит за пределы строки.")
                }
            }
            guard (line["text"] as? String ?? "").count<=1000 else { throw InputError(message:"Строка текста слишком длинная.") }
        }
        return ["plain":plainText,"lines":data] as [String:Any]
    }
}
