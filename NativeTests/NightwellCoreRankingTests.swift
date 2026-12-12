import XCTest
@testable import NightwellMusic

final class NightwellCoreRankingTests: XCTestCase {
    func testRustIsLinkedAndMatchesSwiftReference() {
        XCTAssertTrue(NightwellSearch.rustRankingAvailable, "iOS must use the actual Rust ABI")
        let keys = (0..<20_000).map { i in
            NightwellSearch.RankingKey(score: i * 37 % 101, provider: i % 17 == 0 ? Int.max : i * 13 % 17,
                                      owned: i % 3 == 0, offset: i)
        }
        for limit in [-1, 0, 1, 140, keys.count - 1, keys.count, keys.count + 1] {
            XCTAssertEqual(NightwellSearch.rankedOffsets(keys, limit: limit),
                           NightwellSearch.rankedOffsets(keys, limit: limit, preferRust: false))
        }
    }

    func testSearchStillRejectsArtistOnlyAndDeduplicates() {
        struct Item { let id: String; let title: String; let artist: String }
        let items = [
            Item(id: "other", title: "Other", artist: "Artist"),
            Item(id: "exact", title: "Location", artist: "Artist"),
            Item(id: "exact", title: "Location", artist: "Artist")
        ]
        let actual = NightwellSearch.ordered(items, query: "Location Artist",
            id: { $0.id }, title: { $0.title }, artist: { $0.artist })
        XCTAssertEqual(actual.map { $0.id }, ["exact"])
    }
}
