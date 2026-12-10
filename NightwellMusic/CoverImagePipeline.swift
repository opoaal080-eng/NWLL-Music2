import SwiftUI
import UIKit
import ImageIO

/// One artwork downloader shared by track rows, mini player, full player and
/// backdrop. Deduplicates concurrent requests, caches bytes and decodes thumbnails
/// off the main thread so opening a list never decodes full resolution JPEGs.
actor CoverImagePipeline {
    static let shared = CoverImagePipeline()

    private let decoded = NSCache<NSString, UIImage>()
    private let compressed = NSCache<NSString, NSData>()
    private struct Pending<Value: Sendable>: Sendable {
        let id: UUID
        let task: Task<Value?, Never>
        var users: Set<UUID>
    }
    private var pendingData: [String: Pending<Data>] = [:]
    private var pendingImages: [String: Pending<UIImage>] = [:]

    private func releaseImage(_ key: String, id: UUID, user: UUID) {
        guard var entry = pendingImages[key], entry.id == id else { return }
        entry.users.remove(user)
        if entry.users.isEmpty {
            entry.task.cancel()
            pendingImages[key] = nil
        } else { pendingImages[key] = entry }
    }

    private func releaseData(_ key: String, id: UUID, user: UUID) {
        guard var entry = pendingData[key], entry.id == id else { return }
        entry.users.remove(user)
        if entry.users.isEmpty {
            entry.task.cancel()
            pendingData[key] = nil
        } else { pendingData[key] = entry }
    }
    private var variants: [String: Set<Int>] = [:]

    func cachedArtwork(for url: URL) -> UIImage? {
        let key = url.absoluteString
        for size in (variants[key] ?? []).sorted(by: >) {
            if let image = decoded.object(forKey: "\(key)#\(size)" as NSString) { return image }
        }
        return nil
    }
    // Bad/unavailable provider artwork can otherwise be re-requested by
    // every row in a recycled list, even while the network is struggling.
    private var retryAfter: [String: Date] = [:]
    private let session: URLSession

    private func skipTemporarily(_ url: String) -> Bool {
        guard let deadline = retryAfter[url] else { return false }
        if deadline > Date() { return true }
        retryAfter.removeValue(forKey: url)
        return false
    }

    private func markUnavailable(_ url: String) {
        retryAfter[url] = Date().addingTimeInterval(8)
        if retryAfter.count > 256 {
            let now = Date()
            retryAfter = retryAfter.filter { $0.value > now }
            if retryAfter.count > 256 {
                for key in Array(retryAfter.keys.prefix(retryAfter.count - 192)) {
                    retryAfter.removeValue(forKey: key)
                }
            }
        }
    }

    private init() {
        decoded.totalCostLimit = 32 * 1024 * 1024
        decoded.countLimit = 140
        compressed.totalCostLimit = 12 * 1024 * 1024
        compressed.countLimit = 64

        let configuration = URLSessionConfiguration.default
        // Versioned cache is intentionally separate from pre-v2 artwork.
        // The previous builds could retain modified cover thumbnails.
        configuration.urlCache = URLCache(
            memoryCapacity: 8 * 1024 * 1024,
            diskCapacity: 160 * 1024 * 1024,
            diskPath: "nightwell-cover-thumbnails-raw-v2"
        )
        configuration.httpCookieStorage = .shared
        configuration.httpShouldSetCookies = true
        configuration.httpMaximumConnectionsPerHost = 5
        configuration.timeoutIntervalForRequest = 12
        session = URLSession(configuration: configuration)
    }

    /// Resolve the same server/CDN cover used by the lock-screen player.
    /// Provider tracks sometimes have no cover_url but do have /api/covers/id.
    static func coverURL(for track: Track, origin: URL) -> URL? {
        let raw = track.cover_url?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        let path: String
        if !raw.isEmpty {
            path = raw
        } else if track.is_remote == true || track.source?.lowercased().contains("soundcloud") == true {
            path = "/api/covers/" + track.id
        } else {
            return nil
        }
        guard let url = URL(string: path, relativeTo: origin)?.absoluteURL,
              url.scheme?.lowercased() == "https", url.user == nil, url.password == nil else { return nil }
        return url
    }

    func image(for url: URL, maxPixel: Int = 160, retryFailure: Bool = false) async -> UIImage? {
        guard !Task.isCancelled else { return nil }
        let dimension = min(1200, max(96, maxPixel))
        let key = "\(url.absoluteString)#\(dimension)"
        if let hit = decoded.object(forKey: key as NSString) { return hit }
        if !retryFailure && skipTemporarily(url.absoluteString) {
            return cachedArtwork(for: url)
        }
        let user = UUID()
        let entry: Pending<UIImage>
        if var inFlight = pendingImages[key] {
            inFlight.users.insert(user)
            pendingImages[key] = inFlight
            entry = inFlight
        } else {
        let task = Task<UIImage?, Never>(priority: .utility) {
            guard let bytes = await self.data(for: url, retryFailure: retryFailure), !bytes.isEmpty,
                  !Task.isCancelled else { return nil }
            // ImageIO's thumbnail creation handles orientation without decoding
            // the original multi-megapixel cover into a main-thread UIImage.
            return await Task.detached(priority: .utility) {
                guard let source = CGImageSourceCreateWithData(bytes as CFData, nil) else { return nil }
                let options: [CFString: Any] = [
                    kCGImageSourceCreateThumbnailFromImageAlways: true,
                    kCGImageSourceCreateThumbnailWithTransform: true,
                    kCGImageSourceThumbnailMaxPixelSize: dimension,
                    kCGImageSourceShouldCacheImmediately: true
                ]
                guard let thumbnail = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary)
                else { return nil }
                return UIImage(cgImage: thumbnail)
            }.value
        }
            entry = Pending(id: UUID(), task: task, users: [user])
            pendingImages[key] = entry
        }
        let result = await withTaskCancellationHandler(operation: {
            await entry.task.value
        }, onCancel: {
            Task { await self.releaseImage(key, id: entry.id, user: user) }
        })
        guard pendingImages[key]?.id == entry.id else { return Task.isCancelled ? nil : result }
        pendingImages[key] = nil
        if let result, let cgImage = result.cgImage {
            decoded.setObject(result, forKey: key as NSString,
                              cost: cgImage.bytesPerRow * cgImage.height)
            if variants.count >= 256 && variants[url.absoluteString] == nil {
                for old in Array(variants.keys.prefix(64)) { variants.removeValue(forKey: old) }
            }
            variants[url.absoluteString, default: []].insert(dimension)
            retryAfter.removeValue(forKey: url.absoluteString)
        } else if result == nil && !Task.isCancelled {
            // A server may return HTML or a temporary placeholder with HTTP
            // 200. Do not cache undecodable bytes forever.
            compressed.removeObject(forKey: url.absoluteString as NSString)
            session.configuration.urlCache?.removeCachedResponse(for: URLRequest(url: url))
            markUnavailable(url.absoluteString)
        }
        return Task.isCancelled ? nil : result
    }

    private func data(for url: URL, retryFailure: Bool = false) async -> Data? {
        guard !Task.isCancelled else { return nil }
        let key = url.absoluteString
        if let hit = compressed.object(forKey: key as NSString) { return hit as Data }
        if !retryFailure && skipTemporarily(key) { return nil }
        let user = UUID()
        let entry: Pending<Data>
        if var inFlight = pendingData[key] {
            inFlight.users.insert(user)
            pendingData[key] = inFlight
            entry = inFlight
        } else {
        let task = Task<Data?, Never>(priority: .utility) {
            do {
                var request = URLRequest(url: url)
                // Cover URLs are content-addressed; reuse downloaded images even
                // when the API serves conservative cache headers.
                request.cachePolicy = retryFailure ? .reloadIgnoringLocalCacheData : .returnCacheDataElseLoad
                // Authenticate Nightwell covers only, never an external image CDN.
                let configured = UserDefaults.standard.string(forKey: "nightwell.server") ?? "https://music.nightwell.fun/"
                if let origin = ServerAddress.validated(configured),
                   url.host == origin.host, url.port == origin.port,
                   let data = UserDefaults.standard.data(forKey: "native.account"),
                   let account = try? JSONDecoder().decode(Account.self, from: data),
                   let credential = try? AccountDeviceVault.read(origin: origin, account: account.id) {
                    request.setValue(credential.device_token, forHTTPHeaderField: "X-NW-Device-Token")
                }
                // Download to disk before allocating image data. The old
                // data(for:) could buffer arbitrarily large CDN error bodies.
                let (file, response) = try await session.download(for: request)
                defer { try? FileManager.default.removeItem(at: file) }
                guard !Task.isCancelled, let http = response as? HTTPURLResponse,
                      (200..<300).contains(http.statusCode),
                      let length = try file.resourceValues(forKeys: [.fileSizeKey]).fileSize,
                      length > 0, length <= 8 * 1024 * 1024 else { return nil }
                let bytes = try Data(contentsOf: file)
                guard bytes.count == length,
                      CGImageSourceCreateWithData(bytes as CFData, nil) != nil else { return nil }
                return bytes
            } catch {
                return nil
            }
        }
            entry = Pending(id: UUID(), task: task, users: [user])
            pendingData[key] = entry
        }
        let result = await withTaskCancellationHandler(operation: {
            await entry.task.value
        }, onCancel: {
            Task { await self.releaseData(key, id: entry.id, user: user) }
        })
        guard pendingData[key]?.id == entry.id else { return Task.isCancelled ? nil : result }
        pendingData[key] = nil
        if let result {
            compressed.setObject(result as NSData, forKey: key as NSString, cost: result.count)
            retryAfter.removeValue(forKey: key)
        } else if !Task.isCancelled {
            markUnavailable(key)
        }
        return Task.isCancelled ? nil : result
    }

    /// Warm small groups without serially waiting for each remote cover.
    /// Limit concurrent speculative requests to leave bandwidth for audio.
    func prefetch(_ urls: [URL], maxPixel: Int = 160) async {
        var seen = Set<URL>()
        let candidates = urls.prefix(6).filter { seen.insert($0).inserted }
        for start in stride(from: 0, to: candidates.count, by: 2) {
            if Task.isCancelled { return }
            let groupURLs = Array(candidates[start..<min(start + 2, candidates.count)])
            await withTaskGroup(of: Void.self) { group in
                for url in groupURLs {
                    group.addTask(priority: .utility) {
                        _ = await self.image(for: url, maxPixel: maxPixel)
                    }
                }
            }
        }
    }
}
