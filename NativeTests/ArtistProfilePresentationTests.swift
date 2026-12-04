#if DEBUG
import XCTest
import SwiftUI
import UIKit
@testable import NightwellMusic

@MainActor final class ArtistProfilePresentationTests: XCTestCase {
    func testArtistImageURLSupportsRelativeHTTPSAndRejectsUnsafeSchemes() {
        let origin = URL(string: "https://music.example.com/")!
        XCTAssertEqual(ArtistImageURL.resolve("/api/artists/image/fixture/portrait", origin: origin)?.absoluteString,
                       "https://music.example.com/api/artists/image/fixture/portrait")
        XCTAssertEqual(ArtistImageURL.resolve("https://cdn.example.com/photo.webp", origin: origin)?.host, "cdn.example.com")
        XCTAssertNil(ArtistImageURL.resolve("http://cdn.example.com/photo.webp", origin: origin))
        XCTAssertNil(ArtistImageURL.resolve("https://user:password@cdn.example.com/photo.webp", origin: origin))
    }

    func testIndependentArtistPhotoRequiresExactUnambiguousArtistAndRealImage() {
        let valid = "https://cdn-images.dzcdn.net/images/artist/0123456789abcdef0123456789abcdef/500x500.jpg"
        let empty = "https://cdn-images.dzcdn.net/images/artist//500x500.jpg"
        func page(_ items: [[String: String]]) -> Data {
            try! JSONSerialization.data(withJSONObject: ["data": items])
        }
        XCTAssertEqual(DeviceArtistPhotoDirectory.matchingPhoto(
            in: page([["name": "Big Baby Tape", "picture_big": valid]]), name: "big baby tape")?.absoluteString, valid)
        XCTAssertNil(DeviceArtistPhotoDirectory.matchingPhoto(
            in: page([["name": "Big Baby Tape Type Beat", "picture_big": valid]]), name: "Big Baby Tape"))
        XCTAssertNil(DeviceArtistPhotoDirectory.matchingPhoto(
            in: page([["name": "Big Baby Tape", "picture_big": empty]]), name: "Big Baby Tape"))
        XCTAssertNil(DeviceArtistPhotoDirectory.matchingPhoto(
            in: page([["name": "Big Baby Tape", "picture_big": valid], ["name": "Big Baby Tape", "picture_big": valid]]),
            name: "Big Baby Tape"))
    }

    func testPhotoLookupAcceptsClearlyDominantExactNameAndAlternateSize() throws {
        let url = "https://cdn-images.dzcdn.net/images/artist/0123456789abcdef0123456789abcdef/500x500.jpg"
        let data = try JSONSerialization.data(withJSONObject: ["data": [
            ["id": 11, "name": "Eminem", "nb_fan": 5000000, "picture_medium": url],
            ["id": 12, "name": "Eminem", "nb_fan": 20]
        ]])
        XCTAssertEqual(DeviceArtistPhotoDirectory.matchingPhoto(in: data, name: "Eminem")?.absoluteString, url)
    }

    func testArtistSheetRendersTrackWithoutAnAmbientTogetherSession() async throws {
        let store = MusicStore()
        let session = NightwellTogetherSession()
        let track = Track(id: "artist_profile_fixture", title: "Fixture song", artist: "Fixture artist")
        let appeared = expectation(description: "Artist profile appeared")
        let profile = ArtistProfileView(name: track.artist, togetherSession: session, previewTracks: [track])
            // Deliberately provide only the store as a presenter would. The
            // profile must inject its explicit session before rendering rows.
            .environmentObject(store)
            .onAppear { appeared.fulfill() }
        let hosting = UIHostingController(rootView: profile)
        let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 390, height: 844))
        window.rootViewController = hosting
        window.makeKeyAndVisible()
        defer {
            window.isHidden = true
            window.rootViewController = nil
        }

        hosting.view.frame = window.bounds
        hosting.view.setNeedsLayout()
        hosting.view.layoutIfNeeded()
        await fulfillment(of: [appeared], timeout: 2)
        hosting.view.layoutIfNeeded()
        let renderedSize = hosting.sizeThatFits(in: window.bounds.size)
        XCTAssertGreaterThan(renderedSize.height, 0)
        XCTAssertFalse(hosting.view.subviews.isEmpty)
    }
}
#endif
