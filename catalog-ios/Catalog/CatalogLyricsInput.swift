import Foundation

enum CatalogLyricsInput {
    struct InputError: LocalizedError {
        let message:String
        var errorDescription:String? { message }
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
                guard let time,time.isFinite,time>=0,time<=86400,lyric.count<=1000 else {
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
        let data:[[String:Any]]=sorted.map{["time":$0.0,"text":$0.1]}
        return ["plain":plainText,"lines":data] as [String:Any]
    }
}
