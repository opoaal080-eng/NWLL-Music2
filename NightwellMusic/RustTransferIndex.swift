#if NW_RUST_CORE
import Foundation
import NightwellCore

/// Rust owns posting lists, vote accumulation and candidate ordering.
/// Swift provides existing normalized metadata and retains Codable models.
final class RustTransferIndex {
    private let core = nw_transfer_index_new()!
    deinit { nw_transfer_index_free(core) }
    func add(_ id: String, offset: Int, titles: [String], artists: [String], grams: [String]) {
        id.withCString { nw_transfer_index_id(core, offset, $0) }
        for (kind, keys) in [(UInt32(0),titles),(UInt32(1),artists),(UInt32(2),grams)] {
            for key in keys { key.withCString { nw_transfer_index_add(core, kind, $0, offset) } }
        }
    }
    func lookup(_ variants: [TransferMetadata.Variant], catalogCount: Int) -> (exact: Set<Int>, ranked: [Int]) {
        nw_transfer_query_reset(core)
        for v in variants {
            v.title.core.withCString { nw_transfer_query_vote(core, 0, $0, 0) }
            for credit in v.credits { credit.withCString { nw_transfer_query_vote(core, 1, $0, 3) } }
            for gram in TransferText.grams(v.title.core).sorted() {
                ("t:" + gram).withCString { nw_transfer_query_vote(core, 2, $0, 3) }
            }
            for gram in TransferText.grams(v.artist).sorted() {
                ("a:" + gram).withCString { nw_transfer_query_vote(core, 2, $0, 1) }
            }
        }
        var exact = [Int](repeating: 0, count: catalogCount)
        var ranked = [Int](repeating: 0, count: min(900,catalogCount))
        let count = exact.withUnsafeMutableBufferPointer {
            nw_transfer_query_exact(core, $0.baseAddress, $0.count)
        }
        let rankedCount = ranked.withUnsafeMutableBufferPointer {
            nw_transfer_query_rank(core, catalogCount, $0.baseAddress, $0.count)
        }
        return (Set(exact.prefix(count)), Array(ranked.prefix(rankedCount)))
    }
}
#endif
