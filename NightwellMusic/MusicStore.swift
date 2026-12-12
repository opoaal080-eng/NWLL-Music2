import Foundation
#if NW_RUST_CORE
import NightwellCore
#endif
import SwiftUI
import AVFoundation
import Combine
import Network

// Download byte progress is separate from the app-wide MusicStore.
@MainActor final class DownloadProgressPresentation: ObservableObject {
    @Published var fractions: [String: Double] = [:]
}

@MainActor final class TrackStatus: ObservableObject {
    @Published var id = ""
    @Published var playing = false
}
// Metadata-only observers do not need to rebuild when the playhead advances.
@MainActor final class PlaybackPresentation: ObservableObject {
    @Published private var revision = 0
    func invalidate() { revision &+= 1 }
}
@MainActor final class PlaybackClock: ObservableObject {
    let status = TrackStatus()
    let presentation = PlaybackPresentation()
    // Queue/deck doesn't depend on duration, playhead, buffering or preview.
    let queuePresentation = PlaybackPresentation()
    private var queueRevision = -1
    private var queueIndexByID: [String: Int] = [:]
    private var presentationUpdateDepth = 0
    private var presentationChanged = false
    var onTick: (([String: Any]) -> Void)?
    @Published var position = 0.0
    @Published var duration = 1.0 {
        didSet { if duration != oldValue { invalidatePresentation() } }
    }
    // Visual metadata may lead the actual playhead while the next asset loads.
    @Published var displayID = "" {
        didSet { if displayID != oldValue { invalidatePresentation() } }
    }
    @Published var displayPosition = 0.0
    @Published var displayDuration = 1.0 {
        didSet { if displayDuration != oldValue { invalidatePresentation() } }
    }
    @Published var playing = false {
        didSet { if playing != oldValue { invalidatePresentation() } }
    }
    @Published var preparing = false {
        didSet { if preparing != oldValue { invalidatePresentation() } }
    }
    private(set) var repeatMode = 0 {
        didSet { if repeatMode != oldValue { invalidatePresentation() } }
    }
    private(set) var smartRepeatCount = 0 {
        didSet { if smartRepeatCount != oldValue { invalidatePresentation() } }
    }
    @Published var bufferFraction = 0.0
    @Published var id = "" {
        didSet { if id != oldValue { invalidatePresentation() } }
    }
    private(set) var queueMetadataRevision = 0
    @Published var queue: [Track] = [] {
        didSet {
            queueMetadataRevision &+= 1
            queueIndexByID.removeAll(keepingCapacity: true)
            queueIndexByID.reserveCapacity(queue.count)
            for (index, track) in queue.enumerated() where queueIndexByID[track.id] == nil {
                queueIndexByID[track.id] = index
            }
            if queue != oldValue { invalidatePresentation() }
        }
    }
    @Published var offlineQueueActive = false {
        didSet { if offlineQueueActive != oldValue { invalidatePresentation() } }
    }
    @Published var failure = "" {
        didSet { if failure != oldValue { invalidatePresentation() } }
    }
    init(observesPlayer: Bool = true) {
        guard observesPlayer else { return }
        NativePlayer.shared.onChange = { [weak self] in self?.sync() }
        sync()
    }
    private func invalidatePresentation() {
        if presentationUpdateDepth > 0 { presentationChanged = true }
        else { presentation.invalidate() }
    }
    #if DEBUG
    var preview = false
    #endif
    func sync() {
        #if DEBUG
        if preview { return }
        #endif
        let value = NativePlayer.shared.snapshot(includeQueue: false,
            includeDiagnostics: false, includeQueuedIDs: false)
        let revision = value["queueRevision"] as? Int ?? 0
        var nextQueue: [Track]?
        if revision != queueRevision {
            nextQueue = NativePlayer.shared.presentationQueue()
        }
        applySnapshot(value, queueTracks: nextQueue)
    }
    func applySnapshot(_ value: [String: Any], queueTracks: [Track]? = nil) {
        let oldID = id, oldRevision = queueRevision, oldOffline = offlineQueueActive
        presentationUpdateDepth += 1
        // Streaming manifests occasionally expose NaN or infinite lengths.
        // Never pass those into a SwiftUI ClosedRange or an audio frame seek.
        let nextID = value["id"] as? String ?? ""
        let rawDuration = value["duration"] as? Double ?? 0
        if rawDuration.isFinite && rawDuration > 0.5 {
            let updated = max(1, min(rawDuration, 604800))
            if abs(duration - updated) > 0.01 { duration = updated }
        } else if nextID != id {
            // Keep the known duration for the same song during buffering.
            if duration != 1 { duration = 1 }
        }
        let rawPosition = value["position"] as? Double ?? 0
        let newPosition = rawPosition.isFinite
            ? min(duration, max(0, rawPosition))
            : (nextID == id ? position : 0)
        if abs(position - newPosition) > 0.04 || nextID != id { position = newPosition }
        let next = value["playing"] as? Bool ?? false
        if playing != next { playing = next; status.playing = next }
        if id != nextID { id = nextID; status.id = nextID }
        let nextDisplayID = value["displayID"] as? String ?? nextID
        let displayChanged = displayID != nextDisplayID
        if displayChanged { displayID = nextDisplayID }
        let rawDisplayDuration = value["displayDuration"] as? Double ?? duration
        let nextDisplayDuration = rawDisplayDuration.isFinite && rawDisplayDuration > 0.5
            ? max(1, min(rawDisplayDuration, 604800)) : duration
        if displayChanged || abs(displayDuration - nextDisplayDuration) > 0.15 { displayDuration = nextDisplayDuration }
        let rawDisplayPosition = value["displayPosition"] as? Double ?? position
        let nextDisplayPosition = rawDisplayPosition.isFinite
            ? min(displayDuration, max(0, rawDisplayPosition)) : 0
        if abs(displayPosition - nextDisplayPosition) > 0.04 || displayChanged { displayPosition = nextDisplayPosition }
        let nextRepeat = value["repeat"] as? Int ?? 0
        let nextSmartRepeat = value["smartRepeatCount"] as? Int ?? 0
        if repeatMode != nextRepeat { repeatMode = nextRepeat }
        if smartRepeatCount != nextSmartRepeat { smartRepeatCount = nextSmartRepeat }
        let nextPreparing = value["preparing"] as? Bool ?? false
        let rawBuffered = value["bufferFraction"] as? Double ?? 0
        let nextBuffered = rawBuffered.isFinite ? min(1, max(0, rawBuffered)) : 0
        if preparing != nextPreparing { preparing = nextPreparing }
        if abs(bufferFraction - nextBuffered) > 0.002 { bufferFraction = nextBuffered }
        let offlineSelection = value["offlineQueueActive"] as? Bool ?? false
        if offlineQueueActive != offlineSelection { offlineQueueActive = offlineSelection }
        let nextFailure = value["error"] as? String ?? ""
        if failure != nextFailure { failure = nextFailure }
        let revision = value["queueRevision"] as? Int ?? 0
        if revision != queueRevision {
            queueRevision = revision
            invalidatePresentation()
        }
        if let queueTracks, queueTracks != queue { queue = queueTracks }
        presentationUpdateDepth -= 1
        if presentationUpdateDepth == 0 && presentationChanged {
            presentationChanged = false
            presentation.invalidate()
        }
        if id != oldID || queueRevision != oldRevision || offlineQueueActive != oldOffline {
            queuePresentation.invalidate()
        }
        onTick?(value)
    }
    var currentIndex: Int? { queueIndexByID[id] }
    var displayIndex: Int? { queueIndexByID[displayID.isEmpty ? id : displayID] ?? currentIndex }
    var current: Track? { currentIndex.map { queue[$0] } }
    var displayCurrent: Track? {
        displayIndex.map { queue[$0] }
    }
    func toggle() { playing ? NativePlayer.shared.pause() : NativePlayer.shared.play() }
}

private struct LivePlaybackState: Decodable {
    let revision: Int
    let device_id: String
    let track_id: String
    let queue: [String]
    let position: Double
    let playing: Bool
    let repeatMode: Int
    let shuffle: Bool
    let wave: Bool
    let holiday_wave: Bool?
    enum CodingKeys: String, CodingKey {
        case revision, device_id, track_id, queue, position, playing, shuffle, wave, holiday_wave
        case repeatMode = "repeat"
    }
}
private struct LivePlaybackQueue: Decodable { let tracks: [Track] }
private struct AudioQualityCapabilities: Decodable {
    struct Option: Decodable { let id: String }
    let options: [Option]
}
private struct AudioQualityDecision: Decodable {
    let requested_quality: String
    let selected_quality: String
    let actual_kbps: Int?
    let fallback: Bool
    let message: String?
    let source: String?
}

struct NightwellAccountDevice: Identifiable, Decodable {
    let id: String
    let name: String
    let platform: String
    let created_at: Double
    let last_seen: Double
    let current: Bool
    let blocked: Bool
}

struct NightwellAccountDevicesResponse: Decodable {
    let limit: Int
    let count: Int
    let devices: [NightwellAccountDevice]
}

@MainActor final class MusicStore: ObservableObject {
    enum Screen: String, CaseIterable { case home = "Главная", search = "Поиск", library = "Медиатека", likes = "Избранное", playlists = "Плейлисты", offline = "Офлайн" }
    @Published var screen: Screen = .home
    @Published var catalog: [Track] = [] { didSet { favoriteDataRevision &+= 1 } }
    @Published var results: [Track] = [] { didSet { favoriteDataRevision &+= 1 } }
    @Published var artistResults: [ArtistDirectoryItem] = []
    @Published var searchArtistSuggestions: [ArtistDirectoryItem] = []
    @Published var offline: [Track] = [] {
        didSet {
            downloadedByID = Dictionary(offline.map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
            downloadedTrackIDs = Set(downloadedByID.keys)
            offlineRevision &+= 1; favoriteDataRevision &+= 1
        }
    }
    private var downloadedTrackIDs = Set<String>()
    private var downloadedByID: [String: Track] = [:]
    private var offlineRevision = 0
    private var lastConnectivityRevision = -1
    private var lastConnectivityOnline: Bool?
    private var offlineRefreshTask: Task<Void, Never>?
    private var offlineRefreshPending = false
    private var downloadRefreshTask: Task<Void, Never>?
    @Published private(set) var damagedOffline: [Track] = []
    @Published var playlists: [Playlist] = []
    @Published private(set) var playlistReplacementRevision = 0
    @Published var likes: Set<String> = [] { didSet { favoriteDataRevision &+= 1 } }
    @Published private(set) var favoriteOrder: [String] = [] { didSet { favoriteDataRevision &+= 1 } }
    @Published private(set) var favoriteTrackDetails: [Track] = [] { didSet { favoriteDataRevision &+= 1 } }
    @Published var account: Account?
    @Published private(set) var accountDevices: [NightwellAccountDevice] = []
    @Published private(set) var accountDeviceLimit = 2
    @Published var accountDeviceNotice = ""
    @Published private(set) var accountDeviceSupported = false

    @Published private(set) var deviceLimitReached = false
    @Published private(set) var deviceAccessChecking = false
    @Published private(set) var deviceLimitMessage = ""
    private var deviceRegistrationRevision = UUID()

    private func clearDeviceLimit() {
        deviceLimitReached = false
        deviceLimitMessage = ""
    }

    private func markDeviceLimit(_ failure: Error) {
        let changed = !deviceLimitReached
        deviceLimitReached = true
        deviceLimitMessage = failure.localizedDescription
        if changed {
            libraryRefresh.cancel()
            cancelWavePreparation()
            searchTask?.cancel()
            artistSearchTask?.cancel()
            searchGeneration = UUID()
            preloadTask?.cancel()
            preloadTask = nil
            stopLiveSync()
            // Keep downloaded music available, but don't continue an online queue.
            if clock.current?._offline != true {
                NativePlayer.shared.stop()
            }
            lastConnectivityOnline = nil
            syncPlaybackConnectivity()
        }
    }

    private func handleDeviceLimit(_ failure: Error) {
        if let response = failure as? RequestRetry.HTTPFailure, response.deviceLimit {
            markDeviceLimit(response)
        }
    }

    func registerAccountDevice() async {
        guard let user = account else { clearDeviceLimit(); return }
        let generation = sessionGeneration, server = origin, client = api
        let revision = UUID()
        deviceRegistrationRevision = revision
        deviceAccessChecking = true
        defer { if deviceRegistrationRevision == revision { deviceAccessChecking = false } }
        do {
            try await client.bindDevice(account: user.id)
            guard sessionGeneration == generation, account?.id == user.id,
                  origin == server, deviceRegistrationRevision == revision, !Task.isCancelled else { return }
            clearDeviceLimit()
            accountDeviceSupported = true
            accountDeviceNotice = ""
            await refreshAccountDevices()
        } catch {
            guard sessionGeneration == generation, account?.id == user.id,
                  origin == server, deviceRegistrationRevision == revision, !Task.isCancelled else { return }
            accountDeviceNotice = error.localizedDescription
            if let response = error as? RequestRetry.HTTPFailure,
               response.deviceLimit || response.status == 409 {
                markDeviceLimit(response)
                await refreshAccountDevices()
            }
        }
    }

    func recheckDeviceAccess() async {
        guard !deviceAccessChecking, account != nil else { return }
        await registerAccountDevice()
        guard !deviceLimitReached else { return }
        markServerReachable()
        startLiveSync()
        prepareNextWaveIfNeeded()
        await refresh()
    }

    func refreshAccountDevices() async {
        guard let owner = account?.id else { accountDevices = []; accountDeviceSupported = false; return }
        let client = api, generation = sessionGeneration
        do {
            let result: NightwellAccountDevicesResponse = try await client.request("/api/devices", timeout: 10)
            guard generation == sessionGeneration, account?.id == owner else { return }
            accountDevices = result.devices
            accountDeviceLimit = result.limit
            accountDeviceSupported = true
            if !deviceLimitReached { accountDeviceNotice = "" }
        } catch {
            guard generation == sessionGeneration, account?.id == owner else { return }
            accountDeviceSupported = false
            accountDeviceNotice = error.localizedDescription
        }
    }

    func removeAccountDevice(_ id: String) async {
        guard let owner = account?.id, !id.isEmpty else { return }
        let generation = sessionGeneration
        do {
            let _: OK = try await api.request("/api/devices/" + id, method: "DELETE", timeout: 10)
            guard generation == sessionGeneration, account?.id == owner else { return }
            if id != NightwellClientDevice.id {
                await recheckDeviceAccess()
            } else {
                await refreshAccountDevices()
            }
        } catch {
            accountDeviceNotice = error.localizedDescription
        }
    }

    @Published var profileNickname = ""
    @Published var profileAvatar: UIImage?
    @Published var profileLoadError: String?
    @Published var profileLoading = false
    // Profile loads originate at startup, connectivity restoration and sheet
    // presentation. Coalesce them to avoid hitting the same API repeatedly.
    var profileLastRequestAt = Date.distantPast
    var profileLastRequestScope = ""
    var profileRequestToken: UUID?
    @Published var query = ""
    @Published var searchMessage = ""
    @Published var audioQualityNotice = ""
    @Published private(set) var queueNotice = ""
    @Published var error: String?
    @Published var loading = false
    @Published private(set) var connectionStatus = "Загрузка…"
    @Published var downloadMessage = ""
    @Published var downloading = false
    let downloadProgressPresentation = DownloadProgressPresentation()
    var downloadFractions: [String: Double] {
        get { downloadProgressPresentation.fractions }
        set { if downloadProgressPresentation.fractions != newValue { downloadProgressPresentation.fractions = newValue } }
    }
    @Published private(set) var pendingDownloadKeys = Set<String>()
    @Published private(set) var completedDownloadKeys = Set<String>()
    @Published var authPresented = false
    @Published var emailChallenge: EmailChallenge?
    @Published var likeFlash = 0
    private(set) var api: MusicAPI
    private(set) var origin: URL
    private var searchTask: Task<Void, Never>?
    private var searchDebounceTask: Task<Void, Never>?
    private var artistSearchTask: Task<Void, Never>?
    private var searchArtistSuggestionTask: Task<Void, Never>?
    private var searchIndexMergeTask: Task<Void, Never>?
    private var searchIndexRefreshPending = false
    private enum SearchPreview {
        case local([Track]), fast(TrackResult?), primary(TrackResult?), visibility(Bool)
    }
    private var qualityNoticeTask: Task<Void, Never>?
    private var queueNoticeTask: Task<Void, Never>?
    private var artistSearchCache: [String: [ArtistDirectoryItem]] = [:]
    private var searchGeneration = UUID()
    private var searchCache: [String: [Track]] = [:]
    private var searchCompletedAt: [String: TimeInterval] = [:]
    private var artistSearchCompletedAt: [String: TimeInterval] = [:]
    private var playlistVerifiedAt: [String: TimeInterval] = [:]
    private var indexedPlaylistTracks: [Track] = [] { didSet { favoriteDataRevision &+= 1 } }
    private var indexedPlaylistIDs: Set<String> = []
    private var librarySearchIndexScope = ""
    private var librarySearchIndexTask: Task<Void, Never>?
    @Published private(set) var hasRemotePlayback = false
    private var remotePlaybackState: LivePlaybackState?
    private lazy var liveDeviceID: String = {
        if let current = UserDefaults.standard.string(forKey: "nw-live-sync-device"),
           current.range(of: "^[A-Za-z0-9_-]{8,100}$", options: .regularExpression) != nil {
            return current
        }
        let device = "ios_" + UUID().uuidString.replacingOccurrences(of: "-", with: "")
        UserDefaults.standard.set(device, forKey: "nw-live-sync-device")
        return device
    }()
    #if NW_RUST_CORE
    private let liveCore = RustLiveState()
    private var liveRevision: Int {
        get { Int(nw_live_revision(liveCore.handle)) }
        set { nw_live_set_revision(liveCore.handle, Int64(newValue)) }
    }
    private var liveIsOwner: Bool {
        get { nw_live_flag(liveCore.handle, 0) }
        set { nw_live_set_flag(liveCore.handle, 0, newValue) }
    }
    private var liveBusy: Bool {
        get { nw_live_flag(liveCore.handle, 1) }
        set { nw_live_set_flag(liveCore.handle, 1, newValue) }
    }
    private var liveLastWrite: Date {
        get { Date(timeIntervalSince1970: nw_live_last_write(liveCore.handle)) }
        set { nw_live_set_last_write(liveCore.handle, newValue.timeIntervalSince1970) }
    }
    #else
    private var liveRevision = 0
    private var liveIsOwner = false
    private var liveBusy = false
    private var liveLastWrite = Date.distantPast
    #endif
    private var liveLoop: Task<Void, Never>?
    private func stopLiveSync() {
        liveLoop?.cancel(); liveLoop = nil
        liveBusy = false; liveIsOwner = false; liveRevision = 0
        remotePlaybackState = nil; hasRemotePlayback = false
    }
    private func startLiveSync() {
        guard !deviceLimitReached else { return }
        stopLiveSync()
        guard account != nil else { return }
        let expected = account?.id
        liveLoop = Task { [weak self] in
            guard let self else { return }
            while !Task.isCancelled, self.account?.id == expected {
                if self.hasNetworkPath {
                    await self.pollLiveSync()
                    #if NW_RUST_CORE
                    let shouldPublish = nw_live_should_publish(self.liveCore.handle, self.applicationIsActive,
                        Date().timeIntervalSince1970)
                    #else
                    let shouldPublish = self.liveIsOwner && self.applicationIsActive &&
                        Date().timeIntervalSince(self.liveLastWrite) > 5
                    #endif
                    if shouldPublish {
                        await self.publishLiveSync(takeover: false)
                    }
                }
                do { try await Task.sleep(nanoseconds: 5_000_000_000) }
                catch { return }
            }
        }
    }
    private func pollLiveSync() async {
        guard !liveBusy, let owner = account?.id, hasNetworkPath else { return }
        liveBusy = true; defer { liveBusy = false }
        do {
            let remote: LivePlaybackState = try await api.request("/api/playback/state", timeout: 8)
            guard account?.id == owner else { return }
            let mine = remote.device_id == liveDeviceID
            #if NW_RUST_CORE
            let flags = nw_live_accept(liveCore.handle, Int64(remote.revision), mine, !remote.track_id.isEmpty, clock.playing)
            if flags & 1 != 0 { NativePlayer.shared.pause() }
            let showRemote = flags & 2 != 0
            #else
            liveRevision = remote.revision
            if liveIsOwner && !mine && clock.playing { NativePlayer.shared.pause() }
            liveIsOwner = mine
            let showRemote = !mine && !remote.track_id.isEmpty
            #endif
            if !showRemote {
                remotePlaybackState = nil
                if hasRemotePlayback { hasRemotePlayback = false }
            } else {
                remotePlaybackState = remote
                if !hasRemotePlayback { hasRemotePlayback = true }
            }
        } catch { /* Offline mode must keep local playback unchanged. */ }
    }
    private func publishLiveSync(takeover: Bool) async {
        guard !liveBusy, let owner = account?.id, hasNetworkPath,
              takeover || liveIsOwner else { return }
        let state = NativePlayer.shared.snapshot(includeQueue: true)
        guard let trackID = state["id"] as? String, !trackID.isEmpty,
              let all = state["queueTracks"] as? [[String: Any]] else { return }
        let ids = Array(all.compactMap { raw -> String? in
            guard raw["_offline"] as? Bool != true else { return nil }
            return raw["id"] as? String
        }.prefix(950))
        guard ids.contains(trackID) else { return }
        liveBusy = true; defer { liveBusy = false }
        do {
            if takeover {
                let current: LivePlaybackState = try await api.request("/api/playback/state", timeout: 8)
                guard account?.id == owner else { return }
                liveRevision = current.revision
            }
            let rawPosition = state["position"] as? Double ?? 0
            #if NW_RUST_CORE
            let safePosition = nw_live_position(rawPosition)
            #else
            let safePosition = rawPosition.isFinite ? max(0, min(86400, rawPosition)) : 0
            #endif
            let body: [String: Any] = [
                "device_id": liveDeviceID, "revision": liveRevision, "takeover": takeover,
                "track_id": trackID, "queue": ids,
                "position": safePosition,
                "playing": state["playing"] as? Bool ?? false,
                "repeat": state["repeat"] as? Int ?? 0,
                "shuffle": state["shuffle"] as? Bool ?? false,
                "wave": state["wave"] as? Bool ?? false,
                "holiday_wave": state["holidayWave"] as? Bool ?? false
            ]
            struct Result: Decodable { let revision: Int }
            let answer: Result = try await api.request("/api/playback/state", method: "PUT", body: body, timeout: 9)
            guard account?.id == owner else { return }
            liveRevision = answer.revision; liveIsOwner = true; remotePlaybackState = nil
            hasRemotePlayback = false; liveLastWrite = Date()
        } catch {
            liveIsOwner = false
        }
    }
    func continuePlaybackHere() async {
        guard !liveBusy, let owner = account?.id, hasNetworkPath else { return }
        liveBusy = true
        do {
            let remote: LivePlaybackState = try await api.request("/api/playback/state", timeout: 8)
            guard account?.id == owner, !remote.track_id.isEmpty,
                  remote.device_id != liveDeviceID else { liveBusy = false; return }
            let list: LivePlaybackQueue = try await api.request("/api/playback/queue", timeout: 10)
            guard account?.id == owner,
                  list.tracks.contains(where: { $0.id == remote.track_id }) else {
                liveBusy = false; error = "Трек больше недоступен на сервере."; return
            }
            let seasonal = remote.holiday_wave ?? (remote.wave && !list.tracks.isEmpty && list.tracks.allSatisfy(HolidayWave.matches))
            let body: [String: Any] = [
                "device_id": liveDeviceID, "revision": remote.revision, "takeover": true,
                "track_id": remote.track_id, "queue": remote.queue,
                "position": remote.position, "playing": remote.playing,
                "repeat": remote.repeatMode, "shuffle": remote.shuffle, "wave": remote.wave, "holiday_wave": seasonal
            ]
            struct Result: Decodable { let revision: Int }
            let accepted: Result = try await api.request("/api/playback/state", method: "PUT", body: body, timeout: 9)
            guard account?.id == owner else { liveBusy = false; return }
            liveRevision = accepted.revision; liveIsOwner = true
            remotePlaybackState = nil; hasRemotePlayback = false; liveLastWrite = Date()
            NativePlayer.shared.prepare([
                "id": remote.track_id, "queue": list.tracks.map(\.dictionary),
                "account": owner, "position": remote.position * 1000,
                "wave": remote.wave, "holiday_wave": seasonal, "wave_preferences": WaveSettings.read(origin, owner).dictionary
            ], origin: origin, cookies: HTTPCookieStorage.shared.cookies(for: origin) ?? [])
            NativePlayer.shared.modes(repeatMode: remote.repeatMode, shuffle: remote.shuffle)
            if remote.playing { NativePlayer.shared.play() }
            liveBusy = false
        } catch {
            liveBusy = false
            self.error = "Не удалось перенести воспроизведение: " + error.localizedDescription
        }
    }
    private var starting = false
    private let libraryRefresh = LibraryRefreshCoordinator()
    private var sessionGeneration = UUID()
    private var preloadTask: Task<Void, Never>?
    private var lastPreloadIDs: [String] = []
    private var lastPreloadAt = Date.distantPast
    let clock = PlaybackClock()
    let lyrics = NativeLyrics()
    private var lastSaved = Date.distantPast
    private var lastFullSave = Date.distantPast
    private var lastFullSaveRevision = -1
    private var lastFullSaveScope = ""
    private var lastFullSaveID = ""
    private var listeningID = ""
    private var listeningArtist = "", listeningSession = "", listeningSeconds = 0.0
    private var lastTick = ProcessInfo.processInfo.systemUptime, lastReport = Date.distantPast
    private var listeningOwner: String?
    private var listeningOrigin: URL?
    private var acknowledgedListeningSession = ""
    private var lastSubmittedListeningSeconds = 0.0
    private var previousWave = false
    private var previousPlaying = false
    private var listeningDuration = 0.0, listeningPosition = 0.0
    private var mixRecentIDs: [String] = []
    private var mixRecentKey: String {
        "nw-recent-recommendations|" + origin.absoluteString + "|" + (account?.id ?? "device")
    }
    private func restoreRecent() {
        mixRecentIDs = Array((UserDefaults.standard.stringArray(forKey: mixRecentKey) ?? []).suffix(120))
    }
    private struct CatalogSyncEntry: Decodable {
        let id: String
        let revision: Int
        let lyrics_revision: Int
        let track: Track?
    }
    private struct CatalogSyncPage: Decodable {
        let revision: Int
        let cursor: Int
        let has_more: Bool
        let reset: Bool
        let alias_revision: Int
        let changes: [CatalogSyncEntry]
        let hidden_search: [String]
        let hidden_recommendations: [String]
    }
    private struct CatalogSyncState: Codable {
        var cursor = 0
        var aliasRevision = 0
        var tracks: [String:Track] = [:]
    }
    private var catalogSyncScope = ""
    private var catalogSyncState = CatalogSyncState()
    private var catalogSyncTask: Task<Void,Never>?
    private var catalogSyncTaskScope = ""
    private func catalogSyncSnapshot() -> CatalogSyncState {
        let scope = catalogVisibilityScope
        if catalogSyncScope != scope {
            catalogSyncScope = scope
            catalogSyncState = LocalFirstCache.shared.read("catalog-sync|" + scope)
                .flatMap { try? JSONDecoder().decode(CatalogSyncState.self,from:$0) } ?? CatalogSyncState()
        }
        return catalogSyncState
    }
    private var attributionIndex = ArtistAttribution.ReferenceIndex()
    private var attributionScope = ""
    private var attributionRevision = 0
    private var attributionMemo: [String: (input: Track, output: Track)] = [:]
    private var attributionRestoreTask: Task<Void,Never>?
    private var attributionBuildTicket = UUID()
    private struct AttributionBatch: Sendable {
        let index: ArtistAttribution.ReferenceIndex
        let lists: [[Track]]
    }

    // Keep expensive Unicode matching and index construction off MainActor.
    nonisolated private static func prepareAttribution(_ lists: [[Track]], updates: [String:Track]) -> AttributionBatch? {
        guard !Task.isCancelled, let first = lists.first else { return nil }
        var merged: [[Track]] = []
        for list in lists {
            var values: [Track] = []
            values.reserveCapacity(list.count)
            for (offset, track) in list.enumerated() {
                if offset.isMultiple(of:64), Task.isCancelled { return nil }
                values.append(updates[track.id].map { track.catalogUpdated($0) } ?? track)
            }
            merged.append(values)
        }
        var references: [ArtistAttribution.Reference] = []
        references.reserveCapacity(first.count + updates.count)
        for (offset, track) in (merged[0] + Array(updates.values)).enumerated() {
            if offset.isMultiple(of:64), Task.isCancelled { return nil }
            if let ref = track.attributionReference { references.append(ref) }
        }
        let index = ArtistAttribution.ReferenceIndex(references)
        guard !Task.isCancelled else { return nil }
        var memo: [String:(Track,Track)] = [:]
        var corrected: [[Track]] = []
        for list in merged {
            var values: [Track] = []
            values.reserveCapacity(list.count)
            for (offset, track) in list.enumerated() {
                if offset.isMultiple(of:64), Task.isCancelled { return nil }
                if let cached = memo[track.id], cached.0 == track {
                    values.append(cached.1)
                } else {
                    let output = track.reconciled(using:index)
                    if memo.count < 12000 { memo[track.id] = (track,output) }
                    values.append(output)
                }
            }
            corrected.append(values)
        }
        return AttributionBatch(index:index,lists:corrected)
    }

    private func installAttribution(_ index: ArtistAttribution.ReferenceIndex, scope: String) {
        attributionIndex = index
        attributionRevision &+= 1
        attributionMemo.removeAll(keepingCapacity:true)
        attributionScope = scope
        NativePlayer.shared.setAttributionIndex(index,origin:origin,account:account?.id ?? "")
    }

    private func rebuildAttributionIndex(_ tracks: [Track], expectedCatalog: [Track]? = nil) async -> [Track]? {
        let scope = catalogVisibilityScope, generation = sessionGeneration
        let ticket = UUID()
        attributionBuildTicket = ticket
        while !Task.isCancelled {
            guard generation == sessionGeneration, scope == catalogVisibilityScope,
                  attributionBuildTicket == ticket,
                  expectedCatalog.map({ $0 == catalog }) ?? true else { return nil }
            let updates = catalogSyncSnapshot().tracks, revision = attributionRevision
            let worker = Task.detached(priority:.utility) { Self.prepareAttribution([tracks],updates:updates) }
            let batch = await withTaskCancellationHandler(operation:{ await worker.value },onCancel:{ worker.cancel() })
            guard !Task.isCancelled, generation == sessionGeneration, scope == catalogVisibilityScope,
                  attributionBuildTicket == ticket,
                  expectedCatalog.map({ $0 == catalog }) ?? true, let batch else { return nil }
            if revision != attributionRevision { continue }
            installAttribution(batch.index,scope:scope)
            return batch.lists.first
        }
        return nil
    }
    private func catalogUpdated(_ tracks:[Track]) -> [Track] {
        let updates = catalogSyncSnapshot().tracks
        let merged = updates.isEmpty ? tracks : tracks.map { track in updates[track.id].map { track.catalogUpdated($0) } ?? track }
        guard attributionScope == catalogVisibilityScope else { return merged }
        return reconcileMetadata(merged)
    }
    private func catalogUpdatedOffMain(_ tracks: [Track]) async -> [Track] {
        guard tracks.count > 160 else { return catalogUpdated(tracks) }
        let scope = catalogVisibilityScope
        let generation = sessionGeneration
        let revision = attributionRevision
        let updates = catalogSyncSnapshot().tracks
        let index = attributionScope == scope ? attributionIndex : nil
        let work = Task.detached(priority: .userInitiated) { () -> [Track] in
            var result: [Track] = []
            result.reserveCapacity(tracks.count)
            for (offset, track) in tracks.enumerated() {
                if offset.isMultiple(of: 128), Task.isCancelled { return [] }
                let fresh = updates[track.id].map { track.catalogUpdated($0) } ?? track
                result.append(index.map { fresh.reconciled(using: $0) } ?? fresh)
            }
            return result
        }
        let result = await withTaskCancellationHandler(operation: { await work.value }, onCancel: { work.cancel() })
        guard !Task.isCancelled, sessionGeneration == generation, catalogVisibilityScope == scope else { return [] }
        // A catalog edit during the worker invalidates the old evidence.
        if attributionRevision != revision {
            guard !Task.isCancelled else { return [] }
            return await catalogUpdatedOffMain(tracks)
        }
        return result
    }

    private func reconcileMetadata(_ tracks: [Track]) -> [Track] {
        tracks.map { track in
            if let cached = attributionMemo[track.id], cached.input == track { return cached.output }
            let output = track.reconciled(using: attributionIndex)
            if attributionMemo.count >= 12000 { attributionMemo.removeAll(keepingCapacity: true) }
            attributionMemo[track.id] = (track, output)
            return output
        }
    }
    private func applyCatalogUpdates(_ updates:[String:Track], snapshot:CatalogSyncState,
                                     scope:String,generation:UUID) async -> Bool {
        guard !Task.isCancelled,sessionGeneration == generation,catalogVisibilityScope == scope else { return false }
        if updates.isEmpty && snapshot.tracks == catalogSyncState.tracks && snapshot.aliasRevision == catalogSyncState.aliasRevision {
            catalogSyncState = snapshot
            return true
        }
        // Never overwrite a collection changed while the worker was running.
        // Leave the cursor untouched if the library is busy; the next probe retries.
        for _ in 0..<3 {
            guard !Task.isCancelled,sessionGeneration == generation,catalogVisibilityScope == scope else { return false }
            let before = [catalog,results,favoriteTrackDetails,offline,indexedPlaylistTracks,lastWave]
            let revision = attributionRevision
            let dataRevision = favoriteDataRevision
            let worker = Task.detached(priority:.utility) { Self.prepareAttribution(before,updates:snapshot.tracks) }
            let batch = await withTaskCancellationHandler(operation:{ await worker.value },onCancel:{ worker.cancel() })
            guard !Task.isCancelled,sessionGeneration == generation,catalogVisibilityScope == scope,
                  let batch else { return false }
            guard revision == attributionRevision, dataRevision == favoriteDataRevision,
                  indexedPlaylistTracks == before[4], lastWave == before[5] else { continue }
            catalogSyncState = snapshot
            installAttribution(batch.index,scope:scope)
            let lists = batch.lists
            if lists[0] != catalog { catalog = lists[0] }
            if lists[1] != results { results = lists[1] }
            if lists[2] != favoriteTrackDetails { favoriteTrackDetails = lists[2]; persistFavoriteTrackDetails() }
            if lists[3] != offline { offline = lists[3] }
            if lists[4] != indexedPlaylistTracks { indexedPlaylistTracks = lists[4] }
            if lists[5] != lastWave { lastWave = lists[5] }
            NativePlayer.shared.applyCatalogMetadata(updates)
            saveSessionSnapshot()
            return true
        }
        return false
    }
    private func syncPublishedCatalog(_ revision:Int?) {
        guard let revision, revision >= 0, account != nil, hasNetworkPath, !deviceLimitReached else { return }
        let scope=catalogVisibilityScope, generation=sessionGeneration
        let state=catalogSyncSnapshot()
        #if NW_RUST_CORE
        guard nw_catalog_needs_sync(Int64(revision), Int64(state.cursor)) else { return }
        #else
        guard revision != state.cursor else { return }
        #endif
        if catalogSyncTaskScope == scope && catalogSyncTask != nil { return }
        catalogSyncTask?.cancel()
        catalogSyncTaskScope=scope
        catalogSyncTask=Task { [weak self] in
            guard let self else { return }
            defer { if self.catalogSyncTaskScope == scope { self.catalogSyncTask=nil } }
            var cursor=state.cursor
            var snapshot=state
            var didChange=false, aliasesChanged=false
            var accumulated:[String:Track]=[:]
            var refreshLyrics=false
            do {
                for _ in 0..<12 {
                    let page:CatalogSyncPage=try await self.api.request("/api/catalog-cms/sync?after="+String(cursor),timeout:10,retry:false)
                    guard !Task.isCancelled,self.sessionGeneration==generation,self.catalogVisibilityScope==scope else { return }
                    #if NW_RUST_CORE
                    let pageFlags = nw_catalog_page(page.reset, Int64(snapshot.aliasRevision), Int64(page.alias_revision))
                    if pageFlags & 1 != 0 { snapshot=CatalogSyncState(); accumulated.removeAll() }
                    if pageFlags & 2 != 0 { aliasesChanged=true }
                    snapshot.aliasRevision=page.alias_revision
                    #else
                    if page.reset { snapshot=CatalogSyncState(); aliasesChanged=true }
                    if page.alias_revision != snapshot.aliasRevision { aliasesChanged=true; snapshot.aliasRevision=page.alias_revision }
                    if page.reset { accumulated.removeAll() }
                    #endif
                    for entry in page.changes {
                        if var track=entry.track {
                            track.catalog_revision=entry.revision
                            if snapshot.tracks[entry.id] != track {
                                accumulated[entry.id]=track
                                snapshot.tracks[entry.id]=track
                            }
                        } else {
                            snapshot.tracks.removeValue(forKey:entry.id)
                            accumulated.removeValue(forKey:entry.id)
                        }
                        if entry.lyrics_revision > 0 {
                            let old=await LyricsDisk.shared.requiredRevision(self.origin,entry.id)
                            await LyricsDisk.shared.markRevision(entry.lyrics_revision,self.origin,entry.id)
                            #if NW_RUST_CORE
                            if nw_catalog_refresh_lyrics(entry.id == self.clock.id, Int64(entry.lyrics_revision), Int64(old)) { refreshLyrics=true }
                            #else
                            if entry.id == self.clock.id && entry.lyrics_revision > old { refreshLyrics=true }
                            #endif
                        }
                    }
                    guard !Task.isCancelled,self.sessionGeneration==generation,self.catalogVisibilityScope==scope else { return }
                    let search=Set(page.hidden_search), recs=Set(page.hidden_recommendations)
                    didChange = didChange || !page.changes.isEmpty || search != self.catalogHidden("search") || recs != self.catalogHidden("recommendations")
                    UserDefaults.standard.set(Array(search),forKey:"nw-catalog-visibility|"+scope+"|search")
                    UserDefaults.standard.set(Array(recs),forKey:"nw-catalog-visibility|"+scope+"|recommendations")
                    self.visibilityCheckedAt[scope] = ProcessInfo.processInfo.systemUptime
                    snapshot.cursor=page.cursor
                    cursor=page.cursor
                    if !page.has_more { break }
                }
                guard !Task.isCancelled,self.sessionGeneration==generation,self.catalogVisibilityScope==scope else { return }
                guard await self.applyCatalogUpdates(accumulated,snapshot:snapshot,scope:scope,generation:generation),
                      !Task.isCancelled,self.sessionGeneration==generation,self.catalogVisibilityScope==scope else { return }
                if refreshLyrics { self.lyrics.select(self.clock.current,api:self.api,origin:self.origin,online:true) }
                let persisted = snapshot
                let save = Task.detached(priority:.utility) {
                    if !Task.isCancelled, let data=try? JSONEncoder().encode(persisted), !Task.isCancelled {
                        _ = LocalFirstCache.shared.write(data,key:"catalog-sync|"+scope)
                    }
                }
                await withTaskCancellationHandler(operation:{ await save.value },onCancel:{ save.cancel() })
                guard !Task.isCancelled,self.sessionGeneration==generation,self.catalogVisibilityScope==scope else { return }
                if didChange || aliasesChanged {
                    self.searchCache.removeAll(); self.searchCompletedAt.removeAll()
                    self.artistSearchCache.removeAll(); self.artistSearchCompletedAt.removeAll()
                    self.playlistVerifiedAt.removeAll(); self.librarySearchIndexScope=""
                    self.cancelWavePreparation()
                    let hidden = self.catalogHidden("search")
                    self.results.removeAll{ hidden.contains($0.id) }
                    if self.screen == .search { self.search() }
                }
                // Artist-wide aliases can affect records never individually edited.
                if aliasesChanged { await self.refresh(forceCatalog:true) }
            } catch { /* Retry from the last successful page on the next existing connection probe. */ }
        }
    }
    private struct CatalogVisibility: Decodable {
        let revision: Int
        let hidden_search: [String]
        let hidden_recommendations: [String]
    }
    private var catalogVisibilityScope: String { origin.absoluteString + "|" + (account?.id ?? "device") }
    private func catalogHidden(_ kind: String) -> Set<String> {
        Set(UserDefaults.standard.stringArray(forKey: "nw-catalog-visibility|" + catalogVisibilityScope + "|" + kind) ?? [])
    }
    private var visibilityCheckedAt: [String: TimeInterval] = [:]
    @discardableResult private func refreshCatalogVisibility(force: Bool = false) async -> Bool {
        guard account != nil, hasNetworkPath, !deviceLimitReached else { return false }
        let scope = catalogVisibilityScope, generation = sessionGeneration
        let now = ProcessInfo.processInfo.systemUptime
        #if NW_RUST_CORE
        guard nw_catalog_visibility_due(force, now, visibilityCheckedAt[scope] ?? -.infinity) else { return false }
        #else
        if !force && now - (visibilityCheckedAt[scope] ?? -.infinity) < 4 { return false }
        #endif
        do {
            let policy: CatalogVisibility = try await api.request("/api/catalog-cms/visibility", timeout: 3, retry: false)
            guard !Task.isCancelled, generation == sessionGeneration, catalogVisibilityScope == scope else { return false }
            let search = Set(policy.hidden_search), recommendations = Set(policy.hidden_recommendations)
            let changed = search != catalogHidden("search") || recommendations != catalogHidden("recommendations")
            UserDefaults.standard.set(Array(search), forKey: "nw-catalog-visibility|" + scope + "|search")
            UserDefaults.standard.set(Array(recommendations), forKey: "nw-catalog-visibility|" + scope + "|recommendations")
            visibilityCheckedAt[scope] = now
            if changed {
                searchCache.removeAll()
                searchCompletedAt.removeAll()
                results.removeAll { search.contains($0.id) }
                cancelWavePreparation()
            }
            return changed
        } catch { return false } // retain last confirmed policy offline or on an older server
    }
    private var hiddenRecommendationsKey: String {
        "nw-hidden-recommendations|" + origin.absoluteString + "|" + (account?.id ?? "device")
    }
    private var hiddenRecommendationIDs: Set<String> {
        Set(UserDefaults.standard.stringArray(forKey: hiddenRecommendationsKey) ?? [])
    }
    private var blockedArtistKey: String {
        "nw-hidden-artists|" + origin.absoluteString + "|" + (account?.id ?? "device")
    }
    private var blockedArtists: Set<String> {
        Set(UserDefaults.standard.stringArray(forKey: blockedArtistKey) ?? [])
    }
    private var savedArtistsKey: String {
        "nw-saved-artists|" + origin.absoluteString + "|" + (account?.id ?? "device")
    }
    var savedArtistNames: [String] {
        UserDefaults.standard.stringArray(forKey: savedArtistsKey) ?? []
    }
    private var artistSyncBusy = Set<String>()
    private var nasLibraryScope = ""
    private var nasLibraryRevision = ""
    private var nasLibraryState: NASLibraryState?
    private struct ArtistMutation: Codable, Equatable {
        let name: String
        let favorite: Bool
        let token: String
    }
    private func artistMutations(_ scope: String) -> [ArtistMutation] {
        guard let data = UserDefaults.standard.data(forKey: scope + "|pending") else { return [] }
        return (try? JSONDecoder().decode([ArtistMutation].self, from: data)) ?? []
    }
    private func saveArtistMutations(_ mutations: [ArtistMutation], scope: String) {
        if let data = try? JSONEncoder().encode(mutations) {
            UserDefaults.standard.set(data, forKey: scope + "|pending")
        }
    }
    private func synchronizeSavedArtists() async {
        guard let owner = account?.id, hasNetworkPath, !deviceLimitReached else { return }
        let scope = savedArtistsKey, server = origin, generation = sessionGeneration, client = api
        guard artistSyncBusy.insert(scope).inserted else { return }
        defer { artistSyncBusy.remove(scope) }
        func current() -> Bool { account?.id == owner && origin == server && sessionGeneration == generation && !Task.isCancelled }
        for _ in 0..<4 {
            guard current() else { return }
            let pending = artistMutations(scope)
            let migrated = UserDefaults.standard.bool(forKey: scope + "|nas2-migrated")
            var changes: [String: ArtistMutation] = [:]
            if !migrated {
                for name in savedArtistNames where !ArtistNames.normalized(name).isEmpty {
                    changes[ArtistNames.normalized(name)] = ArtistMutation(name: name, favorite: true, token: "")
                }
            }
            for op in pending { changes[ArtistNames.normalized(op.name)] = op }
            let batch = Array(changes.values.prefix(500))
            do {
                let result: NASArtistResult
                if batch.isEmpty {
                    result = try await client.request("/api/v2/artists/favorites", timeout: 8, retry: false)
                } else {
                    result = try await client.request("/api/v2/artists/sync", method: "POST",
                        body: ["account_id": owner, "changes": batch.map { ["name": $0.name, "favorite": $0.favorite] as [String: Any] }],
                        timeout: 12, retry: false)
                }
                guard current(), result.account_id == owner else { return }
                let sent = Set(batch.map(\.token))
                let outstanding = artistMutations(scope).filter { !sent.contains($0.token) }
                saveArtistMutations(outstanding, scope: scope)
                if !migrated && changes.count <= 500 { UserDefaults.standard.set(true, forKey: scope + "|nas2-migrated") }
                var names = result.artists.map(\.name)
                for op in outstanding {
                    names.removeAll { ArtistNames.normalized($0) == ArtistNames.normalized(op.name) }
                    if op.favorite { names.insert(op.name, at: 0) }
                }
                UserDefaults.standard.set(Array(names.prefix(500)), forKey: scope)
                objectWillChange.send()
                if outstanding.isEmpty { return }
            } catch { return } // preserve local choices and replay on the next refresh
        }
    }
    private func refreshNASLibrary(client: MusicAPI, scope: String, owner: String, server: URL, generation: UUID) async -> NASLibraryState? {
        if nasLibraryScope != scope {
            nasLibraryScope = scope; nasLibraryRevision = ""; nasLibraryState = nil
        }
        let base = nasLibraryRevision
        do {
            let result: NASLibraryDelta = try await client.request("/api/v2/library/delta?since=" + base, timeout: 8, retry: false)
            guard !Task.isCancelled, account?.id == owner, origin == server, sessionGeneration == generation,
                  nasLibraryScope == scope, nasLibraryRevision == base, result.account_id == owner,
                  let state = result.applying(to: nasLibraryState, revision: base) else { return nil }
            nasLibraryRevision = result.revision; nasLibraryState = state
            UserDefaults.standard.set(server.absoluteString, forKey: "nw-nas2-ready-origin")
            return state
        } catch {
            if let failure = error as? RequestRetry.HTTPFailure, failure.status == 404,
               origin == server, sessionGeneration == generation {
                if UserDefaults.standard.string(forKey: "nw-nas2-ready-origin") == server.absoluteString {
                    UserDefaults.standard.removeObject(forKey: "nw-nas2-ready-origin")
                }
                nasLibraryRevision = ""; nasLibraryState = nil
            }
            return nil
        }
    }
    func toggleSavedArtist(_ name: String) {
        let key = ArtistNames.normalized(name)
        guard !key.isEmpty else { return }
        var values = savedArtistNames
        let desired = !values.contains(where: { ArtistNames.normalized($0) == key })
        if desired {
            guard values.count < 500 else { return }
            values.insert(name, at: 0)
        } else { values.removeAll { ArtistNames.normalized($0) == key } }
        let scope = savedArtistsKey
        UserDefaults.standard.set(Array(values.prefix(500)), forKey: scope)
        if account != nil {
            var pending = artistMutations(scope)
            pending.removeAll { ArtistNames.normalized($0.name) == key }
            pending.append(ArtistMutation(name: name, favorite: desired, token: UUID().uuidString))
            saveArtistMutations(pending, scope: scope)
            Task { [weak self] in await self?.synchronizeSavedArtists() }
        }
        objectWillChange.send()
    }
    func isArtistHidden(name: String) -> Bool {
        blockedArtists.contains(RecommendationOrder.key(name))
    }
    func isArtistHidden(_ track: Track) -> Bool {
        ArtistNames.split(track.artist).contains(where: { isArtistHidden(name: $0) }) ||
            isArtistHidden(name: track.artist)
    }
    func toggleArtistHidden(_ track: Track) { toggleArtistHidden(name: track.artist) }
    func toggleArtistHidden(name: String) {
        let normalized = RecommendationOrder.key(name)
        guard !normalized.isEmpty else { return }
        var artists = UserDefaults.standard.stringArray(forKey: blockedArtistKey) ?? []
        if artists.contains(normalized) { artists.removeAll { $0 == normalized } }
        else { artists.append(normalized) }
        UserDefaults.standard.set(Array(artists.suffix(150)), forKey: blockedArtistKey)
        cancelWavePreparation()
        prepareNextWaveIfNeeded()
        objectWillChange.send()
    }
    func isRecommendationHidden(_ track: Track) -> Bool { hiddenRecommendationIDs.contains(track.id) }
    func toggleRecommendationHidden(_ track: Track) {
        let key = hiddenRecommendationsKey
        var ids = UserDefaults.standard.stringArray(forKey: key) ?? []
        if ids.contains(track.id) { ids.removeAll { $0 == track.id } }
        else { ids.append(track.id) }
        objectWillChange.send()
        UserDefaults.standard.set(Array(ids.suffix(300)), forKey: key)
        cancelWavePreparation()
        prepareNextWaveIfNeeded()
    }
    // A liked track may originate in search, recommendations or a shared link,
    // and therefore not yet exist in the main catalogue.
    private var favoriteDataRevision = 0
    private var favoriteCacheRevision = -1
    private var favoriteCacheQueueRevision = -1
    private var favoriteCacheScope = ""
    private var favoriteCache: [Track] = []
    private var favoriteSortedCache: [String: [Track]] = [:]
    var favoriteDisplayTracks: [Track] {
        let scope = origin.absoluteString + "|" + (account?.id ?? "device")
        if favoriteCacheRevision == favoriteDataRevision,
           favoriteCacheQueueRevision == clock.queueMetadataRevision, favoriteCacheScope == scope {
            return favoriteCache
        }
        favoriteCacheRevision = favoriteDataRevision
        favoriteCacheQueueRevision = clock.queueMetadataRevision
        favoriteCacheScope = scope
        favoriteSortedCache.removeAll(keepingCapacity: true)
        favoriteCache = buildFavoriteDisplayTracks()
        return favoriteCache
    }
    func sortedFavoriteTracks(_ mode: String) -> [Track] {
        let entries = favoriteDisplayTracks
        if let cached = favoriteSortedCache[mode] { return cached }
        let sorted: [Track]
        if mode == "title" {
            sorted = entries.sorted { $0.title.localizedStandardCompare($1.title) == .orderedAscending }
        } else if mode == "artist" {
            sorted = entries.sorted { $0.artist.localizedStandardCompare($1.artist) == .orderedAscending }
        } else {
            let ordered = Set(favoriteOrder)
            if let first = entries.firstIndex(where: { !ordered.contains($0.id) }) {
                sorted = Array(entries[..<first]) + entries[first...].sorted {
                    $0.title.localizedStandardCompare($1.title) == .orderedAscending
                }
            } else { sorted = entries }
        }
        favoriteSortedCache[mode] = sorted
        return sorted
    }
    private func buildFavoriteDisplayTracks() -> [Track] {
        guard !likes.isEmpty else { return [] }
        #if NW_RUST_CORE
        // Preserve source priority and original Track values, moving only
        // the selection and missing-cover decisions to the core.
        var candidates: [Track] = []
        for source in [catalog, results, clock.queue, offline, indexedPlaylistTracks, favoriteTrackDetails] {
            for item in source where likes.contains(item.id) { candidates.append(item) }
        }
        var tokens = RustLogicTokens(Array(likes).sorted())
        let preferred = tokens.tokens(favoriteOrder)
        let ids = tokens.tokens(Array(likes).sorted())
        let rows = candidates.enumerated().map { entry in
            NWFavoriteSource(id: tokens.token(entry.element.id), offset: entry.offset,
                has_cover: !(entry.element.cover_url ?? "").isEmpty)
        }
        var out = [NWFavoriteChoice](repeating: NWFavoriteChoice(), count: min(likes.count, rows.count))
        let count = rows.withUnsafeBufferPointer { input in
            preferred.withUnsafeBufferPointer { order in
                ids.withUnsafeBufferPointer { allowed in
                    out.withUnsafeMutableBufferPointer { output in
                        nw_favorite_sources(input.baseAddress, input.count, order.baseAddress, order.count,
                            allowed.baseAddress, allowed.count, output.baseAddress, output.count)
                    }
                }
            }
        }
        return out.prefix(count).map { choice in
            var track = candidates[choice.primary]
            if choice.cover != choice.primary { track.cover_url = candidates[choice.cover].cover_url }
            return track
        }
        #else
        var byID: [String: Track] = [:]
        byID.reserveCapacity(likes.count)
        // Arrays share storage here; avoid copying the full catalogue into one
        // temporary array or indexing metadata that the favorites cannot use.
        // Prefer current metadata over old favorite snapshots. Fill any
        // missing cover from other records without replacing the track.
        for source in [catalog, results, clock.queue, offline, indexedPlaylistTracks, favoriteTrackDetails] {
            for item in source where likes.contains(item.id) {
                if var old = byID[item.id] {
                    if (old.cover_url ?? "").isEmpty, let cover = item.cover_url, !cover.isEmpty {
                        old.cover_url = cover
                        byID[item.id] = old
                    }
                } else { byID[item.id] = item }
            }
        }
        var seen = Set<String>()
        var presented: [Track] = []
        presented.reserveCapacity(byID.count)
        for id in favoriteOrder where likes.contains(id) && seen.insert(id).inserted {
            if let track = byID[id] { presented.append(track) }
        }
        for id in likes.subtracting(seen).sorted() {
            if let track = byID[id] { presented.append(track) }
        }
        return presented
        #endif
    }

    private var favoriteDetailCacheKey: String? {
        guard let id = account?.id else { return nil }
        return "nw-favorite-tracks-v2|" + origin.absoluteString + "|" + id
    }

    private func restoreFavoriteTrackDetails(forAccountID savedAccountID: String? = nil) {
        let key = savedAccountID.map { "nw-favorite-tracks-v2|" + origin.absoluteString + "|" + $0 }
            ?? favoriteDetailCacheKey
        guard let key else { favoriteTrackDetails = []; return }
        // Prefer the full SQLite snapshot, migrate the bounded legacy snapshot
        // only if there is no newer database copy.
        let bytes = LocalFirstCache.favorites.read(key) ?? UserDefaults.standard.data(forKey: key)
        guard let data = bytes else { favoriteTrackDetails = []; return }
        #if NW_RUST_CORE
        let decoded = RustAPIResponse.decode([Track].self, data: data) ?? (try? JSONDecoder().decode([Track].self, from: data))
        #else
        let decoded = try? JSONDecoder().decode([Track].self, from: data)
        #endif
        guard let decoded else { favoriteTrackDetails = []; return }
        favoriteTrackDetails = catalogUpdated(decoded)
    }

    private let favoriteSnapshotIO = DispatchQueue(label: "nightwell.favorites.snapshot", qos: .utility)
    private var favoriteSnapshotWrite: DispatchWorkItem?
    private var favoriteSnapshotWriteKey = ""
    private func persistFavoriteTrackDetails() {
        guard let key = favoriteDetailCacheKey else { return }
        let items = favoriteTrackDetails
        if favoriteSnapshotWriteKey == key { favoriteSnapshotWrite?.cancel() }
        favoriteSnapshotWriteKey = key
        let work = DispatchWorkItem {
            guard let data = try? JSONEncoder().encode(items) else { return }
            if LocalFirstCache.favorites.write(data, key: key) {
                UserDefaults.standard.removeObject(forKey: key)
            }
        }
        favoriteSnapshotWrite = work
        favoriteSnapshotIO.asyncAfter(deadline:.now()+0.12,execute:work)
    }

    private func rememberFavoriteTrack(_ track: Track) {
        favoriteTrackDetails.removeAll { $0.id == track.id }
        favoriteTrackDetails.insert(catalogUpdated([track]).first ?? track, at: 0)
        persistFavoriteTrackDetails()
    }

    private var favoriteOrderKey: String? {
        guard let id = account?.id else { return nil }
        return "nw-favorites-order-v3|" + origin.absoluteString + "|" + id
    }

    private func replacementOrderKey(_ collection: String) -> String? {
        guard let owner = account?.id else { return nil }
        return "nw-replacement-order-v1|" + origin.absoluteString + "|" + owner + "|" + collection
    }

    private func replacementOrder(_ collection: String) -> [String] {
        guard let key = replacementOrderKey(collection) else { return [] }
        return UserDefaults.standard.stringArray(forKey: key) ?? []
    }

    private func saveReplacementOrder(_ ids: [String], collection: String) {
        guard let key = replacementOrderKey(collection) else { return }
        if ids.isEmpty { UserDefaults.standard.removeObject(forKey: key) }
        else { UserDefaults.standard.set(ids, forKey: key) }
    }

    private func forgetReplacementPosition(_ id: String, collection: String) {
        let saved = replacementOrder(collection)
        guard saved.contains(id) else { return }
        saveReplacementOrder(saved.filter { $0 != id }, collection: collection)
    }

    private func orderedPlaylistTracks(_ tracks: [Track], playlist id: String) -> [Track] {
        if canonicalPlaylistOrder(id) { return tracks }
        let preferred = replacementOrder("playlist|" + id)
        guard !preferred.isEmpty else { return tracks }
        let byID = Dictionary(tracks.map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
        let ids = ReplacementCollectionOrder.merge(canonical: tracks.map(\.id), preferred: preferred, newAtFront: true)
        return ids.compactMap { byID[$0] }
    }

    private func saveFavoriteOrder() {
        guard let key = favoriteOrderKey else { return }
        UserDefaults.standard.set(favoriteOrder, forKey: key)
    }

    // Keep the user's explicit add chronology across app restarts.
    // /api/likes uses ORDER BY rowid DESC: latest liked tracks come first.
    // Version the local key so incorrectly inverted prior snapshots cannot win.
    private func reconcileFavoriteOrder(_ serverIDs: [String], newestID: String? = nil,
                                        pendingIDs: [String] = []) {
        // The server returns canonical newest-first chronology. Previously,
        // a stale UserDefaults snapshot was placed ahead of this list, so a
        // restored session could retain the wrong order indefinitely.
        // Only likes still awaiting a server confirmation may precede it.
        let valid = Set(serverIDs).union(pendingIDs)
        #if NW_RUST_CORE
        let result = RustCollectionLogic.edit(5, serverIDs, pendingIDs, [], original: newestID ?? "")
        #else
        var seen = Set<String>()
        let pending = pendingIDs.filter { seen.insert($0).inserted }
        let canonical = serverIDs.filter { seen.insert($0).inserted }
        var result = pending + canonical
        if let newestID, valid.contains(newestID) {
            result.removeAll { $0 == newestID }
            result.insert(newestID, at: 0)
        }
        #endif
        favoriteOrder = ReplacementCollectionOrder.merge(canonical: result,
            preferred: replacementOrder("favorites"), newAtFront: true)
        saveFavoriteOrder()
        favoriteTrackDetails.removeAll { !valid.contains($0.id) }
        persistFavoriteTrackDetails()
    }

    private struct SessionSnapshot: Codable {
        let savedAt: Date
        let tracks: [Track]
        let likes: [String]
        let playlists: [Playlist]
        let wave: [Track]
    }
    private var lastWave: [Track] = []
    private var sessionCacheKey: String? {
        guard let id = account?.id else { return nil }
        return "session|" + origin.absoluteString + "|" + id
    }
    private func restoreSessionSnapshot(forAccountID savedAccountID: String? = nil) {
        restoreRecent()
        let owner = savedAccountID ?? account?.id
        guard let owner else { return }
        let key = "session|" + origin.absoluteString + "|" + owner
        let legacyKey = "nw-session-v1-" + (origin.host ?? "server") + "-" + owner
        // The old key stored only the host. Migrate it only for the standard server.
        let legacy = origin.host == "music.nightwell.fun" && origin.port == nil
            ? UserDefaults.standard.data(forKey: legacyKey) : nil
        guard let data = UserDefaults.standard.data(forKey: key) ?? LocalFirstCache.shared.read(key) ?? legacy else { return }
        guard let cache = try? JSONDecoder().decode(SessionSnapshot.self, from: data),
              cache.savedAt.timeIntervalSinceNow > -365 * 24 * 60 * 60,
              cache.savedAt.timeIntervalSinceNow < 5 * 60 else {
            UserDefaults.standard.removeObject(forKey: key)
            UserDefaults.standard.removeObject(forKey: legacyKey)
            LocalFirstCache.shared.remove(key)
            return
        }
        if legacy != nil, LocalFirstCache.shared.write(data, key: key) {
            UserDefaults.standard.removeObject(forKey: legacyKey)
        }
        catalog = cache.tracks
        attributionRestoreTask?.cancel()
        let cachedTracks = cache.tracks
        attributionRestoreTask = Task(priority:.utility) { [weak self] in
            guard let self, !Task.isCancelled,
                  let corrected = await self.rebuildAttributionIndex(cachedTracks,expectedCatalog:cachedTracks),
                  !Task.isCancelled,self.catalog == cachedTracks else { return }
            if corrected != self.catalog { self.catalog = corrected }
        }
        likes = Set(cache.likes)
        if account?.id == owner {
            // Session snapshots already preserve the displayed newest-first order.
            // Both snapshots and the API are already newest first.
            let saved = favoriteOrderKey.flatMap { UserDefaults.standard.stringArray(forKey: $0) } ?? []
            var seen = Set<String>()
            favoriteOrder = (saved + cache.likes).filter { likes.contains($0) && seen.insert($0).inserted }
        } else {
            // Display the last authorized user's local library without treating
            // the cached identity as an authenticated network session.
            let key = "nw-favorites-order-v3|" + origin.absoluteString + "|" + owner
            let saved = UserDefaults.standard.stringArray(forKey: key) ?? []
            var seen = Set<String>()
            favoriteOrder = (saved + cache.likes).filter {
                likes.contains($0) && seen.insert($0).inserted
            }
        }
        playlists = cache.playlists
        lastWave = cache.wave
    }
    private var snapshotSaveTask: Task<Void, Never>?
    private func saveSessionSnapshot() {
        snapshotSaveTask?.cancel()
        snapshotSaveTask = Task { [weak self] in
            do { try await Task.sleep(nanoseconds: 250_000_000) } catch { return }
            guard let self, let key = self.sessionCacheKey else { return }
            let snapshot = SessionSnapshot(savedAt: Date(), tracks: Array(self.catalog.prefix(1500)),
                                           likes: FavoriteMutationPolicy.order(server: self.favoriteOrder, membership: self.likes, local: []),
                                           playlists: self.playlists,
                                           wave: Array(self.lastWave.prefix(90)))
            let data = await Task.detached(priority: .utility) { try? JSONEncoder().encode(snapshot) }.value
            guard !Task.isCancelled, self.sessionCacheKey == key,
                  let data, data.count < 4_000_000 else { return }
            // Write the SQLite snapshot atomically. Keep a fallback if storage is unavailable.
            if LocalFirstCache.shared.write(data, key: key) {
                UserDefaults.standard.removeObject(forKey: key)
            } else {
                UserDefaults.standard.set(data, forKey: key)
            }
        }
    }
    private let connectionMonitor = NWPathMonitor()
    private let connectionQueue = DispatchQueue(label: "fun.nightwell.connection")
    private var connectionWatcher: Task<Void, Never>?
    private var connectionCheck: Task<Void, Never>?
    private var connectionCheckGeneration = UUID()
    private var applicationIsActive = UIApplication.shared.applicationState == .active
    private var hasNetworkPath = true
    private var networkGeneration = UUID()
    private var lastConnectionRefresh = Date.distantPast
    private var lastConfirmedServerResponse = Date.distantPast
    private var consecutiveConnectionFailures = 0

    // Only a verified server response can turn the offline selection back
    // into its original online queue. An NWPath alone is not sufficient.
    private func syncPlaybackConnectivity() {
        let online: Bool
        if deviceLimitReached || !hasNetworkPath || connectionStatus == "Оффлайн" || connectionStatus == "Ограничен" { online = false }
        else if connectionStatus == "Онлайн" { online = true }
        else { return }
        guard lastConnectivityOnline != online || lastConnectivityRevision != offlineRevision else { return }
        lastConnectivityOnline = online; lastConnectivityRevision = offlineRevision
        NativePlayer.shared.updateConnectivity(online: online, downloaded: offline.map(\.dictionary), favoriteIDs: likes)
    }

    private func markServerReachable() {
        let wasUnavailable = connectionStatus != "Онлайн"
        consecutiveConnectionFailures = 0
        lastConfirmedServerResponse = Date()
        if connectionStatus != "Онлайн" { connectionStatus = "Онлайн" }
        syncPlaybackConnectivity()
        if wasUnavailable, !offline.isEmpty {
            let savedTracks = offline, server = origin
            Task.detached(priority: .utility) {
                await OfflineArtworkArchive.shared.backfill(savedTracks, origin: server)
            }
        }
        // An offline track can have no cached lyrics at selection time.
        // Retry that same track after recovery, retaining any saved text.
        if wasUnavailable, let current = clock.current,
           lyrics.trackID == current.id {
            lyrics.select(current, api: api, origin: origin, online: account != nil)
        }
    }

    // HTTP 4xx or a JSON decoding error means the API responded: it is not
    // evidence that the server is offline. Authentication is a separate state.
    private func isServerResponse(_ error: Error) -> Bool {
        if error is DecodingError { return true }
        if let response = error as? RequestRetry.HTTPFailure {
            return (400..<500).contains(response.status)
        }
        return false
    }

    private func probeAPIReachability(at server: URL) async -> Bool {
        guard let url = URL(string: "/api/me", relativeTo: server)?.absoluteURL else { return false }
        var request = URLRequest(url: url, cachePolicy: .reloadIgnoringLocalCacheData,
                                 timeoutInterval: 6)
        request.httpMethod = "HEAD"
        do {
            let (_, response) = try await URLSession.shared.data(for: request)
            guard let http = response as? HTTPURLResponse,
                  http.url?.host == server.host else { return false }
            // 401/403/404/405 still prove an origin/server response; 5xx does not.
            return (200..<500).contains(http.statusCode)
        } catch { return false }
    }

    private func checkConnection() {
        // Music continues in the background: recover the original queue there,
        // too, without requiring the app to return to the foreground.
        guard (applicationIsActive || NativePlayer.shared.isOfflineQueueActive),
              sessionReady, !starting, connectionCheck == nil else { return }
        guard hasNetworkPath else {
            connectionStatus = "Оффлайн"
            syncPlaybackConnectivity()
            return
        }
        let server = origin
        let client = api
        let session = sessionGeneration
        let checkID = UUID()
        connectionCheckGeneration = checkID
        connectionCheck = Task { [weak self] in
            guard let self else { return }
            defer {
                if self.connectionCheckGeneration == checkID { self.connectionCheck = nil }
            }
            do {
                // Reuse the authenticated connection instead of negotiating a new TLS session.
                let identity: Identity = try await client.request("/api/me", timeout: 8)
                guard !Task.isCancelled, self.hasNetworkPath, self.origin == server,
                      self.sessionGeneration == session, self.connectionCheckGeneration == checkID else { return }
                let wasOffline = self.connectionStatus == "Оффлайн" || self.connectionStatus == "Ограничен"
                let changedAccount = self.account?.id != identity.user?.id
                if changedAccount {
                    self.clearDeviceLimit()
                    self.cancelWavePreparation()
                    self.waveStarterHistory.removeAll()
                    self.libraryRefresh.cancel()
                    self.catalog = []; self.likes = []; self.playlists = []; self.lastWave = []; self.results = []
                    self.searchTask?.cancel(); self.artistSearchTask?.cancel(); self.searchGeneration = UUID(); self.searchCache.removeAll(); self.artistResults = []; self.artistSearchCache.removeAll()
                    NativePlayer.shared.stop()
                }
                if changedAccount || self.account?.email != identity.user?.email ||
                    self.account?.is_admin != identity.user?.is_admin {
                    self.account = identity.user
                }
                if changedAccount { self.restoreFavoriteTrackDetails() }
                self.cacheAccount()
                if changedAccount { self.restoreAutoFavoritesSetting(); self.startLiveSync() }
                await client.setCSRF(identity.csrf)
                if changedAccount || wasOffline {
                    if identity.user != nil {
                        await self.registerAccountDevice()
                    } else {
                        await client.clearDeviceSession()
                    }
                }
                guard !Task.isCancelled, self.origin == server,
                      self.sessionGeneration == session, self.connectionCheckGeneration == checkID else { return }
                if changedAccount { self.restoreCachedProfile(); self.restoreSessionSnapshot() }
                if changedAccount || wasOffline {
                    Task { [weak self] in
                        guard let self, self.sessionGeneration == session,
                              self.origin == server else { return }
                        await self.refreshProfile()
                    }
                }
                self.markServerReachable()
                self.syncPublishedCatalog(identity.catalog_revision)
                self.prepareNextWaveIfNeeded()
                if (wasOffline || changedAccount) && self.account != nil &&
                    Date().timeIntervalSince(self.lastConnectionRefresh) > 30 {
                    self.lastConnectionRefresh = Date()
                    // Keep the connectivity checker free while the library reloads.
                    Task { [weak self] in
                        guard let self, self.sessionGeneration == session, self.origin == server,
                              self.hasNetworkPath else { return }
                        await self.refresh(forceCatalog: false)
                    }
                }
            } catch {
                let responded: Bool
                if self.isServerResponse(error) { responded = true }
                else { responded = await self.probeAPIReachability(at: server) }
                guard !Task.isCancelled, self.origin == server,
                      self.sessionGeneration == session,
                      self.connectionCheckGeneration == checkID,
                      self.hasNetworkPath else { return }
                if responded {
                    self.handleDeviceLimit(error)
                    self.markServerReachable()
                } else {
                    self.consecutiveConnectionFailures += 1
                    // One timeout must not override a recently healthy API.
                    if self.consecutiveConnectionFailures >= 3 &&
                       Date().timeIntervalSince(self.lastConfirmedServerResponse) > 30 {
                        self.connectionStatus = "Ограничен"
                        self.syncPlaybackConnectivity()
                    } else if self.connectionStatus != "Онлайн" {
                        self.connectionStatus = "Загрузка…"
                    }
                }
            }
        }
    }

    private func startConnectionWatcher() {
        connectionMonitor.pathUpdateHandler = { [weak self] path in
            Task { @MainActor [weak self] in
                guard let self else { return }
                let available = path.status == .satisfied
                if available != self.hasNetworkPath {
                    self.networkGeneration = UUID()
                    if !available { self.libraryRefresh.cancel() }
                }
                self.hasNetworkPath = available
                if self.hasNetworkPath {
                    self.checkConnection()
                } else {
                    self.connectionCheck?.cancel()
                    self.connectionCheck = nil
                    self.connectionCheckGeneration = UUID()
                    self.connectionStatus = "Оффлайн"
                }
                self.syncPlaybackConnectivity()
            }
        }
        connectionMonitor.start(queue: connectionQueue)
        connectionWatcher = Task { [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(nanoseconds: 5_000_000_000)
                guard !Task.isCancelled else { return }
                self?.checkConnection()
            }
        }
    }
    private var observers: [NSObjectProtocol] = []
    init() {
        let saved = UserDefaults.standard.string(forKey: "nightwell.server") ?? "https://music.nightwell.fun/"
        origin = ServerAddress.validated(saved) ?? URL(string: "https://music.nightwell.fun/")!
        api = MusicAPI(origin: origin)
        if let bytes = UserDefaults.standard.data(forKey: "native.account") { account = try? JSONDecoder().decode(Account.self, from: bytes) }
        restoreCachedProfile()
        restoreSessionSnapshot()
        startConnectionWatcher()
        clock.onTick = { [weak self] value in self?.playbackTick(value) }
        // Seed the shared snapshot immediately, then update it when playback
        // changes. Do not wait for the first track-end or periodic UI refresh.
        NightwellWidgetBridge.shared.update(track: clock.current, playing: clock.playing,
                                            origin: origin, force: true)
        observers.append(NotificationCenter.default.addObserver(forName: BackgroundDownloads.changed, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self else { return }
                let progress = BackgroundDownloads.shared.progress
                let statusChanged = self.downloadMessage != progress.message
                let completedChanged = self.completedDownloadKeys != progress.completedKeys
                let finished = self.downloading && !progress.active
                if self.downloading != progress.active { self.downloading = progress.active }
                if statusChanged { self.downloadMessage = progress.message }
                if self.downloadFractions != progress.fractions { self.downloadFractions = progress.fractions }
                if self.pendingDownloadKeys != progress.pendingKeys { self.pendingDownloadKeys = progress.pendingKeys }
                if self.completedDownloadKeys != progress.completedKeys { self.completedDownloadKeys = progress.completedKeys }
                // Updating a progress bar must not rescan offline storage each percent.
                if completedChanged || finished {
                    self.downloadRefreshTask?.cancel()
                    self.downloadRefreshTask = Task {
                        if !finished {
                            do { try await Task.sleep(nanoseconds: 700_000_000) } catch { return }
                        }
                        guard !Task.isCancelled else { return }
                        await self.refreshOffline()
                    }
                }
            }
        })
        BackgroundDownloads.shared.setForeground(applicationIsActive)
        BackgroundDownloads.shared.reconnect()
        let progress = BackgroundDownloads.shared.progress
        downloading = progress.active; downloadMessage = progress.message; downloadFractions = progress.fractions
        pendingDownloadKeys = progress.pendingKeys; completedDownloadKeys = progress.completedKeys

        observers.append(NotificationCenter.default.addObserver(forName: UIApplication.didEnterBackgroundNotification, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self else { return }
                self.applicationIsActive = false
                BackgroundDownloads.shared.setForeground(false)
                self.cancelWavePreparation(keepPrepared: true)
                self.connectionCheck?.cancel(); self.connectionCheck = nil
                self.connectionCheckGeneration = UUID()
                self.savePlayback(force: true)
                MusicIdentityHistory.shared.flush()
                // Final sync before the home screen becomes visible. The
                // publisher will reload the WidgetKit timeline after POST succeeds.
                NWWidgetServerPublisher.shared.update(
                    track: self.clock.current, playing: self.clock.playing,
                    account: self.account?.id, api: self.api, origin: self.origin)
            }
        })
        observers.append(NotificationCenter.default.addObserver(forName: UIApplication.didBecomeActiveNotification, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self else { return }
                self.applicationIsActive = true
                BackgroundDownloads.shared.setForeground(true)
                self.prepareNextWaveIfNeeded()
                self.checkConnection()
                self.clock.sync()
                // WidgetKit may have discarded a reload while the app was asleep.
                NightwellWidgetBridge.shared.update(track: self.clock.current,
                                                    playing: self.clock.playing,
                                                    origin: self.origin, force: true)
                NWWidgetServerPublisher.shared.update(track: self.clock.current,
                    playing: self.clock.playing, account: self.account?.id,
                    api: self.api, origin: self.origin, force: true)
                // Restore orphaned background transfers when returning to the app.
                BackgroundDownloads.shared.reconnect()
                // A transfer may have finished while the UI was suspended.
                Task { await self.refreshOffline() }
            }
        })
        observers.append(NotificationCenter.default.addObserver(forName: UIApplication.willTerminateNotification, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.savePlayback(force: true) }
        })
    }
    private var sessionReady = false
    func start() async {
        guard !starting else { return }
        starting = true
        let generation = sessionGeneration
        defer { if generation == sessionGeneration { starting = false } }
        let client = api
        connectionStatus = "Загрузка…"
        #if DEBUG
        if ProcessInfo.processInfo.arguments.contains("--native-smoke-lyrics") {
            clock.preview = true
            let example = Track(id: "native_preview", title: "Твой тёмный ритм", artist: "Nightwell Music")
            clock.queue = [example]; clock.id = example.id; clock.playing = true; clock.position = 12; clock.duration = 180
            clock.status.id = example.id; clock.status.playing = true
            UserDefaults.standard.set(true, forKey: "nw-ambient-lyrics")
            lyrics.trackID = example.id; lyrics.value = Lyrics(status: "found", lines: [.init(time: 0, text: "Музыка этой ночи"), .init(time: 10, text: "Твой ритм растворяется в тумане")], synced: true, source: "Preview")
            return
        }
        if ProcessInfo.processInfo.arguments.contains("--native-smoke") {
            clock.preview = true
            let track = Track(id: "native_preview", title: "Грустная песня (…", artist: "Егор Крид, THRILL PILL")
            clock.queue = [track]; clock.id = track.id; clock.playing = true
            clock.status.id = track.id; clock.status.playing = true
            account = Account(id: "preview", email: "preview@example.invalid", is_admin: true)
            return
        }
        #endif
        // Disk scanning and the session request are independent.
        async let localFiles: Void = refreshOffline()
        restorePlayback()
        // Show previously saved track lists immediately, even if /api/me is
        // slow or the device temporarily has no network connection.
        let savedAccount = UserDefaults.standard.data(forKey: "native.account")
            .flatMap { try? JSONDecoder().decode(Account.self, from: $0) }
        if account == nil, let savedAccount {
            restoreSessionSnapshot(forAccountID: savedAccount.id)
            restoreFavoriteTrackDetails(forAccountID: savedAccount.id)
        }
        do {
            let identity: Identity = try await client.request("/api/me", timeout: 10)
            guard generation == sessionGeneration, !Task.isCancelled else { return }
            if account?.id != identity.user?.id || (identity.user == nil && savedAccount != nil) {
                clearDeviceLimit()
                libraryRefresh.cancel()
                catalog = []; likes = []; favoriteOrder = []; favoriteTrackDetails = []; playlists = []; lastWave = []; results = []
                searchTask?.cancel(); artistSearchTask?.cancel(); searchGeneration = UUID(); searchCache.removeAll(); artistResults = []; artistSearchCache.removeAll()
                NativePlayer.shared.stop()
            }
            account = identity.user
            restoreFavoriteTrackDetails()
            restoreCachedProfile()
            restoreAutoFavoritesSetting()
            cacheAccount()
            await client.setCSRF(identity.csrf)
            guard generation == sessionGeneration, !Task.isCancelled else { return }
            if account != nil { await registerAccountDevice() }
            // This is required even if /api/me returns the same cached account ID.
            // SwiftUI's onChange(account.id) won't fire on that common startup path.
            if account != nil {
                Task { [weak self] in
                    guard let self, self.sessionGeneration == generation else { return }
                    await self.refreshProfile()
                }
            }
            restoreSessionSnapshot()
            markServerReachable()
            sessionReady = true
            if let id = pendingSharedTrackID { pendingSharedTrackID = nil; await openSharedTrack(id) }
            restorePlayback()
            startLiveSync()
            prepareNextWaveIfNeeded()
            // Cached library is already visible. Refresh from the server without holding up startup.
            if account != nil {
                Task { [weak self] in
                    guard let self, self.sessionGeneration == generation else { return }
                    await self.refresh(forceCatalog: false)
                }
            }
        } catch {
            guard generation == sessionGeneration, !Task.isCancelled else { return }
            connectionStatus = hasNetworkPath ? "Загрузка…" : "Оффлайн"
            sessionReady = true
            // A failed identity request is not proof that the server is down.
            // The periodic watcher verifies actual API reachability.
        }
        await localFiles
        guard generation == sessionGeneration else { return }
        if connectionStatus != "Онлайн", catalog.isEmpty {
            // Keep the full saved queue to restore the original upcoming
            // tracks after an offline selection finishes.
            restorePlayback()
            syncPlaybackConnectivity()
            if !offline.isEmpty, screen == .home { screen = .library }
        }
    }

    private func cacheAccount() {
        if let account, let bytes = try? JSONEncoder().encode(account) { UserDefaults.standard.set(bytes, forKey: "native.account") }
        else { UserDefaults.standard.removeObject(forKey: "native.account") }
    }
    func savePlayback(force: Bool = false) {
        // A temporary offline mix must not replace the persisted online queue.
        if NativePlayer.shared.isOfflineQueueActive { return }
        let now = Date()
        guard force || now.timeIntervalSince(lastSaved) >= 5,
              let current = clock.current else { return }
        lastSaved = now
        let origin = origin, owner = account?.id ?? "device"
        let scope = origin.absoluteString + "|" + owner
        let revision = NativePlayer.shared.queueRevision
        // Save large queue snapshots only when the queue/track changes or
        // once a minute; a lightweight checkpoint tracks position every 5s.
        let mustSaveQueue = force || revision != lastFullSaveRevision ||
            current.id != lastFullSaveID || scope != lastFullSaveScope ||
            now.timeIntervalSince(lastFullSave) >= 60
        if !mustSaveQueue {
            let id = current.id, position = clock.position
            Task.detached(priority: .utility) {
                PlaybackMemory.savePosition(id: id, position: position,
                                            origin: origin, account: owner, capturedAt: now)
            }
            return
        }
        lastFullSave = now
        lastFullSaveRevision = revision
        lastFullSaveScope = scope
        lastFullSaveID = current.id
        let state = NativePlayer.shared.snapshot(includeQueue: false)
        let memory = PlaybackMemory(id: current.id,
            tracks: Array(clock.queue.prefix(1000)),
            position: clock.position, repeatMode: state["repeat"] as? Int ?? 0,
            shuffle: state["shuffle"] as? Bool ?? false, wave: state["wave"] as? Bool ?? false,
            queuedIDs: state["queuedIds"] as? [String],
            holidayWave: state["holidayWave"] as? Bool, savedAt: now)
        if force { memory.save(origin, owner) }
        else { Task.detached(priority: .utility) { memory.save(origin, owner) } }
    }
    private func restorePlayback(offlineOnly: Bool = false) {
        guard clock.current == nil, let memory = PlaybackMemory.read(origin, account?.id ?? "device") else { return }
        let localOnly = offlineOnly || deviceLimitReached
        let local = Dictionary(offline.map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
        let items = catalogUpdated(memory.tracks).compactMap { track -> Track? in
            if localOnly { return local[track.id] }; return track
        }
        let eligible = memory.holidayWave == true ? items.filter(HolidayWave.matches) : items
        guard let selected = eligible.first(where: { $0.id == memory.id }) ?? (localOnly ? eligible.first : nil) else { return }
        NativePlayer.shared.prepare(["id": selected.id, "queue": eligible.map(\.dictionary), "account": account?.id ?? "device", "position": selected.id == memory.id ? memory.position * 1000 : 0, "wave": memory.wave, "holiday_wave": memory.holidayWave == true, "queued_ids": memory.queuedIDs ?? [], "wave_preferences": WaveSettings.read(origin, account?.id ?? "device").dictionary], origin: origin, cookies: HTTPCookieStorage.shared.cookies(for: origin) ?? [])
        NativePlayer.shared.modes(repeatMode: memory.repeatMode, shuffle: memory.shuffle)
    }
    private func reportListening(skipped: Bool = false) {
        guard !listeningID.isEmpty, listeningSeconds > 0, let owner = account?.id,
              listeningOwner == owner, listeningOrigin == origin, !deviceLimitReached else { return }
        if skipped && previousWave && listeningSeconds >= 3 && listeningSeconds < 30,
           let id = account?.id {
            SkipFeedback.record(listeningID, origin: origin, account: id)
        }
        RecommendationOrder.learn(session: listeningSession, artist: listeningArtist, seconds: listeningSeconds, skipped: skipped)
        lastReport = Date()
        guard hasNetworkPath, skipped || listeningSeconds > lastSubmittedListeningSeconds + 0.05 else { return }
        let sid = listeningSession, seconds = listeningSeconds, server = origin, generation = sessionGeneration
        lastSubmittedListeningSeconds = seconds
        let body: [String: Any] = ["session_id": sid, "track_id": listeningID, "seconds": seconds, "skipped": skipped]
        let client = api
        Task { [weak self] in
            guard let self, self.account?.id == owner, self.origin == server,
                  self.sessionGeneration == generation, !self.deviceLimitReached else { return }
            do {
                let _: OK = try await client.request("/api/listening", method: "POST", body: body)
                if self.listeningSession == sid { self.acknowledgedListeningSession = sid }
            } catch {
                if self.listeningSession == sid && self.lastSubmittedListeningSeconds == seconds {
                    self.lastSubmittedListeningSeconds = 0
                }
            }
        }
    }
    func checkAudioQualitySupport() async {
        guard account != nil else { return }
        do {
            let response: AudioQualityCapabilities = try await api.request(
                "/api/audio-quality/options", timeout: 7)
            guard response.options.contains(where: { $0.id == "high" }) else {
                throw APIError(message: "Смена качества недоступна")
            }
            UserDefaults.standard.set(true, forKey: "nw-quality-ready")
            UserDefaults.standard.set(origin.absoluteString, forKey: "nw-quality-ready-origin")
        } catch {
            UserDefaults.standard.set(false, forKey: "nw-quality-ready")
            // Ordinary streams remain usable even when the optional endpoint is absent.
            audioQualityNotice = ""
        }
    }
    private func updateAudioQualityNotice(_ trackID: String) {
        qualityNoticeTask?.cancel()
        audioQualityNotice = ""
        let chosenQuality = UserDefaults.standard.string(forKey: "nw-audio-quality") ?? "auto"
        let quality = (chosenQuality == "low" || chosenQuality == "economy") ? "economy" :
            (chosenQuality == "medium" || chosenQuality == "high") ? "high" : "auto"
        guard quality != "auto", account != nil else { return }
        guard clock.current?._offline != true else { return }
        let wasReady = UserDefaults.standard.bool(forKey: "nw-quality-ready") &&
            UserDefaults.standard.string(forKey: "nw-quality-ready-origin") == origin.absoluteString
        qualityNoticeTask = Task { [weak self] in
            guard let self else { return }
            if !wasReady {
                await checkAudioQualitySupport()
                if !Task.isCancelled && clock.id == trackID {
                    audioQualityNotice = UserDefaults.standard.bool(forKey: "nw-quality-ready")
                        ? "Выбранное качество применится со следующего трека" : ""
                }
                return
            }
            do {
                let result: AudioQualityDecision = try await api.request(
                    "/api/audio-quality/options?track_id=" + trackID +
                    "&quality=" + quality, timeout: 12)
                guard !Task.isCancelled && clock.id == trackID else { return }
                let actual = result.selected_quality == "economy" ? "Низкое" :
                    result.selected_quality == "high" ? "Высокое" : "Исходное"
                audioQualityNotice = result.fallback ?
                    "Выбранное качество недоступно. Используется: \(actual)." : ""
            } catch {
                if !Task.isCancelled && clock.id == trackID {
                    audioQualityNotice = "Не удалось проверить качество, играет доступный поток"
                }
            }
        }
    }
    private func playbackTick(_ state: [String: Any]) {
        NightwellWidgetBridge.shared.update(track: clock.current, playing: clock.playing, origin: origin)
        NWWidgetServerPublisher.shared.update(track: clock.current, playing: clock.playing,
                                              account: account?.id, api: api, origin: origin)
        PremiumFeatureState.shared.tick(self)
        let now = ProcessInfo.processInfo.systemUptime, elapsed = min(1, max(0, now - lastTick)); lastTick = now
        if clock.id != listeningID {
            if !clock.id.isEmpty { updateAudioQualityNotice(clock.id) }
            reportListening(skipped: previousPlaying && listeningSeconds < 30 && listeningPosition + 2 < listeningDuration); listeningID = clock.id; listeningArtist = clock.queue.first(where: { $0.id == clock.id })?.artist ?? ""; listeningSession = UUID().uuidString; listeningSeconds = 0
            listeningOwner = account?.id; listeningOrigin = origin; lastSubmittedListeningSeconds = 0
            acknowledgedListeningSession = ""; lastReport = Date()
            if !clock.id.isEmpty {
                mixRecentIDs.removeAll { $0 == clock.id }
                mixRecentIDs.append(clock.id)
                mixRecentIDs = Array(mixRecentIDs.suffix(120))
                UserDefaults.standard.set(mixRecentIDs, forKey: mixRecentKey)
            }
            lastSaved = .distantPast
            lyrics.select(clock.current, api: api, origin: origin, online: account != nil)
            preloadTask?.cancel()
            preloadTask = nil
            if let at = clock.queue.firstIndex(where: { $0.id == clock.id }), account != nil, hasNetworkPath {
                // The stream engine warms the nearest track's segments and
                // two following manifests; avoid a long speculative queue.
                let upcoming = Array(clock.queue.dropFirst(at + 1).prefix(3))
                let api = api, origin = origin, playingID = clock.id
                let ids = upcoming.map(\.id)
                let shouldPreload = ids != lastPreloadIDs || Date().timeIntervalSince(lastPreloadAt) > 45
                if !upcoming.isEmpty && shouldPreload {
                    preloadTask = Task(priority: .utility) {
                        // Don't start server-side preloads alongside the first stream request.
                        // Speculative downloads previously competed with audio for bandwidth.
                        do { try await Task.sleep(nanoseconds: 2_000_000_000) } catch { return }
                        guard !Task.isCancelled, clock.id == playingID else { return }
                        lastPreloadIDs = ids
                        lastPreloadAt = Date()
                        let covers = upcoming.prefix(3).compactMap {
                            CoverImagePipeline.coverURL(for: $0, origin: origin)
                        }
                        // Cover requests do not hold up the next-track audio preload.
                        // Cancel speculative art if a different song takes over.
                        let coverTask = Task(priority: .utility) {
                            await CoverImagePipeline.shared.prefetch(covers)
                        }
                        // Lyrics and small artwork are independent of the server's
                        // audio warmup. Fetch them early, while the current stream
                        // is starting, instead of waiting for a potentially slow
                        // preload endpoint.
                        let lyricTask = Task(priority: .utility) {
                            await lyrics.preload(Array(upcoming.prefix(2)), api: api, origin: origin)
                        }
                        defer { coverTask.cancel(); lyricTask.cancel() }
                        guard !Task.isCancelled, clock.id == playingID else { return }
                        // Only warm new audio after the current track is actually audible.
                        // Give slower mobile networks a short grace period.
                        for _ in 0..<24 {
                            guard !Task.isCancelled, clock.id == playingID else { return }
                            if NativePlayer.shared.snapshot(includeQueue: false)["audible"] as? Bool == true { break }
                            do { try await Task.sleep(nanoseconds: 250_000_000) } catch { return }
                        }
                        guard !Task.isCancelled, clock.id == playingID,
                              NativePlayer.shared.snapshot(includeQueue: false)["audible"] as? Bool == true else { return }
                        let remoteIDs = upcoming.filter { !self.isDownloaded($0) }.map(\.id)
                        if !remoteIDs.isEmpty {
                            let _: OK? = try? await api.request("/api/preload", method: "POST", body: ["ids": remoteIDs, "current_id": playingID], timeout: 10)
                        }
                        guard !Task.isCancelled, clock.id == playingID else { return }
                        await coverTask.value
                        await lyricTask.value
                    }
                }
            }
        }
        if state["audible"] as? Bool == true {
            if clock.current?._offline != true { listeningSeconds += elapsed }
            if let track = clock.current {
                MusicIdentityHistory.shared.record(track: track, seconds: elapsed, session: listeningSession,
                    origin: origin, owner: account?.id ?? "device")
            }
        }
        // Legacy server caps the first report at 30 s. Establish the session early,
        // then send at most once per minute or on pause / track change.
        let reportInterval: TimeInterval = acknowledgedListeningSession == listeningSession ? 60 : 25
        if (clock.playing && Date().timeIntervalSince(lastReport) >= reportInterval) || previousPlaying && !clock.playing { reportListening() }
        if previousPlaying && !clock.playing { savePlayback(force: true) } else { savePlayback() }
        if liveIsOwner && !liveBusy && hasNetworkPath &&
           Date().timeIntervalSince(liveLastWrite) > 6 {
            Task { await publishLiveSync(takeover: false) }
        }
        previousWave = state["wave"] as? Bool ?? false
        previousPlaying = clock.playing; listeningDuration = clock.duration; listeningPosition = clock.position
    }
    // Keep global catalog refreshes separate from small account-data refreshes.
    private var lastCatalogRefreshScope = ""
    private var lastCatalogRefreshUptime = -Double.infinity
    func refresh(forceCatalog: Bool = true) async {
        guard !deviceLimitReached, let owner = account?.id else { return }
        let client = api, server = origin, generation = sessionGeneration
        let network = networkGeneration
        await libraryRefresh.run { [weak self] in
            guard let self else { return }
            @MainActor func current() -> Bool {
                !Task.isCancelled && !self.deviceLimitReached && self.hasNetworkPath &&
                    self.networkGeneration == network && self.sessionGeneration == generation &&
                    self.account?.id == owner && self.origin == server
            }
            guard current() else { return }
            let scope = server.absoluteString + "|" + owner + "|" + generation.uuidString
            let catalogIsFresh = !self.catalog.isEmpty && self.lastCatalogRefreshScope == scope &&
                ProcessInfo.processInfo.systemUptime - self.lastCatalogRefreshUptime < 300
            var successes = 0
            var failures: [String] = []
            let likesAtStart = self.likeRevision
            let playlistsAtStart = self.playlists.map { $0.id + "|" + $0.name }
            let nasTask = Task { await self.refreshNASLibrary(client: client, scope: scope, owner: owner, server: server, generation: generation) }
            let artistTask = Task { await self.synchronizeSavedArtists() }
            defer { nasTask.cancel(); artistTask.cancel() }
            // Each response updates its own section immediately; a slow catalogue
            // must not hold back favourites or playlists.
            await LibraryRefreshCoordinator.load(tracks: {
                guard forceCatalog || !catalogIsFresh else { return }
                do {
                    let value: TrackResult = try await client.request("/api/tracks", timeout: 15)
                    guard current() else { return }
                    self.attributionRestoreTask?.cancel()
                    guard let corrected = await self.rebuildAttributionIndex(value.tracks), current() else { return }
                    let previous = self.favoriteDisplayTracks
                    self.catalog = corrected
                    self.lastCatalogRefreshScope = scope
                    self.lastCatalogRefreshUptime = ProcessInfo.processInfo.systemUptime
                    // Keep liked tracks that temporarily disappear from the catalog.
                    let savedIDs = Set(self.favoriteTrackDetails.map(\.id))
                    self.favoriteTrackDetails.append(contentsOf: previous.filter { !savedIDs.contains($0.id) })
                    self.persistFavoriteTrackDetails()
                    self.syncFavoriteDownloadsIfEnabled()
                    successes += 1
                    self.markServerReachable()
                    self.saveSessionSnapshot()
                } catch { if current() { failures.append(error.localizedDescription); self.handleDeviceLimit(error) } }
            }, likes: {
                do {
                    let revision = likesAtStart
                    let value: LikeResult
                    // /api/likes is the canonical membership list. A stale
                    // or incomplete NAS delta must not silently hide saved IDs.
                    do { value = try await client.request("/api/likes", timeout: 10) }
                    catch {
                        guard let state = await nasTask.value else { throw error }
                        value = LikeResult(ids: state.favorites)
                    }
                    guard current() else { return }
                    // A response started before a heart tap cannot restore a removed ID.
                    if revision == self.likeRevision {
                        self.applyFavoriteSnapshot(value.ids)
                    }
                    self.syncFavoriteDownloadsIfEnabled()
                    successes += 1
                    self.markServerReachable()
                    self.saveSessionSnapshot()
                } catch { if current() { failures.append(error.localizedDescription); self.handleDeviceLimit(error) } }
            }, playlists: {
                do {
                    let value: PlaylistResult
                    if let state = await nasTask.value { value = PlaylistResult(playlists: state.playlists) }
                    else { value = try await client.request("/api/playlists", timeout: 10) }
                    guard current(), self.playlists.map({ $0.id + "|" + $0.name }) == playlistsAtStart else { return }
                    self.playlists = value.playlists
                    self.ensureLibrarySearchIndex()
                    successes += 1
                    self.markServerReachable()
                    self.saveSessionSnapshot()
                } catch { if current() { failures.append(error.localizedDescription); self.handleDeviceLimit(error) } }
            })
            await artistTask.value
            guard current() else { return }
            // Persist known liked records before a future catalog refresh can
            // drop them. Resolve missing metadata through the existing shared
            // track endpoint, without removing the user's saved likes.
            let known = self.favoriteDisplayTracks
            self.favoriteTrackDetails = known
            self.persistFavoriteTrackDetails()
            self.recoverMissingFavorites()
            guard current() else { return }
            self.syncFavoriteDownloadsIfEnabled()
            if successes == 0 {
                // One failed library refresh does not override a healthy API
                // ping. The connection watcher is the only outage authority.
                if self.catalog.isEmpty { self.error = failures.first }
            }
        }
    }
    private var favoriteRecoveryTask: Task<Void, Never>?
    private var favoriteRecoveryScope = ""
    private var favoriteRecoveryTicket = UUID()

    // Recover every absent record, not only the first 12 on each refresh.
    // The Rust planner keeps the user's order and deduplicates requests.
    // Fetches never block the main library refresh or the render thread.
    private func recoverMissingFavorites() {
        guard let owner = account?.id, hasNetworkPath, !deviceLimitReached else { return }
        let server = origin, generation = sessionGeneration, client = api
        let scope = server.absoluteString + "|" + owner + "|" + generation.uuidString
        if favoriteRecoveryScope == scope, favoriteRecoveryTask != nil { return }
        favoriteRecoveryTask?.cancel()
        let known = favoriteDisplayTracks.map(\.id)
        let all = Array(likes).sorted()
        #if NW_RUST_CORE
        var tokens = RustLogicTokens(all)
        let ordered = favoriteOrder + all
        let ids = tokens.tokens(ordered)
        let available = tokens.tokens(known)
        let members = tokens.tokens(all)
        var out = [UInt64](repeating: 0, count: all.count)
        let count = ids.withUnsafeBufferPointer { input in
            available.withUnsafeBufferPointer { have in
                members.withUnsafeBufferPointer { wanted in
                    out.withUnsafeMutableBufferPointer { result in
                        nw_favorite_missing(input.baseAddress, input.count, have.baseAddress, have.count,
                            wanted.baseAddress, wanted.count, result.baseAddress, result.count)
                    }
                }
            }
        }
        let missing = out.prefix(count).compactMap { tokens.name($0) }
        #else
        let have = Set(known)
        var seen = Set<String>()
        let missing = (favoriteOrder + all).filter { likes.contains($0) && !have.contains($0) && seen.insert($0).inserted }
        #endif
        // Shared-track IDs are safe URL segments. Try all supported IDs,
        // including older non-hex IDs; unsupported records are not unliked.
        let idsToFetch = missing.filter { id in
            !id.hasPrefix("local_") && !id.isEmpty && id.utf8.count <= 100 &&
                id.utf8.allSatisfy { b in (48...57).contains(b) || (65...90).contains(b) || (97...122).contains(b) || b == 45 || b == 95 }
        }
        guard !idsToFetch.isEmpty else { favoriteRecoveryTask = nil; return }
        let ticket = UUID()
        favoriteRecoveryTicket = ticket; favoriteRecoveryScope = scope
        favoriteRecoveryTask = Task(priority: .utility) { [weak self] in
            guard let self else { return }
            defer { if self.favoriteRecoveryTicket == ticket { self.favoriteRecoveryTask = nil } }
            @MainActor func current() -> Bool {
                !Task.isCancelled && self.favoriteRecoveryTicket == ticket &&
                self.account?.id == owner && self.origin == server && self.sessionGeneration == generation &&
                self.hasNetworkPath && !self.deviceLimitReached
            }
            // Limit parallel connections rather than total recovered songs.
            for start in stride(from: 0, to: idsToFetch.count, by: 6) {
                guard current() else { return }
                let alreadyKnown = Set(self.favoriteDisplayTracks.map(\.id))
                let batch = idsToFetch[start..<min(start + 6, idsToFetch.count)].filter {
                    self.likes.contains($0) && !alreadyKnown.contains($0)
                }
                if batch.isEmpty { continue }
                let recovered = await withTaskGroup(of: Track?.self, returning: [Track].self) { group in
                    for id in batch {
                        group.addTask {
                            let value: TrackResult? = try? await client.request("/api/shared-track/" + id, timeout: 8, retry: false)
                            return value?.tracks.first { $0.id == id }
                        }
                    }
                    var found: [Track] = []
                    for await track in group { if let track { found.append(track) } }
                    return found
                }
                guard current() else { return }
                let valid = recovered.filter { self.likes.contains($0.id) }
                if !valid.isEmpty {
                    let corrected = await self.catalogUpdatedOffMain(valid)
                    guard current() else { return }
                    let eligible = corrected.filter { self.likes.contains($0.id) }
                    let incoming = Set(eligible.map(\.id))
                    self.favoriteTrackDetails.removeAll { incoming.contains($0.id) }
                    self.favoriteTrackDetails.append(contentsOf: eligible)
                    self.persistFavoriteTrackDetails()
                }
            }
            if current() { self.syncFavoriteDownloadsIfEnabled(force: true) }
        }
    }

    private func finishAuthentication(_ response: EmailAuthResponse) async throws -> Bool {
        #if NW_RUST_CORE
        let decision = nw_auth_result(response.challenge != nil, response.user != nil)
        if decision == 1, let challenge = response.challenge {
            emailChallenge = challenge
            return false
        }
        guard decision == 2, let user = response.user else { throw APIError(message: "Сервер не подтвердил вход") }
        #else
        if let challenge = response.challenge {
            emailChallenge = challenge
            return false
        }
        guard let user = response.user else { throw APIError(message: "Сервер не подтвердил вход") }
        #endif
        cancelWavePreparation()
        waveStarterHistory.removeAll()
        sessionGeneration = UUID()
        starting = false
        snapshotSaveTask?.cancel()
        libraryRefresh.cancel()
        connectionCheck?.cancel()
        connectionCheck = nil
        connectionCheckGeneration = UUID()
        if account?.id != user.id {
            clearDeviceLimit()
            NativePlayer.shared.stop()
            catalog = []; likes = []; favoriteOrder = []; playlists = []; lastWave = []; results = []
            searchTask?.cancel(); artistSearchTask?.cancel(); searchGeneration = UUID(); searchCache = [:]; artistResults = []; artistSearchCache = [:]
        }
        account = user
        restoreFavoriteTrackDetails()
        restoreCachedProfile()
        restoreAutoFavoritesSetting()
        emailChallenge = nil
        cacheAccount()
        await api.setCSRF(response.csrf)
        await registerAccountDevice()
        let signedInGeneration = sessionGeneration
        Task { [weak self] in
            guard let self, self.sessionGeneration == signedInGeneration else { return }
            await self.refreshProfile()
        }
        restoreSessionSnapshot()
        // AuthSheet closes after its animated success confirmation.
        restorePlayback()
        startLiveSync()
        prepareNextWaveIfNeeded()
        // Present the authenticated session immediately while the library refreshes.
        let generation = sessionGeneration
        Task { [weak self] in
            guard let self, self.sessionGeneration == generation else { return }
            await self.refresh(forceCatalog: false)
        }
        if let id = pendingSharedTrackID {
            pendingSharedTrackID = nil
            await openSharedTrack(id)
        }
        return true
    }

    func authenticate(email: String, password: String, register: Bool) async -> Bool {
        error = nil
        emailChallenge = nil
        do {
            let response: EmailAuthResponse = try await api.request(register ? "/api/register" : "/api/login",
                method: "POST", body: ["email": email, "password": password, "supports_email_codes": true])
            return try await finishAuthentication(response)
        } catch { self.error = error.localizedDescription; return false }
    }

    func confirmEmailCode(_ code: String) async -> Bool {
        error = nil
        guard let challenge = emailChallenge else { return false }
        do {
            let path = challenge.action == "register" ? "/api/register" : "/api/login"
            let response: EmailAuthResponse = try await api.request(path, method: "POST",
                body: ["challenge_id": challenge.id, "code": code])
            return try await finishAuthentication(response)
        } catch { self.error = error.localizedDescription; return false }
    }

    func resendEmailCode() async {
        error = nil
        guard let challenge = emailChallenge else { return }
        do {
            let path = challenge.action == "register" ? "/api/register" : "/api/login"
            let response: EmailAuthResponse = try await api.request(path, method: "POST",
                body: ["challenge_id": challenge.id, "resend": true])
            guard let next = response.challenge else { throw APIError(message: "Не удалось запросить код") }
            emailChallenge = next
        } catch { self.error = error.localizedDescription }
    }

    func logout() async {
        do {
            let _: OK = try await api.request("/api/logout", method: "POST")
            cancelWavePreparation()
            waveStarterHistory.removeAll()
            NativePlayer.shared.stop(); preloadTask?.cancel(); preloadTask = nil; lastPreloadIDs = []; lastPreloadAt = .distantPast; searchTask?.cancel(); artistSearchTask?.cancel(); searchGeneration = UUID(); searchCache = [:]; artistResults = []; artistSearchCache = [:]
            sessionGeneration = UUID(); starting = false; snapshotSaveTask?.cancel(); libraryRefresh.cancel()
            connectionCheck?.cancel(); connectionCheck = nil; connectionCheckGeneration = UUID(); sessionReady = false
            stopLiveSync()
            accountDevices = []; accountDeviceNotice = ""; accountDeviceSupported = false
            clearDeviceLimit(); deviceAccessChecking = false; deviceRegistrationRevision = UUID()
            await api.clearDeviceSession()
            account = nil; profileNickname = ""; profileAvatar = nil; restoreAutoFavoritesSetting(); mixRecentIDs = []; cacheAccount(); catalog = []; results = []; likes = []; favoriteOrder = []; favoriteTrackDetails = []; indexedPlaylistTracks = []; playlists = []; lastWave = []; query = ""; await api.setCSRF(nil)
            favoriteRecoveryTask?.cancel(); favoriteRecoveryTask = nil; favoriteRecoveryTicket = UUID()
            authPresented = true
        } catch { self.error = error.localizedDescription }
    }
    private func refreshSearchArtists(for text: String, generation: UUID) {
        searchArtistSuggestionTask?.cancel()
        // Derive short chip lists in the background. The old SwiftUI View ran
        // regular expressions across the entire catalogue on every redraw.
        let visibleTracks = Array(results.prefix(180))
        let directory = Array(artistResults.prefix(16))
        searchArtistSuggestionTask = Task(priority: .utility) {
            let suggestions = await Task.detached(priority: .utility) {
                let names = ArtistNames.matches(query: text, tracks: visibleTracks)
                let byKey = Dictionary(directory.map { (ArtistNames.normalized($0.name), $0) },
                                       uniquingKeysWith: { first, _ in first })
                var seen = Set<String>()
                let queryKey = ArtistNames.normalized(text)
                let matching = directory.filter { ArtistNames.normalized($0.name).contains(queryKey) }
                let local = names.map { name in
                    let key = ArtistNames.normalized(name)
                    return byKey[key] ?? ArtistDirectoryItem(
                        id: key, name: name, image_url: nil,
                        track_count: nil, source: nil)
                }
                return Array((matching + local).filter { seen.insert(ArtistNames.normalized($0.name)).inserted }.prefix(16))
            }.value
            guard !Task.isCancelled, generation == searchGeneration else { return }
            if searchArtistSuggestions != suggestions {
                searchArtistSuggestions = suggestions
            }
        }
    }
    private func ensureLibrarySearchIndex() {
        let keys = playlists.prefix(65).compactMap { playlistCacheKey($0.id) }
        let diskScope = origin.absoluteString
        let scope = (account?.id ?? "guest") + "|" + origin.absoluteString + "|" + keys.joined(separator: "|")
        guard librarySearchIndexScope != scope else { return }
        librarySearchIndexScope = scope
        librarySearchIndexTask?.cancel()
        indexedPlaylistTracks = []
        indexedPlaylistIDs = []
        librarySearchIndexTask = Task(priority: .utility) {
            let loaded = await Task.detached(priority: .utility) { () -> [Track] in
                var seen = Set<String>(), result: [Track] = []
                for key in keys {
                    if Task.isCancelled { break }
                    guard let data = LocalFirstCache.playlists.read(diskScope + "|" + key) ?? UserDefaults.standard.data(forKey: key),
                          let tracks = try? JSONDecoder().decode([Track].self, from: data)
                    else { continue }
                    for track in tracks.prefix(2000) {
                        if seen.insert(track.id).inserted { result.append(track) }
                    }
                }
                return result
            }.value
            guard !Task.isCancelled, librarySearchIndexScope == scope else { return }
            indexedPlaylistIDs = Set(loaded.map(\.id))
            let corrected = await catalogUpdatedOffMain(loaded)
            guard !Task.isCancelled, librarySearchIndexScope == scope else { return }
            indexedPlaylistTracks = corrected
            recoverMissingFavorites()
            if screen == .search && query.trimmingCharacters(in: .whitespacesAndNewlines).count >= 2 {
                // A disk index finishing must not cancel an in-flight provider request.
                if searchTask != nil { searchIndexRefreshPending = true }
                else if searchDebounceTask == nil { mergeIndexedSearchResults(for: query, generation: searchGeneration) }
            }
        }
    }

    private func mergeIndexedSearchResults(for raw: String, generation: UUID) {
        searchIndexMergeTask?.cancel()
        let text = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard text.count >= 2, screen == .search else { return }
        let hidden = catalogHidden("search")
        let previous = results
        let owned = likes.union(indexedPlaylistIDs)
        let candidates = previous + indexedPlaylistTracks
        let ranks = Dictionary(previous.enumerated().map { ($0.element.id, $0.offset) }, uniquingKeysWith: { first,_ in first })
        searchIndexMergeTask = Task {
            let worker = Task.detached(priority: .userInitiated) {
                NightwellSearch.ordered(candidates.filter { !hidden.contains($0.id) }, query: text,
                    priorityIDs: owned, providerRanks: ranks, id: { $0.id }, title: { $0.title }, artist: { $0.artist })
            }
            let matches = await withTaskCancellationHandler(operation: { await worker.value }, onCancel: { worker.cancel() })
            guard !Task.isCancelled, generation == searchGeneration, screen == .search else { return }
            let currentHidden = catalogHidden("search")
            let visible = matches.filter { !currentHidden.contains($0.id) }
            if results != visible { results = visible; refreshSearchArtists(for: text, generation: generation) }
            let key = text.folding(options: [.caseInsensitive, .diacriticInsensitive], locale: .current)
            if searchCompletedAt[key] != nil { searchCache[key] = visible }
            if !visible.isEmpty && searchMessage.contains("Совпадений пока нет") { searchMessage = "" }
        }
    }

    func scheduleSearch() {
        // A separate debounce means typing never scans the catalogue or forces
        // 100+ image rows to refresh for each individual keyboard event.
        searchDebounceTask?.cancel(); searchDebounceTask = nil
        searchTask?.cancel(); searchTask = nil
        searchIndexMergeTask?.cancel(); searchIndexRefreshPending = false
        artistSearchTask?.cancel()
        searchArtistSuggestionTask?.cancel()
        searchGeneration = UUID()
        let expected = query
        if expected.trimmingCharacters(in: .whitespacesAndNewlines).count < 2 {
            search()
            return
        }
        searchDebounceTask = Task { [weak self] in
            try? await Task.sleep(nanoseconds: 100_000_000)
            guard !Task.isCancelled, let self, self.query == expected,
                  self.screen == .search else { return }
            self.search()
        }
    }
    func search() {
        guard !deviceLimitReached else { return }
        ensureLibrarySearchIndex()
        searchDebounceTask?.cancel(); searchDebounceTask = nil
        searchTask?.cancel(); searchTask = nil; artistSearchTask?.cancel(); searchArtistSuggestionTask?.cancel()
        searchIndexMergeTask?.cancel(); searchIndexRefreshPending = false
        searchGeneration = UUID()
        let generation = searchGeneration, text = query.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else {
            results = []; artistResults = []; searchArtistSuggestions = []
            searchMessage = "Введи название трека или исполнителя"
            return
        }
        guard text.count >= 2 else {
            results = []; artistResults = []; searchArtistSuggestions = []
            searchMessage = "Введи ещё один символ"
            return
        }
        let cacheKey = text.folding(options: [.caseInsensitive, .diacriticInsensitive], locale: .current)
        let priorityIDs = likes.union(indexedPlaylistIDs)
        let initialHiddenSearch = catalogHidden("search")
        let cached = (searchCache[cacheKey] ?? []).filter { !initialHiddenSearch.contains($0.id) }
        let now = ProcessInfo.processInfo.systemUptime
        let wanted = NightwellSearch.Query(text)
        let freshSearch = cached.contains { wanted.score(title:$0.title,artist:$0.artist) >= 9000 } && now - (searchCompletedAt[cacheKey] ?? -Double.infinity) < 90
        let freshArtists = artistSearchCache[cacheKey] != nil &&
            now - (artistSearchCompletedAt[cacheKey] ?? -Double.infinity) < 600
        let cachedRanks = Dictionary(cached.enumerated().map { ($0.element.id,$0.offset) },
                                     uniquingKeysWith: { first,_ in first })
        results = NightwellSearch.ordered(cached,query:text,priorityIDs:priorityIDs,providerRanks:cachedRanks,
            id: { $0.id },title: { $0.title },artist: { $0.artist })
        artistResults = artistSearchCache[cacheKey] ?? []
        refreshSearchArtists(for: text, generation: generation)
        searchMessage = results.isEmpty ? "Ищем треки…" : ""
        if account != nil && hasNetworkPath && !freshArtists && text.count >= 2 {
            let encodedArtist = text.addingPercentEncoding(
                withAllowedCharacters: .urlQueryAllowed.subtracting(CharacterSet(charactersIn: "&+=?#"))) ?? ""
            artistSearchTask = Task {
                do {
                    let found: ArtistDirectoryResults = try await api.request(
                        "/api/artists?q=" + encodedArtist + "&limit=16", timeout: 9)
                    guard !Task.isCancelled, generation == searchGeneration else { return }
                    artistResults = found.artists
                    refreshSearchArtists(for: text, generation: generation)
                    if artistSearchCache.count >= 20 { artistSearchCache.removeAll(keepingCapacity: true); artistSearchCompletedAt.removeAll(keepingCapacity: true) }
                    artistSearchCache[cacheKey] = found.artists
                    artistSearchCompletedAt[cacheKey] = ProcessInfo.processInfo.systemUptime
                } catch {
                    // Older servers continue to use local artist matches.
                }
            }
        }
        searchTask = Task {
            defer {
                if generation == searchGeneration {
                    searchTask = nil
                    if searchIndexRefreshPending {
                        searchIndexRefreshPending = false
                        mergeIndexedSearchResults(for: text, generation: generation)
                    }
                }
            }
            do {
                try Task.checkCancellation()
                let client = api
                let online = hasNetworkPath
                let canUseFast = online && account != nil && !freshSearch
                let owned = priorityIDs
                let localCatalog = catalog, localPlaylists = indexedPlaylistTracks
                let localFavorites = favoriteTrackDetails, favoriteIDs = likes
                let allowed = CharacterSet.urlQueryAllowed.subtracting(CharacterSet(charactersIn: "&+=?#"))
                let encoded = text.addingPercentEncoding(withAllowedCharacters: allowed) ?? ""
                var pool = NightwellSearch.Pool<Track>()
                pool.mergeProvider(cached, queryPriority: Int.max, id: { $0.id })
                var requests = NightwellSearch.RequestPlan(queries: NightwellSearch.queries(text))
                let firstRequest = online && !freshSearch ? requests.next(now: ProcessInfo.processInfo.systemUptime) : nil
                var visibilityChanged = false
                var primaryIDs = Set<String>()

                // Do not serialize local ranking, catalog policy, server index and
                // the first literal provider call. Publish each completed preview.
                await withTaskGroup(of: SearchPreview.self) { group in
                    group.addTask(priority: .userInitiated) {
                        let local = (localCatalog + localPlaylists + localFavorites.filter { favoriteIDs.contains($0.id) })
                            .filter { !initialHiddenSearch.contains($0.id) }
                        return .local(NightwellSearch.ordered(local, query: text, priorityIDs: owned, limit: 140,
                            localOnly: true, id: { $0.id }, title: { $0.title }, artist: { $0.artist }))
                    }
                    if online {
                        group.addTask { [weak self] in
                            .visibility(await self?.refreshCatalogVisibility() ?? false)
                        }
                    }
                    if canUseFast {
                        group.addTask {
                            let indexed: TrackResult? = try? await client.request(
                                "/api/search/fast?q=" + encoded, timeout: 1.8, retry: false)
                            return .fast(indexed)
                        }
                    }
                    if let firstRequest {
                        group.addTask {
                            let response: TrackResult? = try? await client.request(firstRequest.path, timeout: 12, retry: false)
                            return .primary(response)
                        }
                    }
                    for await preview in group {
                        guard !Task.isCancelled, generation == searchGeneration else { group.cancelAll(); return }
                        let hidden = catalogHidden("search")
                        switch preview {
                        case .local(let local):
                            pool.mergeLocal(local.filter { !hidden.contains($0.id) }, id: { $0.id })
                        case .fast(let indexed):
                            guard let indexed else { continue }
                            // The slower local/fast preview must not overwrite
                            // the newer literal provider's metadata.
                            pool.mergeProvider(catalogUpdated(indexed.tracks).filter { !hidden.contains($0.id) && !primaryIDs.contains($0.id) },
                                queryPriority: Int.max - 1, id: { $0.id })
                        case .primary(let response):
                            guard let firstRequest else { continue }
                            guard let response else {
                                requests.failed(firstRequest, now: ProcessInfo.processInfo.systemUptime)
                                continue
                            }
                            let incoming = catalogUpdated(response.tracks).filter { !hidden.contains($0.id) }
                            primaryIDs = Set(incoming.map(\.id))
                            pool.mergeProvider(incoming, queryPriority: firstRequest.priority, id: { $0.id })
                            requests.received(firstRequest, pending: response.search_pending == true || response.search_limited == true,
                                retryAfter: response.search_retry_after,
                                relevant: incoming.contains { wanted.score(title: $0.title, artist: $0.artist) >= 9000 },
                                now: ProcessInfo.processInfo.systemUptime)
                        case .visibility(let changed):
                            visibilityChanged = changed
                            if !changed { continue }
                        }
                        let candidates = pool.all.filter { !hidden.contains($0.id) }, ranks = pool.providerRanks
                        let worker = Task.detached(priority: .userInitiated) {
                            NightwellSearch.ordered(candidates, query: text, priorityIDs: owned, providerRanks: ranks,
                                id: { $0.id }, title: { $0.title }, artist: { $0.artist })
                        }
                        let ranked = await withTaskCancellationHandler(operation: { await worker.value }, onCancel: { worker.cancel() })
                        guard !Task.isCancelled, generation == searchGeneration else { group.cancelAll(); return }
                        let currentHidden = catalogHidden("search")
                        let visible = ranked.filter { !currentHidden.contains($0.id) }
                        if results != visible {
                            results = visible
                            refreshSearchArtists(for: text, generation: generation)
                        }
                        if !visible.isEmpty { searchMessage = "" }
                    }
                }
                try Task.checkCancellation()
                guard generation == searchGeneration else { return }
                if (freshSearch && !visibilityChanged) || !online {
                    searchMessage = results.isEmpty ? "Нет сохранённых совпадений" : ""
                    return
                }
                searchMessage = results.isEmpty ? "Ищем полные версии…" : "Ищем ещё треки…"
                var previousCandidates = pool.all
                var previousRanks = pool.providerRanks
                while let request = requests.next(now:ProcessInfo.processInfo.systemUptime) {
                    try Task.checkCancellation()
                    if request.delay > 0 {
                        try await Task.sleep(nanoseconds:UInt64(request.delay * 1_000_000_000))
                    }
                    do {
                        let response: TrackResult = try await client.request(request.path,timeout:12,retry:false)
                        guard generation == searchGeneration, !Task.isCancelled else { return }
                        let hiddenSearch = catalogHidden("search")
                        let incoming = catalogUpdated(response.tracks).filter { !hiddenSearch.contains($0.id) }
                        pool.mergeProvider(incoming,queryPriority:request.priority,id: { $0.id })
                        let candidates = pool.all.filter { !hiddenSearch.contains($0.id) }
                        let providerRanks = pool.providerRanks
                        if candidates != previousCandidates || providerRanks != previousRanks {
                            previousCandidates = candidates
                            previousRanks = providerRanks
                            let rankingTask = Task.detached(priority: .userInitiated) {
                                NightwellSearch.ordered(candidates,query:text,priorityIDs:owned,providerRanks:providerRanks,
                                    id: { $0.id },title: { $0.title },artist: { $0.artist })
                            }
                            let visible = await withTaskCancellationHandler(operation: { await rankingTask.value },
                                onCancel: { rankingTask.cancel() })
                            guard generation == searchGeneration, !Task.isCancelled else { return }
                            let currentHidden = catalogHidden("search")
                            let filtered = visible.filter { !currentHidden.contains($0.id) }
                            if results != filtered {
                                results = filtered
                                refreshSearchArtists(for:text,generation:generation)
                            }
                        }
                        let relevant = incoming.contains { wanted.score(title:$0.title,artist:$0.artist) >= 9000 }
                        requests.received(request,pending:response.search_pending == true || response.search_limited == true,
                            retryAfter:response.search_retry_after,relevant:relevant,
                            now:ProcessInfo.processInfo.systemUptime)
                        searchMessage = response.search_message ?? ""
                    } catch is CancellationError { throw CancellationError() }
                      catch {
                        try Task.checkCancellation()
                        guard generation == searchGeneration else { return }
                        requests.failed(request,now:ProcessInfo.processInfo.systemUptime)
                    }
                }
                guard generation == searchGeneration, !Task.isCancelled else { return }
                if requests.isComplete {
                    searchCache[cacheKey] = results
                    searchCompletedAt[cacheKey] = ProcessInfo.processInfo.systemUptime
                    if searchCache.count > 64, let key = searchCache.keys.first(where: { $0 != cacheKey }) {
                        searchCache.removeValue(forKey: key)
                        searchCompletedAt.removeValue(forKey: key)
                    }
                    searchMessage = results.isEmpty ? "Совпадений пока нет. Попробуй название вместе с исполнителем" : ""
                } else {
                    searchMessage = "Не все источники завершили поиск. Можно повторить запрос"
                }
            } catch is CancellationError { } catch let failure as URLError where failure.code == .cancelled { }
            catch { if generation == searchGeneration { searchMessage = error.localizedDescription } }
        }
    }

    func leaveSearch() {
        searchDebounceTask?.cancel(); searchDebounceTask = nil
        searchTask?.cancel(); searchTask = nil; artistSearchTask?.cancel()
        searchIndexMergeTask?.cancel(); searchIndexRefreshPending = false
        searchArtistSuggestionTask?.cancel()
        searchGeneration = UUID()
        if !searchArtistSuggestions.isEmpty { searchArtistSuggestions = [] }
    }
    // Resolve a shared track URL to the catalogue and start native playback.
    func openSharedTrack(_ id: String) async {
        guard id.count == 32, id.allSatisfy({ $0.isHexDigit }) else { return }
        if !sessionReady { pendingSharedTrackID = id; return }
        if account == nil {
            authPresented = true
            pendingSharedTrackID = id
            return
        }
        let track: Track?
        if let existing = catalog.first(where: { $0.id.lowercased() == id.lowercased() }) {
            track = existing
        } else {
            do {
                let result: TrackResult = try await api.request("/api/shared-track/" + id)
                track = result.tracks.first(where: { $0.id.lowercased() == id.lowercased() })
            } catch {
                self.error = "Не удалось загрузить трек по ссылке: " + error.localizedDescription
                return
            }
        }
        guard let track else {
            error = "Трек из ссылки не найден в каталоге"
            return
        }
        play(track, in: [track])
    }
    private var pendingSharedTrackID: String?
    // Use the same download/authentication checks for starting playback and
    // requesting a song without replacing the active source queue.
    private func playbackSelection(_ track: Track, downloaded: [String: Track]) -> Track? {
        let selected = downloaded[track.id] ?? track
        let scope = selected._offline_account ?? account?.id ?? "device"
        let damaged = selected._offline == true &&
            OfflineStore.audio(origin: origin, account: scope, id: selected.id) == nil
        if damaged && (selected.id.hasPrefix("local_") || account == nil || !hasNetworkPath) {
            error = "Скачанный файл повреждён или удалён. Подключись к интернету и скачай его снова."
            return nil
        }
        if account == nil && selected._offline != true { authPresented = true; return nil }
        if damaged {
            error = "Офлайн-копия недоступна. Воспроизводим через интернет. Загрузи трек повторно."
        }
        // The actual file was already checked above. Do not validate twice.
        if damaged {
            var remote = selected
            remote._offline = false
            remote._offline_account = nil
            return remote
        }
        return selected
    }

    private func verifiedPlaybackTrack(_ candidate: Track) -> Track {
        guard candidate._offline == true else { return candidate }
        let owner = candidate._offline_account ?? account?.id ?? "device"
        guard OfflineStore.audio(origin: origin, account: owner, id: candidate.id) == nil else { return candidate }
        var remote = candidate
        remote._offline = false
        remote._offline_account = nil
        return remote
    }

    @discardableResult
    func enqueue(_ track: Track, next: Bool = false) -> Bool {
        let downloaded = downloadedByID
        guard let selected = playbackSelection(track, downloaded: downloaded) else { return false }
        let player = NativePlayer.shared
        let state = player.snapshot(includeQueue: false)
        if (state["id"] as? String ?? "").isEmpty {
            // Build an initially paused queue. Enqueue is never Play.
            player.prepare(["id": selected.id, "queue": [selected.dictionary],
                            "account": account?.id ?? "device"], origin: origin,
                           cookies: HTTPCookieStorage.shared.cookies(for: origin) ?? [])
        } else {
            guard state["id"] as? String != selected.id else {
                showQueueNotice("Этот трек уже играет")
                return false
            }
            guard state["nextPreparing"] as? Bool != true else {
                showQueueNotice("Дождись переключения трека и добавь ещё раз")
                return false
            }
            guard player.enqueue(selected.dictionary, next: next) else {
                showQueueNotice("Очередь заполнена — сначала прослушай несколько треков")
                return false
            }
        }
        clock.sync()
        savePlayback(force: true)
        // Editing a local queue must not steal playback from another device.
        Task { await publishLiveSync(takeover: false) }
        showQueueNotice(next ? "Будет играть следующим" : "Добавлено в очередь")
        return true
    }

    private func showQueueNotice(_ text: String) {
        queueNoticeTask?.cancel()
        queueNotice = text
        queueNoticeTask = Task { [weak self] in
            do { try await Task.sleep(nanoseconds: 2_500_000_000) } catch { return }
            self?.queueNotice = ""
        }
    }

    func play(_ track: Track, in queue: [Track], wave: Bool = false,
              seedArtists: [String] = [], waveAudio: WaveStartupAudio? = nil,
              holidayWave: Bool = false) {
        let selectionUptime = ProcessInfo.processInfo.systemUptime
        // Reuse the downloaded audio for tracks listed in favorites or playlists.
        let downloaded = downloadedByID
        guard let selected = playbackSelection(track, downloaded: downloaded) else { return }
        if deviceLimitReached && downloaded[selected.id] == nil {
            error = deviceLimitMessage
            return
        }
        // Old restored queues may contain an _offline marker for a file that no
        // longer exists. Fall back to the online source instead of silence.
        let permittedQueue = deviceLimitReached ? queue.filter { downloaded[$0.id] != nil } : queue
        // Bound the metadata work before mapping a large library. The Rust
        // window always includes the selected track and as many following rows
        // as possible within the existing native queue capacity.
        let selectionOffset = permittedQueue.firstIndex(where: { $0.id == selected.id }) ?? 0
        let window = Int(nw_audio_queue_start(permittedQueue.count, selectionOffset, 1000))
        let correctedSelection = catalogUpdated([selected]).first ?? selected
        let updates = catalogSyncSnapshot().tracks
        let localQueue = permittedQueue.dropFirst(window).prefix(1000).map { item -> Track in
            if item.id == selected.id { return correctedSelection }
            if let local = downloaded[item.id] { return updates[local.id].map { local.catalogUpdated($0) } ?? local }
            // The verified library snapshot is enough for upcoming entries;
            // the player validates the actual file when that entry is opened.
            var remote = item
            if remote._offline == true && !remote.id.hasPrefix("local_") {
                remote._offline = false; remote._offline_account = nil
            }
            return updates[remote.id].map { remote.catalogUpdated($0) } ?? remote
        }
        let player = NativePlayer.shared
        player.prepare(["id": selected.id, "account": account?.id ?? "device", "wave": wave, "holiday_wave": holidayWave, "wave_seed_artists": seedArtists, "wave_preferences": WaveSettings.read(origin, account?.id ?? "device").dictionary], origin: origin, cookies: HTTPCookieStorage.shared.cookies(for: origin) ?? [], typedQueue: localQueue, waveAudio: waveAudio, startPlaying: true, selectionUptime: selectionUptime)
        // Apply reference-index corrections away from the tap path, without
        // replacing the audio item or disturbing subsequent queue edits.
        let revision = player.queueRevision, scope = catalogVisibilityScope
        let selectedQueue = localQueue
        Task(priority: .utility) { [weak self] in
            guard let self else { return }
            let corrected = await self.catalogUpdatedOffMain(selectedQueue)
            guard !Task.isCancelled, self.catalogVisibilityScope == scope,
                  player.queueRevision == revision, !corrected.isEmpty else { return }
            let changes = zip(selectedQueue, corrected).filter { $0.0 != $0.1 }.map { ($0.1.id, $0.1) }
            player.applyCatalogMetadata(Dictionary(changes, uniquingKeysWith: { first, _ in first }))
        }
        Task { await publishLiveSync(takeover: true) }
    }
    func rhythm(around track: Track) async {
        await playSeededRhythm(seeds: [track], startWithSeed: track)
    }

    // Favorites use the same genre/artist-aware ranking as a playlist mix.
    // This method works on the already ordered local snapshot, without a
    // redundant server round trip for hundreds of liked tracks.
    func rhythm(around favorites: [Track]) async {
        guard !favorites.isEmpty else {
            error = "В избранном пока нет треков для подборки."
            return
        }
        await playSeededRhythm(seeds: favorites, startWithSeed: nil)
    }

    func rhythm(around playlist: Playlist) async {
        guard account != nil else { authPresented = true; return }
        do {
            let songs = try await playlistTracks(playlist.id)
            guard !songs.isEmpty else {
                error = "В плейлисте нет треков для подбора похожей музыки."
                return
            }
            await playSeededRhythm(seeds: songs, startWithSeed: nil)
        } catch {
            self.error = "Не получилось прочитать плейлист: " + error.localizedDescription
        }
    }

    private func playSeededRhythm(seeds: [Track], startWithSeed: Track?) async {
        guard !deviceLimitReached else { error = deviceLimitMessage; return }
        guard account != nil else { authPresented = true; return }
        guard !loading else { return }
        guard !seeds.isEmpty else { return }
        loading = true
        defer { loading = false }
        let owner = account?.id
        let blocked = blockedArtists
        await refreshCatalogVisibility(force: true)
        guard owner == account?.id else { return }
        let hidden = hiddenRecommendationIDs.union(catalogHidden("recommendations"))
        var songs = catalog
        songs.append(contentsOf: results)
        songs.append(contentsOf: offline)
        songs.append(contentsOf: favoriteTrackDetails)
        songs.append(contentsOf: indexedPlaylistTracks)
        songs.append(contentsOf: lastWave)
        songs.append(contentsOf: clock.queue)
        let preferenceArtists = NightwellSeededRhythm.artists(seeds)
        let seedCopy = Array(seeds.prefix(400))
        func rank(_ pool: [Track]) async -> [Track] {
            await Task.detached(priority: .userInitiated) {
                NightwellSeededRhythm.ranked(
                    candidates: pool, seeds: seedCopy,
                    hidden: hidden, blockedArtists: blocked)
            }.value
        }
        var picked = await rank(songs)
        if picked.count < 25 {
            // One existing recommendation request only: avoid searching the
            // provider independently for every song in a large playlist.
            var query = URLComponents()
            query.path = "/api/wave"
            let settings = WaveSettings.read(origin, owner ?? "device")
            let seedIDs: [String] = seedCopy.prefix(100).map { $0.id }
            let candidateIDs: [String] = picked.prefix(70).map { $0.id }
            let skip = Array(Set(seedIDs + candidateIDs))
            query.queryItems = [
                URLQueryItem(name: "exclude", value: skip.joined(separator: ",")),
                URLQueryItem(name: "artists", value: preferenceArtists.joined(separator: ","))
            ] + WaveSettings.keys.map { URLQueryItem(name: $0, value: settings.dictionary[$0]) }
            if let path = query.string {
                do {
                    let response: TrackResult = try await api.request(path, timeout: 15)
                    picked = await rank(songs + response.tracks)
                } catch {
                    // Usable on-device results still work without a connection.
                }
            }
        }
        guard !Task.isCancelled, account?.id == owner else { return }
        if let seed = startWithSeed {
            let others = picked.filter { $0.id != seed.id }
            guard !others.isEmpty else {
                error = "Не удалось подобрать похожие треки. Попробуй другую песню."
                return
            }
            play(seed, in: [seed] + others, wave: true, seedArtists: preferenceArtists)
        } else if let first = picked.first {
            play(first, in: picked, wave: true, seedArtists: preferenceArtists)
        } else {
            error = "Для этого плейлиста не нашлось похожих треков в доступном каталоге."
        }
    }

    func applyWaveSettings(_ value: WaveSettings) async throws {
        guard let id = account?.id else { authPresented = true; throw APIError(message: "Войди в аккаунт") }
        guard !loading else { throw APIError(message: "Дождись завершения текущей подборки") }
        // Seasonal mode uses the existing search API, including cached and
        // downloaded songs, and needs no new server-side option.
        if !value.holidayEnabled && hasNetworkPath {
            do {
                let capabilities: WaveOptionsResponse = try await api.request("/api/wave-options", timeout: 5, retry: false)
                guard capabilities.version >= 1 else { throw URLError(.unsupportedURL) }
            } catch { throw APIError(message: "Для настроек подборки нужно обновить сервер Nightwell Music.") }
        }
        guard account?.id == id else { throw CancellationError() }
        guard !loading else { throw APIError(message: "Дождись завершения текущей подборки") }
        try Task.checkCancellation()
        let previous = WaveSettings.read(origin, id)
        let previousWave = lastWave
        let server = origin
        if previous.holidayEnabled != value.holidayEnabled { lastWave = [] }
        value.save(server, id)
        cancelWavePreparation()
        error = nil
        await wave()
        if Task.isCancelled || (error != nil && error != "") {
            let failure = error ?? "Подборка отменена."
            if origin == server, account?.id == id {
                previous.save(server, id)
                lastWave = previousWave
                cancelWavePreparation()
            }
            try Task.checkCancellation()
            throw APIError(message: failure)
        }
    }
    private struct WaveScope: Equatable {
        let owner: String
        let origin: URL
        let session: UUID
        let settings: WaveSettings
    }
    private struct PreparedWave {
        let scope: WaveScope
        let tracks: [Track]
        let created: Date
        let message: String?
    }
    private var preparedWave: PreparedWave?
    private var wavePreparationTask: Task<PreparedWave?, Never>?
    private var wavePreparationScope: WaveScope?
    private var wavePreparationID = UUID()
    private var waveWarmupTask: Task<Void, Never>?
    private var preparedWaveAudio: WaveStartupAudio?
    private var waveWarmupID = UUID()
    private var waveStarterHistory: [String] = []
    private var waveRetryAt = Date.distantPast

    private var waveScope: WaveScope? {
        guard !deviceLimitReached, let owner = account?.id else { return nil }
        return WaveScope(owner: owner, origin: origin, session: sessionGeneration,
                         settings: WaveSettings.read(origin, owner))
    }

    func cancelWaveSettingsApplication() {
        cancelWavePreparation()
    }

    private func cancelWavePreparation(keepPrepared: Bool = false) {
        wavePreparationID = UUID()
        wavePreparationTask?.cancel()
        wavePreparationTask = nil
        wavePreparationScope = nil
        waveWarmupID = UUID()
        waveWarmupTask?.cancel()
        waveWarmupTask = nil
        waveRetryAt = .distantPast
        if !keepPrepared { preparedWave = nil; preparedWaveAudio = nil }
    }

    private func usableWave(_ value: PreparedWave, scope: WaveScope) -> [Track] {
        guard value.scope == scope, Date().timeIntervalSince(value.created) < 180 else { return [] }
        let hidden = hiddenRecommendationIDs.union(catalogHidden("recommendations")).union(SkipFeedback.recentIDs(origin: origin, account: scope.owner))
        let candidates = scope.settings.holidayEnabled ? value.tracks.filter(HolidayWave.matches) : value.tracks
        return WavePreparationPolicy.candidates(candidates, current: clock.id,
            previousStarter: waveStarterHistory.last, hidden: hidden, blockedArtists: blockedArtists)
    }

    private func prepareNextWaveIfNeeded(force: Bool = false) {
        guard let scope = waveScope, hasNetworkPath,
              force || applicationIsActive else { return }
        if let ready = preparedWave, !usableWave(ready, scope: scope).isEmpty {
            if waveWarmupTask == nil, let first = usableWave(ready, scope: scope).first {
                warmPreparedWave(first, scope: scope)
            }
            return
        }
        if wavePreparationTask != nil, wavePreparationScope == scope { return }
        if !force && Date() < waveRetryAt { return }
        cancelWavePreparation()
        let ticket = wavePreparationID
        let client = api
        let currentID = clock.id
        let hidden = hiddenRecommendationIDs.union(catalogHidden("recommendations")).union(SkipFeedback.recentIDs(origin: origin, account: scope.owner))
        let artists = blockedArtists
        let recent = Set(mixRecentIDs.suffix(20))
        let starters = Array(waveStarterHistory.suffix(16))
        let queued = Array(clock.queue.prefix(8)).map(\.id)
        let excluded = WavePreparationPolicy.exclusions(recent: mixRecentIDs, queued: queued,
            hidden: hidden, starters: starters, current: currentID)
        let nonce = UUID().uuidString
        let holidayLocal = scope.settings.holidayEnabled
            ? (catalog + offline + favoriteTrackDetails + indexedPlaylistTracks + lastWave).filter(HolidayWave.matches)
            : []
        wavePreparationScope = scope
        wavePreparationTask = Task(priority: force ? .userInitiated : .utility) { [weak self] in
            guard let self else { return nil }
            var prepared: PreparedWave?
            do {
                if scope.settings.holidayEnabled {
                    // Do not wait for a full catalogue: a small verified
                    // queue can start immediately and the player refills it.
                    var found = WavePreparationPolicy.candidates(holidayLocal,
                        current: currentID, previousStarter: starters.last,
                        hidden: hidden, blockedArtists: artists)
                    if found.count < 12 {
                        let local = found
                        let queries = ["новогодние песни", "christmas songs", "happy new year", "last christmas"]
                        let paths = queries.enumerated().map { index, query in
                            var components = URLComponents()
                            components.path = "/api/tracks"
                            components.queryItems = [
                                URLQueryItem(name: "q", value: query),
                                URLQueryItem(name: "provider", value: index == 3 ? "audius" : "soundcloud")
                            ]
                            return components.string ?? ""
                        }
                        found = await withTaskGroup(of: [Track]?.self, returning: [Track].self) { group in
                            for path in paths where !path.isEmpty {
                                group.addTask {
                                    do {
                                        let result: TrackResult = try await client.request(path, timeout: 5, retry: false)
                                        return result.tracks.filter(HolidayWave.matches)
                                    } catch { return [] }
                                }
                            }
                            // The timer is independent of request retries and
                            // provider polling. Cancel all remaining searches.
                            group.addTask {
                                do { try await Task.sleep(nanoseconds: 8_000_000_000) }
                                catch { return [] }
                                return nil
                            }
                            var collected: [Track] = local
                            while let result = await group.next() {
                                guard let result else { break }
                                collected.append(contentsOf: result)
                                collected = WavePreparationPolicy.candidates(collected,
                                    current: currentID, previousStarter: starters.last,
                                    hidden: hidden, blockedArtists: artists)
                                if collected.count >= 12 || Task.isCancelled { break }
                            }
                            group.cancelAll()
                            return collected
                        }
                    }
                    try Task.checkCancellation()
                    let shuffled = found.shuffled()
                    let fresh = await Task.detached(priority: .utility) {
                        WavePreparationPolicy.candidates(shuffled, current: currentID,
                            previousStarter: starters.last, hidden: hidden, blockedArtists: artists)
                    }.value
                    prepared = PreparedWave(scope: scope, tracks: fresh, created: Date(),
                        message: fresh.isEmpty ? "Новогодние треки пока не найдены." : nil)
                } else {
                func path(_ ids: [String]) -> String {
                    let query = ids.joined(separator: ",").addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed) ?? ""
                    return "/api/wave?mix=" + nonce + scope.settings.query + "&exclude=" + query
                }
                var result: TrackResult = try await client.request(path(excluded), timeout: 8, retry: false)
                try Task.checkCancellation()
                if result.tracks.isEmpty && !excluded.isEmpty {
                    let reduced = WavePreparationPolicy.exclusions(recent: Array(starters.suffix(4)),
                        queued: [], hidden: hidden, starters: starters, current: currentID)
                    result = try await client.request(path(reduced), timeout: 5, retry: false)
                }
                let candidates = result.tracks
                let fresh = await Task.detached(priority: .utility) {
                    let arranged = RecommendationOrder.arrange(candidates,
                        recent: recent.union(starters), hidden: hidden, hiddenArtists: artists,
                        current: currentID, identity: { $0.id }, title: { $0.title },
                        artist: { $0.artist }, source: { $0.source })
                    return WavePreparationPolicy.candidates(arranged, current: currentID,
                        previousStarter: starters.last, hidden: hidden, blockedArtists: artists)
                }.value
                prepared = PreparedWave(scope: scope, tracks: fresh, created: Date(), message: result.message)
                }
            } catch {
                if !Task.isCancelled {
                    prepared = PreparedWave(scope: scope, tracks: [], created: Date(), message: error.localizedDescription)
                }
            }
            guard !Task.isCancelled, self.wavePreparationID == ticket, self.waveScope == scope else { return nil }
            self.wavePreparationTask = nil
            self.wavePreparationScope = nil
            if let prepared, let first = self.usableWave(prepared, scope: scope).first {
                self.preparedWave = prepared
                self.warmPreparedWave(first, scope: scope)
            } else {
                self.waveRetryAt = Date().addingTimeInterval(20)
            }
            return prepared
        }
    }

    private var lastWarmedWaveID = ""
    private var lastWarmedWaveAt = Date.distantPast
    private func warmPreparedWave(_ first: Track, scope: WaveScope) {
        guard hasNetworkPath, applicationIsActive, waveScope == scope else { return }
        let quality = UserDefaults.standard.string(forKey: "nw-audio-quality") ?? "auto"
        let key = scope.origin.absoluteString + "|" + scope.owner + "|" + first.id + "|" + quality
        if let audio = preparedWaveAudio,
           audio.matches(id: first.id, origin: scope.origin, owner: scope.owner, quality: quality) { return }
        preparedWaveAudio = nil
        guard key != lastWarmedWaveID || Date().timeIntervalSince(lastWarmedWaveAt) > 20 else { return }
        waveWarmupTask?.cancel()
        let ticket = UUID()
        waveWarmupID = ticket
        let client = api
        waveWarmupTask = Task(priority: .utility) { [weak self] in
            guard let self else { return }
            defer { if self.waveWarmupID == ticket { self.waveWarmupTask = nil } }
            // Wait briefly for a just-started track so speculative audio
            // does not compete with the current player's startup.
            for _ in 0..<20 {
                guard !Task.isCancelled, self.waveWarmupID == ticket, self.waveScope == scope else { return }
                if !self.clock.playing || NativePlayer.shared.snapshot(includeQueue: false)["audible"] as? Bool == true { break }
                do { try await Task.sleep(nanoseconds: 250_000_000) } catch { return }
            }
            guard !Task.isCancelled, self.waveWarmupID == ticket, self.waveScope == scope,
                  !self.clock.playing || NativePlayer.shared.snapshot(includeQueue: false)["audible"] as? Bool == true else { return }
            self.lastWarmedWaveID = key
            self.lastWarmedWaveAt = Date()
            let art = Task(priority: .utility) {
                if let url = CoverImagePipeline.coverURL(for: first, origin: scope.origin) {
                    await CoverImagePipeline.shared.prefetch([url], maxPixel: 512)
                }
            }
            defer { art.cancel() }
            if !self.isDownloaded(first) {
                // A server preload alone does not put audio on the phone.
                // In automatic quality mode, retain a validated local M4A
                // so the next selection needs no audio network round trip.
                if let audio = await client.prepareWaveAudio(first.id, owner: scope.owner, quality: quality) {
                    guard !Task.isCancelled, self.waveWarmupID == ticket, self.waveScope == scope,
                          self.preparedWave.flatMap({ self.usableWave($0, scope: scope).first?.id }) == first.id
                    else { return }
                    self.preparedWaveAudio = audio
                } else if !Task.isCancelled {
                    let _: OK? = try? await client.request("/api/preload", method: "POST",
                        body: ["ids": [first.id], "current_id": self.clock.id], timeout: 10)
                }
            }
            _ = await art.value
        }
    }

    func wave() async {
        guard !deviceLimitReached else { error = deviceLimitMessage; return }
        guard !loading else { return }
        guard let scope = waveScope else { authPresented = true; return }
        loading = true
        defer { loading = false }
        await refreshCatalogVisibility(force: true)
        guard !Task.isCancelled, waveScope == scope else { return }
        var ready = preparedWave
        if ready.map({ usableWave($0, scope: scope).isEmpty }) ?? true {
            prepareNextWaveIfNeeded(force: true)
            // Reuse the already-running startup request, never start a second
            // identical request when the user taps while it is still pending.
            if let task = wavePreparationTask { ready = await task.value }
        }
        guard !Task.isCancelled, waveScope == scope else { return }
        var tracks = ready.map { usableWave($0, scope: scope) } ?? []
        if tracks.isEmpty {
            let hidden = hiddenRecommendationIDs.union(catalogHidden("recommendations")).union(SkipFeedback.recentIDs(origin: origin, account: scope.owner))
            // Preserve existing cached-wave fallback, but never replay the
            // immediately previous starter or the currently playing track.
            let cached = hasNetworkPath ? lastWave : offline
            let seasonalCache = hasNetworkPath
                ? (cached + catalog + offline + favoriteTrackDetails + indexedPlaylistTracks)
                : offline
            let eligible = scope.settings.holidayEnabled ? seasonalCache.filter(HolidayWave.matches) : cached
            tracks = WavePreparationPolicy.candidates(eligible, current: clock.id,
                previousStarter: waveStarterHistory.last, hidden: hidden, blockedArtists: blockedArtists)
        }
        guard let first = tracks.first else {
            error = scope.settings.holidayEnabled
                ? (hasNetworkPath ? "Новогодние треки пока не найдены. Попробуй ещё раз." : "Нет скачанных новогодних треков.")
                : (ready?.message ?? "Нет подходящих треков. Измени настройки или попробуй позже.")
            return
        }
        let quality = UserDefaults.standard.string(forKey: "nw-audio-quality") ?? "auto"
        let warmAudio = preparedWaveAudio.flatMap {
            $0.matches(id: first.id, origin: scope.origin, owner: scope.owner, quality: quality) ? $0 : nil
        }
        cancelWavePreparation()
        waveStarterHistory.append(first.id)
        waveStarterHistory = Array(waveStarterHistory.suffix(16))
        lastWave = tracks
        saveSessionSnapshot()
        play(first, in: tracks, wave: true, waveAudio: warmAudio, holidayWave: scope.settings.holidayEnabled)
        // Consuming a prepared wave immediately schedules a different one.
        // This task cannot start playback itself and never modifies the queue.
        prepareNextWaveIfNeeded()
    }
    @Published private(set) var automaticFavoritesDownload = false
    private var lastAutoFavoritesCheck = Date.distantPast
    private var autoFavoritesKey: String? {
        guard let user = account?.id else { return nil }
        return "nw-auto-favorites|" + origin.absoluteString + "|" + user
    }
    func restoreAutoFavoritesSetting() {
        // Automatic downloads require opting in. Preserve explicit per-account choices.
        automaticFavoritesDownload = autoFavoritesKey.flatMap {
            UserDefaults.standard.object(forKey: $0) as? Bool ?? false
        } ?? false
        lastAutoFavoritesCheck = .distantPast
    }
    func setAutomaticFavoritesDownload(_ enabled: Bool) {
        guard let key = autoFavoritesKey else { authPresented = true; return }
        UserDefaults.standard.set(enabled, forKey: key)
        automaticFavoritesDownload = enabled
        lastAutoFavoritesCheck = .distantPast
        if enabled { syncFavoriteDownloadsIfEnabled(force: true) }
    }
    private func syncFavoriteDownloadsIfEnabled(force: Bool = false, newest: Track? = nil) {
        guard automaticFavoritesDownload, account != nil else { return }
        if let newest {
            Task { await download([newest]) }
            return
        }
        guard force || Date().timeIntervalSince(lastAutoFavoritesCheck) > 120 else { return }
        let missing = favoriteDisplayTracks.filter { !isDownloaded($0) }
        guard !missing.isEmpty else { return }
        lastAutoFavoritesCheck = Date()
        Task { await download(Array(missing.prefix(500))) }
    }
    private struct PendingFavorite {
        let desired: Bool
        let token: UUID
        let session: UUID
        let owner: String
        let origin: URL
    }
    private var pendingFavorites: [String: PendingFavorite] = [:]
    private var likeRevision = 0

    private func pendingFavoriteStates() -> [String: Bool] {
        guard let owner = account?.id else { return [:] }
        return pendingFavorites.compactMapValues {
            $0.session == sessionGeneration && $0.owner == owner && $0.origin == origin ? $0.desired : nil
        }
    }

    private func applyFavoriteSnapshot(_ ids: [String]) {
        let membership = FavoriteMutationPolicy.membership(server: ids, pending: pendingFavoriteStates())
        let canonical = FavoriteMutationPolicy.order(server: ids, membership: membership, local: favoriteOrder)
        let order = ReplacementCollectionOrder.merge(canonical: canonical,
            preferred: replacementOrder("favorites"), newAtFront: true)
        if likes != membership { likes = membership }
        if favoriteOrder != order { favoriteOrder = order; saveFavoriteOrder() }
        favoriteTrackDetails.removeAll { !membership.contains($0.id) }
        persistFavoriteTrackDetails()
    }

    private func setFavoriteMembership(_ track: Track, desired: Bool, oldPosition: Int? = nil) {
        if desired {
            likes.insert(track.id)
            favoriteTrackDetails.removeAll { $0.id == track.id }
            favoriteTrackDetails.insert(catalogUpdated([track]).first ?? track, at: 0)
            favoriteOrder.removeAll { $0 == track.id }
            favoriteOrder.insert(track.id, at: min(oldPosition ?? 0, favoriteOrder.count))
        } else {
            likes.remove(track.id)
            favoriteOrder.removeAll { $0 == track.id }
            favoriteTrackDetails.removeAll { $0.id == track.id }
        }
        persistFavoriteTrackDetails()
        saveFavoriteOrder()
        saveSessionSnapshot()
    }

    func like(_ track: Track) async {
        guard let owner = account?.id else { authPresented = true; return }
        let id = track.id
        let session = sessionGeneration
        let server = origin
        let client = api
        if let existing = pendingFavorites[id],
           existing.session == session && existing.owner == owner && existing.origin == server { return }
        let desired = !likes.contains(id)
        let previousPosition = favoriteOrder.firstIndex(of: id)
        let previousDetails = favoriteTrackDetails.first { $0.id == id } ?? track
        let token = UUID()
        pendingFavorites[id] = PendingFavorite(desired: desired, token: token,
                                                session: session, owner: owner, origin: server)
        likeRevision &+= 1
        func valid() -> Bool {
            account?.id == owner && sessionGeneration == session && origin == server &&
                pendingFavorites[id]?.token == token
        }
        defer {
            if pendingFavorites[id]?.token == token {
                pendingFavorites.removeValue(forKey: id)
                likeRevision &+= 1
                saveSessionSnapshot()
            }
        }
        setFavoriteMembership(track, desired: desired)
        if desired { likeFlash += 1 }

        var writeError: Error?
        var accepted = false
        do {
            let response: OK = try await client.request("/api/likes/" + id,
                                                        method: desired ? "POST" : "DELETE", timeout: 12)
            accepted = response.ok != false
            if !accepted { writeError = APIError(message: "Сервер не подтвердил изменение избранного.") }
        } catch { writeError = error }
        guard valid() else { return }

        // GET can race a write or be stale at the proxy. Never overwrite the
        // optimistic removal while the server result is being verified.
        var lastServerState: Bool?
        for attempt in 0..<3 {
            guard valid() else { return }
            if attempt > 0 {
                try? await Task.sleep(nanoseconds: attempt == 1 ? 400_000_000 : 1_200_000_000)
                guard valid() else { return }
            }
            do {
                let response: LikeResult = try await client.request("/api/likes", timeout: 5)
                guard valid() else { return }
                let confirmed = response.ids.contains(id)
                lastServerState = confirmed
                if confirmed == desired {
                    // This read confirms this mutation only. A concurrent
                    // write for another track must not be overwritten.
                    if desired { syncFavoriteDownloadsIfEnabled(newest: track) }
                    else { forgetReplacementPosition(id, collection: "favorites") }
                    return
                }
            } catch {
                guard valid() else { return }
            }
        }
        guard valid() else { return }
        if accepted && lastServerState == nil {
            // A successful HTTP mutation is not undone merely because a
            // follow-up read failed. The next normal refresh verifies it.
            if desired { syncFavoriteDownloadsIfEnabled(newest: track) }
            else { forgetReplacementPosition(id, collection: "favorites") }
            return
        }
        // A contradictory fresh server response or a failed write without
        // confirmation is surfaced rather than silently pretending success.
        setFavoriteMembership(previousDetails, desired: !desired, oldPosition: previousPosition)
        self.error = writeError?.localizedDescription ??
            "Сервер не подтвердил изменение избранного. Повтори попытку."
    }
    private func playlistCacheKey(_ id: String) -> String? {
        guard !id.isEmpty else { return nil }
        // The server may be unavailable at startup, so reading on-device
        // playlists must not depend on an authenticated session response.
        let owner = account?.id ?? UserDefaults.standard.data(forKey: "native.account")
            .flatMap { try? JSONDecoder().decode(Account.self, from: $0).id }
        guard let owner else { return nil }
        return "nw-session-v1-" + (origin.host ?? "server") + "-" + owner + "-playlist-" + id
    }

    private func canonicalPlaylistOrder(_ id: String) -> Bool {
        guard let key = replacementOrderKey("playlist|" + id) else { return false }
        return UserDefaults.standard.bool(forKey: key + "|server-v2")
    }

    private func acceptPlaylistOrderVersion(_ version: Int?, playlist id: String) {
        guard let key = replacementOrderKey("playlist|" + id) else { return }
        if (version ?? 0) >= 2 {
            UserDefaults.standard.set(true, forKey: key + "|server-v2")
            saveReplacementOrder([], collection: "playlist|" + id)
        } else {
            UserDefaults.standard.removeObject(forKey: key + "|server-v2")
        }
    }

    private var playlistMemory: [String: [Track]] = [:]
    private var playlistMemoryOrder: [String] = []
    private var playlistDiskRevision: [String: UUID] = [:]
    private func rememberPlaylist(_ tracks: [Track], key: String) {
        playlistMemory[key] = tracks
        playlistMemoryOrder.removeAll { $0 == key }
        playlistMemoryOrder.append(key)
        #if NW_RUST_CORE
        let sizes = playlistMemoryOrder.map { playlistMemory[$0]?.count ?? 0 }
        let evictions = sizes.withUnsafeBufferPointer {
            nw_playlist_cache_evict($0.baseAddress, $0.count, 12, 12000)
        }
        for removed in playlistMemoryOrder.prefix(evictions) { playlistMemory.removeValue(forKey: removed) }
        playlistMemoryOrder.removeFirst(evictions)
        #else
        var count = playlistMemory.values.reduce(0) { $0 + $1.count }
        while playlistMemoryOrder.count > 12 || (count > 12000 && playlistMemoryOrder.count > 1) {
            let removed = playlistMemoryOrder.removeFirst()
            count -= playlistMemory.removeValue(forKey: removed)?.count ?? 0
        }
        #endif
    }

    // Decode and normalize the saved snapshot away from the render thread.
    func loadCachedPlaylistTracks(_ id: String) async -> [Track]? {
        guard let key = playlistCacheKey(id) else { return nil }
        let diskKey = origin.absoluteString + "|" + key
        let generation = sessionGeneration
        if let memory = playlistMemory[diskKey] {
            return catalogUpdated(memory)
        }
        let revision = playlistDiskRevision[diskKey]
        let decoded: [Track]? = await withCheckedContinuation { continuation in
            LocalFirstCache.playlistIO.async {
                let data = LocalFirstCache.playlists.read(diskKey) ?? UserDefaults.standard.data(forKey: key)
                let tracks = data.flatMap { try? JSONDecoder().decode([Track].self, from: $0) }
                continuation.resume(returning: tracks)
            }
        }
        guard !Task.isCancelled, generation == sessionGeneration,
              playlistCacheKey(id) == key, origin.absoluteString + "|" + key == diskKey else { return nil }
        if playlistDiskRevision[diskKey] != revision {
            return playlistMemory[diskKey].map { catalogUpdated($0) }
        }
        if let decoded {
            let corrected = await catalogUpdatedOffMain(decoded)
            guard !Task.isCancelled, generation == sessionGeneration,
                  playlistCacheKey(id) == key else { return nil }
            if playlistDiskRevision[diskKey] != revision {
                return playlistMemory[diskKey].map { catalogUpdated($0) }
            }
            rememberPlaylist(corrected, key: diskKey)
            return corrected
        }
        return nil
    }

    // Existing synchronous callers outside the UI can still read a snapshot.
    // The collection screens and mutation paths use the asynchronous method.
    func cachedPlaylistTracks(_ id: String) -> [Track]? {
        guard let key = playlistCacheKey(id) else { return nil }
        let diskKey = origin.absoluteString + "|" + key
        if let memory = playlistMemory[diskKey] { return catalogUpdated(memory) }
        guard let data = LocalFirstCache.playlists.read(diskKey) ?? UserDefaults.standard.data(forKey: key),
              let tracks = try? JSONDecoder().decode([Track].self, from: data) else { return nil }
        rememberPlaylist(tracks, key: diskKey)
        return catalogUpdated(tracks)
    }

    private func persistPlaylistTracks(_ tracks: [Track], playlist id: String, fromServer: Bool = false, version: Int? = nil) {
        if fromServer { acceptPlaylistOrderVersion(version, playlist: id) }
        guard let key = playlistCacheKey(id) else { return }
        let diskKey = origin.absoluteString + "|" + key
        let generation = sessionGeneration
        let ordered = orderedPlaylistTracks(tracks, playlist: id)
        let revision = UUID()
        playlistDiskRevision[diskKey] = revision
        rememberPlaylist(ordered, key: diskKey)
        playlistVerifiedAt.removeValue(forKey: key + "|" + generation.uuidString)
        librarySearchIndexScope = ""
        LocalFirstCache.playlistIO.async { [weak self] in
            let data = try? JSONEncoder().encode(ordered)
            let written = data.map { LocalFirstCache.playlists.write($0, key: diskKey) } ?? false
            if written { UserDefaults.standard.removeObject(forKey: key) }
            else { NSLog("Nightwell playlist snapshot exceeded disk cache bounds or could not be saved") }
            Task { @MainActor [weak self] in
                guard let self, self.sessionGeneration == generation,
                      self.playlistDiskRevision[diskKey] == revision else { return }
                self.librarySearchIndexScope = ""
                if self.screen == .search { self.ensureLibrarySearchIndex() }
            }
        }
    }

    func playlistTracks(_ id: String, allowFreshCache: Bool = false) async throws -> [Track] {
        guard !deviceLimitReached else { throw APIError(message: deviceLimitMessage) }
        let key = playlistCacheKey(id), generation = sessionGeneration, client = api, server = origin
        let verifiedKey = key.map { $0 + "|" + generation.uuidString }
        if allowFreshCache, account != nil, !deviceAccessChecking, let verifiedKey,
           ProcessInfo.processInfo.systemUptime - (playlistVerifiedAt[verifiedKey] ?? -Double.infinity) < 60,
           let saved = await loadCachedPlaylistTracks(id) { return saved }
        do {
            let value: TrackResult = try await client.request("/api/playlists/" + id + "/tracks", timeout: 10)
            guard !Task.isCancelled, generation == sessionGeneration, server == origin,
                  key == playlistCacheKey(id) else { throw CancellationError() }
            let corrected = await catalogUpdatedOffMain(value.tracks)
            guard !Task.isCancelled, generation == sessionGeneration, server == origin, key == playlistCacheKey(id) else { throw CancellationError() }
            if key != nil { persistPlaylistTracks(corrected, playlist: id, fromServer: true, version: value.playlist_order_version) }
            if let verifiedKey {
                if playlistVerifiedAt.count >= 256 { playlistVerifiedAt.removeAll(keepingCapacity: true) }
                playlistVerifiedAt[verifiedKey] = ProcessInfo.processInfo.systemUptime
            }
            return orderedPlaylistTracks(corrected, playlist: id)
        } catch {
            guard !Task.isCancelled, generation == sessionGeneration, server == origin,
                  key == playlistCacheKey(id) else { throw CancellationError() }
            handleDeviceLimit(error)
            guard !deviceLimitReached else { throw error }
            if key != nil, let saved = await loadCachedPlaylistTracks(id) {
                return saved
            }
            throw error
        }
    }
    func createPlaylist(_ name: String) async {
        do {
            let created: Playlist = try await api.request("/api/playlists", method: "POST", body: ["name": name])
            playlists.append(created)
            librarySearchIndexScope = ""
            saveSessionSnapshot()
            await refresh(forceCatalog: false)
        } catch { self.error = error.localizedDescription }
    }
    // Copy with existing API routes. Never modify or delete the original.
    func duplicatePlaylist(_ original: Playlist) async {
        guard let owner = account?.id else { authPresented = true; return }
        let server = origin, client = api, generation = sessionGeneration
        func current() -> Bool { account?.id == owner && origin == server && sessionGeneration == generation }
        var copy: Playlist?
        var expected = Set<String>()
        do {
            // Do not silently duplicate a stale cache.
            let source: TrackResult = try await client.request("/api/playlists/" + original.id + "/tracks", timeout: 15)
            guard current(), !Task.isCancelled else { return }
            let name = PlaylistOrganization.copyName(original.name, existing: playlists.map(\.name))
            let created: Playlist = try await client.request("/api/playlists", method: "POST", body: ["name": name])
            guard current() else { return }
            copy = created
            if !playlists.contains(where: { $0.id == created.id }) { playlists.append(created) }
            librarySearchIndexScope = ""
            saveSessionSnapshot()
            let path = "/api/playlists/" + created.id + "/tracks"
            expected = Set(source.tracks.map(\.id))
            var sent = Set<String>()
            let copyOrder = (source.playlist_order_version ?? 0) >= 2 ? Array(source.tracks.reversed()) : source.tracks
            for track in copyOrder where sent.insert(track.id).inserted {
                guard current(), !Task.isCancelled else { return }
                let _: OK = try await client.request(path + "/" + track.id, method: "POST")
            }
            let verified: TrackResult = try await client.request(path, timeout: 15)
            guard current() else { return }
            persistPlaylistTracks(verified.tracks, playlist: created.id, fromServer: true, version: verified.playlist_order_version)
            guard Set(verified.tracks.map(\.id)) == expected else {
                error = "Копия создана, но сервер подтвердил не все треки. Проверь новый плейлист."
                return
            }
            await refresh(forceCatalog: false)
        } catch {
            guard current() else { return }
            if let copy {
                let path = "/api/playlists/" + copy.id + "/tracks"
                if let partial: TrackResult = try? await client.request(path, timeout: 10), current() {
                    persistPlaylistTracks(partial.tracks, playlist: copy.id, fromServer: true, version: partial.playlist_order_version)
                }
                guard current() else { return }
                self.error = "Копия создана, но копирование могло завершиться не полностью. Исходный плейлист не изменён."
            } else {
                self.error = error.localizedDescription
            }
        }
    }

    @discardableResult
    func renamePlaylist(_ id: String, name: String) async -> Bool {
        guard let owner = account?.id else { authPresented = true; return false }
        let name = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard (1...80).contains(name.unicodeScalars.count) else {
            error = "Название должно содержать от 1 до 80 символов"
            return false
        }
        guard playlists.contains(where: { $0.id == id }) else { return false }
        let client = api, server = origin, generation = sessionGeneration
        func current() -> Bool { account?.id == owner && origin == server && sessionGeneration == generation }
        do {
            let updated: Playlist = try await client.request("/api/playlists/" + id, method: "PATCH", body: ["name": name])
            guard current(), updated.id == id else { return false }
            if let index = playlists.firstIndex(where: { $0.id == id }) {
                playlists[index] = updated
            }
            librarySearchIndexScope = ""
            saveSessionSnapshot()
            await refresh(forceCatalog: false)
            return current()
        } catch {
            if current() { self.error = error.localizedDescription }
            return false
        }
    }

    @discardableResult
    func deletePlaylist(_ id: String) async -> Bool {
        guard let owner = account?.id else { authPresented = true; return false }
        guard playlists.contains(where: { $0.id == id }) else { return false }
        let client = api, server = origin, generation = sessionGeneration
        func current() -> Bool { account?.id == owner && origin == server && sessionGeneration == generation }
        do {
            let _: OK = try await client.request("/api/playlists/" + id, method: "DELETE")
            guard current() else { return false }
            playlists.removeAll { $0.id == id }
            librarySearchIndexScope = ""
            if let key = playlistCacheKey(id) {
                let diskKey = origin.absoluteString + "|" + key
                playlistDiskRevision[diskKey] = UUID()
                playlistMemory.removeValue(forKey: diskKey)
                playlistMemoryOrder.removeAll { $0 == diskKey }
                LocalFirstCache.playlistIO.async {
                    UserDefaults.standard.removeObject(forKey: key)
                    LocalFirstCache.playlists.remove(diskKey)
                }
            }
            acceptPlaylistOrderVersion(nil, playlist: id)
            saveReplacementOrder([], collection: "playlist|" + id)
            saveSessionSnapshot()
            await refresh(forceCatalog: false)
            return current()
        } catch {
            if current() { self.error = error.localizedDescription }
            return false
        }
    }
    func add(_ track: Track, playlist: Playlist, remove: Bool = false) async {
        let generation = sessionGeneration, server = origin, client = api
        let path = "/api/playlists/" + playlist.id + "/tracks"
        do {
            var before = await loadCachedPlaylistTracks(playlist.id)
            if !canonicalPlaylistOrder(playlist.id) {
                let snapshot: TrackResult = try await client.request(path, timeout: 10)
                guard generation == sessionGeneration, server == origin else { return }
                acceptPlaylistOrderVersion(snapshot.playlist_order_version, playlist: playlist.id)
                before = orderedPlaylistTracks(snapshot.tracks, playlist: playlist.id)
            }
            guard generation == sessionGeneration, server == origin else { return }
            let mutation: PlaylistMutationResult = try await client.request(path + "/" + track.id + "?snapshot=1",
                method: remove ? "DELETE" : "POST", timeout: 15)
            guard generation == sessionGeneration, server == origin, mutation.ok else { return }
            if (mutation.playlist_order_version ?? 0) >= 2, let tracks = mutation.tracks {
                persistPlaylistTracks(tracks, playlist: playlist.id, fromServer: true, version: mutation.playlist_order_version)
            } else {
                acceptPlaylistOrderVersion(nil, playlist: playlist.id)
                if remove { forgetReplacementPosition(track.id, collection: "playlist|" + playlist.id) }
                if var cached = before {
                    if remove { cached.removeAll { $0.id == track.id } }
                    else if !cached.contains(where: { $0.id == track.id }) {
                        cached.insert(track, at: 0)
                        saveReplacementOrder(cached.map(\.id), collection: "playlist|" + playlist.id)
                    }
                    persistPlaylistTracks(cached, playlist: playlist.id)
                }
            }
            playlistReplacementRevision &+= 1
        } catch {
            if generation == sessionGeneration, server == origin { self.error = error.localizedDescription }
        }
    }
    // Bulk copy confirms the destination's actual contents, without changing the source.
    @discardableResult
    func removeUpcomingTracks(_ ids: Set<String>) -> Bool {
        guard NativePlayer.shared.removeUpcomingTracks(ids: ids) else { return false }
        clock.sync()
        savePlayback(force: true)
        Task { await publishLiveSync(takeover: false) }
        return true
    }

    func saveQueueAsPlaylist(_ tracks: [Track], name: String) async -> Bool {
        guard let owner = account?.id else { authPresented = true; return false }
        let title = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !title.isEmpty, !tracks.isEmpty else { return false }
        let server = origin, client = api, generation = sessionGeneration
        do {
            let created: Playlist = try await client.request("/api/playlists", method: "POST",
                body: ["name": String(title.prefix(80))])
            guard account?.id == owner, origin == server, sessionGeneration == generation else { return false }
            if !playlists.contains(where: { $0.id == created.id }) { playlists.append(created) }
            librarySearchIndexScope = ""
            saveSessionSnapshot()
            guard let count = await addCollectionTracks(tracks, to: created) else { return false }
            guard account?.id == owner, origin == server, sessionGeneration == generation else { return false }
            if count != Set(tracks.map(\.id)).count {
                error = "Плейлист создан, но не все треки подтверждены сервером."
                return false
            }
            return true
        } catch {
            if account?.id == owner, origin == server, sessionGeneration == generation { self.error = error.localizedDescription }
            return false
        }
    }

    func addCollectionTracks(_ tracks: [Track], to target: Playlist) async -> Int? {
        guard let owner = account?.id else { authPresented = true; return nil }
        let server = origin, client = api, generation = sessionGeneration
        func current() -> Bool { account?.id == owner && origin == server && sessionGeneration == generation }
        let path = "/api/playlists/" + target.id + "/tracks"
        let wanted = Set(tracks.map(\.id))
        guard !wanted.isEmpty else { return 0 }
        do {
            let before: TrackResult = try await client.request(path, timeout: 15)
            guard current(), !Task.isCancelled else { return nil }
            acceptPlaylistOrderVersion(before.playlist_order_version, playlist: target.id)
            var known = Set(before.tracks.map(\.id))
            let additions = tracks.filter { known.insert($0.id).inserted }
            if (before.playlist_order_version ?? 0) >= 2 {
                // Inserting in reverse preserves the selected batch's visual order.
                let ids = Array(additions.reversed().map(\.id))
                for start in stride(from: 0, to: ids.count, by: 200) {
                    guard current(), !Task.isCancelled else { return nil }
                    do {
                        let _: PlaylistMutationResult = try await client.request(
                            "/api/playlists/" + target.id + "/bulk-add", method: "POST",
                            body: ["ids": Array(ids[start..<min(start + 200, ids.count)])], timeout: 20)
                    } catch { break }
                }
            } else {
                for track in additions {
                    guard current(), !Task.isCancelled else { return nil }
                    do { let _: OK = try await client.request(path + "/" + track.id, method: "POST") }
                    catch { break }
                }
            }
            guard current(), !Task.isCancelled else { return nil }
            let after: TrackResult = try await client.request(path, timeout: 15)
            guard current() else { return nil }
            let priorIDs = Set(before.tracks.map(\.id))
            let existing = orderedPlaylistTracks(before.tracks, playlist: target.id).map(\.id)
            let confirmed = Set(after.tracks.map(\.id))
            var seen = Set<String>()
            let added = tracks.map(\.id).filter { !priorIDs.contains($0) && confirmed.contains($0) && seen.insert($0).inserted }
            if (after.playlist_order_version ?? 0) < 2, !added.isEmpty {
                saveReplacementOrder(added + existing, collection: "playlist|" + target.id)
            }
            persistPlaylistTracks(after.tracks, playlist: target.id, fromServer: true, version: after.playlist_order_version)
            playlistReplacementRevision &+= 1
            return Set(after.tracks.map(\.id)).intersection(wanted).count
        } catch {
            if current() { self.error = "Не удалось подтвердить добавление треков. Проверь плейлист и подключение." }
            return nil
        }
    }

    // Resolve real playlist membership even when the tool was opened from
    // the full player, which has no playlist argument.
    func replacementPlaylists(containing track: Track) async -> [Playlist] {
        guard let owner = account?.id else { return [] }
        let server = origin, client = api, generation = sessionGeneration
        let available = playlists
        var matches: [Playlist] = []
        for item in available {
            guard !Task.isCancelled, account?.id == owner, origin == server,
                  sessionGeneration == generation else { return [] }
            if let result: TrackResult = try? await client.request("/api/playlists/" + item.id + "/tracks", timeout: 8) {
                guard account?.id == owner, origin == server, sessionGeneration == generation else { return [] }
                persistPlaylistTracks(result.tracks, playlist: item.id, fromServer: true, version: result.playlist_order_version)
                if result.tracks.contains(where: { $0.id == track.id }) { matches.append(item) }
            } else if (await loadCachedPlaylistTracks(item.id))?.contains(where: { $0.id == track.id }) == true {
                matches.append(item)
            }
        }
        return matches
    }

    // Auditioning should not discard the original playback queue.
    func previewReplacement(_ candidate: Track) {
        if clock.queue.isEmpty {
            play(candidate, in: [candidate])
            return
        }
        if !clock.queue.contains(where: { $0.id == candidate.id }) {
            guard enqueue(candidate, next: true) else { return }
        }
        _ = NativePlayer.shared.playQueueTrackNow(trackID: candidate.id)
        clock.sync()
        savePlayback(force: true)
        Task { await publishLiveSync(takeover: true) }
    }

    func replaceQueuedTrack(_ original: Track, with replacement: Track) -> Bool {
        let downloaded = downloadedByID
        guard let selected = playbackSelection(replacement, downloaded: downloaded),
              NativePlayer.shared.replaceQueueRecording(id: original.id, with: selected.dictionary) else { return false }
        clock.sync()
        savePlayback(force: true)
        Task { await publishLiveSync(takeover: false) }
        return true
    }

    func findReplacement(for track: Track) async -> [Track] {
        let server = origin, owner = account?.id, client = api
        var candidates = catalog + offline + results
        var components = URLComponents()
        components.path = "/api/tracks"
        components.queryItems = [URLQueryItem(name: "q", value: track.artist + " " + track.title)]
        if owner != nil, let path = components.string,
           let response: TrackResult = try? await client.request(path, timeout: 12) {
            candidates.append(contentsOf: response.tracks)
        }
        guard !Task.isCancelled, origin == server, account?.id == owner else { return [] }
        return await Task.detached(priority: .utility) {
            var seen = Set<String>()
            return candidates.filter { seen.insert($0.id).inserted }
                .map { ($0, TrackPersonalization.replacementScore(track, $0)) }
                .filter { $0.1 > 0 }.sorted { $0.1 > $1.1 }.prefix(12).map { $0.0 }
        }.value
    }

    // Add and verify the replacement before removing an old favorite.
    // Never automatically mutate a user's playlists based on a similarity score.
    func replaceFavorite(_ original: Track, with replacement: Track) async -> Bool {
        guard account != nil, likes.contains(original.id), original.id != replacement.id else { return false }
        let owner = account?.id, server = origin, generation = sessionGeneration, client = api
        let before = FavoriteMutationPolicy.order(server: favoriteOrder, membership: likes, local: [])
        func current() -> Bool { account?.id == owner && origin == server && sessionGeneration == generation }
        if !likes.contains(replacement.id) { await like(replacement) }
        guard current(), likes.contains(replacement.id) else { return false }
        // Independently confirm the new membership before deleting the old track.
        guard let added: LikeResult = try? await client.request("/api/likes", timeout: 10),
              current(), added.ids.contains(replacement.id) else { return false }
        if likes.contains(original.id) { await like(original) }
        guard current(), !likes.contains(original.id), likes.contains(replacement.id),
              let verified: LikeResult = try? await client.request("/api/likes", timeout: 10),
              current(), verified.ids.contains(replacement.id), !verified.ids.contains(original.id) else { return false }
        let desired = ReplacementCollectionOrder.replacing(original.id, with: replacement.id, in: before)
        let canonical = FavoriteMutationPolicy.order(server: verified.ids, membership: likes, local: favoriteOrder)
        favoriteOrder = ReplacementCollectionOrder.merge(canonical: canonical, preferred: desired, newAtFront: true)
        saveReplacementOrder(favoriteOrder, collection: "favorites")
        saveFavoriteOrder()
        saveSessionSnapshot()
        let scope = owner ?? "device"
        let settings = TrackPersonalization.sound(origin: server, owner: scope, id: original.id)
        if !TrackPersonalization.sound(origin: server, owner: scope, id: replacement.id).enabled {
            TrackPersonalization.save(settings, origin: server, owner: scope, id: replacement.id)
        }
        return true
    }

    func replacePlaylistTrack(_ original: Track, with replacement: Track, playlist: Playlist) async -> Bool {
        guard let owner = account?.id, original.id != replacement.id else { return false }
        let server = origin, client = api, generation = sessionGeneration
        let path = "/api/playlists/" + playlist.id + "/tracks"
        func current() -> Bool { account?.id == owner && origin == server && sessionGeneration == generation }
        do {
            let before: TrackResult = try await client.request(path, timeout: 10)
            guard current(), before.tracks.contains(where: { $0.id == original.id }) else { return false }
            acceptPlaylistOrderVersion(before.playlist_order_version, playlist: playlist.id)
            if (before.playlist_order_version ?? 0) >= 2 {
                let mutation: PlaylistMutationResult = try await client.request(
                    "/api/playlists/" + playlist.id + "/replace/" + original.id + "/" + replacement.id,
                    method: "POST", timeout: 15)
                guard current(), mutation.ok, let tracks = mutation.tracks,
                      tracks.contains(where: { $0.id == replacement.id }),
                      !tracks.contains(where: { $0.id == original.id }) else { return false }
                persistPlaylistTracks(tracks, playlist: playlist.id, fromServer: true, version: mutation.playlist_order_version)
                playlistReplacementRevision &+= 1
                return true
            }
            let originalOrder = orderedPlaylistTracks(before.tracks, playlist: playlist.id).map(\.id)
            if !before.tracks.contains(where: { $0.id == replacement.id }) {
                let _: OK = try await client.request(path + "/" + replacement.id, method: "POST")
            }
            guard current() else { return false }
            let added: TrackResult = try await client.request(path, timeout: 10)
            guard current(), added.tracks.contains(where: { $0.id == replacement.id }) else { return false }
            let _: OK = try await client.request(path + "/" + original.id, method: "DELETE")
            guard current() else { return false }
            let after: TrackResult = try await client.request(path, timeout: 10)
            guard current(), after.tracks.contains(where: { $0.id == replacement.id }),
                  !after.tracks.contains(where: { $0.id == original.id }) else { return false }
            let desired = ReplacementCollectionOrder.replacing(original.id, with: replacement.id, in: originalOrder)
            let order = ReplacementCollectionOrder.merge(canonical: after.tracks.map(\.id),
                preferred: desired, newAtFront: false)
            saveReplacementOrder(order, collection: "playlist|" + playlist.id)
            persistPlaylistTracks(after.tracks, playlist: playlist.id, fromServer: true, version: after.playlist_order_version)
            playlistReplacementRevision &+= 1
            return true
        } catch { return false }
    }

    func share(kind: String, playlist: String = "", title: String = "", tracks: [Track] = []) async -> String? {
        // Prefer an actual hosted collection link if the current server supports it.
        // Older Nightwell servers do not expose /api/shares at all: fall back to
        // a real shareable text list, not an invented or broken URL.
        if account != nil {
            do {
                let response: ShareResult = try await api.request(
                    "/api/shares", method: "POST",
                    body: ["kind": kind, "playlist_id": playlist])
                let path = response.path.trimmingCharacters(in: .whitespacesAndNewlines)
                if !path.isEmpty, !path.contains("\n"),
                   let link = URL(string: path, relativeTo: origin)?.absoluteURL,
                   link.scheme == "https", link.host == origin.host {
                    return link.absoluteString
                }
            } catch {
                // Continue with a usable collection export if sharing is not deployed.
            }
        }
        var entries = tracks
        if kind == "playlist" && !playlist.isEmpty && entries.isEmpty {
            entries = (try? await playlistTracks(playlist)) ?? []
        } else if kind == "likes" && entries.isEmpty {
            entries = catalog.filter { likes.contains($0.id) }
        }
        let header = title.isEmpty ? (kind == "likes" ? "Избранное Nightwell Music" : "Плейлист Nightwell Music") : title
        guard !entries.isEmpty else {
            self.error = "Не получилось получить треки для отправки. Проверь подключение и повтори."
            return nil
        }
        var lines = ["🎵 " + header, "Nightwell Music", ""]
        for (index, track) in entries.prefix(300).enumerated() {
            lines.append("\(index + 1). \(track.artist) — \(track.title)")
        }
        if entries.count > 300 { lines.append("И ещё \(entries.count - 300) треков") }
        return lines.joined(separator: "\n")
    }
    func refreshOffline() async {
        if let running = offlineRefreshTask {
            offlineRefreshPending = true
            await running.value
            return
        }
        let task = Task { [weak self] in
            guard let self else { return }
            repeat {
                self.offlineRefreshPending = false
                await self.scanOffline()
            } while self.offlineRefreshPending && !Task.isCancelled
            self.offlineRefreshTask = nil
        }
        offlineRefreshTask = task
        await task.value
    }
    private func scanOffline() async {
        let server = origin, generation = sessionGeneration
        let value = await Task.detached(priority: .utility) { () -> (tracks: [Track]?, damaged: [Track]?)? in
            guard let raw = try? OfflineStore.operation(["op": "listAll"], origin: server) else { return nil }
            func decode(_ key: String) -> [Track]? {
                guard let data = try? JSONSerialization.data(withJSONObject: raw[key] ?? []) else { return nil }
                return try? JSONDecoder().decode([Track].self, from: data)
            }
            return (decode("tracks"), decode("damaged"))
        }.value
        guard origin == server, sessionGeneration == generation, let value else { return }
        let updatedTracks = value.tracks.map { catalogUpdated($0) }
        let changed = updatedTracks.map { $0 != offline } ?? false
        if let tracks = updatedTracks, changed { offline = tracks }
        if let broken = value.damaged, broken != damagedOffline { damagedOffline = broken }
        syncPlaybackConnectivity()
        if changed && hasNetworkPath && connectionStatus == "Онлайн" && !offline.isEmpty {
            let savedTracks = offline
            Task.detached(priority: .utility) {
                await OfflineArtworkArchive.shared.backfill(savedTracks, origin: server)
            }
        }
    }
    func download(_ list: [Track]) async {
        guard !deviceLimitReached else { error = deviceLimitMessage; return }
        guard !list.isEmpty else { return }
        guard let account else { authPresented = true; return }
        // The user may lock the phone immediately after pressing Download.
        // Allow the entitlement check to finish and the entire playlist to
        // enter URLSession.background before foreground execution is suspended.
        let preparation = OfflineDownloadPreparation()
        defer { preparation.end() }
        struct DownloadAccess: Decodable { let premium: Bool }
        let owner = account.id
        do {
            let state: DownloadAccess = try await api.request("api/premium/me")
            // Personal Premium already grants access. Only query family
            // entitlement if the first response did not grant it.
            var allowed = state.premium
            if !allowed {
                let family: AccountAccessStatus? = try? await api.request("/api/account/access")
                allowed = family?.premium == true
            }
            guard self.account?.id == owner else { return }
            guard allowed else {
                error = "Скачивание доступно с личным или семейным Premium."
                return
            }
        } catch { self.error = error.localizedDescription; return }
        await BackgroundDownloads.shared.enqueue(list, origin: origin, account: account.id)
    }
    func repairDamagedDownloads() async {
        guard account != nil else { authPresented = true; return }
        let broken = damagedOffline.filter { !$0.id.hasPrefix("local_") }
        guard !broken.isEmpty else {
            error = "Повреждённые локальные файлы нужно импортировать заново из «Файлов»."
            return
        }
        await download(broken)
    }
    func downloadProgress(_ id: String) -> Double? {
        guard let account else { return nil }
        let key = origin.absoluteString + "|" + account.id + "|" + id
        // Include queued tracks at 0%, and hide the indicator as soon as the
        // underlying job finishes instead of retaining the last displayed value.
        guard pendingDownloadKeys.contains(key) else { return nil }
        let fraction = downloadFractions[key] ?? 0
        return fraction.isFinite ? min(1, max(0, fraction)) : 0
    }
    func playlistDownloadProgress(_ tracks: [Track]) -> Double? {
        guard !pendingDownloadKeys.isEmpty else { return nil }
        return playlistDownloadProgress(trackIDs: tracks.map(\.id))
    }
    func playlistDownloadProgress(trackIDs: [String]) -> Double? {
        guard let account, !trackIDs.isEmpty, !pendingDownloadKeys.isEmpty else { return nil }
        let prefix = origin.absoluteString + "|" + account.id + "|"
        // No pending job means the circular ring and playlist progress bar hide.
        guard trackIDs.contains(where: { pendingDownloadKeys.contains(prefix + $0) }) else { return nil }
        let total = trackIDs.reduce(0.0) { result, id in
            let key = prefix + id
            if completedDownloadKeys.contains(key) || downloadedTrackIDs.contains(id) {
                return result + 1
            }
            // Queued tracks contribute 0 until data is actually transferred.
            if pendingDownloadKeys.contains(key) {
                let fraction = downloadFractions[key] ?? 0
                return result + (fraction.isFinite ? min(0.999, max(0, fraction)) : 0)
            }
            return result
        }
        return min(0.999, total / Double(trackIDs.count))
    }
    func isDownloaded(_ track: Track) -> Bool {
        // Row rendering is a pure in-memory lookup; playback still validates
        // the actual file and refreshOffline supplies authoritative IDs.
        downloadedTrackIDs.contains(track.id)
    }
    func removeDownload(_ track: Track) async {
        // A playback projection can carry an empty account string. Resolve
        // the actual saved recording first, never treat an empty scope as a path.
        let saved = downloadedByID[track.id] ?? damagedOffline.first(where: { $0.id == track.id })
        let owner = [saved?._offline_account, track._offline_account, account?.id]
            .compactMap { $0 }.first { !$0.isEmpty } ?? "device"
        let server = origin, generation = sessionGeneration
        do {
            try await Task.detached(priority: .utility) {
                try OfflineStore.removeDownload(origin: server, account: owner, id: track.id)
            }.value
            guard origin == server, sessionGeneration == generation else { return }
            offline.removeAll { $0.id == track.id && ($0._offline_account ?? owner) == owner }
            damagedOffline.removeAll { $0.id == track.id && ($0._offline_account ?? owner) == owner }
            syncPlaybackConnectivity()
            await refreshOffline()
        } catch {
            guard origin == server, sessionGeneration == generation else { return }
            self.error = "Не удалось удалить скачанный трек: " + error.localizedDescription
        }
    }
    func importFiles(_ urls: [URL]) async {
        let server = origin
        for url in urls {
            let access = url.startAccessingSecurityScopedResource()
            defer { if access { url.stopAccessingSecurityScopedResource() } }
            do {
                let asset = AVURLAsset(url: url)
                guard let exporter = AVAssetExportSession(
                    asset: asset, presetName: AVAssetExportPresetAppleM4A)
                else { throw APIError(message: "Не удалось прочитать аудиофайл") }
                let temp = FileManager.default.temporaryDirectory
                    .appendingPathComponent(UUID().uuidString + ".m4a")
                defer { try? FileManager.default.removeItem(at: temp) }
                exporter.outputURL = temp
                exporter.outputFileType = .m4a
                await withCheckedContinuation { (continuation: CheckedContinuation<Void, Never>) in
                    exporter.exportAsynchronously { continuation.resume() }
                }
                guard exporter.status == .completed else {
                    throw exporter.error ?? APIError(message: "Неподдерживаемый формат")
                }
                let duration = try await asset.load(.duration).seconds
                let id = "local_" + UUID().uuidString.replacingOccurrences(of: "-", with: "")
                let title = url.deletingPathExtension().lastPathComponent
                // Avoid a full-file Data/Base64 allocation on the main actor.
                try await Task.detached(priority: .utility) {
                    try OfflineStore.importLocalFile(
                        temp, id: id, title: title, duration: duration, origin: server)
                }.value
            } catch { self.error = error.localizedDescription }
        }
        await refreshOffline()
        screen = .offline
    }
    func changeServer(_ value: String) async {
        guard let url = ServerAddress.validated(value) else { error = "Нужен HTTPS-адрес без пути и параметров"; return }
        cancelWavePreparation()
        waveStarterHistory.removeAll()
        NativePlayer.shared.stop(); preloadTask?.cancel(); preloadTask = nil; lastPreloadIDs = []; lastPreloadAt = .distantPast; leaveSearch(); catalog = []; results = []; artistResults = []; playlists = []; likes = []; account = nil; profileNickname = ""; profileAvatar = nil; searchCache = [:]; artistSearchCache = [:]
        sessionGeneration = UUID(); starting = false; snapshotSaveTask?.cancel(); libraryRefresh.cancel(); connectionCheck?.cancel(); connectionCheck = nil; connectionCheckGeneration = UUID(); sessionReady = false
        stopLiveSync()
        clearDeviceLimit(); deviceAccessChecking = false; deviceRegistrationRevision = UUID()
        origin = url; api = MusicAPI(origin: url); lastWave = []; restoreAutoFavoritesSetting(); cacheAccount(); await api.setCSRF(nil); UserDefaults.standard.set(url.absoluteString, forKey: "nightwell.server"); await start()
    }
}




