import XCTest
@testable import NightwellMusic

final class CatalogExplicitTests: XCTestCase {
    func testExplicitTitlePreservesOriginal() throws {
        let data = Data(#"{"id":"test","title":"Song","artist":"Artist","explicit":true}"#.utf8)
        let track = try JSONDecoder().decode(Track.self, from: data)
        XCTAssertEqual(track.title, "Song")
        XCTAssertEqual(track.displayTitle, "Song 🅴")
        XCTAssertEqual(track.dictionary["explicit"] as? Bool, true)
    }
    func testOldTrackDecodesWithoutLabel() throws {
        let data = Data(#"{"id":"test","title":"Song","artist":"Artist"}"#.utf8)
        let track = try JSONDecoder().decode(Track.self, from: data)
        XCTAssertNil(track.explicit)
        XCTAssertEqual(track.displayTitle, "Song")
    }
}
