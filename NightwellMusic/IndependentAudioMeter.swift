import Foundation
import CryptoKit

// Main-queue owner. Only the current, audible track is analysed, and analysis
// never participates in the AVPlayer output path.
final class IndependentAudioMeter {
    private(set) var key = ""
    private(set) var envelope: TrackEnvelope?
    private var generation = UUID()
    private var preparation = AuraPreparationPolicy()
    private var download: EnvelopeDownload?
    private var worker: Task<Void, Never>?
    private let cache = NSCache<NSString, NSData>()
    init() { cache.totalCostLimit = 2 * 1024 * 1024; cache.countLimit = 24 }

    func cancel(keepingEnvelope: Bool = false) {
        preparation = AuraPreparationPolicy()
        generation = UUID(); download?.cancel(); download = nil; worker?.cancel(); worker = nil
        if !keepingEnvelope || envelope == nil { envelope = nil; key = "" }
    }
    func needsPreparation(for key: String) -> Bool {
        self.key != key || (envelope == nil && worker == nil && download == nil &&
            preparation.canBegin(now: ProcessInfo.processInfo.systemUptime))
    }
    func prepare(key: String, local: URL?, request: URLRequest?, origin: URL) {
        if self.key != key { cancel(); self.key = key }
        guard envelope == nil, worker == nil, download == nil,
              preparation.begin(now: ProcessInfo.processInfo.systemUptime) else { return }
        if let data = cache.object(forKey: key as NSString) as Data?,
           let value = try? JSONDecoder().decode(TrackEnvelope.self, from: data), value.valid { envelope = value; return }
        let expected = generation
        // Cache reads and decoding also run off the UI thread.
        worker = Task.detached(priority: .utility) { [weak self] in
            let cached = EnvelopeCache.read(key)
            guard !Task.isCancelled else { return }
            await MainActor.run { [weak self] in
                guard let self, self.generation == expected else { return }
                self.worker = nil
                if let cached { self.accept(cached, key: key); return }
                if let local { self.analyse(local, temporary: false, expected: expected); return }
                guard let request else { self.failed(expected: expected); return }
                let download = EnvelopeDownload(origin: origin)
                self.download = download
                download.start(request) { [weak self] result in
                    DispatchQueue.main.async {
                        guard let self, self.generation == expected else {
                            if case let .success(file) = result { try? FileManager.default.removeItem(at: file) }
                            return
                        }
                        self.download = nil
                        switch result {
                        case let .success(file): self.analyse(file, temporary: true, expected: expected)
                        case .failure: self.failed(expected: expected)
                        }
                    }
                }
            }
        }
    }
    private func analyse(_ file: URL, temporary: Bool, expected: UUID) {
        let currentKey = key
        worker = Task.detached(priority: .utility) { [weak self] in
            defer { if temporary { try? FileManager.default.removeItem(at: file) } }
            let input: URL
            if NWZResourceLoader.compressed(file) {
                guard let decoded = try? NWZ.compatibilityFile(file, cancelled: { Task.isCancelled }) else {
                    await MainActor.run { [weak self] in self?.failed(expected: expected) }
                    return
                }
                input = decoded
            } else { input = file }
            defer { if input != file { try? FileManager.default.removeItem(at: input) } }
            guard let value = try? TrackEnvelope.analyse(input, cancelled: { Task.isCancelled }), !Task.isCancelled else {
                await MainActor.run { [weak self] in self?.failed(expected: expected) }
                return
            }
            EnvelopeCache.write(value, key: currentKey)
            await MainActor.run { [weak self] in
                guard let self, self.generation == expected else { return }
                self.worker = nil; self.accept(value, key: currentKey)
            }
        }
    }
    private func failed(expected: UUID) {
        guard generation == expected else { return }
        worker = nil; download = nil
        preparation.failed(now: ProcessInfo.processInfo.systemUptime)
    }
    private func accept(_ value: TrackEnvelope, key: String) {
        envelope = value
        if let data = try? JSONEncoder().encode(value) { cache.setObject(data as NSData, forKey: key as NSString, cost: data.count) }
    }
    // Precompute only the immediately upcoming OFFLINE track. Never download the
    // next track for visualization and never run more than one prewarm worker.
    private var prewarmWorker: Task<Void, Never>?
    private var prewarmKey = ""
    func prewarm(key: String, local: URL?) {
        // Avoid writing a second full temporary file before a compressed
        // track becomes current. The live tap or current envelope handles it.
        guard let local, !NWZResourceLoader.compressed(local) else { return }
        if prewarmKey == key { return }
        prewarmWorker?.cancel()
        prewarmKey = key
        prewarmWorker = Task.detached(priority: .background) {
            if EnvelopeCache.read(key) != nil || Task.isCancelled { return }
            guard let value = try? TrackEnvelope.analyse(local, cancelled: { Task.isCancelled }),
                  !Task.isCancelled else { return }
            EnvelopeCache.write(value, key: key)
        }
    }
    func loudnessRMS() -> Double? {
        guard let envelope else { return nil }
        if let value = envelope.averageRMS, value.isFinite, value > 0 { return Double(value) }
        // Older cached envelopes contain a weighted visualization envelope only.
        // It is not a calibrated loudness measurement, so don't use it for gain.
        return nil
    }
    func level(at seconds: Double, playing: Bool) -> Double { envelope?.level(at: seconds, playing: playing) ?? 0 }
}

private enum EnvelopeCache {
    static func directory() -> URL? {
        guard let base = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask).first else { return nil }
        let root = base.appendingPathComponent("aura-envelopes-v1", isDirectory: true)
        do { try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true); return root } catch { return nil }
    }
    static func file(_ key: String) -> URL? {
        let digest = SHA256.hash(data: Data(key.utf8)).map { String(format: "%02x", $0) }.joined()
        return directory()?.appendingPathComponent(digest + ".json")
    }
    static func read(_ key: String) -> TrackEnvelope? {
        guard let file = file(key), let size = try? file.resourceValues(forKeys: [.fileSizeKey]).fileSize,
              size <= 512 * 1024, let data = try? Data(contentsOf: file),
              let value = try? JSONDecoder().decode(TrackEnvelope.self, from: data), value.valid else { return nil }
        try? FileManager.default.setAttributes([.modificationDate: Date()], ofItemAtPath: file.path)
        return value
    }
    static func write(_ value: TrackEnvelope, key: String) {
        guard let file = file(key), let bytes = try? JSONEncoder().encode(value) else { return }
        try? bytes.write(to: file, options: [.atomic, .completeFileProtectionUntilFirstUserAuthentication])
        guard let root = directory(), let files = try? FileManager.default.contentsOfDirectory(at: root,
            includingPropertiesForKeys: [.contentModificationDateKey, .fileSizeKey]) else { return }
        let ordered = files.sorted {
            ((try? $0.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate) ?? .distantPast) >
            ((try? $1.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate) ?? .distantPast)
        }
        var total = 0
        for (index, file) in ordered.enumerated() {
            total += (try? file.resourceValues(forKeys: [.fileSizeKey]).fileSize) ?? 0
            if index >= 64 || total > 8 * 1024 * 1024 { try? FileManager.default.removeItem(at: file) }
        }
    }
}

// Bounded, low-priority transfer on disk, separate from audio playback. Cancelling
// UI analysis closes this foreground session and never cancels the player's stream.
final class EnvelopeDownload: NSObject, URLSessionDownloadDelegate {
    private let origin: URL
    private let byteLimit: Int
    private let priority: Float
    private let lock = NSLock()
    private var session: URLSession?
    private var task: URLSessionDownloadTask?
    private var complete: ((Result<URL, Error>) -> Void)?
    private var finished = false
    init(origin: URL, byteLimit: Int = OfflineStore.limit, priority: Float = URLSessionTask.lowPriority) {
        self.origin = origin; self.byteLimit = min(OfflineStore.limit, max(1024, byteLimit)); self.priority = priority
    }
    func start(_ request: URLRequest, complete: @escaping (Result<URL, Error>) -> Void) {
        // Cancellation may arrive before the operation starts, or while
        // the URLSession is being installed. Publish all state under the
        // same lock as finish and never strand a checked continuation.
        lock.lock()
        guard !finished, self.complete == nil else {
            lock.unlock()
            complete(.failure(URLError(.cancelled)))
            return
        }
        self.complete = complete
        let config = URLSessionConfiguration.ephemeral
        config.httpCookieStorage = nil; config.urlCache = nil
        config.timeoutIntervalForRequest = 60; config.timeoutIntervalForResource = 120
        config.httpMaximumConnectionsPerHost = 1
        let queue = OperationQueue(); queue.maxConcurrentOperationCount = 1; queue.qualityOfService = .utility
        let session = URLSession(configuration: config, delegate: self, delegateQueue: queue)
        self.session = session
        let task = session.downloadTask(with: request); self.task = task
        task.priority = priority
        lock.unlock()
        task.resume()
    }
    func cancel() { finish(.failure(URLError(.cancelled))) }
    private func finish(_ result: Result<URL, Error>) {
        lock.lock()
        if finished {
            lock.unlock()
            if case let .success(file) = result { try? FileManager.default.removeItem(at: file) }
            return
        }
        finished = true; let callback = complete; complete = nil
        let session = self.session; self.session = nil; task = nil; lock.unlock()
        session?.invalidateAndCancel(); callback?(result)
    }
    func urlSession(_ session: URLSession, downloadTask: URLSessionDownloadTask, didFinishDownloadingTo location: URL) {
        do {
            guard (downloadTask.response as? HTTPURLResponse)?.statusCode == 200,
                  let size = try location.resourceValues(forKeys: [.fileSizeKey]).fileSize,
                  size > 256, size <= byteLimit else { throw URLError(.badServerResponse) }
            let input = try FileHandle(forReadingFrom: location); defer { try? input.close() }
            let header = try input.read(upToCount: 12) ?? Data()
            guard let fileExtension = AuraAudioContainer.fileExtension(header) else { throw URLError(.cannotDecodeContentData) }
            let target = FileManager.default.temporaryDirectory.appendingPathComponent("aura-" + UUID().uuidString + "." + fileExtension)
            try FileManager.default.moveItem(at: location, to: target); finish(.success(target))
        } catch { finish(.failure(error)) }
    }
    func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
        // A normal successful transfer already finished in the download
        // delegate. If that callback did not deliver a file, still settle.
        finish(.failure(error ?? URLError(.cannotDecodeContentData)))
    }
    func urlSession(_ session: URLSession, downloadTask: URLSessionDownloadTask, didWriteData bytesWritten: Int64,
                    totalBytesWritten: Int64, totalBytesExpectedToWrite: Int64) {
        if totalBytesWritten > Int64(byteLimit) || totalBytesExpectedToWrite > Int64(byteLimit) { finish(.failure(URLError(.dataLengthExceedsMaximum))) }
    }
    func urlSession(_ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse,
                    newRequest request: URLRequest, completionHandler: @escaping (URLRequest?) -> Void) {
        completionHandler(request.url.map { ServerAddress.sameOrigin(origin, $0) } == true ? request : nil)
    }
}

