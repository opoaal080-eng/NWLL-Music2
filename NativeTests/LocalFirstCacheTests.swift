import XCTest
@testable import NightwellMusic

final class LocalFirstCacheTests: XCTestCase {
    func testPersistentAccountScopedSnapshotsAndReplacement() throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: directory) }
        let path = directory.appendingPathComponent("library.sqlite")
        let cache = LocalFirstCache(file: path)
        let a = "session|https://music.example|account-a"
        let b = "session|https://music.example|account-b"
        let otherServer = "session|https://other.example|account-a"
        XCTAssertTrue(cache.write(Data("first".utf8), key: a))
        XCTAssertTrue(cache.write(Data("other".utf8), key: b))
        XCTAssertNil(cache.read(otherServer))
        XCTAssertTrue(cache.write(Data("second".utf8), key: a))
        let reopened = LocalFirstCache(file: path)
        XCTAssertEqual(reopened.read(a), Data("second".utf8))
        XCTAssertEqual(reopened.read(b), Data("other".utf8))
        reopened.remove(a)
        XCTAssertNil(cache.read(a))
        XCTAssertEqual(cache.read(b), Data("other".utf8))
    }
    @MainActor func testLargeFavoriteSnapshotRefreshesWhenMetadataChanges() {
        let store = MusicStore()
        let input = (0..<3000).map {
            Track(id: "fixture_\($0)", title: "Song \($0)", artist: "Artist \($0 % 12)")
        }
        store.catalog = input
        store.likes = Set(input.map(\.id))
        XCTAssertEqual(store.favoriteDisplayTracks.count, 3000)
        let sorted = store.sortedFavoriteTracks("title")
        XCTAssertEqual(sorted, store.sortedFavoriteTracks("title"))
        XCTAssertEqual(Set(sorted.map(\.id)), store.likes)
        var renamed = input
        renamed[100].title = "Renamed"
        store.catalog = renamed
        XCTAssertEqual(store.sortedFavoriteTracks("title").first(where: { $0.id == "fixture_100" })?.title, "Renamed")
        store.likes.remove("fixture_100")
        XCTAssertEqual(store.favoriteDisplayTracks.count, 2999)
        XCTAssertFalse(store.sortedFavoriteTracks("artist").contains { $0.id == "fixture_100" })
    }

    func testLargeCollectionFilterKeepsOrderAndMatchesAllTerms() {
        let tracks = (0..<10000).map {
            Track(id: "filter_\($0)", title: $0.isMultiple(of: 10) ? "Ночная песня" : "Другая песня", artist: "Артист")
        }
        let matches = CollectionTrackFilter.matching(tracks, query: "НОЧНАЯ артист")
        XCTAssertEqual(matches.count, 1000)
        XCTAssertEqual(matches.map(\.id), tracks.filter { $0.title == "Ночная песня" }.map(\.id))
        XCTAssertEqual(CollectionTrackFilter.matching(tracks, query: ""), tracks)
    }

    func testRejectsOversizedAndEmptyPayloads() {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: directory) }
        let cache = LocalFirstCache(file: directory.appendingPathComponent("library.sqlite"))
        XCTAssertFalse(cache.write(Data(), key: "empty"))
        XCTAssertFalse(cache.write(Data(count: 4_000_001), key: "large"))
        XCTAssertNil(cache.read("large"))
    }
}
