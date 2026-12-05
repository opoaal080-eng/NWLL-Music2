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
    func testRejectsOversizedAndEmptyPayloads() {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: directory) }
        let cache = LocalFirstCache(file: directory.appendingPathComponent("library.sqlite"))
        XCTAssertFalse(cache.write(Data(), key: "empty"))
        XCTAssertFalse(cache.write(Data(count: 4_000_001), key: "large"))
        XCTAssertNil(cache.read("large"))
    }
}
