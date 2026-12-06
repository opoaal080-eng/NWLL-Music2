import XCTest
import AVFoundation
@testable import NightwellMusic

@MainActor final class PlaybackQueueTests: XCTestCase {
    func testWaveScenarioAndPromptUseExistingValidatedFilters() {
        let base = WaveSettings()
        XCTAssertEqual(WaveScenario.study.applying(to: base).language, "instrumental")
        XCTAssertEqual(WaveScenario.workout.applying(to: base).mood, "energetic")
        XCTAssertEqual(WaveScenario.suggested(hour: 23), .night)
        let parsed = WaveTextIntent.parse("спокойное на вечер на русском", base: base)
        XCTAssertEqual(parsed?.mood, "calm")
        XCTAssertEqual(parsed?.language, "ru")
        XCTAssertNil(WaveTextIntent.parse("xyz", base: base))
    }
    func testWavePresetsAreNamedBoundedAndAccountScoped() throws {
        let suite = "nw-wave-preset-test-" + UUID().uuidString
        let defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        defer { defaults.removePersistentDomain(forName: suite) }
        let url = URL(string: "https://music.nightwell.fun/")!
        let calm = WaveSettings(["mood": "calm", "language": "instrumental"])
        let energetic = WaveSettings(["mood": "energetic"])
        var values = WavePresets.adding(name: "  Учёба  ", settings: calm, to: [])
        XCTAssertEqual(values.first?.name, "Учёба")
        XCTAssertEqual(values.first?.settings, calm)
        let id = values.first?.id
        values = WavePresets.adding(name: "учёба", settings: energetic, to: values)
        XCTAssertEqual(values.count, 1)
        XCTAssertEqual(values.first?.id, id)
        XCTAssertEqual(values.first?.settings, energetic)
        XCTAssertEqual(WavePresets.adding(name: " ", settings: calm, to: values), values)
        for i in 0..<12 {
            values = WavePresets.adding(name: "Preset " + String(i), settings: calm, to: values)
        }
        XCTAssertEqual(values.count, WavePresets.limit)
        WavePresets.save(values, url, "A", defaults: defaults)
        XCTAssertEqual(WavePresets.read(url, "A", defaults: defaults), values)
        XCTAssertTrue(WavePresets.read(url, "B", defaults: defaults).isEmpty)
        XCTAssertTrue(WavePresets.read(URL(string: "https://example.com/")!, "A", defaults: defaults).isEmpty)
    }

    func testListeningLibraryRanksHistoryAndFiltersOfflinePlayback() throws {
        let now = Date()
        let today = Calendar.current.startOfDay(for: now)
        let yesterday = try XCTUnwrap(Calendar.current.date(byAdding: .day, value: -1, to: today))
        let old = try XCTUnwrap(Calendar.current.date(byAdding: .day, value: -20, to: today))
        let a = MusicIdentityEntry(id: "1", day: today, trackID: "a", title: "Ночь", artist: "Artist", seconds: 60, plays: 1)
        let b = MusicIdentityEntry(id: "2", day: yesterday, trackID: "a", title: "Ночь", artist: "Artist", seconds: 120, plays: 2)
        let c = MusicIdentityEntry(id: "3", day: today, trackID: "b", title: "Other", artist: "Singer", seconds: 150, plays: 1)
        let d = MusicIdentityEntry(id: "4", day: old, trackID: "c", title: "Old", artist: "Artist", seconds: 400, plays: 3)
        let rows = [a, b, c, d]
        let week = ListeningLibrary.ranked(rows, days: 7, now: now)
        XCTAssertEqual(week.map(\.trackID), ["a", "b"])
        XCTAssertEqual(week.first?.seconds, 180)
        XCTAssertEqual(week.first?.plays, 3)
        XCTAssertEqual(ListeningLibrary.ranked(rows, days: 30, now: now).first?.trackID, "c")
        XCTAssertTrue(ListeningLibrary.matches(a, query: "ночь artist"))
        XCTAssertFalse(ListeningLibrary.matches(a, query: "other"))
        XCTAssertNil(ListeningLibrary.track(a, known: [:], downloaded: [:], online: false))
        XCTAssertEqual(ListeningLibrary.track(a, known: [:], downloaded: [:], online: true)?.id, "a")
        let downloaded = Track(id: "a", title: "Ночь", artist: "Artist", _offline: true)
        XCTAssertEqual(ListeningLibrary.track(a, known: [:], downloaded: ["a": downloaded], online: false), downloaded)
        let legacy = try JSONEncoder().encode(a)
        let decoded = try JSONDecoder().decode(MusicIdentityEntry.self, from: legacy)
        XCTAssertNil(decoded.lastPlayed)
        XCTAssertNil(decoded.playbackTrack)
    }

    func testCollectionFilterPreservesOrderAndMatchesTrackMetadata() {
        let a = Track(id: "a", title: "Ночь", artist: "Artist", album: "Album One")
        let b = Track(id: "b", title: "Other", artist: "Artist")
        let c = Track(id: "c", title: "Ночь", artist: "Другой")
        let tracks = [c, a, b]
        XCTAssertEqual(CollectionTrackFilter.matching(tracks, query: " "), tracks)
        XCTAssertEqual(CollectionTrackFilter.matching(tracks, query: "НОЧЬ").map(\.id), ["c", "a"])
        XCTAssertEqual(CollectionTrackFilter.matching(tracks, query: "ночь artist").map(\.id), ["a"])
        XCTAssertEqual(CollectionTrackFilter.matching(tracks, query: "album one").map(\.id), ["a"])
        XCTAssertTrue(CollectionTrackFilter.matching(tracks, query: "missing").isEmpty)
    }

    func testPlaylistOrganizationPinsSortsAndKeepsAccountsSeparate() throws {
        let suite = "nw-playlist-org-" + UUID().uuidString
        let defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        defer { defaults.removePersistentDomain(forName: suite) }
        let playlists = [Playlist(id: "b", name: "Beta"), Playlist(id: "a", name: "Alpha"), Playlist(id: "c", name: "Charlie")]
        var settings = PlaylistOrganization()
        XCTAssertEqual(settings.ordered(playlists).map(\.id), ["b", "a", "c"])
        settings.togglePin("c")
        settings.sort = .name
        XCTAssertEqual(settings.ordered(playlists).map(\.id), ["c", "a", "b"])
        settings.save(scope: "A", defaults: defaults)
        XCTAssertEqual(PlaylistOrganization.read(scope: "A", defaults: defaults), settings)
        XCTAssertEqual(PlaylistOrganization.read(scope: "B", defaults: defaults), PlaylistOrganization())
        settings.togglePin("c")
        XCTAssertEqual(settings.ordered(playlists).map(\.id), ["a", "b", "c"])
        XCTAssertEqual(PlaylistOrganization.copyName("Mix", existing: ["Mix (копия)", "mix (копия 2)"]), "Mix (копия 3)")
    }

    func testCollectionSelectionKeepsOriginalOrderAndHiddenSelections() {
        let tracks = ["a", "b", "c", "a"].map { Track(id: $0, title: $0, artist: "Artist") }
        let selected: Set<String> = ["c", "a"]
        XCTAssertEqual(CollectionSelection.tracks(tracks, ids: selected).map(\.id), ["a", "c"])
        let visible = Array(tracks.prefix(2))
        XCTAssertEqual(CollectionSelection.toggleVisible(selected, visible: visible), ["a", "b", "c"])
        XCTAssertEqual(CollectionSelection.toggleVisible(["a", "b", "c"], visible: visible), ["c"])
        XCTAssertTrue(CollectionSelection.tracks(tracks, ids: ["missing"]).isEmpty)
    }

    func testSleepTimerBoundsAndCountdown() throws {
        let now = Date(timeIntervalSince1970: 1000)
        XCTAssertNil(PlaybackSleepTimer.deadline(minutes: 0, now: now))
        XCTAssertNil(PlaybackSleepTimer.deadline(minutes: 181, now: now))
        let deadline = try XCTUnwrap(PlaybackSleepTimer.deadline(minutes: 15, now: now))
        XCTAssertEqual(PlaybackSleepTimer.remaining(deadline, now: now), 900)
        XCTAssertEqual(PlaybackSleepTimer.remaining(deadline, now: now.addingTimeInterval(899.5)), 1)
        XCTAssertEqual(PlaybackSleepTimer.remaining(deadline, now: deadline), 0)
        XCTAssertEqual(PlaybackSleepTimer.remaining(nil, now: now), 0)
        let player = NativePlayer.shared
        defer { player.cancelSleepTimer() }
        player.setSleepTimer(minutes: 30)
        XCTAssertNotNil(player.sleepDeadline)
        player.cancelSleepTimer()
        XCTAssertNil(player.sleepDeadline)
    }

    func testQueueRemovalPreservesDecoderAndCurrentTrack() {
        let player = NativePlayer.shared
        defer { player.stop() }
        player.prepare(["id": "A", "queue": ["past", "A", "B", "C"].map { track($0).dictionary }],
                       origin: origin, cookies: [])
        XCTAssertTrue(player.enqueue(track("X").dictionary))
        let decoder = player.player.currentItem
        let before = player.snapshot()
        XCTAssertTrue(player.removeUpcomingTracks(ids: ["A", "past", "X", "C"]))
        let after = player.snapshot()
        XCTAssertEqual(after["queueIds"] as? [String], ["past", "A", "B"])
        XCTAssertEqual(after["queuedIds"] as? [String], [])
        XCTAssertEqual(after["id"] as? String, "A")
        XCTAssertEqual(after["position"] as? Double, before["position"] as? Double)
        XCTAssertEqual(after["playing"] as? Bool, before["playing"] as? Bool)
        XCTAssertTrue(player.player.currentItem === decoder)
        XCTAssertFalse(player.removeUpcomingTracks(ids: ["A", "past"]))
    }

    func testLyricSearchPreservesRepeatedLinesAndSupportsPlainText() {
        let timed = Lyrics(lines: [
            Lyrics.Line(time: 5, text: "Hello world"),
            Lyrics.Line(time: 10, text: "Other line"),
            Lyrics.Line(time: 30, text: "HELLO world"),
            Lyrics.Line(time: 40, text: " ")
        ], synced: true)
        let entries = LyricSearch.entries(timed)
        XCTAssertEqual(entries.count, 3)
        let found = LyricSearch.matching(entries, query: "hello WORLD")
        XCTAssertEqual(found.map(\.id), [0, 2])
        XCTAssertEqual(found.compactMap(\.time), [5, 30])
        XCTAssertTrue(LyricSearch.matching(entries, query: "missing").isEmpty)
        let plain = LyricSearch.entries(Lyrics(plain: "Первая\n\nВторая", synced: false))
        XCTAssertEqual(plain.map(\.text), ["Первая", "Вторая"])
        XCTAssertTrue(plain.allSatisfy { $0.time == nil })
        XCTAssertTrue(LyricSearch.entries(nil).isEmpty)
    }

    func testRecognitionSearchQueryUsesAvailableMetadata() {
        XCTAssertEqual(MusicRecognitionMatch(title: " Song ", artist: " Artist ").searchQuery, "Artist Song")
        XCTAssertEqual(MusicRecognitionMatch(title: " Song ", artist: "").searchQuery, "Song")
        XCTAssertEqual(MusicRecognitionMatch(title: "", artist: " Artist ").searchQuery, "Artist")
        XCTAssertTrue(MusicRecognitionMatch(title: " ", artist: "").searchQuery.isEmpty)
    }

    func testTogetherRhythmDiversifiesAndExcludesExistingTracks() {
        let tracks = [
            Track(id: "a", title: "One", artist: "Artist"),
            Track(id: "b", title: "Two", artist: "ARTIST"),
            Track(id: "c", title: "Three", artist: "Other"),
            Track(id: "local_x", title: "Local", artist: "Third"),
            Track(id: "d", title: "Four", artist: "Third")
        ]
        XCTAssertEqual(TogetherRhythm.diverse(tracks, limit: 3).map(\.id), ["a", "c", "d"])
        XCTAssertEqual(TogetherRhythm.diverse(tracks, excluding: ["a", "c"], limit: 2).map(\.id), ["b", "d"])
        XCTAssertEqual(TogetherRhythm.seedArtists(Array(tracks.prefix(3))), ["Other", "ARTIST"])
    }

    func testNASLibraryDeltaAppliesOnlyMatchingRevision() throws {
        let start = NASLibraryState(favorites: ["old"], favorite_artists: [NASArtist(id:"a", name:"Artist A", added_at:1)],
                                    playlists:[Playlist(id:"p",name:"Old")], schema:2)
        let raw = """
        {"mode":"delta","account_id":"u","revision":"r2","base_revision":"r1","favorites_added":["new"],
         "favorites_removed":["old"],"favorites_order":["new"],"playlists_upserted":[{"id":"p","name":"New","track_ids":["new"]}],
         "playlists_removed":[],"favorite_artists_upserted":[{"id":"b","name":"Artist B","added_at":2}],"favorite_artists_removed":["a"]}
        """
        let delta = try JSONDecoder().decode(NASLibraryDelta.self, from: Data(raw.utf8))
        XCTAssertNil(delta.applying(to:start,revision:"wrong"))
        let next = try XCTUnwrap(delta.applying(to:start,revision:"r1"))
        XCTAssertEqual(next.favorites,["new"])
        XCTAssertEqual(next.playlists.map(\.name),["New"])
        XCTAssertEqual(next.favorite_artists.map(\.id),["b"])
        XCTAssertEqual(delta.account_id,"u")
    }

    func testPersonalSoundClampsInvalidValuesAndReplacementRequiresMatchingMetadata() {
        var sound = TrackSoundProfile()
        sound.enabled = true; sound.speed = 4; sound.pitch = -99; sound.volume = -1
        XCTAssertEqual(sound.safe.speed, 2)
        XCTAssertEqual(sound.safe.pitch, -12)
        XCTAssertEqual(sound.safe.volume, 0)
        let a = Track(id: "a", title: "Song", artist: "Artist", duration: 180)
        let b = Track(id: "b", title: "Song", artist: "Artist", duration: 181)
        let c = Track(id: "c", title: "Song", artist: "Other", duration: 180)
        XCTAssertGreaterThan(TrackPersonalization.replacementScore(a, b), 0)
        XCTAssertEqual(TrackPersonalization.replacementScore(a, c), 0)
        XCTAssertFalse(TrackMoment(name: "Invalid", start: 5, end: 4).valid)
    }
    func testWaveStartupCacheIsBoundedAndRespectsExplicitQuality() {
        XCTAssertFalse(WaveStartupAudio.validSize(0))
        XCTAssertTrue(WaveStartupAudio.validSize(4096))
        XCTAssertFalse(WaveStartupAudio.validSize(WaveStartupAudio.byteLimit + 1))
        XCTAssertTrue(WaveStartupAudio.permitsExport(quality: "auto"))
        XCTAssertFalse(WaveStartupAudio.permitsExport(quality: "economy"))
        XCTAssertFalse(WaveStartupAudio.permitsExport(quality: "high"))
    }

    func testPreparedWaveNeverRepeatsCurrentOrPreviousStarter() {
        let tracks = ["current", "previous", "hidden", "next", "next", "later"].map {
            Track(id: $0, title: $0, artist: "Artist")
        }
        let selected = WavePreparationPolicy.candidates(tracks, current: "current",
            previousStarter: "previous", hidden: ["hidden"], blockedArtists: [])
        XCTAssertEqual(selected.map(\.id), ["next", "later"])
        let excluded = WavePreparationPolicy.exclusions(recent: (0..<250).map { "old-\($0)" },
            queued: ["queued"], hidden: ["hidden"], starters: ["previous"], current: "current")
        XCTAssertEqual(excluded.count, 200)
        XCTAssertEqual(Array(excluded.prefix(3)), ["current", "previous", "queued"])
    }

    private let origin = URL(string: "https://music.nightwell.fun/")!
    private func track(_ id: String) -> Track {
        Track(id: id, title: id, artist: "Artist")
    }

    func testEnqueueKeepsCurrentAudioItemSourceAndPlaybackModes() throws {
        let player = NativePlayer.shared
        defer { player.stop() }
        player.prepare(["id": "A", "queue": ["A", "B", "C"].map { track($0).dictionary },
                        "account": "device", "wave": true], origin: origin, cookies: [])
        player.modes(repeatMode: 2, shuffle: true)
        let item = player.player.currentItem
        let before = player.snapshot()
        XCTAssertTrue(player.enqueue(track("X").dictionary))
        XCTAssertTrue(player.enqueue(track("Y").dictionary))
        XCTAssertTrue(player.enqueue(track("Z").dictionary, next: true))
        let after = player.snapshot()
        XCTAssertEqual(after["queueIds"] as? [String], ["A", "Z", "X", "Y", "B", "C"])
        XCTAssertEqual(after["queuedIds"] as? [String], ["Z", "X", "Y"])
        XCTAssertEqual(after["id"] as? String, "A")
        XCTAssertTrue(player.player.currentItem === item, "Enqueue must not replace the decoder item")
        XCTAssertEqual(after["position"] as? Double, before["position"] as? Double)
        XCTAssertEqual(after["playing"] as? Bool, before["playing"] as? Bool)
        XCTAssertEqual(after["repeat"] as? Int, 2)
        XCTAssertEqual(after["shuffle"] as? Bool, true)
        XCTAssertEqual(after["wave"] as? Bool, true)
    }

    func testExistingAndCurrentTracksCannotDuplicateQueueIDs() {
        let player = NativePlayer.shared
        defer { player.stop() }
        player.prepare(["id": "A", "queue": ["past", "A", "B", "C"].map { track($0).dictionary }],
                       origin: origin, cookies: [])
        let item = player.player.currentItem
        XCTAssertTrue(player.enqueue(track("past").dictionary))
        XCTAssertTrue(player.enqueue(track("C").dictionary, next: true))
        XCTAssertFalse(player.enqueue(track("A").dictionary))
        XCTAssertEqual(player.snapshot()["queueIds"] as? [String], ["A", "C", "past", "B"])
        XCTAssertTrue(player.player.currentItem === item)
    }

    func testManualQueuePrioritySurvivesPlaybackMemoryAndRestore() throws {
        let player = NativePlayer.shared
        defer { player.stop() }
        let original = ["A", "X", "B"].map { track($0) }
        let memory = PlaybackMemory(id: "A", tracks: original, position: 15,
            repeatMode: 1, shuffle: true, wave: true, queuedIDs: ["X"])
        let restored = try JSONDecoder().decode(PlaybackMemory.self,
            from: JSONEncoder().encode(memory))
        player.prepare(["id": restored.id, "queue": restored.tracks.map(\.dictionary),
                        "queued_ids": restored.queuedIDs ?? [], "wave": restored.wave],
                       origin: origin, cookies: [])
        XCTAssertTrue(player.enqueue(track("Y").dictionary))
        XCTAssertEqual(player.snapshot()["queueIds"] as? [String], ["A", "X", "Y", "B"])
        // Existing saved sessions lack queuedIDs and must remain readable.
        var legacy = try XCTUnwrap(JSONSerialization.jsonObject(with: JSONEncoder().encode(memory)) as? [String: Any])
        legacy.removeValue(forKey: "queuedIDs")
        let old = try JSONDecoder().decode(PlaybackMemory.self,
            from: JSONSerialization.data(withJSONObject: legacy))
        XCTAssertNil(old.queuedIDs)
    }
}
