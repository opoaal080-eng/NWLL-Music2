import AVFoundation
import MediaPlayer
import UIKit
import CryptoKit

struct NativeTrack {
    let id: String
    let title: String
    let artist: String
    let album: String
    let duration: Double
    let cover: String?
    let source: String?
    let sourceURL: String?
    let remote: Bool
    var offline: Bool = false
    var offlineAccount: String = ""
    var offlineLyrics: [String: Any]? = nil
    var explicit: Bool? = nil
    var catalogRevision: Int? = nil
}

enum OfflineRhythmRanker {
    static func rank(_ tracks: [NativeTrack], history: [MusicIdentityEntry], favorites: Set<String>,
                     skipped: Set<String>, hidden: Set<String>, blocked: Set<String>, now: Date = Date()) -> [NativeTrack] {
        let recent = history.filter { now.timeIntervalSince($0.day) < 30 * 86400 }
        var affinity: [String: Double] = [:]
        var lastHeard: [String: Date] = [:]
        for item in recent {
            affinity[RecommendationOrder.key(item.artist), default: 0] += max(0, item.seconds) / 60
            lastHeard[item.trackID] = max(lastHeard[item.trackID] ?? .distantPast, item.day)
        }
        func score(_ track: NativeTrack) -> Double {
            let age = now.timeIntervalSince(lastHeard[track.id] ?? .distantPast) / 86400
            let artistScore: Double = min(12.0, affinity[RecommendationOrder.key(track.artist)] ?? 0.0)
            let favoriteScore: Double = favorites.contains(track.id) ? 5.0 : 0.0
            let freshness: Double = min(6.0, max(0.0, age))
            let penalty: Double = skipped.contains(track.id) ? 30.0 : 0.0
            return artistScore + favoriteScore + freshness - penalty
        }
        var ranked: [(offset: Int, track: NativeTrack, score: Double)] = []
        ranked.reserveCapacity(tracks.count)
        for (offset, track) in tracks.enumerated() {
            if hidden.contains(track.id) { continue }
            if blocked.contains(RecommendationOrder.key(track.artist)) { continue }
            ranked.append((offset: offset, track: track, score: score(track)))
        }
        ranked.sort { left, right in
            if left.score == right.score { return left.offset < right.offset }
            return left.score > right.score
        }
        return ranked.map { $0.track }
    }
}

/// Persistent cover cache for the iOS lock screen and Dynamic Island.
/// A successfully loaded original image stays available after app suspension.
/// Never store the generated NW placeholder or alter album artwork pixels.
enum LockScreenArtworkCache {
    private static let lock = NSLock()
    private static let maxFiles = 160

    private static func file(origin: URL, track: NativeTrack) -> URL? {
        guard !track.id.isEmpty,
              let caches = FileManager.default.urls(
                for: .cachesDirectory, in: .userDomainMask).first else { return nil }
        let key = origin.absoluteString + "|" + track.id + "|" + (track.cover ?? "")
        let digest = SHA256.hash(data: Data(key.utf8))
        let name = digest.map { String(format: "%02x", $0) }.joined() + ".jpg"
        return caches.appendingPathComponent("nw-lock-screen-artwork-v1", isDirectory: true)
            .appendingPathComponent(name)
    }

    static func load(origin: URL, track: NativeTrack) -> UIImage? {
        guard let path = file(origin: origin, track: track) else { return nil }
        lock.lock(); defer { lock.unlock() }
        guard let length = (try? path.resourceValues(forKeys: [.fileSizeKey]))?.fileSize,
              length > 0 && length <= 3 * 1024 * 1024,
              let bytes = try? Data(contentsOf: path, options: .mappedIfSafe)
        else { return nil }
        return UIImage(data: bytes)
    }

    static func save(_ image: UIImage, origin: URL, track: NativeTrack) {
        guard let path = file(origin: origin, track: track),
              let bytes = image.jpegData(compressionQuality: 0.87),
              bytes.count > 0 && bytes.count <= 3 * 1024 * 1024 else { return }
        lock.lock(); defer { lock.unlock() }
        do {
            let parent = path.deletingLastPathComponent()
            try FileManager.default.createDirectory(at: parent, withIntermediateDirectories: true)
            try bytes.write(to: path, options: [.atomic, .completeFileProtectionUntilFirstUserAuthentication])
            var file = path
            var resources = URLResourceValues()
            resources.isExcludedFromBackup = true
            try? file.setResourceValues(resources)
            let files = (try? FileManager.default.contentsOfDirectory(
                at: parent, includingPropertiesForKeys: [.contentModificationDateKey],
                options: [.skipsHiddenFiles])) ?? []
            if files.count > maxFiles {
                let oldFirst = files.sorted {
                    let a = (try? $0.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate) ?? .distantPast
                    let b = (try? $1.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate) ?? .distantPast
                    return a < b
                }
                for stale in oldFirst.prefix(files.count - maxFiles) {
                    try? FileManager.default.removeItem(at: stale)
                }
            }
        } catch {
            // Artwork persistence is best effort, never block audio.
        }
    }
}

// Manually publish playback state: the local EQ engine and the streaming
// AVPlayer can each be the audible source, but share one remote command center.
// All state changes and AVPlayer commands run on the main thread.
enum PlaybackSleepTimer {
    static func deadline(minutes: Int, now: Date = Date()) -> Date? {
        guard (1...180).contains(minutes) else { return nil }
        return now.addingTimeInterval(Double(minutes) * 60)
    }
    static func remaining(_ deadline: Date?, now: Date = Date()) -> Int {
        guard let deadline else { return 0 }
        let seconds = deadline.timeIntervalSince(now)
        guard seconds.isFinite else { return 0 }
        return Int(max(0, min(10800, ceil(seconds))))
    }
}

final class NativePlayer {
    static let shared = NativePlayer()
    let player = AVPlayer()
    private var nextAsset: AVURLAsset?
    private var pendingWaveAudio: WaveStartupAudio?
    private var activeWaveAudio: WaveStartupAudio?
    private var nextAssetID: String?
    private var nextAssetWarmup: Task<Void, Never>?
    private var nextFileDownload: EnvelopeDownload?
    private var nextFileAttempt: Int?
    private var nextWarmFile: WaveStartupAudio?
    private var nextWarmFileIdentity: Int?
    private var shufflePlanSource = ""
    private var shufflePlanRevision = -1
    private var shufflePlanID = ""

    private func plannedShuffleIndex(_ options: [Int]) -> Int {
        let source = current?.id ?? ""
        if shufflePlanSource == source, shufflePlanRevision == Int(queueRevision),
           let selected = options.first(where: { tracks[$0].id == shufflePlanID }) { return selected }
        let selected = shuffledIndex(options)
        shufflePlanSource = source; shufflePlanRevision = Int(queueRevision)
        shufflePlanID = tracks.indices.contains(selected) ? tracks[selected].id : ""
        return selected
    }

    private func nextPrefetchIndex() -> Int? {
        if let queued = nextQueuedIndex { return queued }
        if shuffle && tracks.count > 1 {
            let choices = waveActive ? tracks.indices.filter { $0 > index } : tracks.indices.filter { $0 != index }
            return choices.isEmpty ? nil : plannedShuffleIndex(choices)
        }
        if index + 1 < tracks.count { return index + 1 }
        return !waveActive && repeatMode == 1 && tracks.count > 1 ? 0 : nil
    }

    private func cancelNextFileDownload(clear: Bool = false) {
        let download = nextFileDownload
        nextFileDownload = nil
        download?.cancel()
        nextFileAttempt = nil
        if clear { nextWarmFile = nil; nextWarmFileIdentity = nil }
    }

    private func prefetchNativeFile(_ track: NativeTrack, url: URL, origin: URL, identity: Int) {
        guard nextFileDownload == nil, nextFileAttempt != identity,
              nextWarmFileIdentity != identity, track.duration > 0, track.duration <= 600,
              AudioStreamPrefetch.sameOrigin(origin, url),
              URLComponents(url: url, resolvingAgainstBaseURL: true)?.queryItems?.contains(where: { $0.name == "format" && $0.value == "file" }) == true,
              enginePlayback.ready || (player.currentItem?.asset as? AVURLAsset)?.url.isFileURL == true || bufferedAudioSeconds() >= 8 else { return }
        nextFileAttempt = identity
        let ticket = warmupGeneration
        let owner = offlineAccount
        let quality = UserDefaults.standard.string(forKey: "nw-audio-quality") ?? "auto"
        var request = URLRequest(url: url, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 30)
        request.allHTTPHeaderFields = HTTPCookie.requestHeaderFields(with: cookies)
        request.setValue(NightwellClientDevice.id, forHTTPHeaderField: "X-NW-Device-ID")
        request.setValue("ios", forHTTPHeaderField: "X-NW-Device-Platform")
        if let credential = try? AccountDeviceVault.read(origin: origin, account: owner) {
            request.setValue(credential.device_token, forHTTPHeaderField: "X-NW-Device-Token")
        }
        let download = EnvelopeDownload(origin: origin, byteLimit: 12 * 1024 * 1024, priority: URLSessionTask.lowPriority)
        nextFileDownload = download
        download.start(request) { [weak self] result in
            DispatchQueue.main.async {
                guard let self, self.warmupGeneration == ticket, self.nextFileDownload === download else {
                    if case let .success(file) = result { try? FileManager.default.removeItem(at: file) }
                    return
                }
                self.nextFileDownload = nil
                self.nextFileAttempt = nil
                guard case let .success(file) = result else {
                    NSLog("Nightwell next-file prefetch: %@", String(describing: result))
                    self.nextWarmAttempt = ProcessInfo.processInfo.systemUptime + 8
                    return
                }
                let asset = AVURLAsset(url: file)
                Task { @MainActor [weak self] in
                    let duration = (try? await asset.load(.duration).seconds) ?? 0
                    guard let self, self.warmupGeneration == ticket, self.nextAssetID == track.id,
                          self.origin == origin, self.offlineAccount == owner,
                          self.streamRequestIdentity(track: track, url: url, origin: origin) == identity,
                          duration.isFinite, duration > 0, duration >= track.duration - 2 else {
                        try? FileManager.default.removeItem(at: file); return
                    }
                    self.nextWarmFile = WaveStartupAudio(id: track.id, origin: origin, owner: owner,
                        quality: quality, url: file, asset: asset)
                    self.nextWarmFileIdentity = identity
                }
            }
        }
    }
    private var pausedWarmup: Task<Void, Never>?
    private var pausedWarmupID = UUID()
    private var pausedWarmupKey = ""
    private var pausedWarmRetryAt: TimeInterval = 0
    private var pausedAudio: [Int: WaveStartupAudio] = [:]
    private var pausedAssets: [Int: AVURLAsset] = [:]
    private var pausedBufferRequested = false

    private func cancelPausedWarmup(clear: Bool = false) {
        pausedWarmupID = UUID()
        pausedWarmup?.cancel(); pausedWarmup = nil
        pausedWarmupKey = ""
        pausedWarmRetryAt = 0
        if clear { pausedAudio.removeAll(); pausedAssets.removeAll() }
    }

    private func prepareWhilePaused() {
        guard pausedBufferRequested, !wantsPlay, !transportPausePending,
              compatibilityDownload == nil, appIsActive, connectionOnline, let current, let origin else { return }
        if let item = player.currentItem, let asset = item.asset as? AVURLAsset,
           !asset.url.isFileURL, !enginePlayback.ready {
            // The current AVPlayerItem remains attached at rate zero.
            // Increase forward loading without starting a muted decoder.
            item.preferredForwardBufferDuration = max(60, streamBufferSeconds)
            item.canUseNetworkResourcesForLiveStreamingWhilePaused = true
            ProgressiveHTTPSLoader.warm(asset, bytes: 2 * 1024 * 1024, fromPlayhead: true)
        }
        let first = nextPrefetchIndex()
        var indices = [index]
        if let first, tracks.indices.contains(first), first != index { indices.append(first) }
        if !shuffle {
            for i in tracks.indices where i > index && !indices.contains(i) && indices.count < 4 {
                indices.append(i)
            }
            if repeatMode == 1 && !waveActive {
                for i in tracks.indices where !indices.contains(i) && indices.count < 4 { indices.append(i) }
            }
        }
        let candidates = indices.map { tracks[$0] }
        let quality = UserDefaults.standard.string(forKey: "nw-audio-quality") ?? "auto"
        let requests = candidates.compactMap { track -> (NativeTrack, URL, Int)? in
            guard !track.offline,
                  OfflineStore.audio(origin: origin, account: track.offlineAccount.isEmpty ? offlineAccount : track.offlineAccount, id: track.id) == nil,
                  let url = URL(string: streamPath(for: track), relativeTo: origin)?.absoluteURL else { return nil }
            return (track, url, streamRequestIdentity(track: track, url: url, origin: origin))
        }
        let identities = Set(requests.map { $0.2 })
        let key = current.id + "|" + String(queueRevision) + "|" + quality + "|" + requests.map { String($0.2) }.joined(separator: ",")
        if key == pausedWarmupKey {
            guard pausedWarmup == nil, ProcessInfo.processInfo.systemUptime >= pausedWarmRetryAt else { return }
        }
        cancelPausedWarmup()
        pausedAudio = pausedAudio.filter { identities.contains($0.key) }
        pausedAssets = pausedAssets.filter { identities.contains($0.key) }
        pausedWarmupKey = key
        pausedWarmRetryAt = ProcessInfo.processInfo.systemUptime + 12
        let ticket = pausedWarmupID
        let owner = offlineAccount
        let cookieSnapshot = cookies
        pausedWarmup = Task(priority: .utility) { @MainActor [weak self] in
            guard let self else { return }
            defer { if self.pausedWarmupID == ticket { self.pausedWarmup = nil } }
            // Current stream gets first opportunity to fill its forward buffer.
            do { try await Task.sleep(nanoseconds: 2_000_000_000) } catch { return }
            for (track, url, identity) in requests {
                guard !Task.isCancelled, self.pausedWarmupID == ticket,
                      self.pausedBufferRequested, !self.wantsPlay, self.connectionOnline,
                      self.current?.id == current.id,
                      self.streamRequestIdentity(track: track, url: url, origin: origin) == identity else { return }
                if self.pausedAudio[identity] != nil || self.nextWarmFileIdentity == identity || self.nextFileAttempt == identity { continue }
                let isCurrent = track.id == current.id
                let asset = self.pausedAssets[identity] ?? self.playbackAsset(track, url: url, cookies: cookieSnapshot)
                if asset.url.scheme == "nightwell-progressive" {
                    self.pausedAssets[identity] = asset
                    if !isCurrent {
                        if await ProgressiveHTTPSLoader.hasPrefix(asset, bytes: 1024 * 1024) { continue }
                        ProgressiveHTTPSLoader.warm(asset, bytes: 1024 * 1024)
                    }
                    if !(await ProgressiveHTTPSLoader.hasFailed(asset)) { continue }
                }
                // Cache original FILE bytes without lossy conversion, including on pause.
                if track.duration > 0, track.duration <= 720,
                   AudioStreamPrefetch.sameOrigin(origin, url),
                   URLComponents(url: url, resolvingAgainstBaseURL: true)?.queryItems?.contains(where: { $0.name == "format" && $0.value == "file" }) == true {
                    let download = EnvelopeDownload(origin: origin, byteLimit: 12 * 1024 * 1024, priority: URLSessionTask.lowPriority)
                    var request = URLRequest(url: url, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 30)
                    request.allHTTPHeaderFields = HTTPCookie.requestHeaderFields(with: cookieSnapshot)
                    request.setValue(NightwellClientDevice.id, forHTTPHeaderField: "X-NW-Device-ID")
                    request.setValue("ios", forHTTPHeaderField: "X-NW-Device-Platform")
                    if let credential = try? AccountDeviceVault.read(origin: origin, account: owner) {
                        request.setValue(credential.device_token, forHTTPHeaderField: "X-NW-Device-Token")
                    }
                    let received: Result<URL, Error> = await withTaskCancellationHandler(operation: {
                        await withCheckedContinuation { continuation in download.start(request) { continuation.resume(returning: $0) } }
                    }, onCancel: { Task { @MainActor in download.cancel() } })
                    if case let .success(file) = received {
                        let local = AVURLAsset(url: file)
                        let duration = (try? await local.load(.duration).seconds) ?? 0
                        if !Task.isCancelled, self.pausedWarmupID == ticket, duration.isFinite, duration > 0, duration >= track.duration - 2 {
                            self.pausedAudio[identity] = WaveStartupAudio(id: track.id, origin: origin, owner: owner, quality: quality, url: file, asset: local)
                            continue
                        }
                        try? FileManager.default.removeItem(at: file)
                    } else { NSLog("Nightwell paused FILE prefetch: %@", String(describing: received)) }
                    guard !Task.isCancelled, self.pausedWarmupID == ticket else { return }
                    continue
                }
                let playable = (try? await asset.load(.isPlayable)) ?? false
                guard !Task.isCancelled, self.pausedWarmupID == ticket else { return }
                if playable {
                    self.pausedAssets[identity] = asset
                    // Export only compatible short recordings, with a strict
                    // per-track file cap. HLS that cannot be exported still
                    // receives the existing manifest/media-byte warmup.
                    if quality == "auto", track.duration > 0, track.duration <= 720,
                       let exporter = AVAssetExportSession(asset: asset, presetName: AVAssetExportPresetAppleM4A) {
                        let temp = FileManager.default.temporaryDirectory.appendingPathComponent("nw-pause-" + UUID().uuidString + ".m4a")
                        exporter.outputURL = temp
                        exporter.outputFileType = .m4a
                        exporter.fileLengthLimit = 12 * 1024 * 1024
                        await withTaskCancellationHandler(operation: {
                            await withCheckedContinuation { (continuation: CheckedContinuation<Void, Never>) in
                                exporter.exportAsynchronously { continuation.resume() }
                            }
                        }, onCancel: { exporter.cancelExport() })
                        let size = (try? temp.resourceValues(forKeys: [.fileSizeKey]).fileSize) ?? 0
                        if !Task.isCancelled, self.pausedWarmupID == ticket,
                           exporter.status == .completed, WaveStartupAudio.validSize(size), size <= 12 * 1024 * 1024 {
                            let local = AVURLAsset(url: temp)
                            let length = (try? await local.load(.duration).seconds) ?? 0
                            if !Task.isCancelled, self.pausedWarmupID == ticket, length.isFinite,
                               length >= track.duration - 2 {
                                self.pausedAudio[identity] = WaveStartupAudio(id: track.id, origin: origin,
                                    owner: owner, quality: quality, url: temp, asset: local)
                                continue
                            }
                        }
                        try? FileManager.default.removeItem(at: temp)
                    }
                    guard !Task.isCancelled, self.pausedWarmupID == ticket else { return }
                    _ = await AudioStreamPrefetch.check(url, origin: origin, cookies: cookieSnapshot)
                }
            }
            if self.pausedWarmupID == ticket { self.pausedWarmup = nil }
        }
    }
    private var warmupGeneration = UUID()
    private var nextWarmAttempt = 0.0
    private struct VerifiedNextAudio {
        let asset: AVURLAsset
        let requestIdentity: Int
        let checkedAt: TimeInterval
    }
    private var verifiedNextAudio: VerifiedNextAudio?

    private func streamRequestIdentity(track: NativeTrack, url: URL, origin: URL) -> Int {
        var hash = Hasher()
        hash.combine(track.id); hash.combine(track.offlineAccount)
        hash.combine(offlineAccount)
        hash.combine(url.absoluteString); hash.combine(origin.absoluteString)
        for cookie in cookies.sorted(by: { $0.name < $1.name }) {
            hash.combine(cookie.name); hash.combine(cookie.domain)
            hash.combine(cookie.path); hash.combine(cookie.value)
        }
        return hash.finalize()
    }

    private func invalidateNextAudioWarmup() {
        warmupGeneration = UUID()
        nextAssetWarmup?.cancel(); nextAssetWarmup = nil
        ProgressiveHTTPSLoader.stopWarm(nextAsset)
        cancelNextFileDownload(clear: true)
        nextAsset = nil; nextAssetID = nil; verifiedNextAudio = nil
        nextWarmAttempt = 0
        cancelPausedWarmup(clear: true)
    }

    // Only one AVPlayer owns decoding. Preparing the next AVURLAsset
    // asynchronously leaves the current song audible without creating a
    // second native decoder (the old pre-rolling player could crash at handoff).
    private var pendingNextTask: Task<Void, Never>?
    private var pendingNextTimeout: DispatchWorkItem?
    private var pendingNextIndex: Int?
    private var pendingManualSelection = false
    private var pendingForwardButton = false
    // Only a visible load error unlocks a second-tap skip.
    private var failedForwardTrackID: String?
    // A direct Next (when keep-playing is off) also requires a visible error
    // before a second tap skips the unsuccessful destination.
    private var directForwardTrackID: String?
    private var pendingNextGeneration = UUID()
    // Enabled by default, including for existing installations. Only new
    // playback selection commands consult this; no second decoder is created.
    private var keepCurrentUntilNextReady: Bool {
        UserDefaults.standard.object(forKey: "nw-keep-current-until-ready") as? Bool ?? true
    }

    func setKeepCurrentUntilNextReady(_ enabled: Bool) {
        UserDefaults.standard.set(enabled, forKey: "nw-keep-current-until-ready")
        if !enabled, let destination = pendingNextIndex {
            // If the user disables this while a track is preparing, immediately
            // release the pending handoff and load that requested track instead.
            cancelPendingNext()
            switchDirectly(to: destination)
        } else {
            publish()
        }
    }
    // Failed candidates stay excluded until audio from a working track starts.
    private var unavailableIDs = Set<String>()
    private let maxConsecutiveUnavailable = 12

    private func nextAvailableIndex(after failed: Int) -> Int? {
        guard unavailableIDs.count < maxConsecutiveUnavailable else { return nil }
        if let queued = nextQueuedIndex { return queued }
        let choices = tracks.indices.filter {
            $0 != index && !unavailableIDs.contains(tracks[$0].id)
                && (!waveActive || $0 > failed)
        }
        guard !choices.isEmpty else { return nil }
        if shuffle { return smartShuffleIndex(choices) }
        if let forward = choices.first(where: { $0 > failed }) { return forward }
        return !waveActive && repeatMode != 0 ? choices.first : nil
    }

    // When Next is pressed, keep the previous stream audible until a good
    // candidate can be prepared. An already-failed current stream is skipped
    // directly. Never retry an unavailable candidate in the same chain.
    @discardableResult
    private func skipUnavailable(at failed: Int, whileCurrentPlays: Bool) -> Bool {
        guard tracks.indices.contains(failed) else { return false }
        unavailableIDs.insert(tracks[failed].id)
        if let target = nextAvailableIndex(after: failed) {
            if whileCurrentPlays && keepCurrentUntilNextReady {
                beginPreparedNext(at: target)
            } else {
                switchDirectly(to: target)
            }
            return true
        }
        if waveActive && wantsPlay &&
           unavailableIDs.count < maxConsecutiveUnavailable && !waveWaiting {
            waveWaiting = true
            refillWave(force: true)
            if waveTask != nil {
                if !whileCurrentPlays { player.pause() }
                publish()
                return true
            }
            waveWaiting = false
        }
        return false
    }

    private func cancelPendingNext() {
        pendingNextGeneration = UUID()
        pendingNextTask?.cancel(); pendingNextTask = nil
        pendingNextTimeout?.cancel(); pendingNextTimeout = nil
        pendingNextIndex = nil
        pendingManualSelection = false
        pendingForwardButton = false
        failedForwardTrackID = nil
    }

    private func beginPreparedNext(at destination: Int, manual: Bool = false,
                                   forwardButton: Bool = false, retryingRoute: Bool = false) {
        guard pendingNextIndex == nil, !waveWaiting,
              tracks.indices.contains(destination), let origin else { return }
        failedForwardTrackID = nil
        directForwardTrackID = nil
        pendingManualSelection = manual
        pendingForwardButton = forwardButton
        let track = tracks[destination]
        if !retryingRoute && current?.id != track.id { resetStreamRoute(for: track) }
        let saved = OfflineStore.audio(origin: origin,
            account: track.offlineAccount.isEmpty ? offlineAccount : track.offlineAccount,
            id: track.id)
        guard !track.offline || saved != nil,
              let url = saved ?? URL(string: streamPath(for: track),
                relativeTo: origin)?.absoluteURL else {
            pendingNextIndex = destination
            pendingNextGeneration = UUID()
            handleNextFailure(ticket: pendingNextGeneration, reason: "Следующий трек недоступен.")
            return
        }
        pendingNextIndex = destination
        pendingNextGeneration = UUID()
        let ticket = pendingNextGeneration
        let identity = streamRequestIdentity(track: track, url: url, origin: origin)
        if let cached = (nextWarmFileIdentity == identity ? nextWarmFile : nil) ?? pausedAudio[identity], FileManager.default.fileExists(atPath: cached.url.path) {
            pendingWaveAudio = cached
            commitPreparedNext(cached.asset, destination: destination, ticket: ticket)
            return
        }
        let expectedURL = playbackAssetURL(track, url: url)
        let paused = pausedAssets[identity].flatMap { $0.url == expectedURL ? $0 : nil }
        let asset = nextAssetID == track.id && nextAsset?.url == expectedURL
            ? nextAsset! : (paused ?? playbackAsset(track, url: url, cookies: cookies))
        let trustWarm = verifiedNextAudio.map {
            $0.asset === asset && $0.requestIdentity == identity &&
            AudioStreamPrefetch.isFresh($0.checkedAt)
        } ?? false
        let requestCookies = cookies
        error = ""
        beginBackgroundHandoff()
        pendingNextTask = Task { @MainActor [weak self] in
            guard let self else { return }
            do {
                // Real audio bytes for the SAME URL/account, verified recently,
                // permit skipping the extra HTTP check. Metadata alone does not.
                async let playable = asset.load(.isPlayable)
                let cachedPrefix = await ProgressiveHTTPSLoader.hasPrefix(asset)
                async let responding = self.hasFirstStreamBytes(
                    url, origin: origin, cookies: requestCookies, reusable: trustWarm || cachedPrefix)
                let (isPlayable, hasBytes) = try await (playable, responding)
                guard !Task.isCancelled,
                      self.pendingNextGeneration == ticket,
                      self.pendingNextIndex == destination else { return }
                if isPlayable && hasBytes {
                    self.commitPreparedNext(asset, destination: destination, ticket: ticket)
                } else {
                    self.handleNextFailure(ticket: ticket, reason: "Не удалось получить аудиоданные следующего трека.")
                }
            } catch {
                guard !Task.isCancelled else { return }
                self.handleNextFailure(ticket: ticket, reason: "Следующий трек не загрузился.")
            }
        }
        let deadline = DispatchWorkItem { [weak self] in
            self?.handleNextFailure(ticket: ticket,
                reason: "Следующий трек загружается слишком долго.")
        }
        pendingNextTimeout = deadline
        DispatchQueue.main.asyncAfter(deadline: .now() + (manual ? 60 : 60), execute: deadline)
        publish()
    }

    private func hasFirstStreamBytes(_ url: URL, origin: URL,
                                     cookies: [HTTPCookie], reusable: Bool) async -> Bool {
        if reusable { return true }
        // HLS playlist alone is available but never accepted as cached audio.
        return await AudioStreamPrefetch.check(url, origin: origin, cookies: cookies).available
    }

    private func handleNextFailure(ticket: UUID, reason: String) {
        guard pendingNextGeneration == ticket else { return }
        let destination = pendingNextIndex
        let manuallySelected = pendingManualSelection
        let wasForwardButton = pendingForwardButton
        let length = player.currentItem?.duration.seconds ?? .nan
        let reachedEnd = ended || (length.isFinite && length > 0 &&
            playbackPosition >= length - 0.25)
        cancelPendingNext()
        if let destination, tracks.indices.contains(destination),
           wantsPlay, advanceStreamRoute(for: tracks[destination]) {
            beginPreparedNext(at: destination, manual: manuallySelected, forwardButton: wasForwardButton, retryingRoute: true)
            return
        }
        // A manual Next request must show a failure before a further press
        // can skip the failed candidate. The previous song stays audible.
        if manuallySelected, wasForwardButton, let destination,
           tracks.indices.contains(destination) {
            failedForwardTrackID = tracks[destination].id
            endBackgroundHandoff()
            if reachedEnd { wantsPlay = false; player.pause() }
            error = "Не удалось загрузить трек. Нажми «Далее» ещё раз, чтобы пропустить его."
            publish()
            return
        }
        // A tapped song is an explicit selection: on timeout keep the old
        // stream instead of silently jumping to a third track.
        if !manuallySelected,
           let destination, skipUnavailable(at: destination, whileCurrentPlays: !reachedEnd) {
            return
        }
        endBackgroundHandoff()
        if reachedEnd { wantsPlay = false; player.pause() }
        error = reason + (reachedEnd
            ? " Доступных следующих треков пока нет."
            : " Текущий трек продолжает играть.")
        publish()
    }

    private func commitPreparedNext(_ asset: AVURLAsset,
                                    destination: Int, ticket: UUID) {
        guard pendingNextGeneration == ticket,
              pendingNextIndex == destination,
              tracks.indices.contains(destination) else { return }
        cancelPendingNext()
        nextAsset = asset
        nextAssetID = tracks[destination].id
        switchDirectly(to: destination, preparedRoute: true)
    }

    private func switchForward(to destination: Int) {
        guard tracks.indices.contains(destination) else { return }
        directForwardTrackID = tracks[destination].id
        switchDirectly(to: destination)
    }

    private func switchDirectly(to destination: Int, preparedRoute: Bool = false) {
        guard tracks.indices.contains(destination) else { return }
        index = destination
        let remaining = queuedIDs.intersection(tracks.dropFirst(index + 1).map { $0.id })
        if remaining != queuedIDs { queuedIDs = remaining; queueRevision += 1 }
        // Deleted local downloads cannot recover via network retries.
        if let origin, tracks[destination].offline,
           OfflineStore.audio(origin: origin,
               account: tracks[destination].offlineAccount.isEmpty
                   ? offlineAccount : tracks[destination].offlineAccount,
               id: tracks[destination].id) == nil {
            if skipUnavailable(at: destination, whileCurrentPlays: false) { return }
            wantsPlay = false
            player.pause()
            error = "Офлайн-файл недоступен. Других доступных треков нет."
            endBackgroundHandoff()
            publish()
            return
        }
        fadeNextAutomatically = true
        load(preparedRoute: preparedRoute)
        play()
    }

    private let nowPlayingCenter = MPNowPlayingInfoCenter.default()
    private let remoteCommands = MPRemoteCommandCenter.shared()
    // Writing the system Now Playing dictionary on every visual tick causes
    // avoidable main-thread work, especially during EQ playback.
    private var lastNowPlayingID = ""
    private var lastNowPlayingIndex = -1
    private var lastNowPlayingQueueRevision = -1
    private var lastNowPlayingState = -1
    private var lastNowPlayingPosition = -1.0
    private var lastNowPlayingUpdate = 0.0
    private var lastNowPlayingArtwork: MPMediaItemArtwork?
    private var audioMeter = LocalAudioMeter()
    private let enginePlayback = NativeEQPlayback()
    private var eqDownload: EnvelopeDownload?
    private var premiumEQRequested = false
    private var trackSound = TrackSoundProfile()
    private var eqRequested: Bool { premiumEQRequested || trackSound.needsEngine }
    private var repeatTrackID: String?
    private var repeatsRemaining = 0
    private var activeMoment: TrackMoment?
    private var momentTrackID: String?
    private var loopMoment = false
    private var personalTrackID: String?
    private var personalTrackScope = ""
    private var eqGeneration = UUID()
    private var eqAttempted = false
    private var eqBands = [Double](repeating: 0, count: 5)
    private var eqExpiry = 0.0
    private var engineTimer: Timer?
    private(set) var sleepDeadline: Date?
    private var sleepTimer: Timer?

    func setSleepTimer(minutes: Int) {
        guard let deadline = PlaybackSleepTimer.deadline(minutes: minutes) else { return }
        cancelSleepTimer()
        sleepDeadline = deadline
        let timer = Timer(fire: deadline, interval: 0, repeats: false) { [weak self] _ in
            _ = self?.checkSleepTimer()
        }
        sleepTimer = timer
        RunLoop.main.add(timer, forMode: .common)
    }

    func cancelSleepTimer() {
        sleepTimer?.invalidate()
        sleepTimer = nil
        sleepDeadline = nil
    }

    @discardableResult private func checkSleepTimer() -> Bool {
        guard let deadline = sleepDeadline, deadline <= Date() else { return false }
        cancelSleepTimer()
        pause()
        return true
    }
    private(set) var premiumSoundStatus = "Запустите трек и выберите пресет."
    // Keep the last real playhead when AVPlayer/AVAudioPlayerNode stop advancing on pause.
    private var playbackPosition: Double {
        // Never ask a stopped decoder for the visible paused position.
        // The renderer may briefly report an older sample or zero after pausing.
        if !wantsPlay { return lastPosition }
        let live = enginePlayback.ready ? enginePlayback.position : player.currentTime().seconds
        return live.isFinite && live >= 0 ? max(lastPosition, live) : lastPosition
    }
    private var audible: Bool { enginePlayback.ready ? enginePlayback.playing : player.timeControlStatus == .playing }
    private let independentMeter = IndependentAudioMeter()
    private var usesLiveMeter = true
    private var liveMeterStartUptime = ProcessInfo.processInfo.systemUptime
    var onChange: (() -> Void)?
    private(set) var origin: URL?
    private var tracks: [NativeTrack] = []
    // Explicit requests take priority over automatic playlist/mix choices.
    // Keep IDs separate from catalogue metadata and persist them with playback.
    private var queuedIDs = Set<String>()
    private var nextQueuedIndex: Int? {
        PlaybackQueueInsertion.nextQueuedIndex(in: tracks, after: index,
            queuedIDs: queuedIDs.subtracting(unavailableIDs), id: { $0.id })
    }
    private(set) var queueRevision = 0

    // The online queue is held separately while a confirmed, prolonged outage
    // changes only the upcoming songs. All transitions remain on the main queue.
    private struct OnlineQueueBeforeOutage {
        let tracks: [NativeTrack]
        let index: Int
        let queuedIDs: Set<String>
        let waveActive: Bool
    }
    private var onlineQueueBeforeOutage: OnlineQueueBeforeOutage?
    private var connectionOnline = true
    // A decoder failure is not the same as the user pressing Pause.
    private var playbackRequested = false
    private var offlineCandidates: [NativeTrack] = []
    private var offlineFavoriteIDs: Set<String> = []
    private var offlineSwitchWork: DispatchWorkItem?
    private var resumeOriginalQueueAfterSong = false
    private let offlineSwitchDelay: TimeInterval = 12

    var isOfflineQueueActive: Bool { onlineQueueBeforeOutage != nil }

    // Called by MusicStore's existing NWPathMonitor / verified API checks.
    // A network path alone is not treated as proof that the server recovered.
    func updateConnectivity(online: Bool, downloaded: [[String: Any]], favoriteIDs: Set<String> = []) {
        offlineFavoriteIDs = favoriteIDs
        offlineCandidates = downloaded.compactMap { nativeTrack(from: $0) }
            .filter { $0.offline }
        let changed = connectionOnline != online
        connectionOnline = online
        if online {
            offlineSwitchWork?.cancel()
            offlineSwitchWork = nil
            // Restore the online *upcoming* queue immediately after the server
            // is reachable. The local/current audio item keeps playing until
            // its natural end; only the subsequent songs change.
            if onlineQueueBeforeOutage != nil {
                restoreOriginalQueueAfterCurrent()
            } else if changed, wantsPlay, current?.offline != true, !audible, !enginePlayback.ready {
                recovery.cancel(resetBudget: true)
                if let current { failedStreamRoutes[current.id] = nil }
                load(position: lastPosition, recovering: true)
            }
        } else if changed || (onlineQueueBeforeOutage == nil && offlineSwitchWork == nil) {
            scheduleOfflineQueue()
        }
    }

    private func scheduleOfflineQueue() {
        guard !connectionOnline, onlineQueueBeforeOutage == nil,
              offlineSwitchWork == nil, current != nil else { return }
        let work = DispatchWorkItem { [weak self] in
            guard let self else { return }
            self.offlineSwitchWork = nil
            guard !self.connectionOnline, self.onlineQueueBeforeOutage == nil else { return }
            self.activateOfflineQueue()
        }
        offlineSwitchWork = work
        DispatchQueue.main.asyncAfter(deadline: .now() + offlineSwitchDelay, execute: work)
    }

    private func activateOfflineQueue() {
        guard let current, origin != nil, tracks.indices.contains(index) else { return }
        var verified: [NativeTrack] = []
        var seen = Set<String>()
        // MusicStore has already verified the files off the main thread.
        // Avoid scanning every audio file again during a UI queue handoff.
        for track in offlineCandidates where
            (!holidayWaveActive || HolidayWave.matches(title: track.title, artist: track.artist)) &&
            seen.insert(track.id).inserted {
            verified.append(track)
        }
        let byID = Dictionary(uniqueKeysWithValues: verified.map { ($0.id, $0) })
        let currentLocal = byID[current.id] ?? (current.offline ? current : nil)
        var following: [NativeTrack] = []
        var selected = Set([current.id])
        // Prefer the offline copies of songs already planned to play next.
        for track in tracks.dropFirst(index + 1) {
            if let local = byID[track.id], selected.insert(local.id).inserted {
                following.append(local)
            }
        }
        // Rank remaining verified downloads without a network request.
        // Never reorder the explicitly queued, locally available songs.
        if let origin = origin {
            let history = MusicIdentityHistory.shared.snapshot(origin: origin, owner: offlineAccount)
            let hidden = Set(UserDefaults.standard.stringArray(forKey: "nw-hidden-recommendations|" + origin.absoluteString + "|" + offlineAccount) ?? [])
            let blocked = Set(UserDefaults.standard.stringArray(forKey: "nw-hidden-artists|" + origin.absoluteString + "|" + offlineAccount) ?? [])
            let skipped = SkipFeedback.recentIDs(origin: origin, account: offlineAccount)
            let ranked = OfflineRhythmRanker.rank(verified, history: history, favorites: offlineFavoriteIDs,
                skipped: Set(skipped), hidden: hidden, blocked: blocked)
            for local in ranked where selected.insert(local.id).inserted { following.append(local) }
        } else {
            for local in verified where selected.insert(local.id).inserted { following.append(local) }
        }
        guard currentLocal != nil || !following.isEmpty else { return }

        onlineQueueBeforeOutage = OnlineQueueBeforeOutage(
            tracks: tracks, index: index, queuedIDs: queuedIDs, waveActive: waveActive)
        cancelPendingNext()
        invalidateNextAudioWarmup()
        waveTask?.cancel(); waveTask = nil; waveGeneration = UUID()
        waveWaiting = false
        waveActive = false
        unavailableIDs.removeAll()
        queuedIDs.removeAll()
        tracks = [currentLocal ?? current] + following
        index = 0
        queueRevision += 1
        // Never cut off an audible buffered stream. If the stream has already
        // stalled, start the first local file rather than retry remote tracks.
        if (wantsPlay || playbackRequested) && !audible {
            recovery.cancel(resetBudget: true)
            if currentLocal != nil {
                load(position: playbackPosition)
                play()
            } else if tracks.count > 1 {
                switchDirectly(to: 1)
            }
        }
        // A buffered online song may continue playing during the handoff.
        // Reload its locally saved artwork without restarting the audio item.
        if currentLocal != nil && audible {
            fetchArtwork(tracks[0], generation: itemGeneration, preferOffline: true)
        }
        prewarmNextAsset()
        publish()
    }

    // Switch the visible/upcoming queue back without replacing the decoder.
    // The current local song finishes normally before the first online song.
    private func restoreOriginalQueueAfterCurrent() {
        guard let saved = onlineQueueBeforeOutage, let playingTrack = current else { return }
        cancelPendingNext()
        invalidateNextAudioWarmup()
        let prefix = Array(saved.tracks.prefix(saved.index)).filter { $0.id != playingTrack.id }
        let remainder = saved.tracks.dropFirst(saved.index + 1)
            .filter { $0.id != playingTrack.id }
        tracks = prefix + [playingTrack] + remainder
        index = prefix.count
        queuedIDs = saved.queuedIDs.intersection(Set(remainder.map(\.id)))
        waveActive = saved.waveActive
        waveWaiting = false
        unavailableIDs.removeAll()
        onlineQueueBeforeOutage = nil
        resumeOriginalQueueAfterSong = true
        queueRevision += 1
        prewarmNextAsset()
        publish()
        // Offline queue may already be exhausted before connection recovers.
        if ended && playbackRequested && index + 1 < tracks.count {
            resumeOriginalQueueAfterSong = false
            switchDirectly(to: index + 1)
        }
    }

    private var appIsActive = UIApplication.shared.applicationState == .active
    private var usesNowPlaying27: Bool {
        #if canImport(NowPlaying)
        if #available(iOS 27.0, *) { return true }
        #endif
        return false
    }
    private var offlineAccount = ""
    private var index = 0
    private var cookies: [HTTPCookie] = []
    private var requestedPosition = 0.0
    private var waitingForReady = false
    private var wantsPlay = false
    private var ended = false
    private var repeatMode = 0
    private var shuffle = UserDefaults.standard.integer(forKey: "nw-shuffle-mode") != 0
    private var shuffleStyle = max(0, min(2, UserDefaults.standard.integer(forKey: "nw-shuffle-mode"))) // off, random, smart
    private var shuffleHistory: [String] = []
    private func shuffledIndex(_ options: [Int]) -> Int {
        guard !options.isEmpty else { return index }
        return shuffleStyle == 2 ? smartShuffleIndex(options) : (options.randomElement() ?? options[0])
    }
    private func smartShuffleIndex(_ options: [Int]) -> Int {
        guard !options.isEmpty else { return index }
        let recentIDs = Array(shuffleHistory.suffix(max(5,min(36,tracks.count/2))))
        let recentArtists = Set(shuffleHistory.suffix(6).compactMap { id in
            tracks.first(where: { $0.id == id })?.artist.lowercased()
        })
        var best = -Double.infinity
        var selected = options[0]
        for candidate in options {
            let track = tracks[candidate]
            let lastPlayed = recentIDs.lastIndex(of: track.id)
            let repeatedPenalty = lastPlayed.map {
                8.0 * Double($0 + 1) / Double(max(1,recentIDs.count))
            } ?? 0
            let sameArtist = current?.artist.lowercased() == track.artist.lowercased()
            let artistPenalty = sameArtist ? 3.5 :
                (recentArtists.contains(track.artist.lowercased()) ? 1.8 : 0)
            let value = Double.random(in:0..<2) - repeatedPenalty - artistPenalty
            if value > best { best = value; selected = candidate }
        }
        return selected
    }
    private var error = ""
    private var waveSettings = WaveSettings()
    private var waveActive = false
    private var holidayWaveActive = false
    private var holidaySearchIndex = 0
    private var waveSeedArtists: [String] = []
    private var waveSeen: [String] = []
    private var waveTask: URLSessionDataTask?
    private var waveGeneration = UUID()
    private var waveRetryAt = Date.distantPast
    private var waveRefillFailures = 0
    private var waveWaiting = false
    private var waveTimer: Timer?
    private var itemObservation: NSKeyValueObservation?
    // Visualizer audio taps are optional work: attaching before the first
    // samples can delay a fresh AVPlayerItem on slower networks.
    private var meterActivation: DispatchWorkItem?
    private var playbackStatusObservation: NSKeyValueObservation?
    private var endObserver: NSObjectProtocol?
    private var failureObserver: NSObjectProtocol?
    private var stallObserver: NSObjectProtocol?
    private var stallCheck: DispatchWorkItem?
    private var startupTimeout: DispatchWorkItem?
    private var attemptedTrackID = ""
    private var attemptedTrackLoads = 0

    // AVPlayer can remain in an unknown or waiting state without reporting
    // .failed. Give it a chance to start, then use the usual recovery/skip path.
    private func bufferedAudioSeconds() -> Double {
        guard let item = player.currentItem else { return 0 }
        let position = player.currentTime().seconds
        guard position.isFinite else { return 0 }
        return item.loadedTimeRanges.reduce(0.0) { result, value in
            let range = value.timeRangeValue
            let start = range.start.seconds, end = CMTimeRangeGetEnd(range).seconds
            guard start.isFinite, end.isFinite, start <= position + 0.25, end >= position else { return result }
            return max(result, end - position)
        }
    }

    private func monitorStartup(generation: UUID, began: TimeInterval? = nil, previousBuffer: Double = 0) {
        startupTimeout?.cancel()
        let start = began ?? ProcessInfo.processInfo.systemUptime
        let check = DispatchWorkItem { [weak self] in
            guard let self, self.itemGeneration == generation, self.wantsPlay,
                  (self.waitingForReady || !self.audible) else { return }
            let buffered = self.bufferedAudioSeconds()
            let elapsed = ProcessInfo.processInfo.systemUptime - start
            // Extend only while real buffered media is increasing; absolute
            // cap prevents a slow manifest/decoder from waiting forever.
            if elapsed < 60 && buffered > previousBuffer + 0.20 {
                self.monitorStartup(generation: generation, began: start, previousBuffer: buffered)
            } else {
                self.playbackFailed(URLError(.timedOut), generation: generation)
            }
        }
        startupTimeout = check
        let delay: TimeInterval = began == nil ? 30 : min(10, max(0.5, 60 - (ProcessInfo.processInfo.systemUptime - start)))
        DispatchQueue.main.asyncAfter(deadline: .now() + delay, execute: check)
    }
    private var backgroundHandoffTask: UIBackgroundTaskIdentifier = .invalid
    private let recovery = PlaybackRecovery()
    private var lastPosition = 0.0
    private var streamBufferSeconds = UserDefaults.standard.object(forKey: "nw-stream-buffer-seconds") == nil
        ? 0.0 : min(12.0, max(0.0, UserDefaults.standard.double(forKey: "nw-stream-buffer-seconds")))
    private var startupUptime = 0.0
    private var readyAfterSeconds: Double?
    private var audibleAfterSeconds: Double?
    private var streamStalls = 0
    private var lastAdaptiveBufferCheck = 0.0
    var startupDiagnostics: String {
        let ready = readyAfterSeconds.map { String(format: "%.2f с", $0) } ?? "…"
        let sound = audibleAfterSeconds.map { String(format: "%.2f с", $0) } ?? "…"
        let observed = player.currentItem?.accessLog()?.events.last?.observedBitrate ?? 0
        let throughput = observed.isFinite && observed > 0 ? String(format: "%.2f Мбит/с", observed / 1_000_000) : "нет замера"
        let state = compatibilityDownload != nil ? "загрузка" : (audible ? "воспроизводится" : (wantsPlay ? "загрузка" : "пауза"))
        let audio = "NAS · API: \(connectionOnline ? "доступен" : "нет связи") · Аудио: \(state)\nПодготовка: \(ready) · Звук: \(sound) · Остановки: \(streamStalls)\nСкорость аудио: \(throughput) · Буфер: \(String(format: "%.1f с", bufferedAudioSeconds()))" + (lastAudioFailure.isEmpty ? "" : "\nПоследний сбой: " + lastAudioFailure)
        #if canImport(NowPlaying)
        if #available(iOS 27.0, *) {
            let nowPlaying = MainActor.assumeIsolated {
                NightwellNowPlayingBridge27.shared.diagnostics
            }
            return audio + " | " + nowPlaying
        }
        #endif
        return audio + " | MediaPlayer"
    }
    private var fadeObserver: Any?
    private var baseVolume: Float = 1
    // Separate transport envelope preserves the user, EQ and track gains.
    private var transportGain: Float = 0
    private var transportRampTimer: Timer?
    private var transportRampID = UUID()
    private var transportPausePending = false
    private var awaitingTransportResume = false
    private let pauseFadeDuration: TimeInterval = 0.20
    private let resumeFadeDuration: TimeInterval = 0.30
    private var loudnessStrength = UserDefaults.standard.object(forKey: "nw-equal-volume") == nil ? 1.0 : min(1, max(0, UserDefaults.standard.double(forKey: "nw-equal-volume") / 100))
    private var loudnessAverage = 0.0
    private var loudnessGain = 1.0
    private var transitionSeconds = UserDefaults.standard.object(forKey: "nw-transition-seconds") == nil ? 0.0 : UserDefaults.standard.double(forKey: "nw-transition-seconds")
    private var fadeInActive = false
    private var fadeNextAutomatically = false
    private var timeObserver: Any?
    private var artwork: MPMediaItemArtwork?
    private var artworkImage: UIImage?
    private var artworkTrackID: String?
    private var artworkIdentity: String?
    private var artworkResolution = 0
    private var systemArtwork: MPMediaItemArtwork? {
        guard let current, let origin, artworkTrackID == current.id,
              artworkIdentity == DisplayedSystemArtwork.key(origin: origin, id: current.id, cover: current.cover)
        else { return nil }
        return artwork
    }
    private var artworkLoadTask: Task<Void, Never>?
    private var itemGeneration = UUID()
    private var seekGeneration = UUID()
    private var resumeAfterInterruption = false
    private var callInterruptionEnded = false
    private var callResumeRetry: DispatchWorkItem?
    private var callResumeAttempts = 0
    private var observers: [NSObjectProtocol] = []
    private var current: NativeTrack? { tracks.indices.contains(index) ? tracks[index] : nil }
    private init() {
        UserDefaults.standard.removeObject(forKey: "nw-child-playback-policy-v1")
        // Buffer intermittent HLS/HTTP streams instead of forcing immediate playback
        // and risking short rebuffering gaps on fluctuating connections.
        player.automaticallyWaitsToMinimizeStalling = true
        // Track the native playback clock even while the SwiftUI scene is asleep.
        // A handoff task is released only once the new stream really starts.
        playbackStatusObservation = player.observe(\.timeControlStatus, options: [.new]) { [weak self] player, _ in
            DispatchQueue.main.async { [weak self] in
                guard let self else { return }
                if player.timeControlStatus == .playing && self.wantsPlay {
                    self.beginTransportResumeIfReady()
                    // Start with a small forward buffer, then restore the user's
                    // full jitter-resistance preference after audio begins.
                    if self.current?.offline != true, let item = player.currentItem {
                        self.updateAdaptiveBuffer(item, force: true)
                    }
                    if let item = player.currentItem {
                        self.scheduleLiveMeterActivation(for: item)
                    }
                    // Full-file remote EQ export must not compete with the
                    // first audible samples of a newly selected stream.
                    self.prepareEqualizerPlayback()
                    self.endBackgroundHandoff()
                    self.prewarmNextAsset()
                    if !self.waitingForReady {
                        // A playable next item resets the bounded failure chain.
                        self.unavailableIDs.removeAll()
                        self.attemptedTrackLoads = 0
                    }
                }
            }
        }
        do { try AVAudioSession.sharedInstance().setCategory(.playback, mode: .default, policy: .longFormAudio) }
        catch { self.error = "Не удалось настроить звук." }
        timeObserver = player.addPeriodicTimeObserver(forInterval: CMTime(seconds: 0.5, preferredTimescale: 600),
                                                      queue: .main) { [weak self] _ in
            // The EQ source has its own clock. Publishing both clocks made the
            // complete playback/UI pipeline run twice for the same audio source.
            guard let self, !self.enginePlayback.ready else { return }
            if self.checkSleepTimer() { return }
            self.beginTransportResumeIfReady()
            if self.wantsPlay && !self.waitingForReady && self.player.currentItem?.status == .readyToPlay {
                let position = self.playbackPosition
                if position.isFinite && position >= 0 { self.lastPosition = position }
            }
            if self.wantsPlay && self.audible && self.audibleAfterSeconds == nil && self.startupUptime > 0 {
                self.audibleAfterSeconds = max(0, ProcessInfo.processInfo.systemUptime - self.startupUptime)
                self.directForwardTrackID = nil
                self.startupTimeout?.cancel(); self.startupTimeout = nil
            }
            if self.checkMomentBoundary() { return }
            self.updateLoudnessLeveling()
            if let item = self.player.currentItem, self.wantsPlay, self.audible {
                self.updateAdaptiveBuffer(item)
                if self.eqRequested && !self.eqAttempted { self.prepareEqualizerPlayback() }
                if self.nextAssetWarmup == nil && ProcessInfo.processInfo.systemUptime >= self.nextWarmAttempt &&
                    (self.verifiedNextAudio == nil || !AudioStreamPrefetch.isFresh(self.verifiedNextAudio!.checkedAt)) {
                    self.prewarmNextAsset()
                }
            }
            self.refreshIndependentMeter(); self.refillWave(); self.publish()
        }
        observers.append(NotificationCenter.default.addObserver(forName: UIApplication.didBecomeActiveNotification,
            object: nil, queue: .main) { [weak self] _ in
                guard let self else { return }
                self.appIsActive = true
                if self.checkSleepTimer() { return }
                self.endBackgroundHandoff()
                if self.callInterruptionEnded { self.attemptCallResume() }
                self.refreshIndependentMeter()
                self.prepareWhilePaused()
                if self.systemArtwork == nil, let track = self.current {
                    self.fetchArtwork(track, generation: self.itemGeneration, preferOffline: track.offline)
                }
                // Never remove Now Playing on foreground entry. iOS owns the
                // Dynamic Island's presentation; the lock screen, Control
                // Center and connected accessories need the same media session.
                self.publish()
            })
        observers.append(NotificationCenter.default.addObserver(forName: UIApplication.willResignActiveNotification,
            object: nil, queue: .main) { [weak self] _ in
                self?.appIsActive = false
                self?.cancelPausedWarmup()
                self?.updateFade()
                self?.independentMeter.cancel(keepingEnvelope: true)
                self?.publish()
            })
        observers.append(NotificationCenter.default.addObserver(forName: UIApplication.didEnterBackgroundNotification,
            object: nil, queue: .main) { [weak self] _ in
                // Refresh playback position on background transition without
                // recreating or withdrawing the system media session.
                if let self {
                    if self.transportPausePending { self.finishTransportPause() }
                    else if self.transportRampTimer != nil {
                        self.cancelTransportRamp()
                        self.transportGain = self.wantsPlay ? 1 : 0
                        self.updateFade()
                    }
                    self.publish()
                }
            })
        fadeObserver = player.addPeriodicTimeObserver(forInterval: CMTime(seconds: 0.04, preferredTimescale: 600), queue: .main) { [weak self] _ in
            guard let self, self.transitionSeconds > 0, self.wantsPlay,
                  self.appIsActive else { return }
            self.updateFade()
        }
        if usesNowPlaying27 {
            // Avoid two competing Now Playing publishers/command handlers.
            // iOS 27 is handled by NightwellNowPlayingBridge27.
            nowPlayingCenter.nowPlayingInfo = nil
        } else {
            // The AVPlayer is intentionally paused when the local EQ engine owns
            // playback. An AVPlayer-backed MPNowPlayingSession would therefore
            // advertise Pause (rate=0) even while the EQ engine is audible.
            let center = remoteCommands
            center.skipForwardCommand.isEnabled = false
            center.skipBackwardCommand.isEnabled = false
            center.seekForwardCommand.isEnabled = false
            center.seekBackwardCommand.isEnabled = false
            center.playCommand.addTarget { [weak self] _ in
                DispatchQueue.main.async { self?.play() }
                return .success
            }
            center.pauseCommand.addTarget { [weak self] _ in
                DispatchQueue.main.async { self?.pause() }
                return .success
            }
            center.togglePlayPauseCommand.addTarget { [weak self] _ in
                DispatchQueue.main.async {
                    guard let self else { return }
                    self.wantsPlay ? self.pause() : self.play()
                }
                return .success
            }
            center.nextTrackCommand.addTarget { [weak self] _ in DispatchQueue.main.async { self?.step(1) }; return .success }
            center.previousTrackCommand.addTarget { [weak self] _ in DispatchQueue.main.async { self?.step(-1) }; return .success }
            center.changePlaybackPositionCommand.addTarget { [weak self] event in
                guard let event = event as? MPChangePlaybackPositionCommandEvent else { return .commandFailed }
                DispatchQueue.main.async { self?.seek(event.positionTime) }; return .success
            }
        }
        observers.append(NotificationCenter.default.addObserver(forName: AVAudioSession.interruptionNotification,
            object: nil, queue: .main) { [weak self] note in self?.interruption(note) })
        observers.append(NotificationCenter.default.addObserver(forName: AVAudioSession.routeChangeNotification,
            object: nil, queue: .main) { [weak self] note in
                self?.routeChanged(note)
            })
        waveTimer = Timer(timeInterval: 5, repeats: true) { [weak self] _ in
            self?.refillWave()
            self?.prepareWhilePaused()
        }
        if let waveTimer { RunLoop.main.add(waveTimer, forMode: .common) }
        enginePlayback.onEnd = { [weak self] in self?.finishTrack() }
        engineTimer = Timer(timeInterval: 0.25, repeats: true) { [weak self] _ in
            guard let self else { return }
            if self.checkSleepTimer() { return }
            self.enginePlayback.apply()
            if self.enginePlayback.ready {
                self.beginTransportResumeIfReady()
                if self.wantsPlay && self.enginePlayback.playing {
                    let position = self.enginePlayback.position
                    if position.isFinite && position >= 0 { self.lastPosition = position }
                    if self.audibleAfterSeconds == nil && self.startupUptime > 0 {
                        self.audibleAfterSeconds = max(0, ProcessInfo.processInfo.systemUptime - self.startupUptime)
                        self.directForwardTrackID = nil
                    }
                }
                if self.checkMomentBoundary() { return }
                if self.wantsPlay && self.enginePlayback.playing { self.prewarmNextAsset() }
                self.updateFade(); self.refillWave(); self.refreshIndependentMeter(); self.publish()
            }
        }
        if let engineTimer { RunLoop.main.add(engineTimer, forMode: .common) }
        publish()
    }

    func prepare(_ data: [String: Any], origin: URL, cookies: [HTTPCookie],
                 typedQueue: [Track]? = nil, waveAudio: WaveStartupAudio? = nil) {
        guard let selected = data["id"] as? String else { return }
        let incoming: [NativeTrack]
        if let typedQueue {
            incoming = typedQueue.prefix(1000).compactMap { nativeTrack(from: $0) }
        } else {
            guard let raw = data["queue"] as? [[String: Any]] else { return }
            incoming = raw.prefix(1000).compactMap { nativeTrack(from: $0) }
        }
        let seasonal = (data["holiday_wave"] as? Bool == true)
        let queue = incoming.filter {
            (!seasonal || HolidayWave.matches(title: $0.title, artist: $0.artist))
        }
        guard let selectedIndex = queue.firstIndex(where: { $0.id == selected }) else { return }
        cancelCompatibilityDownload(); compatibilityAttempted.removeAll(); clearProgressiveAssets()
        streamRouteOverrides.removeAll(); failedStreamRoutes.removeAll(); recentStreamFiles.removeAll(); diagnosticsTrack = ""; lastAudioFailure = ""
        cancelPendingNext()
        invalidateNextAudioWarmup()
        directForwardTrackID = nil
        unavailableIDs.removeAll()
        attemptedTrackID = ""; attemptedTrackLoads = 0
        startupTimeout?.cancel(); startupTimeout = nil
        fadeInActive = false; fadeNextAutomatically = false
        offlineSwitchWork?.cancel(); offlineSwitchWork = nil
        onlineQueueBeforeOutage = nil
        resumeOriginalQueueAfterSong = false
        playbackRequested = false
        let nextAccount = data["account"] as? String ?? ""
        if self.offlineAccount != nextAccount || self.origin != origin { cancelSleepTimer() }
        self.offlineAccount = nextAccount
        let previousOrigin = self.origin
        self.origin = origin
        self.cookies = cookies.filter { cookie in
            let domain = cookie.domain.trimmingCharacters(in: CharacterSet(charactersIn: ".")).lowercased()
            let host = origin.host?.lowercased() ?? ""
            return (host == domain || host.hasSuffix("." + domain)) && (cookie.expiresDate ?? .distantFuture) > Date()
        }
        // iOS AVPlayer cannot attach custom headers reliably. The Nightwell server
        // supports the same device credential as a scoped in-memory HTTP cookie.
        // Never save this cookie in the global cookie jar or send it to an outside host.
        if self.offlineAccount != "device",
           let credential = try? AccountDeviceVault.read(origin: origin, account: self.offlineAccount),
           let tokenCookie = HTTPCookie(properties: [
                .domain: origin.host ?? "", .path: "/", .name: "nw_device_token",
                .value: credential.device_token, .secure: "TRUE"
           ]) {
            self.cookies.removeAll(where: { $0.name == "nw_device_token" })
            self.cookies.append(tokenCookie)
        }
        let nextWave = ((data["wave"] as? Bool ?? false) || seasonal)
        if !waveActive || !nextWave || previousOrigin != origin { waveSeen = [] }
        waveTask?.cancel(); waveTask = nil; waveGeneration = UUID()
        waveSettings = WaveSettings(data["wave_preferences"] as? [String: Any] ?? [:])
        waveActive = nextWave
        holidayWaveActive = seasonal
        holidaySearchIndex = Int.random(in: 0..<HolidayWave.queries.count * 2)
        waveSeedArtists = Array((data["wave_seed_artists"] as? [String] ?? []).prefix(5))
        waveWaiting = false; waveRetryAt = .distantPast; waveRefillFailures = 0
        pendingWaveAudio = waveAudio
        tracks = queue; queueRevision += 1; index = selectedIndex; wantsPlay = false
        queuedIDs = Set(data["queued_ids"] as? [String] ?? [])
            .intersection(queue.dropFirst(selectedIndex + 1).map { $0.id })
        load(position: max(0, ((data["position"] as? NSNumber)?.doubleValue ?? 0) / 1000))
        if !connectionOnline { scheduleOfflineQueue() }
    }

    private func nativeTrack(from track: Track) -> NativeTrack? {
        // Preserve the existing normalization for any unverified metadata.
        if track._artist_attribution_version != ArtistAttribution.version { return nativeTrack(from: track.dictionary) }
        let allowed = CharacterSet(charactersIn: "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_-")
        guard !track.id.isEmpty, track.id.unicodeScalars.allSatisfy({ allowed.contains($0) }) else { return nil }
        var lyrics: [String: Any]?
        if let value = track._offline_lyrics, let data = try? JSONEncoder().encode(value) {
            lyrics = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
        }
        let credit = artistCredit(for: track.dictionary)
        return NativeTrack(id: track.id, title: credit.title, artist: credit.artist,
            album: track.album ?? "", duration: track.duration ?? 0, cover: track.cover_url,
            source: track.source, sourceURL: track.source_url, remote: track.is_remote ?? false,
            offline: track._offline ?? false, offlineAccount: track._offline_account ?? "", offlineLyrics: lyrics, explicit: track.explicit, catalogRevision: track.catalog_revision)
    }

    // Called on the main thread. Update the display queue without preparing
    // audio again, seeking, or changing the user's playback order.
    func applyCatalogMetadata(_ updates: [String:Track]) {
        guard !updates.isEmpty else { return }
        var changed = false
        func updated(_ item: NativeTrack) -> NativeTrack {
            guard let fresh = updates[item.id], (item.catalogRevision ?? 0) <= (fresh.catalog_revision ?? 0) else { return item }
            let revision = fresh.catalog_revision
            if item.title == fresh.title, item.artist == fresh.artist, item.album == (fresh.album ?? ""),
               item.cover == fresh.cover_url, item.explicit == fresh.explicit, item.catalogRevision == revision { return item }
            changed = true
            return NativeTrack(id:item.id,title:fresh.title,artist:fresh.artist,album:fresh.album ?? "",
                duration:item.duration,cover:fresh.cover_url,source:item.source,sourceURL:item.sourceURL,remote:item.remote,
                offline:item.offline,offlineAccount:item.offlineAccount,offlineLyrics:item.offlineLyrics,
                explicit:fresh.explicit,catalogRevision:revision)
        }
        tracks = tracks.map(updated)
        offlineCandidates = offlineCandidates.map(updated)
        if let saved = onlineQueueBeforeOutage {
            onlineQueueBeforeOutage = OnlineQueueBeforeOutage(tracks:saved.tracks.map(updated),index:saved.index,queuedIDs:saved.queuedIDs,waveActive:saved.waveActive)
        }
        if changed { queueRevision += 1; publish() }
    }

    func presentationQueue() -> [Track] {
        tracks.map { item in
            var lyrics: Lyrics?
            if let raw = item.offlineLyrics, let data = try? JSONSerialization.data(withJSONObject: raw) {
                lyrics = try? JSONDecoder().decode(Lyrics.self, from: data)
            }
            var track = Track(id: item.id, title: item.title, artist: item.artist,
                album: item.album, duration: item.duration, cover_url: item.cover,
                source: item.source, source_url: item.sourceURL, is_remote: item.remote,
                _offline: item.offline, _offline_account: item.offlineAccount,
                _offline_lyrics: lyrics, _artist_checked: true, explicit: item.explicit, _artist_attribution_version: ArtistAttribution.version)
            track.catalog_revision = item.catalogRevision
            return track
        }
    }

    private func nativeTrack(from item: [String: Any]) -> NativeTrack? {
        let allowed = CharacterSet(charactersIn: "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_-")
        guard let id = item["id"] as? String, !id.isEmpty,
              id.unicodeScalars.allSatisfy({ allowed.contains($0) }) else { return nil }
        let performer = artistCredit(for: item)
        return NativeTrack(id: id, title: performer.title, artist: performer.artist,
            album: item["album"] as? String ?? "",
            duration: (item["duration"] as? NSNumber)?.doubleValue ?? 0,
            cover: item["cover_url"] as? String, source: item["source"] as? String,
            sourceURL: item["source_url"] as? String, remote: item["is_remote"] as? Bool ?? false,
            offline: item["_offline"] as? Bool ?? false,
            offlineAccount: item["_offline_account"] as? String ?? "",
            offlineLyrics: item["_offline_lyrics"] as? [String: Any], explicit: item["explicit"] as? Bool, catalogRevision: (item["catalog_revision"] as? NSNumber)?.intValue)
    }

    private var attributionIndex = ArtistAttribution.ReferenceIndex()
    private var attributionOrigin: URL?
    private var attributionAccount = ""
    func setAttributionIndex(_ index: ArtistAttribution.ReferenceIndex, origin: URL, account: String) {
        attributionIndex = index
        attributionOrigin = origin
        attributionAccount = account
    }
    private func artistCredit(for item: [String: Any]) -> (title: String, artist: String) {
        let title = item["title"] as? String ?? ""
        let artist = item["artist"] as? String ?? ""
        func corrected(_ title: String, _ artist: String) -> (title: String, artist: String) {
            guard attributionOrigin == origin, attributionAccount == offlineAccount,
                  !(item["metadata_title"] is String && (item["metadata_artist"] is String || item["performer"] is String || item["artist_credit"] is String)),
                  let fix = attributionIndex.correct(title: title, artist: artist, id: item["id"] as? String ?? "",
                      isrc: item["isrc"] as? String, duration: (item["duration"] as? NSNumber)?.doubleValue)
            else { return (title, artist) }
            return fix
        }
        if (item["_artist_attribution_version"] as? NSNumber)?.intValue == ArtistAttribution.version {
            return corrected(title, artist)
        }
        let recovered = ArtistAttribution.recoverV2(artist: artist, uploader: item["uploader"] as? String,
            version: (item["_artist_attribution_version"] as? NSNumber)?.intValue)
        let value = ArtistAttribution.resolve(
            title: title, artist: recovered.artist, source: item["source"] as? String,
            sourceURL: item["source_url"] as? String, remote: item["is_remote"] as? Bool,
            performer: item["performer"] as? String,
            artistCredit: item["artist_credit"] as? String,
            metadataArtist: item["metadata_artist"] as? String,
            metadataTitle: item["metadata_title"] as? String, uploader: recovered.uploader
        )
        return corrected(value.title, value.artist)
    }

    // Nightwell Adaptive Streaming: routes are scoped to this queue/account.
    // Always use the existing authenticated server endpoints; no new API.
    private var streamRouteOverrides: [String: String] = [:]
    private var nativeFILEOnly = Set<String>()
    private var progressiveAssets: [Int: AVURLAsset] = [:]
    private var progressiveOrder: [Int] = []

    private func usesProgressiveRange(_ track: NativeTrack, url: URL) -> Bool {
        guard let origin, AudioStreamPrefetch.sameOrigin(origin, url), url.scheme == "https",
              !nativeFILEOnly.contains(track.id), url.path.hasPrefix("/api/stream/") else { return false }
        return URLComponents(url: url, resolvingAgainstBaseURL: true)?.queryItems?.contains { $0.name == "format" && $0.value == "file" } == true
    }
    private func playbackAssetURL(_ track: NativeTrack, url: URL) -> URL {
        usesProgressiveRange(track, url: url) ? ProgressiveHTTPSLoader.assetURL(url) : NWZResourceLoader.assetURL(url)
    }
    private func playbackAsset(_ track: NativeTrack, url: URL, cookies: [HTTPCookie]) -> AVURLAsset {
        guard usesProgressiveRange(track, url: url), let origin else { return NWZResourceLoader.asset(url, cookies: cookies) }
        let identity = streamRequestIdentity(track: track, url: url, origin: origin)
        progressiveOrder.removeAll { $0 == identity }; progressiveOrder.append(identity)
        if let asset = progressiveAssets[identity] { return asset }
        var headers = HTTPCookie.requestHeaderFields(with: cookies)
        headers["X-NW-Device-ID"] = NightwellClientDevice.id
        headers["X-NW-Device-Platform"] = "ios"
        if let credential = try? AccountDeviceVault.read(origin: origin, account: offlineAccount) { headers["X-NW-Device-Token"] = credential.device_token }
        let asset = ProgressiveHTTPSLoader.asset(url, origin: origin, headers: headers)
        progressiveAssets[identity] = asset
        while progressiveOrder.count > 4 {
            let removed = progressiveAssets.removeValue(forKey: progressiveOrder.removeFirst())
            ProgressiveHTTPSLoader.stopWarm(removed)
        }
        return asset
    }
    private func clearProgressiveAssets() {
        for asset in progressiveAssets.values { ProgressiveHTTPSLoader.stopWarm(asset) }
        progressiveAssets.removeAll(); progressiveOrder.removeAll(); nativeFILEOnly.removeAll()
    }

    private var failedStreamRoutes: [String: Set<String>] = [:]
    private var lastAudioFailure = ""
    private var diagnosticsTrack = ""
    private var recentStreamFiles: [WaveStartupAudio] = []
    private var compatibilityDownload: EnvelopeDownload?
    private var compatibilityTicket = UUID()
    private var compatibilityTimeout: DispatchWorkItem?
    private var compatibilityAttempted = Set<String>()

    private func cancelCompatibilityDownload() {
        compatibilityTicket = UUID()
        compatibilityTimeout?.cancel(); compatibilityTimeout = nil
        let download = compatibilityDownload
        compatibilityDownload = nil
        download?.cancel()
    }

    // Last-resort transport for an authenticated FILE response that AVPlayer
    // cannot open remotely. It never uses the offline library or a third-party
    // cookie jar. A verified temporary audio file feeds the same AVPlayer.
    private func beginCompatibilityDownload(_ track: NativeTrack) -> Bool {
        guard wantsPlay, connectionOnline, !track.offline, let origin,
              compatibilityDownload == nil, !compatibilityAttempted.contains(track.id),
              (track.duration <= 0 || track.duration <= 1200),
              let url = URL(string: "api/stream/" + track.id + "?cache=1&format=file", relativeTo: origin)?.absoluteURL else { return false }
        compatibilityAttempted.insert(track.id)
        let ticket = UUID()
        compatibilityTicket = ticket
        let owner = offlineAccount
        let quality = UserDefaults.standard.string(forKey: "nw-audio-quality") ?? "auto"
        let generation = itemGeneration
        var request = URLRequest(url: url, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 30)
        request.allHTTPHeaderFields = HTTPCookie.requestHeaderFields(with: cookies)
        request.setValue(NightwellClientDevice.id, forHTTPHeaderField: "X-NW-Device-ID")
        request.setValue("ios", forHTTPHeaderField: "X-NW-Device-Platform")
        if let credential = try? AccountDeviceVault.read(origin: origin, account: owner) {
            request.setValue(credential.device_token, forHTTPHeaderField: "X-NW-Device-Token")
        }
        let download = EnvelopeDownload(origin: origin, byteLimit: 24 * 1024 * 1024, priority: URLSessionTask.highPriority)
        compatibilityDownload = download
        nextAssetWarmup?.cancel(); nextAssetWarmup = nil; warmupGeneration = UUID()
        cancelPausedWarmup()
        stallCheck?.cancel(); stallCheck = nil
        waitingForReady = true
        error = ""
        NSLog("Nightwell audio: compatibility download")
        let timeout = DispatchWorkItem { [weak self] in
            guard let self, self.compatibilityTicket == ticket else { return }
            self.compatibilityDownload?.cancel()
        }
        compatibilityTimeout = timeout
        DispatchQueue.main.asyncAfter(deadline: .now() + 60, execute: timeout)
        download.start(request) { [weak self] result in
            DispatchQueue.main.async {
                guard let self, self.compatibilityTicket == ticket,
                      self.itemGeneration == generation, self.current?.id == track.id,
                      self.origin == origin, self.offlineAccount == owner else {
                    if case let .success(file) = result { try? FileManager.default.removeItem(at: file) }
                    return
                }
                self.compatibilityTimeout?.cancel(); self.compatibilityTimeout = nil
                self.compatibilityDownload = nil
                switch result {
                case let .success(file):
                    let asset = AVURLAsset(url: file)
                    self.pendingWaveAudio = WaveStartupAudio(id: track.id, origin: origin, owner: owner,
                        quality: quality, url: file, asset: asset)
                    self.lastAudioFailure = ""
                    self.load(position: self.requestedPosition, recovering: true)
                case let .failure(failure):
                    let ns = failure as NSError
                    self.lastAudioFailure = ns.domain + " " + String(ns.code)
                    self.waitingForReady = false
                    self.wantsPlay = false
                    self.error = "Не удалось получить аудио. Нажми воспроизведение для повторной попытки."
                    self.endBackgroundHandoff()
                    self.publish()
                }
            }
        }
        publish()
        return true
    }

    private func resetStreamRoute(for track: NativeTrack) { resetStreamRoute(id: track.id) }

    private func resetStreamRoute(id: String) {
        failedStreamRoutes[id] = nil
        streamRouteOverrides[id] = nil
        compatibilityAttempted.remove(id)
        nativeFILEOnly.remove(id)
    }

    private func streamPath(for track: NativeTrack) -> String {
        streamRouteOverrides[track.id] ?? primaryStreamPath(for: track)
    }

    private func advanceStreamRoute(for track: NativeTrack) -> Bool {
        guard connectionOnline, !track.offline, let origin,
              OfflineStore.audio(origin: origin, account: track.offlineAccount.isEmpty ? offlineAccount : track.offlineAccount, id: track.id) == nil else { return false }
        let previous = streamPath(for: track)
        if let url = URL(string: previous, relativeTo: origin)?.absoluteURL, usesProgressiveRange(track, url: url) {
            nativeFILEOnly.insert(track.id)
            let key = streamRequestIdentity(track: track, url: url, origin: origin)
            ProgressiveHTTPSLoader.stopWarm(progressiveAssets.removeValue(forKey: key))
            progressiveOrder.removeAll { $0 == key }
            invalidateNextAudioWarmup()
            return true
        }
        failedStreamRoutes[track.id, default: []].insert(previous)
        let hls = "api/stream/" + track.id + "?cache=1&format=hls"
        let file = "api/stream/" + track.id + "?cache=1&format=file"
        let legacy = "api/stream/" + track.id + "?cache=1"
        let candidates = [primaryStreamPath(for: track), file, qualityHLSPath(for: track) ?? hls, hls, legacy]
        guard let next = candidates.first(where: { !(failedStreamRoutes[track.id] ?? []).contains($0) }) else { return false }
        streamRouteOverrides[track.id] = next
        // Previously verified bytes are specific to their original URL.
        invalidateNextAudioWarmup()
        return true
    }

    private func routeLabel(_ track: NativeTrack) -> String {
        let path = streamPath(for: track)
        if path.contains("audio-quality/") { return "HLS (качество)" }
        if path.hasSuffix("format=hls") { return "HLS" }
        if path.hasSuffix("format=file") { return nativeFILEOnly.contains(track.id) ? "HTTPS FILE (native)" : "HTTPS Range" }
        return "Авто сервера"
    }

    private func primaryStreamPath(for track: NativeTrack) -> String {
        let ready = UserDefaults.standard.string(forKey: "nw-nas2-ready-origin") == origin?.absoluteString
        return "api/stream/" + track.id + (ready ? "?cache=1&nas=2&format=file" : "?cache=1&format=file")
    }

    private func qualityHLSPath(for track: NativeTrack) -> String? {
        let choice = UserDefaults.standard.string(forKey: "nw-audio-quality") ?? "auto"
        let quality = (choice == "low" || choice == "economy") ? "economy" :
            (choice == "medium" || choice == "high") ? "high" : "auto"
        let soundCloud = track.source?.lowercased().contains("soundcloud") == true ||
            track.sourceURL?.lowercased().contains("soundcloud.com/") == true
        let available = UserDefaults.standard.bool(forKey: "nw-quality-ready") &&
            UserDefaults.standard.string(forKey: "nw-quality-ready-origin") == origin?.absoluteString
        if available && soundCloud && (quality == "economy" || quality == "high") {
            return "api/audio-quality/stream/" + track.id +
                "?quality=" + quality + "&format=hls"
        }
        return nil
    }

    // Use real AVPlayer bandwidth observations rather than assuming Wi-Fi
    // is always fast. Leave explicit user buffer settings unchanged.
    private func updateAdaptiveBuffer(_ item: AVPlayerItem, force: Bool = false) {
        let now = ProcessInfo.processInfo.systemUptime
        guard current?.offline != true, item.asset is AVURLAsset,
              let asset = item.asset as? AVURLAsset, !asset.url.isFileURL,
              force || now - lastAdaptiveBufferCheck >= 4 else { return }
        lastAdaptiveBufferCheck = now
        let target: Double
        if streamBufferSeconds > 0 { target = streamBufferSeconds }
        else if streamStalls > 0 { target = 8 }
        else if let event = item.accessLog()?.events.last,
                event.observedBitrate > 0, event.indicatedBitrate > 0 {
            let ratio = event.observedBitrate / event.indicatedBitrate
            target = ratio >= 4 ? 4 : (ratio >= 2 ? 6 : 8)
        } else { target = 0 } // Preserve native automatic estimation until measured.
        if abs(item.preferredForwardBufferDuration - target) > 0.1 {
            item.preferredForwardBufferDuration = target
        }
    }

    private func prewarmNextAsset() {
        guard compatibilityDownload == nil, wantsPlay, audible else { return }
        // Respect the user's explicit "play next" queue; never guess a
        // shuffle destination or prefetch an unrelated stream.
        let destination = nextPrefetchIndex()
        guard let destination, tracks.indices.contains(destination),
              !waveWaiting, let origin else {
            invalidateNextAudioWarmup()
            return
        }
        let next = tracks[destination]
        let saved = OfflineStore.audio(origin: origin,
            account: next.offlineAccount.isEmpty ? offlineAccount : next.offlineAccount, id: next.id)
        guard !next.offline || saved != nil,
              let url = saved ?? URL(string: streamPath(for: next), relativeTo: origin)?.absoluteURL else {
            invalidateNextAudioWarmup()
            return
        }
        if nextAssetID != next.id || nextAsset?.url != playbackAssetURL(next, url: url) {
            invalidateNextAudioWarmup()
            nextAsset = playbackAsset(next, url: url, cookies: cookies)
            nextAssetID = next.id
        }
        guard let asset = nextAsset else { return }
        let requestIdentity = streamRequestIdentity(track: next, url: url, origin: origin)
        if nextWarmFileIdentity == requestIdentity, let file = nextWarmFile, FileManager.default.fileExists(atPath: file.url.path) { return }
        if let proof = verifiedNextAudio, proof.asset === asset,
           proof.requestIdentity == requestIdentity,
           AudioStreamPrefetch.isFresh(proof.checkedAt) { return }
        if let saved {
            let key = origin.absoluteString + "|" + offlineAccount + "|" + next.offlineAccount + "|" + next.id
            independentMeter.prewarm(key: key, local: saved)
        }
        guard nextAssetWarmup == nil, wantsPlay,
              nextFileDownload == nil, ProcessInfo.processInfo.systemUptime >= nextWarmAttempt else { return }
        nextWarmAttempt = ProcessInfo.processInfo.systemUptime + 4
        let ticket = UUID()
        warmupGeneration = ticket
        let sourceID = current?.id
        nextAssetWarmup = Task(priority: .utility) { @MainActor [weak self] in
            do { try await Task.sleep(nanoseconds: saved == nil ? 350_000_000 : 100_000_000) }
            catch { return }
            guard let self, !Task.isCancelled, self.warmupGeneration == ticket else { return }
            guard self.wantsPlay, self.audible, self.current?.id == sourceID,
                  self.nextAsset === asset else {
                self.nextAssetWarmup = nil
                return
            }
            if saved == nil, !self.enginePlayback.ready,
               self.player.currentItem?.isPlaybackLikelyToKeepUp != true,
               self.bufferedAudioSeconds() < 4,
               (self.player.currentItem?.asset as? AVURLAsset)?.url.isFileURL != true {
                self.nextAssetWarmup = nil
                return
            }
            if asset.url.scheme == "nightwell-progressive" {
                ProgressiveHTTPSLoader.warm(asset, bytes: 1024 * 1024)
            }
            let playable = (try? await asset.load(.isPlayable)) ?? false
            guard !Task.isCancelled, self.warmupGeneration == ticket else { return }
            if saved == nil && (asset.url.scheme != "nightwell-progressive" || !playable) {
                self.prefetchNativeFile(next, url: url, origin: origin, identity: requestIdentity)
            }
            if playable {
                let cachedPrefix = await ProgressiveHTTPSLoader.hasPrefix(asset)
                let result: AudioStreamPrefetch.Outcome = saved != nil || cachedPrefix ? .audioBytes : .manifestOnly
                guard !Task.isCancelled, self.warmupGeneration == ticket else { return }
                if result.verifiedAudio, self.nextAsset === asset,
                   self.nextAssetID == next.id,
                   self.streamRequestIdentity(track: next, url: url, origin: origin) == requestIdentity {
                    self.verifiedNextAudio = VerifiedNextAudio(
                        asset: asset, requestIdentity: requestIdentity,
                        checkedAt: ProcessInfo.processInfo.systemUptime)
                }
            }
            self.nextAssetWarmup = nil
        }
    }

    private func beginBackgroundHandoff() {
        guard !appIsActive, wantsPlay, backgroundHandoffTask == .invalid else { return }
        // Finishing a stream must not leave the process suspended before the
        // replacement AVPlayerItem becomes ready and produces audio.
        backgroundHandoffTask = UIApplication.shared.beginBackgroundTask(
            withName: "Nightwell audio track transition") { [weak self] in
                DispatchQueue.main.async { [weak self] in self?.endBackgroundHandoff() }
            }
    }

    private func endBackgroundHandoff() {
        let task = backgroundHandoffTask
        guard task != .invalid else { return }
        backgroundHandoffTask = .invalid
        UIApplication.shared.endBackgroundTask(task)
    }

    private func load(position: Double = 0, recovering: Bool = false, preparedRoute: Bool = false) {
        cancelCompatibilityDownload()
        cancelPausedWarmup()
        let resumeOnReady = wantsPlay && (awaitingTransportResume || transportRampTimer != nil)
        let previousGain = transportGain
        if transportPausePending {
            enginePlayback.pause()
            player.pause()
        }
        cancelTransportRamp()
        transportGain = wantsPlay ? (resumeOnReady ? previousGain : 1) : 0
        awaitingTransportResume = resumeOnReady
        startupTimeout?.cancel(); startupTimeout = nil
        meterActivation?.cancel(); meterActivation = nil
        warmupGeneration = UUID()
        nextAssetWarmup?.cancel(); nextAssetWarmup = nil
        cancelNextFileDownload()
        startupUptime = ProcessInfo.processInfo.systemUptime
        lastAdaptiveBufferCheck = 0; nextWarmAttempt = 0
        readyAfterSeconds = nil; audibleAfterSeconds = nil
        if !recovering { streamStalls = 0; recovery.cancel(resetBudget: true); independentMeter.cancel(); resumeAfterInterruption = false }
        loudnessAverage = 0; loudnessGain = 1
        eqGeneration = UUID(); eqDownload?.cancel(); eqDownload = nil; eqAttempted = false; enginePlayback.stop()
        stallCheck?.cancel(); stallCheck = nil
        itemGeneration = UUID(); let generation = itemGeneration
        guard let current, let origin else { return }
        if !recovering && diagnosticsTrack != current.id {
            // Retire fallback state when leaving a track; a later selection starts with HTTPS.
            // Preserve a fallback already verified by the current prepared handoff.
            if !diagnosticsTrack.isEmpty { resetStreamRoute(id: diagnosticsTrack) }
            if !preparedRoute { resetStreamRoute(for: current) }
        }
        if diagnosticsTrack != current.id { diagnosticsTrack = current.id; lastAudioFailure = "" }
        let personalScope = origin.absoluteString + "|" + offlineAccount
        if personalTrackID != current.id || personalTrackScope != personalScope || !recovering {
            if personalTrackID != current.id || personalTrackScope != personalScope {
                repeatTrackID = nil; repeatsRemaining = 0
                activeMoment = nil; momentTrackID = nil
            }
            personalTrackID = current.id
            personalTrackScope = personalScope
            trackSound = TrackPersonalization.sound(origin: origin, owner: offlineAccount, id: current.id)
            applyTrackSound()
        }
        // Missing artwork is represented by nil, not a branded image.
        // Keep genuine artwork during a retry of the same recording only.
        if systemArtwork == nil {
            artwork = nil; artworkImage = nil; artworkTrackID = nil; artworkIdentity = nil; artworkResolution = 0
        }
        if let image = DisplayedSystemArtwork.image(origin: origin, id: current.id, cover: current.cover),
           installSystemArtwork(image, track: current, origin: origin, notify: false) {
            let track = current
            let owner = track.offlineAccount.isEmpty ? offlineAccount : track.offlineAccount
            Task.detached(priority: .utility) {
                LockScreenArtworkCache.save(image, origin: origin, track: track)
                if track.offline {
                    try? OfflineStore.saveCover(image, origin: origin, account: owner, id: track.id)
                }
            }
        }
        if attemptedTrackID != current.id {
            attemptedTrackID = current.id
            attemptedTrackLoads = 0
        }
        attemptedTrackLoads += 1
        let saved = OfflineStore.audio(origin: origin, account: current.offlineAccount.isEmpty ? offlineAccount : current.offlineAccount, id: current.id)
        if current.offline && saved == nil {
            itemObservation = nil
            if let endObserver { NotificationCenter.default.removeObserver(endObserver); self.endObserver = nil }
            if let failureObserver { NotificationCenter.default.removeObserver(failureObserver); self.failureObserver = nil }
            artworkLoadTask?.cancel(); audioMeter = LocalAudioMeter()
            player.pause(); player.replaceCurrentItem(with: nil)
            wantsPlay = false; waitingForReady = false; requestedPosition = max(0, position); lastPosition = requestedPosition
            error = "Офлайн-файл не найден. Скачай трек заново."; endBackgroundHandoff(); publish(); return
        }
        let quality = UserDefaults.standard.string(forKey: "nw-audio-quality") ?? "auto"
        let pausedFile = URL(string: streamPath(for: current), relativeTo: origin).flatMap { url in
            pausedAudio.removeValue(forKey: streamRequestIdentity(track: current, url: url.absoluteURL, origin: origin))
        }
        if let previous = activeWaveAudio {
            recentStreamFiles.removeAll { $0.id == previous.id }
            recentStreamFiles.append(previous)
            if recentStreamFiles.count > 3 { recentStreamFiles.removeFirst(recentStreamFiles.count - 3) }
        }
        let recent = recentStreamFiles.last { $0.matches(id: current.id, origin: origin, owner: offlineAccount, quality: quality) }
        let prefetched = URL(string: streamPath(for: current), relativeTo: origin).flatMap { url in
            nextWarmFileIdentity == streamRequestIdentity(track: current, url: url.absoluteURL, origin: origin) ? nextWarmFile : nil
        }
        let warm = (pendingWaveAudio ?? prefetched ?? pausedFile ?? recent ?? activeWaveAudio).flatMap {
            $0.matches(id: current.id, origin: origin, owner: offlineAccount, quality: quality) ? $0 : nil
        }
        pendingWaveAudio = nil
        nextWarmFile = nil; nextWarmFileIdentity = nil
        let previousWaveAudio = activeWaveAudio
        let cached = saved == nil ? warm : nil
        guard let url = saved ?? cached?.url ?? URL(string: streamPath(for: current), relativeTo: origin)?.absoluteURL else { return }
        beginBackgroundHandoff()
        if waveActive && !recovering { waveSeen.append(current.id); waveSeen = Array(waveSeen.suffix(120)) }
        fadeInActive = appIsActive && fadeNextAutomatically && transitionSeconds > 0; fadeNextAutomatically = false
        player.volume = (fadeInActive ? 0 : baseVolume) * transportGain
        requestedPosition = position; lastPosition = position; waitingForReady = true
        ended = false; error = ""; artworkLoadTask?.cancel()
        if let endObserver { NotificationCenter.default.removeObserver(endObserver) }
        if let failureObserver { NotificationCenter.default.removeObserver(failureObserver) }
        if let stallObserver { NotificationCenter.default.removeObserver(stallObserver); self.stallObserver = nil }
        itemObservation = nil
        let asset = cached?.asset ?? (nextAssetID == current.id && nextAsset?.url == playbackAssetURL(current, url: url)
            ? nextAsset! : playbackAsset(current, url: url, cookies: cookies))
        nextAsset = nil; nextAssetID = nil; verifiedNextAudio = nil
        let item = AVPlayerItem(asset: asset)
        item.audioTimePitchAlgorithm = .timeDomain
        // Give remote streams enough audio ahead to absorb network jitter.
        // Locally downloaded tracks do not need forward network buffering.
        item.preferredForwardBufferDuration = (saved == nil && cached == nil) ? min(1.5, streamBufferSeconds) : 0
        // Respect AVPlayer's buffering decisions rather than forcing playback
        // immediately with too little media in the buffer.
        // Keep the old processing tap alive until the old AVPlayerItem
        // is detached. Cancel its async install as part of cleanup so a
        // late audio-track load cannot install a tap on the retired item.
        let previousItem = player.currentItem
        ProgressiveHTTPSLoader.stopWarm(previousItem?.asset as? AVURLAsset)
        let previousMeter = audioMeter
        audioMeter = LocalAudioMeter()
        configureStreamSound()
        liveMeterStartUptime = ProcessInfo.processInfo.systemUptime
        // Attach optional audio analysis only after audible playback starts.
        player.replaceCurrentItem(with: item)
        activeWaveAudio = cached
        // Keep the retired file alive until its AVPlayerItem is detached.
        withExtendedLifetime(previousWaveAudio) {
            if let previousItem { previousMeter.detach(from: previousItem) }
        }
        itemObservation = item.observe(\.status, options: [.initial, .new]) { [weak self] item, _ in
            DispatchQueue.main.async {
                guard let self, self.itemGeneration == generation else { return }
                if item.status == .readyToPlay {
                    if self.readyAfterSeconds == nil {
                        self.readyAfterSeconds = max(0, ProcessInfo.processInfo.systemUptime - self.startupUptime)
                    }
                    // Start fallback envelope preparation as soon as the stream is ready.
                    // It runs independently from playback and must never block the first samples.
                    self.prewarmNextAsset()
                    self.prepareWhilePaused()
                    let length = item.duration.seconds
                    let target = length.isFinite && self.requestedPosition >= length ? 0 : self.requestedPosition
                    self.requestedPosition = target; self.lastPosition = target
                    if target <= 0 {
                        self.waitingForReady = false
                        if self.wantsPlay && !self.enginePlayback.ready { self.player.play() }
                        self.updateFade()
                        self.publish(); return
                    }
                    self.seekCurrentItem(to: target)
                } else if item.status == .failed {
                    self.playbackFailed(item.error, generation: generation)
                }
            }
        }
        endObserver = NotificationCenter.default.addObserver(forName: .AVPlayerItemDidPlayToEndTime,
            object: item, queue: .main) { [weak self] _ in
                guard let self, self.itemGeneration == generation else { return }
                if !self.enginePlayback.ready { self.finishTrack() }
            }
        failureObserver = NotificationCenter.default.addObserver(forName: .AVPlayerItemFailedToPlayToEndTime,
            object: item, queue: .main) { [weak self] note in
                self?.playbackFailed(note.userInfo?[AVPlayerItemFailedToPlayToEndTimeErrorKey] as? Error ?? item.error, generation: generation)
            }
        stallObserver = NotificationCenter.default.addObserver(forName: .AVPlayerItemPlaybackStalled,
            object: item, queue: .main) { [weak self] _ in
                guard let self, self.wantsPlay, self.itemGeneration == generation else { return }
                self.streamStalls += 1
                if self.streamBufferSeconds == 0 { self.updateAdaptiveBuffer(item, force: true) }
                self.nextAssetWarmup?.cancel(); self.nextAssetWarmup = nil
                self.warmupGeneration = UUID()
                self.cancelNextFileDownload()
                ProgressiveHTTPSLoader.stopWarm(self.nextAsset)
                self.nextWarmAttempt = ProcessInfo.processInfo.systemUptime + 4
                self.stallCheck?.cancel()
                let stalledAt = self.player.currentTime().seconds
                let check = DispatchWorkItem { [weak self] in
                    guard let self, self.wantsPlay, self.itemGeneration == generation,
                          self.player.currentItem === item else { return }
                    let now = self.player.currentTime().seconds
                    if self.player.timeControlStatus != .playing &&
                       (!now.isFinite || !stalledAt.isFinite || now - stalledAt < 0.5) {
                        self.playbackFailed(URLError(.networkConnectionLost), generation: generation)
                    }
                }
                self.stallCheck = check
                DispatchQueue.main.asyncAfter(deadline: .now() + 30, execute: check)
            }
        if wantsPlay {
            if requestedPosition <= 0 { player.play() }
            monitorStartup(generation: generation)
        }
        // Offline EQ can start immediately; remote EQ export is delayed
        // until the normal stream starts playing.
        prepareEqualizerPlayback(); fetchArtwork(current, generation: generation, preferOffline: saved != nil); publish()
    }

    private func playbackFailed(_ failure: Error?, generation: UUID) {
        guard generation == itemGeneration, !enginePlayback.ready else { return }
        if transportPausePending { finishTransportPause() }
        guard !recovery.pending, compatibilityDownload == nil else { return }
        let failedDuringStartup = waitingForReady || audibleAfterSeconds == nil
        let ns = failure as NSError?
        let http = player.currentItem?.errorLog()?.events.last?.errorStatusCode ?? 0
        lastAudioFailure = http != 0 ? "Код аудио: \(http)" : (ns.map { "\($0.domain) \($0.code)" } ?? "Нет аудиоданных")
        startupTimeout?.cancel(); startupTimeout = nil
        if !waitingForReady {
            let position = playbackPosition
            if position.isFinite { lastPosition = max(0, position) }
        }
        requestedPosition = lastPosition; waitingForReady = false
        player.pause()
        if wantsPlay, !connectionOnline, onlineQueueBeforeOutage != nil,
           current?.offline != true, index + 1 < tracks.count {
            recovery.cancel(resetBudget: true)
            switchDirectly(to: index + 1)
            return
        }
        // Try the same track using the other existing route, including fallback
        // from the optional quality endpoint. Do not lose the saved playhead.
        if wantsPlay, let track = current, player.currentItem?.asset is AVURLAsset,
           let asset = player.currentItem?.asset as? AVURLAsset, !asset.url.isFileURL,
           advanceStreamRoute(for: track) {
            recovery.cancel()
            let position = requestedPosition
            load(position: position, recovering: true)
            NSLog("Nightwell audio route: %@", routeLabel(track))
            publish()
            return
        }
        if wantsPlay, let track = current, let asset = player.currentItem?.asset as? AVURLAsset,
           !asset.url.isFileURL, beginCompatibilityDownload(track) { return }
        if wantsPlay, current?.offline != true, PlaybackRecovery.isTransient(failure),
           (!failedDuringStartup || attemptedTrackLoads < 2),
           recovery.schedule({ [weak self] in
               guard let self, self.wantsPlay, self.itemGeneration == generation else { return }
               self.load(position: self.requestedPosition, recovering: true)
           }) {
            error = "Восстанавливаем подключение…"
        } else {
            recovery.cancel()
            if let failed = directForwardTrackID, failed == current?.id {
                // Do not auto-skip a manually selected Next. Wait until the
                // exact failure is visible and the user presses Next again.
                directForwardTrackID = nil
                failedForwardTrackID = failed
                wantsPlay = false
                error = "Не удалось загрузить трек. Нажми «Далее» ещё раз, чтобы пропустить его."
                endBackgroundHandoff()
                publish()
                return
            }
            // Network/HTTP failures must not drain the queue by silently skipping.
            if wantsPlay, current?.offline == true, skipUnavailable(at: index, whileCurrentPlays: false) { return }
            wantsPlay = false
            error = current?.offline == true
                ? "Скачанный аудиофайл не воспроизводится. Доступных следующих треков нет."
                : "Не удалось получить аудио. Нажми воспроизведение для повторной попытки."
        }
        if !wantsPlay { endBackgroundHandoff() }
        publish()
    }

    func play() {
        if checkSleepTimer() { return }
        guard let current else { return }
        playbackRequested = true
        pausedBufferRequested = false
        cancelPausedWarmup()
        let resuming = !wantsPlay
        if resuming {
            ProgressiveHTTPSLoader.stopWarm(player.currentItem?.asset as? AVURLAsset)
        }
        if resuming {
            let reversing = transportPausePending && audible
            cancelTransportRamp()
            if !reversing { transportGain = 0 }
            awaitingTransportResume = true
            updateFade()
        }
        if enginePlayback.ready {
            do {
                try AVAudioSession.sharedInstance().setActive(true)
                try enginePlayback.play()
                resumeAfterInterruption = false
                wantsPlay = true; ended = false; error = ""
                // The local EQ engine now owns the audible stream. Do not keep
                // a second network decoder running silently alongside it.
                player.isMuted = true; player.pause()
                updateFade()
                beginTransportResumeIfReady()
                publish(); return
            } catch { fallbackFromEngine() }
        }
        do {
            let session = AVAudioSession.sharedInstance()
            if session.category != .playback || session.mode != .default || session.routeSharingPolicy != .longFormAudio {
                try session.setCategory(.playback, mode: .default, policy: .longFormAudio)
            }
            try session.setActive(true)
            // The audio tap is attached after playback starts, not here.
        }
        catch {
            wantsPlay = false
            finishTransportPause()
            self.error = "Не удалось включить аудиосессию."
            publish(); return
        }
        if compatibilityDownload != nil {
            wantsPlay = true; ended = false; error = ""; publish(); return
        }
        let hasPausedFile = origin.flatMap { base in
            URL(string: streamPath(for: current), relativeTo: base).map {
                pausedAudio[streamRequestIdentity(track: current, url: $0.absoluteURL, origin: base)] != nil
            }
        } ?? false
        let rebuild = hasPausedFile || player.currentItem == nil || player.currentItem?.status == .failed || recovery.pending || !error.isEmpty
        if rebuild && !recovery.pending && !hasPausedFile {
            resetStreamRoute(for: current)
        }
        recovery.cancel(resetBudget: true)
        resumeAfterInterruption = false
        wantsPlay = true; ended = false; error = ""
        if rebuild { load(position: lastPosition) }
        guard wantsPlay else { return }
        if resuming && rebuild {
            transportGain = 0
            awaitingTransportResume = true
        }
        updateFade()
        // Queue AVPlayer playback before a zero-position stream is ready.
        // Waiting for status KVO can strand the app after a background transition.
        if !waitingForReady || requestedPosition <= 0 { player.play() }
        if !audible { monitorStartup(generation: itemGeneration) }
        beginTransportResumeIfReady()
        refreshIndependentMeter()
        refillWave(); publish()
    }
    func pause(clearIntent: Bool = true, smooth: Bool = true) {
        if clearIntent { playbackRequested = false }
        pausedBufferRequested = clearIntent
        if transportPausePending && smooth { return }
        let shouldFade = smooth && wantsPlay && audible && transportGain > 0.001
        cancelTransportRamp()
        meterActivation?.cancel(); meterActivation = nil
        cancelPendingNext()
        if !clearIntent {
            warmupGeneration = UUID()
            cancelNextFileDownload()
        }
        nextAssetWarmup?.cancel(); nextAssetWarmup = nil
        startupTimeout?.cancel(); startupTimeout = nil
        endBackgroundHandoff()
        // Snapshot the running clock BEFORE pausing either audio engine.
        // Some output routes report zero render time immediately after pause.
        if wantsPlay && !waitingForReady {
            let position = enginePlayback.ready ? enginePlayback.position : player.currentTime().seconds
            if position.isFinite && position >= 0 {
                // Pausing must not move the UI behind the last published playhead.
                lastPosition = max(lastPosition, position)
            }
        }
        callResumeRetry?.cancel(); callResumeRetry = nil
        callInterruptionEnded = false; callResumeAttempts = 0
        resumeAfterInterruption = false; recovery.cancel()
        independentMeter.cancel(keepingEnvelope: true)
        wantsPlay = false; waveWaiting = false
        if shouldFade {
            // Publish paused intent immediately; only the audio renderer
            // continues for the short, cancellable fade tail.
            transportPausePending = true
            rampTransport(to: 0, duration: pauseFadeDuration)
            publish()
        } else {
            finishTransportPause()
        }
    }

    private func cancelTransportRamp() {
        transportRampTimer?.invalidate()
        transportRampTimer = nil
        transportRampID = UUID()
        transportPausePending = false
        awaitingTransportResume = false
    }

    private func finishTransportPause() {
        guard !wantsPlay else { return }
        // Capture the last audible sample before stopping either decoder.
        if !waitingForReady, audible {
            let position = enginePlayback.ready ? enginePlayback.position : player.currentTime().seconds
            if position.isFinite && position >= 0 { lastPosition = max(lastPosition, position) }
        }
        cancelTransportRamp()
        transportGain = 0
        updateFade()
        enginePlayback.pause()
        player.pause()
        prepareWhilePaused()
        if pausedBufferRequested { refillWave() }
        publish()
    }

    private func beginTransportResumeIfReady() {
        guard awaitingTransportResume, wantsPlay, audible else { return }
        awaitingTransportResume = false
        rampTransport(to: 1, duration: resumeFadeDuration)
    }

    private func rampTransport(to target: Float, duration: TimeInterval) {
        transportRampTimer?.invalidate()
        transportRampTimer = nil
        let ticket = UUID()
        transportRampID = ticket
        let initial = transportGain
        let span = max(0.04, duration * Double(abs(target - initial)))
        let began = ProcessInfo.processInfo.systemUptime
        let timer = Timer(timeInterval: 0.01, repeats: true) { [weak self] timer in
            guard let self, self.transportRampID == ticket else {
                timer.invalidate()
                return
            }
            let t = min(1, max(0, (ProcessInfo.processInfo.systemUptime - began) / span))
            let eased = Float(t * t * (3 - 2 * t))
            self.transportGain = initial + (target - initial) * eased
            self.updateFade()
            guard t >= 1 else { return }
            timer.invalidate()
            self.transportRampTimer = nil
            if target == 0 && self.transportPausePending {
                self.finishTransportPause()
            }
        }
        transportRampTimer = timer
        RunLoop.main.add(timer, forMode: .common)
    }

    func setStreamBufferDuration(_ value: Double) {
        guard value.isFinite else { return }
        streamBufferSeconds = min(12, max(0, value))
        UserDefaults.standard.set(streamBufferSeconds, forKey: "nw-stream-buffer-seconds")
        if let item = player.currentItem, current?.offline != true {
            item.preferredForwardBufferDuration = player.timeControlStatus == .playing
                ? streamBufferSeconds : min(1.5, streamBufferSeconds)
        }
    }
    func stop() {
        cancelCompatibilityDownload(); compatibilityAttempted.removeAll(); clearProgressiveAssets()
        cancelSleepTimer()
        offlineSwitchWork?.cancel(); offlineSwitchWork = nil
        onlineQueueBeforeOutage = nil
        resumeOriginalQueueAfterSong = false
        cancelPendingNext()
        directForwardTrackID = nil
        startupTimeout?.cancel(); startupTimeout = nil
        unavailableIDs.removeAll()
        attemptedTrackID = ""; attemptedTrackLoads = 0
        waveActive = false; holidayWaveActive = false; waveSeedArtists = []
        waveTask?.cancel(); waveTask = nil; waveGeneration = UUID(); waveSeen = []
        invalidateNextAudioWarmup()
        pause(smooth: false); stallCheck?.cancel(); stallCheck = nil; itemGeneration = UUID(); itemObservation = nil; artworkLoadTask?.cancel()
        if let endObserver { NotificationCenter.default.removeObserver(endObserver); self.endObserver = nil }
        if let failureObserver { NotificationCenter.default.removeObserver(failureObserver); self.failureObserver = nil }
        independentMeter.cancel()
        eqGeneration = UUID(); eqDownload?.cancel(); eqDownload = nil; enginePlayback.stop(); player.isMuted = false
        artwork = nil; artworkImage = nil; artworkTrackID = nil; artworkIdentity = nil; artworkResolution = 0
        pausedBufferRequested = false; cancelPausedWarmup(clear: true)
        streamRouteOverrides.removeAll(); failedStreamRoutes.removeAll(); recentStreamFiles.removeAll(); lastAudioFailure = ""; diagnosticsTrack = ""
        tracks = []; queuedIDs.removeAll(); waitingForReady = false; requestedPosition = 0; lastPosition = 0; error = ""
        queueRevision += 1; player.replaceCurrentItem(with: nil)
        pendingWaveAudio = nil; activeWaveAudio = nil
        repeatTrackID = nil; repeatsRemaining = 0
        activeMoment = nil; momentTrackID = nil; personalTrackID = nil
        trackSound = TrackSoundProfile(); applyTrackSound()
        publish()
        try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
    }
    func seek(_ seconds: Double) {
        guard seconds.isFinite else { return }
        if transportPausePending { finishTransportPause() }
        cancelPendingNext()
        fadeInActive = false; fadeNextAutomatically = false; updateFade()
        ended = false; requestedPosition = max(0, seconds); lastPosition = requestedPosition
        if enginePlayback.ready {
            do { try enginePlayback.seek(requestedPosition, playing: wantsPlay) }
            catch { fallbackFromEngine() }
        }
        if wantsPlay && (recovery.pending || player.currentItem?.status == .failed) {
            recovery.cancel(resetBudget: true); load(position: requestedPosition); return
        }
        if player.currentItem?.status != .readyToPlay { publish(); return }
        seekCurrentItem(to: requestedPosition)
    }
    private func seekCurrentItem(to seconds: Double) {
        let item = itemGeneration; seekGeneration = UUID(); let seek = seekGeneration
        waitingForReady = true
        // Small tolerance lets the streaming decoder seek to nearby buffered samples.
        // Keep exact seeks for downloaded local files.
        let tolerance = current?.offline == true ? CMTime.zero : CMTime(seconds: 0.15, preferredTimescale: 600)
        player.seek(to: CMTime(seconds: seconds, preferredTimescale: 600),
            toleranceBefore: tolerance, toleranceAfter: tolerance) { [weak self] _ in
                DispatchQueue.main.async {
                    guard let self, self.itemGeneration == item, self.seekGeneration == seek else { return }
                    self.waitingForReady = false
                    if self.wantsPlay && self.player.currentItem?.status == .readyToPlay && !self.enginePlayback.ready { self.player.play() }
                    self.publish()
                }
            }
    }
    func setEqualVolume(_ percent: Double) {
        guard percent.isFinite else { return }
        loudnessStrength = max(0, min(1, percent / 100))
        UserDefaults.standard.set(loudnessStrength * 100, forKey: "nw-equal-volume")
        if loudnessStrength == 0 { loudnessAverage = 0; loudnessGain = 1 }
        updateFade()
    }
    private func updateLoudnessLeveling() {
        guard loudnessStrength > 0, wantsPlay, audible, !waitingForReady else { return }
        // Use live decoded PCM where Apple's tap is supported. On Bluetooth,
        // only use the separately analysed whole-file RMS if available.
        guard let rms = audioMeter.loudnessRMS() ?? independentMeter.loudnessRMS(),
              rms.isFinite, rms > 0.018 else { return }
        loudnessAverage = loudnessAverage == 0 ? rms : loudnessAverage * 0.91 + rms * 0.09
        let attenuation = min(1.0, max(0.48, 0.105 / max(0.025, loudnessAverage)))
        let target = 1.0 - (1.0 - attenuation) * loudnessStrength
        loudnessGain += (target - loudnessGain) * 0.16
        updateFade()
    }
    func volume(_ value: Double) { if value.isFinite { baseVolume = Float(max(0, min(1, value))); updateFade() } }
    func transitionDuration(_ value: Double) {
        guard value.isFinite else { return }
        transitionSeconds = max(0, min(5, value))
        UserDefaults.standard.set(transitionSeconds, forKey: "nw-transition-seconds")
        updateFade(); publish()
    }
    private func updateFade() {
        defer {
            if enginePlayback.ready { enginePlayback.volume = player.volume; player.isMuted = true }
            else { player.isMuted = false }
        }
        let leveledVolume = baseVolume * Float(loudnessGain) * Float(trackSound.enabled ? trackSound.volume : 1) * transportGain
        // Foreground animations may pause in the background. Never depend on
        // a periodic timer to lift a new track from zero volume.
        guard appIsActive else {
            fadeInActive = false
            player.volume = leveledVolume
            return
        }
        guard transitionSeconds > 0 else { fadeInActive = false; player.volume = leveledVolume; return }
        guard (wantsPlay || transportPausePending), !waitingForReady else {
            player.volume = fadeInActive ? 0 : leveledVolume
            return
        }
        let position = playbackPosition
        let duration = player.currentItem?.duration.seconds ?? .nan
        guard position.isFinite else { return }
        let known = duration.isFinite && duration > 0.2
        let span = known ? min(transitionSeconds, duration / 4) : transitionSeconds
        if fadeInActive && position >= span { fadeInActive = false }
        let hasNext = (repeatTrackID == current?.id && repeatsRemaining > 0) || repeatMode != 0 || waveActive || index + 1 < tracks.count || (shuffle && tracks.count > 1)
        let entry = fadeInActive ? max(0, min(1, position / span)) : 1
        let exit = known && hasNext && pendingNextIndex == nil ? max(0, min(1, (duration - position) / span)) : 1
        player.volume = leveledVolume * Float(min(entry, exit))
    }
    deinit {
        transportRampTimer?.invalidate()
        if let fadeObserver { player.removeTimeObserver(fadeObserver) }
    }

    // Changes only future tracks. The currently playing track keeps its
    // decoder, position and playback state.
    func moveUpcomingTrack(from source: Int, to destination: Int) {
        guard tracks.indices.contains(source), tracks.indices.contains(destination),
              source > index, destination > index, source != destination else { return }
        cancelPendingNext()
        let song = tracks.remove(at: source)
        tracks.insert(song, at: destination)
        queueRevision += 1
        prewarmNextAsset()
        publish()
    }

    @discardableResult
    func removeUpcomingTracks(ids: Set<String>) -> Bool {
        guard pendingNextIndex == nil, !waveWaiting,
              let edit = PlaybackQueueInsertion.removing(ids: ids, from: tracks,
                  currentIndex: index, queuedIDs: queuedIDs, id: { $0.id }) else { return false }
        let removed = Set(tracks.dropFirst(index + 1).map(\.id)).intersection(ids)
        if waveActive { waveSeen.append(contentsOf: removed.filter { !waveSeen.contains($0) }.sorted()) }
        if let saved = onlineQueueBeforeOutage,
           let savedEdit = PlaybackQueueInsertion.removing(ids: removed, from: saved.tracks,
               currentIndex: saved.index, queuedIDs: saved.queuedIDs, id: { $0.id }) {
            onlineQueueBeforeOutage = OnlineQueueBeforeOutage(tracks: savedEdit.tracks,
                index: savedEdit.index, queuedIDs: savedEdit.queuedIDs, waveActive: saved.waveActive)
        }
        invalidateNextAudioWarmup()
        applyQueueEdit(edit)
        return true
    }

    func playNextFromQueue(at source: Int) {
        guard tracks.indices.contains(source), source > index,
              pendingNextIndex == nil, !waveWaiting else { return }
        if let edit = PlaybackQueueInsertion.inserting(tracks[source], into: tracks,
                currentIndex: index, queuedIDs: queuedIDs, next: true, id: { $0.id }) {
            applyQueueEdit(edit)
        }
    }

    // Replace the existing queue slots rather than starting a one-song queue.
    // Preserve playback mode, index and pause state; refuse during handoff or
    // an offline fallback to avoid corrupting its separately saved online queue.
    func replaceQueueRecording(id original: String, with item: [String: Any]) -> Bool {
        guard pendingNextIndex == nil, !waveWaiting, onlineQueueBeforeOutage == nil,
              let replacement = nativeTrack(from: item), replacement.id != original,
              (!holidayWaveActive || HolidayWave.matches(title: replacement.title, artist: replacement.artist)),
              tracks.contains(where: { $0.id == original }) else { return false }
        let replacingCurrent = current?.id == original
        let wasPlaying = wantsPlay
        invalidateNextAudioWarmup()
        tracks = tracks.map { $0.id == original ? replacement : $0 }
        if queuedIDs.remove(original) != nil { queuedIDs.insert(replacement.id) }
        if waveActive && !waveSeen.contains(replacement.id) { waveSeen.append(replacement.id) }
        queueRevision += 1
        if replacingCurrent {
            cancelPendingNext()
            directForwardTrackID = nil
            unavailableIDs.remove(replacement.id)
            ended = false
            load()
            if wasPlaying { play() } else { pause() }
        } else {
            prewarmNextAsset()
            publish()
        }
        return true
    }

    // Never call prepare/load/play here: a queue edit must leave the current
    // audio item, playhead, pause state and source recommendation mode intact.
    @discardableResult
    func enqueue(_ item: [String: Any], next: Bool = false) -> Bool {
        guard pendingNextIndex == nil, !waveWaiting, let track = nativeTrack(from: item),
              (!holidayWaveActive || HolidayWave.matches(title: track.title, artist: track.artist)),
              let edit = PlaybackQueueInsertion.inserting(track, into: tracks,
                currentIndex: index, queuedIDs: queuedIDs, next: next, id: { $0.id }) else { return false }
        applyQueueEdit(edit)
        return true
    }

    private func applyQueueEdit(_ edit: PlaybackQueueInsertion.Edit<NativeTrack>) {
        tracks = edit.tracks
        index = edit.index
        queuedIDs = edit.queuedIDs
        queueRevision += 1
        prewarmNextAsset()
        publish()
    }

    // Explicit selection from the cover deck is an immediate playback command.
    // Use the track ID rather than a potentially stale cover-stack index; the
    // queue can be expanded or rearranged while the user browses its cards.
    // Unlike the Next button this must not silently wait behind a wave refill.
    @discardableResult
    func playQueueTrackNow(trackID: String) -> Bool {
        guard let destination = tracks.firstIndex(where: { $0.id == trackID }) else { return false }
        if destination == index {
            if !wantsPlay { play() }
            return wantsPlay && current?.id == trackID
        }

        cancelPendingNext()
        directForwardTrackID = nil
        unavailableIDs.removeAll()
        // Keep the existing audio stream alive while the selected song is
        // prepared. UI metadata advances now; the decoder switches later.
        waveWaiting = false
        if keepCurrentUntilNextReady && wantsPlay && !ended && audible {
            beginPreparedNext(at: destination, manual: true)
            return pendingNextIndex == destination
        }
        switchDirectly(to: destination)
        return current?.id == trackID && wantsPlay
    }

    // Preserve the original index-based API for other native callers.
    @discardableResult
    func playQueueTrackNow(at source: Int) -> Bool {
        guard tracks.indices.contains(source) else { return false }
        return playQueueTrackNow(trackID: tracks[source].id)
    }

    func modes(repeatMode: Int, shuffle: Bool) {
        self.repeatMode = max(0, min(2, repeatMode))
        repeatTrackID = nil; repeatsRemaining = 0
        // Preserve smart mode when playback is restored from an older
        // boolean-only state or handed off from a different device.
        let saved = UserDefaults.standard.integer(forKey: "nw-shuffle-mode")
        shuffleStyle = shuffle ? max(1, min(2, saved)) : 0
        self.shuffle = shuffleStyle != 0
        publish()
    }
    func setShuffleMode(_ mode: Int) {
        shuffleStyle = max(0, min(2, mode))
        shuffle = shuffleStyle != 0
        UserDefaults.standard.set(shuffleStyle, forKey: "nw-shuffle-mode")
        publish()
    }
    private var previousRestartTrackID: String?
    private var previousRestartAt: TimeInterval = -Double.infinity
    func step(_ direction: Int, restartCurrent: Bool = true) {
        guard !tracks.isEmpty, tracks.indices.contains(index) else { return }
        if transportPausePending { finishTransportPause() }
         // Repeated Next is ignored while loading. It can skip only after
        // the player has shown the actual loading-failure message.
        if direction > 0, pendingNextIndex == nil, !waveWaiting,
           let failedID = failedForwardTrackID,
           error.hasPrefix("Не удалось загрузить трек"),
           let failed = tracks.firstIndex(where: { $0.id == failedID }) {
            failedForwardTrackID = nil
            directForwardTrackID = nil
            unavailableIDs.insert(failedID)
            if let destination = nextAvailableIndex(after: failed) {
                if ended || !keepCurrentUntilNextReady {
                    switchForward(to: destination)
                } else {
                    beginPreparedNext(at: destination, manual: true, forwardButton: true)
                }
            } else if waveActive && wantsPlay && !waveWaiting {
                waveWaiting = true
                refillWave(force: true)
                publish()
            } else {
                error = "Не удалось загрузить трек. Других доступных треков в очереди нет."
                publish()
            }
            return
        }
        let now = ProcessInfo.processInfo.systemUptime
        // User-requested navigation allows a fresh availability pass.
        if pendingNextIndex == nil { unavailableIDs.removeAll() }
        if direction < 0 { directForwardTrackID = nil }
        let repeated = previousRestartTrackID == tracks[index].id && now - previousRestartAt < 3
        let position = playbackPosition
        if direction < 0 && restartCurrent && !repeated && position.isFinite && position > 3 {
            previousRestartTrackID = tracks[index].id
            previousRestartAt = now
            seek(0)
            return
        }
        previousRestartTrackID = nil; previousRestartAt = -Double.infinity
        if direction > 0 {
            // Ignore every repeated Next while the same request is outstanding.
            guard pendingNextIndex == nil, !waveWaiting else { return }
            if waveActive && index + 1 >= tracks.count {
                waveRefillFailures = 0
                waveRetryAt = .distantPast
                wantsPlay = true; playbackRequested = true
                waveWaiting = true
                refillWave(force: true)
                publish()
                return
            }
            if !waveActive && !shuffle && repeatMode == 0 && index + 1 >= tracks.count {
                return
            }
            let target: Int
            if let queued = nextQueuedIndex {
                target = queued
            } else if shuffle && tracks.count > 1 {
                let choices = waveActive ? tracks.indices.filter { $0 > index } : tracks.indices.filter { $0 != index }
                target = plannedShuffleIndex(choices)
            } else { target = (index + 1) % tracks.count }
            // When the previous song has already ended, start the next
            // item directly instead of creating a second loading pipeline.
            if ended || !keepCurrentUntilNextReady {
                switchForward(to: target)
            } else {
                beginPreparedNext(at: target, manual: true, forwardButton: true)
            }
            return
        }
        cancelPendingNext()
        let destination = (index + direction + tracks.count) % tracks.count
        if keepCurrentUntilNextReady && wantsPlay && !ended && audible {
            beginPreparedNext(at: destination, manual: true)
        } else {
            switchDirectly(to: destination)
        }
    }
    private func restartSmoothly() {
        if enginePlayback.ready { seek(0); return }
        fadeInActive = transitionSeconds > 0; requestedPosition = 0; lastPosition = 0; ended = false; player.volume = (fadeInActive ? 0 : baseVolume) * transportGain
        seekCurrentItem(to: 0)
    }
    private func finishTrack() {
        if transportPausePending { finishTransportPause(); return }
        if checkSleepTimer() { return }
        // A second callback from AVPlayer or the EQ engine must not start
        // another transition while the first is already in progress.
        guard wantsPlay, !ended, !tracks.isEmpty else { return }
        if momentTrackID == current?.id, let value = activeMoment {
            if loopMoment { seek(value.start); return }
            activeMoment = nil; momentTrackID = nil; pause(); return
        }
        ended = true
        if pendingNextIndex != nil {
            // A manual Next may already be preparing. Its completion
            // remains responsible for the single handoff.
            return
        }
        // The first song after an outage must come from the saved online queue,
        // even if repeat-one was previously enabled.
        let resumeFollowing = resumeOriginalQueueAfterSong
        resumeOriginalQueueAfterSong = false
        if repeatTrackID == current?.id && repeatsRemaining > 0 && !resumeFollowing {
            repeatsRemaining -= 1
            restartSmoothly()
            publish()
            return
        }
        repeatTrackID = nil; repeatsRemaining = 0
        if repeatMode == 2 && !resumeFollowing {
            restartSmoothly()
        } else if waveActive && index + 1 >= tracks.count {
            waveRefillFailures = 0
            waveWaiting = true
            enginePlayback.pause(); player.pause()
            refillWave(force: true)
            publish()
        } else if shuffle || index + 1 < tracks.count || repeatMode == 1 {
            let next: Int
            if let queued = nextQueuedIndex {
                next = queued
            } else if shuffle && tracks.count > 1 {
                next = plannedShuffleIndex(waveActive ? tracks.indices.filter { $0 > index } : tracks.indices.filter { $0 != index })
            } else { next = (index + 1) % tracks.count }
            // Audio has finished; the former stream cannot continue playing.
            // Switch immediately on the primary AVPlayer, no second player.
            switchDirectly(to: next)
        } else {
            pause(clearIntent: connectionOnline)
        }
    }
    private func refillWave(force: Bool = false) {
        guard waveActive, (wantsPlay || (pausedBufferRequested && appIsActive)), let origin, current != nil else {
            if waveWaiting { waveWaiting = false; publish() }
            return
        }
        guard waveTask == nil, (force || Date() >= waveRetryAt),
              force || waveWaiting || tracks.count - index - 1 <= 16 else { return }
        let hiddenKey = "nw-hidden-recommendations|" + origin.absoluteString + "|" + offlineAccount
        let artistKey = "nw-hidden-artists|" + origin.absoluteString + "|" + offlineAccount
        let hiddenArtists = Set(UserDefaults.standard.stringArray(forKey: artistKey) ?? [])
        let historyKey = "nw-recent-recommendations|" + origin.absoluteString + "|" + offlineAccount
        let hidden = Set(UserDefaults.standard.stringArray(forKey: hiddenKey) ?? []).union(SkipFeedback.recentIDs(origin: origin, account: offlineAccount))
        let recent = Array((UserDefaults.standard.stringArray(forKey: historyKey) ?? []).suffix(60))
        var excluded = waveSeen
        excluded.append(contentsOf: tracks.dropFirst(index).map { $0.id })
        excluded.append(contentsOf: recent)
        excluded.append(contentsOf: hidden.sorted().prefix(70))
        var seen = Set<String>()
        excluded = excluded.filter { seen.insert($0).inserted }
        let endpoint = holidayWaveActive ? "api/tracks" : "api/wave"
        guard let base = URL(string: endpoint, relativeTo: origin)?.absoluteURL,
              var components = URLComponents(url: base, resolvingAgainstBaseURL: false) else { return }
        if holidayWaveActive {
            let slot = holidaySearchIndex % (HolidayWave.queries.count * 2)
            holidaySearchIndex = (holidaySearchIndex + 1) % (HolidayWave.queries.count * 2)
            components.queryItems = [
                URLQueryItem(name: "q", value: HolidayWave.queries[slot / 2]),
                URLQueryItem(name: "provider", value: slot.isMultiple(of: 2) ? "soundcloud" : "audius")
            ]
        } else {
            components.queryItems = [URLQueryItem(name: "exclude", value: Array(excluded.suffix(200)).joined(separator: ","))] + WaveSettings.keys.map { URLQueryItem(name: $0, value: waveSettings.dictionary[$0]) } + [URLQueryItem(name: "artists", value: (waveSeedArtists.isEmpty
                ? RecommendationOrder.preferredArtists() : waveSeedArtists).joined(separator: ","))]
        }
        guard let url = components.url else {
            if waveWaiting { waveWaiting = false; publish() }
            return
        }
        var request = URLRequest(url: url)
        request.timeoutInterval = holidayWaveActive ? 7 : 12
        request.cachePolicy = .reloadIgnoringLocalCacheData
        request.allHTTPHeaderFields = HTTPCookie.requestHeaderFields(with: cookies)
        request.setValue(NightwellClientDevice.id, forHTTPHeaderField: "X-NW-Device-ID")
        request.setValue("ios", forHTTPHeaderField: "X-NW-Device-Platform")
        if let credential = try? AccountDeviceVault.read(origin: origin, account: offlineAccount) {
            request.setValue(credential.device_token, forHTTPHeaderField: "X-NW-Device-Token")
        }
        let generation = waveGeneration
        waveTask = URLSession.shared.dataTask(with: request) { [weak self] data, response, _ in
            // Reject oversized responses before allocating the JSON object.
            let json = data.flatMap { bytes -> [String: Any]? in
                guard bytes.count <= 2 * 1024 * 1024 else { return nil }
                return (try? JSONSerialization.jsonObject(with: bytes)) as? [String: Any]
            }
            DispatchQueue.main.async {
                guard let self, self.waveGeneration == generation, self.waveActive else { return }
                self.waveTask = nil; self.waveRetryAt = Date().addingTimeInterval(5)
                guard self.tracks.indices.contains(self.index) else { return }
                guard let response = response as? HTTPURLResponse, response.statusCode == 200,
                      let data, data.count <= 2 * 1024 * 1024, let raw = json?["tracks"] as? [[String: Any]] else {
                    self.handleWaveRefillFailure("Не удалось пополнить подборку.")
                    return
                }
                let allowed = CharacterSet(charactersIn: "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_-")
                let waiting = Set(self.tracks.dropFirst(self.index).map { $0.id })
                var added = Set<String>()
                let fresh = raw.prefix(self.holidayWaveActive ? 120 : 20).compactMap { item -> NativeTrack? in
                    guard let id = item["id"] as? String, !id.isEmpty, id.count <= 80,
                          id.unicodeScalars.allSatisfy({ allowed.contains($0) }),
                          !waiting.contains(id), !hidden.contains(id), !hiddenArtists.contains(RecommendationOrder.key(item["artist"] as? String ?? "")), !self.waveSeen.contains(id), added.insert(id).inserted else { return nil }
                    let performer = self.artistCredit(for: item)
                    guard !self.holidayWaveActive || HolidayWave.matches(title: performer.title, artist: performer.artist) else { return nil }
                    return NativeTrack(id: id, title: performer.title,
                        artist: performer.artist, album: item["album"] as? String ?? "",
                        duration: (item["duration"] as? NSNumber)?.doubleValue ?? 0, cover: item["cover_url"] as? String, source: item["source"] as? String,
                sourceURL: item["source_url"] as? String, remote: item["is_remote"] as? Bool ?? false, offline: item["_offline"] as? Bool ?? false, offlineAccount: item["_offline_account"] as? String ?? "", offlineLyrics: item["_offline_lyrics"] as? [String: Any], explicit: item["explicit"] as? Bool, catalogRevision: (item["catalog_revision"] as? NSNumber)?.intValue)
                }
                if fresh.isEmpty {
                    self.handleWaveRefillFailure(self.holidayWaveActive ? "Новые новогодние треки пока не найдены." : (json?["message"] as? String ?? "Новые треки пока не найдены."))
                    return
                }
                self.error = ""; self.waveRefillFailures = 0
                self.waveRetryAt = Date().addingTimeInterval(self.tracks.count - self.index - 1 + fresh.count < 8 ? 2 : 30)
                let removeCount = min(self.tracks.count, max(0, self.index - 5))
                if removeCount > 0 && self.pendingNextIndex == nil {
                    self.tracks.removeFirst(removeCount); self.index -= removeCount
                }
                let ordered = RecommendationOrder.arrange(fresh, recent: Set(recent), hidden: hidden, hiddenArtists: hiddenArtists,
                    current: self.current?.id ?? "", identity: { $0.id }, title: { $0.title }, artist: { $0.artist }, source: { $0.source })
                self.tracks.append(contentsOf: ordered); self.queueRevision += 1
                self.prepareWhilePaused()
                if self.waveWaiting && self.wantsPlay {
                    self.waveWaiting = false
                    self.switchDirectly(to: min(self.index + 1, self.tracks.count - 1))
                }
                self.publish()
            }
        }
        waveTask?.resume()
    }
    private func handleWaveRefillFailure(_ message: String) {
        waveRefillFailures += 1
        waveRetryAt = Date().addingTimeInterval(waveWaiting ? 1 : 8)
        guard waveWaiting else { return }
        if waveRefillFailures >= 4 {
            pause(smooth: false)
            error = message + " Нажми «Далее», чтобы повторить."
        }
        publish()
    }
    func setPremiumSound(_ values: [Double], until: Double) {
        eqBands = values; eqExpiry = until
        premiumEQRequested = Date().timeIntervalSince1970 < until
        applyTrackSound()
        if eqRequested { prepareEqualizerPlayback() }
        else { eqGeneration = UUID(); eqDownload?.cancel(); eqDownload = nil; eqAttempted = false }
    }
    private func applyTrackSound() {
        let custom = trackSound.enabled
        let speed = custom ? trackSound.speed : 1
        player.defaultRate = Float(speed)
        if wantsPlay && player.rate != 0 && !enginePlayback.ready { player.rate = Float(speed) }
        do {
            try enginePlayback.setSpeed(speed, pitch: custom ? trackSound.pitch : 0,
                                        acoustic: custom ? trackSound.acousticAmount : 0)
        }
        catch { fallbackFromEngine() }
        enginePlayback.set(custom ? trackSound.bands : eqBands,
                           until: custom ? Date.distantFuture.timeIntervalSince1970 : eqExpiry)
        configureStreamSound()
        updateFade()
    }

    func setTrackSound(_ profile: TrackSoundProfile, trackID: String) {
        guard current?.id == trackID else { return }
        trackSound = profile.safe
        applyTrackSound()
        if eqRequested { prepareEqualizerPlayback() }
        else { eqGeneration = UUID(); eqDownload?.cancel(); eqDownload = nil; eqAttempted = false }
        publish()
    }

    func setSmartRepeat(trackID: String, total: Int) {
        guard current?.id == trackID else { return }
        repeatMode = 0
        repeatTrackID = total > 1 ? trackID : nil
        repeatsRemaining = max(0, min(99, total) - 1)
        publish()
    }

    func playMoment(_ value: TrackMoment, trackID: String, loop: Bool) {
        guard current?.id == trackID, value.valid else { return }
        activeMoment = value; momentTrackID = trackID; loopMoment = loop
        seek(value.start)
        play()
    }
    func clearMoment(trackID: String) {
        guard momentTrackID == trackID else { return }
        activeMoment = nil; momentTrackID = nil
        publish()
    }
    private func checkMomentBoundary() -> Bool {
        guard wantsPlay, !waitingForReady, momentTrackID == current?.id,
              let value = activeMoment, playbackPosition >= value.end else { return false }
        if loopMoment { seek(value.start) }
        else { activeMoment = nil; momentTrackID = nil; pause() }
        return true
    }

    private var canUseStreamSound: Bool {
        #if canImport(NowPlaying)
        if #available(iOS 27.0, *) {
            let outputs = AVAudioSession.sharedInstance().currentRoute.outputs.map(\.portType)
            return AudioOutputPolicy.usesAudioTap(outputs) && !(trackSound.enabled && trackSound.pitch != 0)
        }
        #endif
        return false
    }
    private func configureStreamSound() {
        let custom = trackSound.enabled
        if canUseStreamSound && !enginePlayback.ready {
            audioMeter.setSound(custom ? trackSound.bands : eqBands,
                until: custom ? Date.distantFuture.timeIntervalSince1970 : eqExpiry,
                acoustic: custom ? trackSound.acousticAmount : 0)
        } else {
            audioMeter.setSound([0,0,0,0,0], until: 0, acoustic: 0)
        }
    }
    var premiumSoundAvailable: Bool { enginePlayback.ready || (canUseStreamSound && audioMeter.processing) }
    private func prepareEqualizerPlayback() {
        guard eqRequested, !eqAttempted, let current, let origin else { return }
        let local = OfflineStore.audio(origin: origin, account: current.offlineAccount.isEmpty ? offlineAccount : current.offlineAccount, id: current.id) ?? activeWaveAudio?.url
        // iOS 27 supports processing the decoded HLS mix. Keep the
        // established file engine for downloaded tracks, pitch and legacy routes.
        if local == nil, canUseStreamSound, !enginePlayback.ready {
            configureStreamSound()
            if let item = player.currentItem, audible { configureAudioMeter(for: item) }
            premiumSoundStatus = audioMeter.processing
                ? "Обработка звука в потоке."
                : "Подключаем потоковую обработку звука."
            if audioMeter.processing || ProcessInfo.processInfo.systemUptime - liveMeterStartUptime < 6 {
                return
            }
            // Unsupported formats or a tap that never receives PCM fall back
            // to the established file engine, rather than silently losing EQ.
        }
        guard local != nil || audible else { return }
        eqAttempted = true
        let requestGeneration = eqGeneration
        let generation = itemGeneration
        if let local {
            if NWZResourceLoader.compressed(local) {
                // Preserve AVAudioEngine EQ with a protected, short-lived
                // compatibility file. Ordinary AVPlayer never needs it.
                premiumSoundStatus = "Готовим локальный файл для эквалайзера. Музыка продолжает играть."
                Task.detached(priority: .utility) { [weak self] in
                    let file = try? NWZ.compatibilityFile(local)
                    await MainActor.run { [weak self] in
                        guard let self, self.itemGeneration == generation,
                              self.eqGeneration == requestGeneration, self.eqRequested else {
                            if let file { try? FileManager.default.removeItem(at: file) }
                            return
                        }
                        if let file { self.activateEqualizerFile(file, temporary: true, generation: generation) }
                        else { self.eqAttempted = false; self.premiumSoundStatus = "Не удалось подготовить локальный файл для EQ." }
                    }
                }
            } else { activateEqualizerFile(local, temporary: false, generation: generation) }
            return
        }
        premiumSoundStatus = "Готовим аудиофайл для эквалайзера. Музыка продолжает играть."
        var request = URLRequest(url: origin.appendingPathComponent("api/offline-export/" + current.id))
        request.url = URL(string: "api/offline-export/" + current.id + "?download=true&wait=true", relativeTo: origin)
        request.allHTTPHeaderFields = HTTPCookie.requestHeaderFields(with: cookies)
        request.setValue(NightwellClientDevice.id, forHTTPHeaderField: "X-NW-Device-ID")
        request.setValue("ios", forHTTPHeaderField: "X-NW-Device-Platform")
        if let credential = try? AccountDeviceVault.read(origin: origin, account: offlineAccount) {
            request.setValue(credential.device_token, forHTTPHeaderField: "X-NW-Device-Token")
        }
        let download = EnvelopeDownload(origin: origin)
        eqDownload = download
        download.start(request) { [weak self] result in
            DispatchQueue.main.async {
                guard let self, self.itemGeneration == generation, self.eqGeneration == requestGeneration, self.eqRequested else {
                    if case let .success(file) = result { try? FileManager.default.removeItem(at: file) }
                    return
                }
                self.eqDownload = nil
                switch result {
                case let .success(file): self.activateEqualizerFile(file, temporary: true, generation: generation)
                case .failure: self.premiumSoundStatus = "Не удалось подготовить файл для EQ. Повторите выбор пресета или включите другой трек."; self.eqAttempted = false
                }
            }
        }
    }
    private func activateEqualizerFile(_ file: URL, temporary: Bool, generation: UUID) {
        guard itemGeneration == generation else { if temporary { try? FileManager.default.removeItem(at: file) }; return }
        if transportPausePending { finishTransportPause() }
        let position = waitingForReady ? requestedPosition : playbackPosition
        do {
            // Keep AVPlayer audible until the EQ engine has actually started.
            // Muting it before loading the file caused a short silence at the
            // moment the downloaded EQ file became available.
            enginePlayback.volume = player.volume
            try enginePlayback.load(file, temporary: temporary, position: position.isFinite ? position : lastPosition, playing: wantsPlay)
            applyTrackSound()
            player.isMuted = true
            player.pause()
            waitingForReady = false
            premiumSoundStatus = "Эквалайзер подключён к аудиовыходу."
            updateFade()
            beginTransportResumeIfReady()
            if enginePlayback.playing { endBackgroundHandoff() }; publish()
        } catch {
            if temporary { try? FileManager.default.removeItem(at: file) }
            player.isMuted = false
            premiumSoundStatus = "Формат этого файла не поддерживает EQ. Музыка играет без обработки."
        }
    }
    private func fallbackFromEngine() {
        let position = enginePlayback.position
        enginePlayback.stop(); player.isMuted = false
        premiumSoundStatus = "Аудиовыход изменился. Музыка играет без EQ."
        seekCurrentItem(to: position)
    }
    // The source audio must become audible before attaching the optional
    // visualizer tap. Avoid demanding audio tracks metadata during startup.
    private func scheduleLiveMeterActivation(for item: AVPlayerItem) {
        meterActivation?.cancel()
        let generation = itemGeneration
        let work = DispatchWorkItem { [weak self, weak item] in
            guard let self, let item, self.itemGeneration == generation,
                  self.player.currentItem === item,
                  self.player.timeControlStatus == .playing,
                  self.wantsPlay else { return }
            self.configureAudioMeter(for: item)
        }
        meterActivation = work
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.3, execute: work)
    }

    private func configureAudioMeter(for item: AVPlayerItem) {
        let outputs = AVAudioSession.sharedInstance().currentRoute.outputs.map(\.portType)
        usesLiveMeter = AudioOutputPolicy.usesAudioTap(outputs)
        configureStreamSound()
        if !usesLiveMeter {
            audioMeter.detach(from: item)
        } else if !audioMeter.attached {
            audioMeter.attach(to: item)
        }
    }
    private func refreshIndependentMeter() {
        guard appIsActive, (audible || wantsPlay),
              let current, let origin, !AVAudioSession.sharedInstance().currentRoute.outputs.isEmpty else { return }
        // Live taps can take a moment to start, but avoid downloading a second
        // copy of the track once live PCM analysis is already available.
        if usesLiveMeter {
            if audioMeter.processing { return }
            // Give the local PCM tap time to start before initiating a separate
            // network download and full-file envelope analysis.
            if ProcessInfo.processInfo.systemUptime - liveMeterStartUptime < 2.5 { return }
        }
        let key = origin.absoluteString + "|" + offlineAccount + "|" + current.offlineAccount + "|" + current.id
        guard independentMeter.needsPreparation(for: key) else { return }
        let local = OfflineStore.audio(origin: origin, account: current.offlineAccount.isEmpty ? offlineAccount : current.offlineAccount, id: current.id)
        // A decorative visualizer must not compete for the same audio-export
        // worker while the user's explicit offline batch is downloading.
        // Decorative analysis must not trigger a second full audio download
        // while a remote stream is playing. Use live PCM or a saved file.
        if local == nil { return }
        var request = URLRequest(url: origin.appendingPathComponent("api/offline-export/" + current.id))
        request.url = URL(string: "api/offline-export/" + current.id + "?download=true&wait=true", relativeTo: origin)
        request.timeoutInterval = 90
        for (name, value) in HTTPCookie.requestHeaderFields(with: cookies) { request.setValue(value, forHTTPHeaderField: name) }
        request.setValue(NightwellClientDevice.id, forHTTPHeaderField: "X-NW-Device-ID")
        request.setValue("ios", forHTTPHeaderField: "X-NW-Device-Platform")
        independentMeter.prepare(key: key, local: local, request: request, origin: origin)
    }
    private func routeChanged(_ note: Notification) {
        // Changing output route must not force media metadata while buffering.
        if let item = player.currentItem, player.timeControlStatus == .playing {
            scheduleLiveMeterActivation(for: item)
        }
        guard let raw = note.userInfo?[AVAudioSessionRouteChangeReasonKey] as? UInt,
              let reason = AVAudioSession.RouteChangeReason(rawValue: raw) else { publish(); return }
        // Disconnecting headphones still pauses, so audio cannot unexpectedly
        // start on the iPhone speaker. A route change never starts paused music.
        if reason == .oldDeviceUnavailable {
            // Compare the previous output against the new output. Only pause when
            // personal listening ends on the built-in speaker/receiver.
            let previous = (note.userInfo?[AVAudioSessionRouteChangePreviousRouteKey] as? AVAudioSessionRouteDescription)?
                .outputs.map { $0.portType } ?? []
            let headphonePorts: Set<AVAudioSession.Port> = [.headphones, .bluetoothA2DP, .bluetoothHFP, .bluetoothLE, .usbAudio]
            let wasHeadphones = previous.contains { headphonePorts.contains($0) }
            let outputs = AVAudioSession.sharedInstance().currentRoute.outputs.map { $0.portType }
            let nowOnSpeaker = outputs.contains(.builtInSpeaker) || outputs.contains(.builtInReceiver)
            if wasHeadphones && nowOnSpeaker {
                pause(smooth: false)
                return
            }
        }
        if transportPausePending { finishTransportPause() }
        if enginePlayback.ready {
            do { try enginePlayback.rebuild(playing: wantsPlay) }
            catch { fallbackFromEngine() }
            publish(); return
        }
        if reason == .oldDeviceUnavailable && !wantsPlay { return }
        if wantsPlay && !waitingForReady && !recovery.pending && player.currentItem?.status == .readyToPlay {
            switch reason {
            case .newDeviceAvailable, .override, .routeConfigurationChange:
                player.play()
            default: break
            }
        }
        publish()
    }
    // Phone and VoIP calls may end without iOS setting .shouldResume.
    // Remember the listener's playback intent and current position locally.
    // A manual Pause/Stop cancels pending automatic resumption.
    private func interruption(_ note: Notification) {
        guard let raw = note.userInfo?[AVAudioSessionInterruptionTypeKey] as? UInt,
              let type = AVAudioSession.InterruptionType(rawValue: raw) else { return }
        if type == .began {
            let wasPlaying = wantsPlay || resumeAfterInterruption
            let saved = playbackPosition
            callResumeRetry?.cancel(); callResumeRetry = nil
            pause(smooth: false)
            if saved.isFinite && saved >= 0 { lastPosition = max(lastPosition, saved) }
            resumeAfterInterruption = wasPlaying
            callInterruptionEnded = false
            callResumeAttempts = 0
            publish()
        } else {
            // Do not depend solely on shouldResume. Incoming calls often omit
            // it even though playback was running before interruption.
            callInterruptionEnded = true
            attemptCallResume()
        }
    }
    private func attemptCallResume() {
        guard callInterruptionEnded, resumeAfterInterruption, current != nil else { return }
        callResumeRetry?.cancel(); callResumeRetry = nil
        callResumeAttempts += 1
        // The EQ engine's graph can be invalidated while the phone owns audio.
        if enginePlayback.ready {
            do { try enginePlayback.rebuild(playing: false) }
            catch { fallbackFromEngine() }
        }
        play() // Restarts the same item/position, never moves to the next track.
        if wantsPlay {
            resumeAfterInterruption = false
            callInterruptionEnded = false
            callResumeAttempts = 0
            return
        }
        // Audio activation can still be unavailable for a moment after a call.
        // Retry a few times, unless the user manually pauses or stops.
        guard callResumeAttempts < 5 else {
            resumeAfterInterruption = false
            callInterruptionEnded = false
            return
        }
        let retry = DispatchWorkItem { [weak self] in self?.attemptCallResume() }
        callResumeRetry = retry
        DispatchQueue.main.asyncAfter(deadline: .now() + Double(callResumeAttempts), execute: retry)
    }
    private func fetchArtwork(_ track: NativeTrack, generation: UUID, attempt: Int = 0, preferOffline: Bool = false) {
        if attempt == 0 { artworkLoadTask?.cancel() }
        guard itemGeneration == generation, current?.id == track.id, let origin else { return }
        let owner = track.offlineAccount.isEmpty ? offlineAccount : track.offlineAccount
        let identity = DisplayedSystemArtwork.key(origin: origin, id: track.id, cover: track.cover)
        if let displayed = DisplayedSystemArtwork.image(origin: origin, id: track.id, cover: track.cover) {
            installSystemArtwork(displayed, track: track, origin: origin)
        }

        if let cover = track.cover, cover.hasPrefix("data:image/"),
           let comma = cover.firstIndex(of: ","),
           let data = Data(base64Encoded: String(cover[cover.index(after: comma)...])),
           data.count < 2 * 1024 * 1024, let image = UIImage(data: data) {
            installSystemArtwork(image, track: track, origin: origin)
            Task.detached(priority: .utility) {
                LockScreenArtworkCache.save(image, origin: origin, track: track)
                if track.offline {
                    try? OfflineStore.saveCover(image, origin: origin,
                                                account: owner, id: track.id)
                }
            }
            return
        }

        let raw = track.cover?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        let address = raw.isEmpty && !track.id.hasPrefix("local_")
            ? "/api/covers/" + track.id : raw
        let url = address.isEmpty ? nil : URL(string: address, relativeTo: origin)?.absoluteURL
        let trustedURL = url.flatMap { item -> URL? in
            guard item.scheme?.lowercased() == "https", item.user == nil, item.password == nil
            else { return nil }
            return item
        }
        // A downloaded local song might have no cover URL. It can still have
        // artwork stored next to its audio, so never return before reading it.
        artworkLoadTask = Task { [weak self] in
            // Local saved art is available immediately after device lock,
            // without waiting for an external CDN or a suspended URLSession.
            var image: UIImage? = await Task.detached(priority: .utility) {
                if track.offline || preferOffline {
                    return OfflineStore.cover(origin: origin, account: owner, id: track.id)
                        ?? LockScreenArtworkCache.load(origin: origin, track: track)
                }
                return LockScreenArtworkCache.load(origin: origin, track: track)
            }.value
            if let cached = image, !Task.isCancelled {
                await MainActor.run { [weak self] in
                    guard let self, self.itemGeneration == generation else { return }
                    guard self.current?.id == track.id else { return }
                    self.installSystemArtwork(cached, track: track, origin: origin)
                }
                // A small row thumbnail is sufficient immediately; keep
                // looking for a higher-resolution original if available.
                if max(cached.size.width * cached.scale, cached.size.height * cached.scale) >= 384 ||
                    trustedURL == nil { return }
            }
            if let url = trustedURL {
                if let cached = await CoverImagePipeline.shared.cachedArtwork(for: url) {
                    await MainActor.run { [weak self] in
                        guard let self, self.itemGeneration == generation, self.current?.id == track.id else { return }
                        self.installSystemArtwork(cached, track: track, origin: origin)
                    }
                }
                image = await CoverImagePipeline.shared.image(for: url, maxPixel: 512,
                                                               retryFailure: true)
                if image == nil { image = await CoverImagePipeline.shared.cachedArtwork(for: url) }
                // A server-origin cover may need the current scoped cookie.
                // Never send Nightwell credentials to an external image CDN.
                if image == nil && !Task.isCancelled && ServerAddress.sameOrigin(origin, url) {
                    var request = URLRequest(url: url)
                    request.timeoutInterval = 10
                    request.cachePolicy = .returnCacheDataElseLoad
                    request.allHTTPHeaderFields = HTTPCookie.requestHeaderFields(
                        with: self?.cookies ?? [])
                    if let (data, response) = try? await URLSession.shared.data(for: request),
                       let http = response as? HTTPURLResponse, http.statusCode == 200,
                       data.count <= 6 * 1024 * 1024 {
                        image = UIImage(data: data)
                    }
                }
            }
            guard !Task.isCancelled else { return }
            if image == nil && !Task.isCancelled && !track.id.hasPrefix("local_"),
               let fallback = URL(string: "/api/covers/" + track.id, relativeTo: origin)?.absoluteURL,
               fallback != trustedURL {
                image = await CoverImagePipeline.shared.image(for: fallback, maxPixel: 512,
                                                               retryFailure: attempt > 0)
            }
            guard !Task.isCancelled else { return }
            if let image {
                // Publish the cover before any JPEG encoding or disk cleanup.
                await MainActor.run { [weak self] in
                    guard let self, self.itemGeneration == generation, self.current?.id == track.id else { return }
                    self.installSystemArtwork(image, track: track, origin: origin)
                }
                Task.detached(priority: .utility) {
                    LockScreenArtworkCache.save(image, origin: origin, track: track)
                    if track.offline || preferOffline {
                        try? OfflineStore.saveCover(image, origin: origin,
                                                    account: owner, id: track.id)
                    }
                }
            } else if attempt < 2 && self?.systemArtwork == nil && (trustedURL != nil || !track.id.hasPrefix("local_")) {
                // Existing downloads with no permanent image can still migrate
                // previously cached CDN artwork if connectivity returns.
                try? await Task.sleep(nanoseconds: attempt == 0 ? 750_000_000 : 2_000_000_000)
                guard !Task.isCancelled else { return }
                await MainActor.run { [weak self] in
                    guard let self, self.itemGeneration == generation, self.systemArtwork == nil,
                          let current = self.current, let activeOrigin = self.origin,
                          DisplayedSystemArtwork.key(origin: activeOrigin, id: current.id, cover: current.cover) == identity else { return }
                    self.fetchArtwork(track, generation: generation, attempt: attempt + 1, preferOffline: preferOffline)
                }
            }
        }
    }
    // Cover views can already hold the correct thumbnail (including offline
    // artwork) while a separate Now Playing fetch has failed. Accept only
    // real artwork for the actual current song and the active server.
    func acceptDisplayedArtwork(_ image: UIImage, trackID: String, origin: URL, cover: String? = nil) {
        DisplayedSystemArtwork.store(image, origin: origin, id: trackID, cover: cover)
        guard let activeOrigin = self.origin, let current, current.id == trackID,
              ServerAddress.sameOrigin(activeOrigin, origin),
              DisplayedSystemArtwork.matches(origin: activeOrigin, id: trackID, first: current.cover, second: cover)
        else { return }
        if installSystemArtwork(image, track: current, origin: activeOrigin) {
            let owner = current.offlineAccount.isEmpty ? offlineAccount : current.offlineAccount
            Task.detached(priority: .utility) {
                LockScreenArtworkCache.save(image, origin: activeOrigin, track: current)
                if current.offline {
                    try? OfflineStore.saveCover(image, origin: activeOrigin, account: owner, id: current.id)
                }
            }
        }
    }

    @discardableResult
    private func installSystemArtwork(_ image: UIImage, track: NativeTrack, origin: URL,
                                      notify: Bool = true) -> Bool {
        guard let active = current, let activeOrigin = self.origin,
              DisplayedSystemArtwork.key(origin: activeOrigin, id: active.id, cover: active.cover) ==
                DisplayedSystemArtwork.key(origin: origin, id: track.id, cover: track.cover),
              image.size.width.isFinite, image.size.height.isFinite,
              image.size.width > 0, image.size.height > 0 else { return false }
        let pixels = max(image.size.width, image.size.height) * image.scale
        guard pixels.isFinite, pixels > 0 else { return false }
        let resolution = Int(min(8192, pixels))
        guard systemArtwork == nil || resolution > artworkResolution else { return false }
        artworkImage = image
        artwork = makeArtwork(image)
        artworkTrackID = track.id
        artworkIdentity = DisplayedSystemArtwork.key(origin: origin, id: track.id, cover: track.cover)
        artworkResolution = resolution
        if notify { publish() }
        return true
    }

    private func makeArtwork(_ image: UIImage) -> MPMediaItemArtwork {
        let size = CGSize(width: image.size.width * image.scale, height: image.size.height * image.scale)
        return MPMediaItemArtwork(boundsSize: size) { requested in
            SystemArtworkEncoding.raster(image, maxPixel: min(1024, max(requested.width, requested.height))) ?? image
        }
    }
    func auraLevels() -> [Double] {
        let playing = audible
        if usesLiveMeter && audioMeter.processing { return audioMeter.frequencyLevels(playing: playing) }
        let fallback = independentMeter.level(at: playbackPosition, playing: playing)
        // A quiet neutral ambient layer begins immediately while AirPods/Bluetooth
        // visualization prepares a real amplitude envelope. No synthetic beat:
        // reactive movement still comes from decoded audio once available.
        let visible = playing && independentMeter.envelope == nil ? max(0.055, fallback) : fallback
        return [visible, visible, visible, visible]
    }
    func audioLevel() -> Double {
        let playing = audible
        return usesLiveMeter && audioMeter.processing ? audioMeter.level(playing: playing) : independentMeter.level(at: playbackPosition, playing: playing)
    }
    func meterState() -> [String: Any] {
        ["id": current?.id ?? "", "level": audioLevel(), "ready": (usesLiveMeter && audioMeter.processing) || independentMeter.envelope != nil]
    }
    // Fast path used by the 160ms lyrics timer. Avoid dictionary construction,
    // audio-meter queries and route enumeration on each word update.
    func lyricPlaybackPosition() -> Double {
        let time = !wantsPlay ? lastPosition :
            ((waitingForReady || player.currentItem?.status == .failed)
                ? requestedPosition : playbackPosition)
        return time.isFinite && time >= 0 ? time : lastPosition
    }
    func snapshot(includeQueue: Bool = true, includeDiagnostics: Bool = true,
                  includeQueuedIDs: Bool = true) -> [String: Any] {
        let measuredDuration = player.currentItem?.duration.seconds ?? 0
        let metadataDuration = current?.duration ?? 0
        let duration = measuredDuration.isFinite && measuredDuration > 0.5
            ? measuredDuration : (metadataDuration.isFinite && metadataDuration > 0
                ? metadataDuration : 0)
        // Use the frozen playhead while paused, including when the EQ engine
        // is active. Reading enginePlayback.position here bypasses pause()'s
        // snapshot and caused the visible slider to jump backward.
        let position = !wantsPlay ? lastPosition :
            ((waitingForReady || player.currentItem?.status == .failed)
                ? requestedPosition : playbackPosition)
        // loadedTimeRanges reports bytes/time actually buffered by AVPlayer.
        // Never pretend to know server-side preparation percent before media
        // ranges become available. The UI shows an indeterminate animation then.
        let loadedEnd = (player.currentItem?.loadedTimeRanges ?? [])
            .map { $0.timeRangeValue }
            .compactMap { span -> Double? in
                let begin = span.start.seconds
                let length = span.duration.seconds
                guard begin.isFinite, length.isFinite, begin >= 0, length >= 0 else { return nil }
                return begin + length
            }
            .max() ?? 0
        let bufferFraction = duration.isFinite && duration > 0
            ? min(1.0, max(0.0, loadedEnd / duration)) : 0.0
        // Keep the actual-playing ID and playhead stable for analytics,
        // remote controls and persistence. The SwiftUI player can show the
        // incoming metadata immediately during a background handoff.
        let preview = pendingNextIndex.flatMap { tracks.indices.contains($0) ? tracks[$0] : nil }
        let preparing = preview != nil || (current != nil && wantsPlay && !audible)
        return ["id": current?.id ?? "",
            "displayID": preview?.id ?? current?.id ?? "",
            "displayPosition": preview == nil ? (position.isFinite ? max(0, position) : 0.0) : 0.0,
            "displayDuration": preview?.duration ?? duration,
            "origin": origin?.absoluteString ?? "",
            "position": position.isFinite ? max(0, position) : 0.0,
            "duration": duration.isFinite ? max(0, duration) : (current?.duration ?? 0),
            "playing": wantsPlay, "audible": wantsPlay && audible, "preparing": preparing,
            "bufferFraction": preview != nil ? 0.0 : bufferFraction,
            "nextPreparing": pendingNextIndex != nil || waveWaiting, "account": offlineAccount, "ended": ended, "repeat": repeatMode, "smartRepeatCount": repeatTrackID == current?.id && repeatTrackID != nil ? repeatsRemaining + 1 : 0, "shuffle": shuffle, "shuffleMode": shuffleStyle,
            "volume": baseVolume, "smoothTransitions": true, "transitionSeconds": transitionSeconds, "queueRevision": queueRevision, "queueIds": includeQueue ? tracks.map { $0.id } : [], "error": error,
            "wave": waveActive, "holidayWave": holidayWaveActive, "waveSupported": true,
            "offlineQueueActive": onlineQueueBeforeOutage != nil,
            "queuedIds": includeQueuedIDs ? tracks.dropFirst(index + 1).filter { queuedIDs.contains($0.id) }.map { $0.id } : [],
            "audioOutput": includeDiagnostics ? AVAudioSession.sharedInstance().currentRoute.outputs.map { ["type": $0.portType.rawValue, "name": $0.portName] } : [],
            "audioTap": audioMeter.attached, "independentAuraReady": independentMeter.envelope != nil,
            "queueTracks": (includeQueue ? tracks : []).map { track -> [String: Any] in
                var item: [String: Any] = ["id": track.id, "title": track.title, "artist": track.artist,
                    "album": track.album, "duration": track.duration, "is_remote": track.remote, "_artist_checked": true, "_artist_attribution_version": ArtistAttribution.version]
                if let explicit = track.explicit { item["explicit"] = explicit }
                if let revision = track.catalogRevision { item["catalog_revision"] = revision }
                if let cover = track.cover { item["cover_url"] = cover }
                if let source = track.source { item["source"] = source }
                if let sourceURL = track.sourceURL { item["source_url"] = sourceURL }
                item["_offline"] = track.offline; item["_offline_account"] = track.offlineAccount
                if let lyrics = track.offlineLyrics { item["_offline_lyrics"] = lyrics }
                return item
            }]
    }
    private func publish() {
        if let playing = current, shuffleHistory.last != playing.id {
            shuffleHistory.append(playing.id)
            if shuffleHistory.count > 120 { shuffleHistory.removeFirst(shuffleHistory.count - 120) }
        }
        if usesNowPlaying27 {
            #if canImport(NowPlaying)
            if #available(iOS 27.0, *) {
                // NativePlayer is driven on the main thread. Tell the
                // Swift concurrency checker before touching the @MainActor
                // MediaSession adapter, without introducing an async lag.
                MainActor.assumeIsolated {
                    NightwellNowPlayingBridge27.shared.update(
                        track: current,
                        playing: wantsPlay && audible,
                        playbackIntent: wantsPlay,
                        elapsed: playbackPosition,
                        artwork: systemArtwork == nil ? nil : artworkImage,
                        queueCount: tracks.count
                    )
                }
            }
            #endif
        } else {
            let commands = remoteCommands
            commands.nextTrackCommand.isEnabled = tracks.count > 1 && pendingNextIndex == nil && !waveWaiting
            commands.previousTrackCommand.isEnabled = !tracks.isEmpty
            commands.playCommand.isEnabled = current != nil
            commands.pauseCommand.isEnabled = current != nil
            commands.togglePlayPauseCommand.isEnabled = current != nil
            commands.changePlaybackPositionCommand.isEnabled = current != nil
            // Keep one Now Playing session across foreground/background transitions.
            // iOS decides when to present playback in Dynamic Island; removing
            // metadata while the app is open would also disrupt system controls,
            // the lock screen, CarPlay and connected accessories.
            // The custom local EQ engine and AVPlayer publish through this same
            // session and use the existing remote-command handlers.
            if let current {
                let now = ProcessInfo.processInfo.systemUptime
                let position = playbackPosition
                let stateCode = (wantsPlay ? 1 : 0) + (wantsPlay && audible ? 2 : 0)
                let stateChanged = current.id != lastNowPlayingID ||
                    index != lastNowPlayingIndex ||
                    queueRevision != lastNowPlayingQueueRevision ||
                    stateCode != lastNowPlayingState ||
                    lastNowPlayingArtwork !== systemArtwork
                let playheadChanged = position.isFinite &&
                    abs(position - lastNowPlayingPosition) >= 1.0
                if stateChanged || playheadChanged || now - lastNowPlayingUpdate >= 1.5 {
                    let state = snapshot(includeQueue: false)
                    var info: [String: Any] = [MPMediaItemPropertyTitle: current.title,
                    MPMediaItemPropertyArtist: current.artist, MPMediaItemPropertyAlbumTitle: current.album,
                    MPMediaItemPropertyPlaybackDuration: state["duration"] ?? 0,
                    MPNowPlayingInfoPropertyElapsedPlaybackTime: state["position"] ?? 0,
                    // Play intent is distinct from buffering, but the system must
                    // never resume its own UI while our actual transport is paused.
                    MPNowPlayingInfoPropertyPlaybackRate: wantsPlay && audible ? 1.0 : 0.0,
                    MPNowPlayingInfoPropertyDefaultPlaybackRate: 1.0,
                    MPNowPlayingInfoPropertyMediaType: MPNowPlayingInfoMediaType.audio.rawValue,
                    MPNowPlayingInfoPropertyPlaybackQueueIndex: index,
                    MPNowPlayingInfoPropertyPlaybackQueueCount: tracks.count,
                    MPNowPlayingInfoPropertyExternalContentIdentifier: current.id]
                    if let artwork = systemArtwork { info[MPMediaItemPropertyArtwork] = artwork }
                    nowPlayingCenter.nowPlayingInfo = info
                    lastNowPlayingID = current.id
                    lastNowPlayingIndex = index
                    lastNowPlayingQueueRevision = queueRevision
                    lastNowPlayingState = stateCode
                    lastNowPlayingPosition = position.isFinite ? position : 0
                    lastNowPlayingUpdate = now
                    lastNowPlayingArtwork = systemArtwork
                }
            } else if !lastNowPlayingID.isEmpty {
                nowPlayingCenter.nowPlayingInfo = nil
                lastNowPlayingID = ""
                lastNowPlayingIndex = -1
                lastNowPlayingQueueRevision = -1
                lastNowPlayingState = -1
                lastNowPlayingPosition = -1
                lastNowPlayingUpdate = 0
                lastNowPlayingArtwork = nil
            }
        }
        onChange?()
    }
}





