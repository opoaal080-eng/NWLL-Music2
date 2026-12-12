#if NW_RUST_CORE
import Foundation
import NightwellCore

enum RustTextLogic {
    // Character keys preserve Swift's extended grapheme-cluster equality.
    // The usual normalized ASCII metadata path avoids building a dictionary.
    static func compare(_ left: String, _ right: String, mode: UInt32) -> Double {
        let limit = mode == 0 ? 180 : 96
        let a: [UInt64], b: [UInt64]
        if left.utf8.allSatisfy({ $0 < 128 }) && right.utf8.allSatisfy({ $0 < 128 }) &&
            !left.contains("\r\n") && !right.contains("\r\n") {
            a = left.utf8.prefix(limit).map(UInt64.init)
            b = right.utf8.prefix(limit).map(UInt64.init)
        } else {
            var tokens = RustLogicTokens()
            a = left.prefix(limit).map { tokens.token(String($0)) }
            b = right.prefix(limit).map { tokens.token(String($0)) }
        }
        return a.withUnsafeBufferPointer { x in b.withUnsafeBufferPointer { y in
            nw_text_compare(mode, x.baseAddress, x.count, y.baseAddress, y.count)
        } }
    }
    static func completeWords(_ query: [String], fields: [String]) -> Bool {
        let q = query.joined(separator: " "), f = fields.joined(separator: " ")
        return q.withCString { qp in f.withCString { fp in nw_search_complete_words(qp, fp) } }
    }
}
#endif
