#if NW_RUST_CORE
import Foundation
import NightwellCore

/// Stable token mapping. Swift retains its existing model instances; Rust
/// receives only numeric keys and returns an ordering, never UI objects.
struct RustLogicTokens {
    private var ids: [String: UInt64] = [:]
    private var names: [String] = []
    init(_ values: [String] = []) {
        for value in values { _ = token(value) }
    }
    mutating func token(_ value: String) -> UInt64 {
        if let found = ids[value] { return found }
        names.append(value)
        let found = UInt64(names.count)
        ids[value] = found
        return found
    }
    func name(_ token: UInt64) -> String? {
        guard token > 0, token <= UInt64(names.count) else { return nil }
        return names[Int(token) - 1]
    }
    mutating func tokens(_ values: [String]) -> [UInt64] {
        values.map { token($0) }
    }
}

enum RustCollectionLogic {
    static func edit(_ op: UInt32, _ a: [String], _ b: [String] = [], _ c: [String] = [],
                     original: String = "", replacement: String = "", front: Bool = false) -> [String] {
        var map = RustLogicTokens(Array(Set(a + b + c + [original, replacement])).sorted())
        let aa = map.tokens(a), bb = map.tokens(b), cc = map.tokens(c)
        let x = map.token(original), y = map.token(replacement)
        var out = [UInt64](repeating: 0, count: max(1, a.count + b.count + c.count + 1))
        let count = aa.withUnsafeBufferPointer { av in
            bb.withUnsafeBufferPointer { bv in
                cc.withUnsafeBufferPointer { cv in
                    out.withUnsafeMutableBufferPointer { result in
                        nw_collection_edit(op, av.baseAddress, av.count, bv.baseAddress, bv.count,
                            cv.baseAddress, cv.count, x, y, front, result.baseAddress, result.count)
                    }
                }
            }
        }
        guard count >= 0, count <= out.count else { return a }
        return out.prefix(count).compactMap { map.name($0) }
    }
}
enum RustSyncLogic {
    static func merge<T>(_ old: [T], updates: [T], removed: [String], id: (T) -> String) -> [T] {
        let combined = old + updates
        var map = RustLogicTokens()
        let rows = map.tokens(combined.map(id))
        let deleted = map.tokens(removed)
        var out = [Int](repeating: 0, count: combined.count)
        let count = rows.withUnsafeBufferPointer { input in
            deleted.withUnsafeBufferPointer { removal in
                out.withUnsafeMutableBufferPointer { output in
                    nw_sync_merge(input.baseAddress, input.count, old.count, removal.baseAddress,
                        removal.count, output.baseAddress, output.count)
                }
            }
        }
        return out.prefix(count).map { combined[$0] }
    }
}
#endif
