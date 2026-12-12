import Foundation
import Compression
import CryptoKit
import AVFoundation
import UniformTypeIdentifiers
import ObjectiveC
#if NW_RUST_CORE
import NightwellCore
#endif

// NWZ1: fixed 256 KiB chunks, a bounded index, independent codecs and SHA256
// per chunk. All sizes are little endian. No transcoding or PCM conversion.
enum NWZ {
    static let block = 256 * 1024
    static let maximum = 128 * 1024 * 1024
    static let magic = Data([78, 87, 90, 49])
    static let entrySize = 40
    static var invalid: URLError { URLError(.cannotDecodeContentData) }
    static func number(_ n: Int) -> Data {
        let v = UInt32(n)
        return Data([UInt8(truncatingIfNeeded: v), UInt8(truncatingIfNeeded: v >> 8),
                     UInt8(truncatingIfNeeded: v >> 16), UInt8(truncatingIfNeeded: v >> 24)])
    }
    static func integer(_ d: Data, _ i: Int) -> Int {
        Int(d[i]) | (Int(d[i+1]) << 8) | (Int(d[i+2]) << 16) | (Int(d[i+3]) << 24)
    }
    static func read(_ handle: FileHandle, _ count: Int) throws -> Data {
        let data = try handle.read(upToCount: count) ?? Data()
        guard data.count == count else { throw invalid }
        return data
    }
    static func algorithm(_ code: Int) -> compression_algorithm? {
        switch code {
        case 1: return COMPRESSION_LZFSE
        case 2: return COMPRESSION_ZLIB
        case 3: return COMPRESSION_LZMA
        default: return nil
        }
    }
    static func decode(_ data: Data, code: Int, size: Int) throws -> Data {
        if code == 0 {
            guard data.count == size else { throw invalid }
            return data
        }
        guard let algorithm = algorithm(code), !data.isEmpty, size > 0, size <= block else { throw invalid }
        var result = Data(count: size + 1)
        let capacity = result.count
        let n = result.withUnsafeMutableBytes { dst in
            data.withUnsafeBytes { src in
                compression_decode_buffer(dst.bindMemory(to: UInt8.self).baseAddress!, capacity,
                    src.bindMemory(to: UInt8.self).baseAddress!, data.count, nil, algorithm)
            }
        }
        guard n == size else { throw invalid }
        return Data(result.prefix(size))
    }
    // Legacy archive compatibility. Playback validates the full index and
    // checks every decoded block with SHA256; new downloads are plain M4A.
    static func originalLength(_ url: URL) throws -> Int {
        let input = try FileHandle(forReadingFrom: url)
        defer { try? input.close() }
        let fileSize = try input.seekToEnd()
        try input.seek(toOffset: 0)
        let header = try read(input, 12)
        guard header.prefix(4) == magic else { throw invalid }
        let length = integer(header, 4), count = integer(header, 8)
        guard length > 256, length <= maximum,
              count == (length + block - 1) / block,
              fileSize > UInt64(12 + count * entrySize) else { throw invalid }
        return length
    }

    #if NW_RUST_CORE
    // AVFoundation's serial loader queue owns the native reader. The Rust
    // implementation preserves the NWZ1 format and verifies every chunk.
    final class Reader {
        let length: Int
        private let core: UnsafeMutableRawPointer
        init(_ url: URL) throws {
            var length = 0
            guard let pointer = url.path.withCString({ nw_nwz_open($0, &length) }) else { throw NWZ.invalid }
            self.core = pointer
            self.length = length
        }
        deinit { nw_nwz_close(core) }
        func chunk(_ i: Int) throws -> Data {
            guard i >= 0, i < (length + NWZ.block - 1) / NWZ.block else { throw NWZ.invalid }
            let offset = i * NWZ.block
            return try range(offset, count: min(NWZ.block, length - offset))
        }
        func range(_ offset: Int, count: Int) throws -> Data {
            guard offset >= 0, offset <= length, count >= 0, count <= length - offset else { throw NWZ.invalid }
            if count == 0 { return Data() }
            var result = Data(count: count)
            let success = result.withUnsafeMutableBytes { bytes in
                nw_nwz_range(core, offset, count, bytes.bindMemory(to: UInt8.self).baseAddress)
            }
            guard success else { throw NWZ.invalid }
            return result
        }
    }
    #else
    final class Reader {
        private struct Entry { let offset: UInt64; let size: Int; let codec: Int; let digest: Data }
        let length: Int
        private let entries: [Entry]
        private let handle: FileHandle
        private var cached: [Int: Data] = [:]
        private var order: [Int] = []
        init(_ url: URL) throws {
            let input = try FileHandle(forReadingFrom: url)
            do {
                let fileSize = try input.seekToEnd()
                try input.seek(toOffset: 0)
                let header = try NWZ.read(input, 12)
                guard header.prefix(4) == NWZ.magic else { throw NWZ.invalid }
                let length = NWZ.integer(header, 4), count = NWZ.integer(header, 8)
                guard length > 256, length <= NWZ.maximum, count == (length + NWZ.block - 1) / NWZ.block else { throw NWZ.invalid }
                let index = try NWZ.read(input, count * NWZ.entrySize)
                var offset = UInt64(12 + index.count), entries: [Entry] = []
                for i in 0..<count {
                    let p = i * NWZ.entrySize
                    let size = NWZ.integer(index, p), code = NWZ.integer(index, p + 4)
                    let plain = min(NWZ.block, length - i * NWZ.block)
                    guard size > 0, size <= plain, (code == 0 && size == plain) ||
                            (NWZ.algorithm(code) != nil && size < plain),
                          offset + UInt64(size) <= fileSize else { throw NWZ.invalid }
                    entries.append(Entry(offset: offset, size: size, codec: code,
                                         digest: index.subdata(in: (p+8)..<(p+40))))
                    offset += UInt64(size)
                }
                guard offset == fileSize else { throw NWZ.invalid }
                self.length = length; self.entries = entries; self.handle = input
            } catch { try? input.close(); throw error }
        }
        deinit { try? handle.close() }
        // A reader belongs to a single serial queue; only four chunks stay hot.
        func chunk(_ i: Int) throws -> Data {
            guard entries.indices.contains(i) else { throw NWZ.invalid }
            if let hit = cached[i] { order.removeAll { $0 == i }; order.append(i); return hit }
            let e = entries[i]
            try handle.seek(toOffset: e.offset)
            let data = try NWZ.decode(NWZ.read(handle, e.size), code: e.codec,
                                      size: min(NWZ.block, length - i * NWZ.block))
            guard Data(SHA256.hash(data: data)) == e.digest else { throw NWZ.invalid }
            cached[i] = data; order.append(i)
            if order.count > 4 { cached.removeValue(forKey: order.removeFirst()) }
            return data
        }
        func range(_ offset: Int, count: Int) throws -> Data {
            guard offset >= 0, offset <= length, count >= 0, count <= length - offset else { throw NWZ.invalid }
            var cursor = offset, result = Data()
            while cursor < offset + count {
                let part = try chunk(cursor / NWZ.block), start = cursor % NWZ.block
                let n = min(part.count - start, offset + count - cursor)
                result.append(part.subdata(in: start..<(start+n))); cursor += n
            }
            return result
        }
    }

    #endif

    // AVAudioFile has no resource-loader API. Only EQ and legacy envelope
    // analysis use this protected transient compatibility file, off the UI thread.
    static func compatibilityFile(_ url: URL, cancelled: () -> Bool = { false }) throws -> URL {
        let reader = try Reader(url)
        let target = FileManager.default.temporaryDirectory.appendingPathComponent("nwz-" + UUID().uuidString + ".m4a")
        guard FileManager.default.createFile(atPath: target.path, contents: nil,
            attributes: [.protectionKey: FileProtectionType.completeUntilFirstUserAuthentication]) else { throw invalid }
        do {
            let output = try FileHandle(forWritingTo: target); defer { try? output.close() }
            for i in 0..<((reader.length + block - 1) / block) {
                if cancelled() { throw URLError(.cancelled) }
                try output.write(contentsOf: reader.chunk(i))
            }
            return target
        } catch { try? FileManager.default.removeItem(at: target); throw error }
    }
}

// AVFoundation asks for original M4A byte ranges, not a complete file.
// Delegate is retained by the asset; a serial queue owns its reader.
final class NWZResourceLoader: NSObject, AVAssetResourceLoaderDelegate {
    private static var association: UInt8 = 0
    private let file: URL
    private var reader: NWZ.Reader?
    private let queue = DispatchQueue(label: "fun.nightwell.nwz.reader", qos: .userInitiated)
    private init(_ file: URL) { self.file = file }
    static func compressed(_ url: URL) -> Bool { url.isFileURL && url.pathExtension == "nwz" }
    static func assetURL(_ url: URL) -> URL {
        guard compressed(url) else { return url }
        var parts = URLComponents()
        parts.scheme = "nightwell-nwz"; parts.host = "offline"
        parts.path = url.path + ".m4a"
        return parts.url ?? url
    }
    static func asset(_ url: URL, cookies: [HTTPCookie]) -> AVURLAsset {
        guard compressed(url) else { return AVURLAsset(url: url, options: [AVURLAssetHTTPCookiesKey: cookies]) }
        let asset = AVURLAsset(url: assetURL(url))
        let loader = NWZResourceLoader(url)
        asset.resourceLoader.setDelegate(loader, queue: loader.queue)
        objc_setAssociatedObject(asset, &association, loader, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
        return asset
    }
    func resourceLoader(_ resourceLoader: AVAssetResourceLoader,
                        shouldWaitForLoadingOfRequestedResource request: AVAssetResourceLoadingRequest) -> Bool {
        do {
            if reader == nil { reader = try NWZ.Reader(file) }
            guard let reader else { throw NWZ.invalid }
            if let info = request.contentInformationRequest {
                info.contentType = UTType.mpeg4Audio.identifier
                info.contentLength = Int64(reader.length)
                info.isByteRangeAccessSupported = true
            }
            if let data = request.dataRequest {
                let start = max(data.requestedOffset, data.currentOffset)
                guard start >= 0, start <= Int64(reader.length),
                      data.requestedOffset >= 0, data.requestedOffset <= Int64(reader.length),
                      data.requestedLength >= 0 else { throw NWZ.invalid }
                let end = data.requestsAllDataToEndOfResource ? reader.length :
                    Int(data.requestedOffset) + min(data.requestedLength, reader.length - Int(data.requestedOffset))
                var offset = Int(start)
                while offset < end {
                    if request.isCancelled { return true }
                    let n = min(NWZ.block, end - offset)
                    data.respond(with: try reader.range(offset, count: n)); offset += n
                }
            }
            request.finishLoading()
        } catch { if !request.isCancelled { request.finishLoading(with: error) } }
        return true
    }
}


// Progressive HTTPS with bounded, authenticated byte ranges. Unsupported
// servers (200 instead of 206, HLS, redirects outside the origin) fall back
// to the native HTTPS asset, never to an unbounded allocation.
private final class ProgressiveRangeTransfer: NSObject, URLSessionDataDelegate {
    private let origin: URL
    private let start: Int64
    private let end: Int64
    private let request: URLRequest
    private var completion: ((Result<(Data, Int64, String?), Error>) -> Void)?
    private var session: URLSession?
    private var body = Data()
    private var total: Int64 = 0
    private var expected: Int = 0
    private var validator: String?
    init(origin: URL, request: URLRequest, start: Int64, end: Int64,
         completion: @escaping (Result<(Data, Int64, String?), Error>) -> Void) {
        self.origin = origin; self.request = request; self.start = start; self.end = end
        self.completion = completion
    }
    func begin(on queue: OperationQueue) {
        let config = URLSessionConfiguration.ephemeral
        config.httpCookieStorage = nil; config.urlCache = nil; config.httpShouldSetCookies = false
        config.timeoutIntervalForRequest = 30; config.timeoutIntervalForResource = 60
        let session = URLSession(configuration: config, delegate: self, delegateQueue: queue)
        self.session = session
        session.dataTask(with: request).resume()
    }
    func cancel() { finish(.failure(URLError(.cancelled))) }
    private func finish(_ result: Result<(Data, Int64, String?), Error>) {
        guard let callback = completion else { return }
        completion = nil
        let old = session; session = nil
        old?.invalidateAndCancel()
        callback(result)
    }
    func urlSession(_ session: URLSession, task: URLSessionTask,
                    willPerformHTTPRedirection response: HTTPURLResponse,
                    newRequest request: URLRequest, completionHandler: @escaping (URLRequest?) -> Void) {
        guard let url = request.url, AudioStreamPrefetch.sameOrigin(origin, url) else {
            completionHandler(nil); return
        }
        var redirected = request
        for (name, value) in self.request.allHTTPHeaderFields ?? [:] {
            redirected.setValue(value, forHTTPHeaderField: name)
        }
        completionHandler(redirected)
    }
    func urlSession(_ session: URLSession, dataTask: URLSessionDataTask,
                    didReceive response: URLResponse, completionHandler: @escaping (URLSession.ResponseDisposition) -> Void) {
        guard let http = response as? HTTPURLResponse, http.statusCode == 206,
              let value = http.value(forHTTPHeaderField: "Content-Range"),
              value.lowercased().hasPrefix("bytes ") else {
            completionHandler(.cancel)
            finish(.failure(NSError(domain: "NightwellRangeHTTP", code: (response as? HTTPURLResponse)?.statusCode ?? 0)))
            return
        }
        let parts = value.dropFirst(6).split(separator: "/")
        let bounds = parts.first?.split(separator: "-") ?? []
        guard parts.count == 2, bounds.count == 2,
              let first = Int64(bounds[0]), let last = Int64(bounds[1]), let length = Int64(parts[1]),
              first == start, last >= first, last == min(end, length - 1),
              length > last, length <= Int64(OfflineStore.limit),
              last - first < Int64(ProgressiveHTTPSLoader.blockSize),
              (http.value(forHTTPHeaderField: "Content-Encoding") ?? "identity").lowercased() == "identity" else {
            completionHandler(.cancel); finish(.failure(URLError(.badServerResponse))); return
        }
        total = length; expected = Int(last - first + 1)
        validator = http.value(forHTTPHeaderField: "ETag") ?? http.value(forHTTPHeaderField: "Last-Modified")
        completionHandler(.allow)
    }
    func urlSession(_ session: URLSession, dataTask: URLSessionDataTask, didReceive data: Data) {
        guard completion != nil, expected > 0, data.count <= expected - body.count else {
            finish(.failure(URLError(.dataLengthExceedsMaximum))); return
        }
        body.append(data)
    }
    func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
        if let error { finish(.failure(error)); return }
        guard expected > 0, body.count == expected else {
            finish(.failure(URLError(.badServerResponse))); return
        }
        finish(.success((body, total, validator)))
    }
}

final class ProgressiveHTTPSLoader: NSObject, AVAssetResourceLoaderDelegate {
    static let blockSize = 128 * 1024
    private static let maximumBlocks = 32 // 4 MiB per asset, memory only
    private static var association: UInt8 = 0
    private let url: URL
    private let origin: URL
    private let headers: [String: String]
    private let queue = DispatchQueue(label: "fun.nightwell.progressive", qos: .userInitiated)
    private let callbacks = OperationQueue()
    private var pending: [AVAssetResourceLoadingRequest] = []
    private var blocks: [Int64: Data] = [:]
    private var order: [Int64] = []
    private var total: Int64?
    private var contentType: String?
    private var validator: String?
    private var transfer: ProgressiveRangeTransfer?
    private var failure: Error?
    private var warmCursor: Int64?
    private var warmEnd: Int64 = 0
    private var lastRead: Int64 = 0

    private init(url: URL, origin: URL, headers: [String: String]) {
        self.url = url; self.origin = origin; self.headers = headers
        super.init()
        callbacks.maxConcurrentOperationCount = 1
        callbacks.underlyingQueue = queue
    }
    static func assetURL(_ url: URL) -> URL {
        var parts = URLComponents(url: url, resolvingAgainstBaseURL: true)
        parts?.scheme = "nightwell-progressive"
        return parts?.url ?? url
    }
    static func asset(_ url: URL, origin: URL, headers: [String: String]) -> AVURLAsset {
        let asset = AVURLAsset(url: assetURL(url))
        let loader = ProgressiveHTTPSLoader(url: url, origin: origin, headers: headers)
        asset.resourceLoader.setDelegate(loader, queue: loader.queue)
        objc_setAssociatedObject(asset, &association, loader, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
        return asset
    }
    static func warm(_ asset: AVURLAsset, bytes: Int, fromPlayhead: Bool = false) {
        guard let loader = objc_getAssociatedObject(asset, &association) as? ProgressiveHTTPSLoader else { return }
        loader.queue.async { [weak loader] in
            guard let loader, loader.failure == nil else { return }
            let start = fromPlayhead ? loader.lastRead : 0
            let aligned = (start / Int64(blockSize)) * Int64(blockSize)
            loader.warmCursor = aligned
            loader.warmEnd = aligned + Int64(min(max(bytes, blockSize), 2 * 1024 * 1024))
            loader.pump()
        }
    }
    // A scheduled range is not cached audio. Read the loader's actual state.
    static func hasPrefix(_ asset: AVURLAsset, bytes: Int = 128 * 1024) async -> Bool {
        guard let loader = objc_getAssociatedObject(asset, &association) as? ProgressiveHTTPSLoader else { return false }
        return await withCheckedContinuation { continuation in
            loader.queue.async {
                let target = min(Int64(bytes), loader.total ?? Int64(bytes))
                var offset: Int64 = 0
                while offset < target, let block = loader.blocks[offset], !block.isEmpty {
                    offset += Int64(block.count)
                }
                continuation.resume(returning: loader.failure == nil && loader.contentType != nil && offset >= target && target > 0)
            }
        }
    }

    static func hasFailed(_ asset: AVURLAsset) async -> Bool {
        guard let loader = objc_getAssociatedObject(asset, &association) as? ProgressiveHTTPSLoader else { return true }
        return await withCheckedContinuation { continuation in
            loader.queue.async { continuation.resume(returning: loader.failure != nil) }
        }
    }

    static func stopWarm(_ asset: AVURLAsset?) {
        guard let asset, let loader = objc_getAssociatedObject(asset, &association) as? ProgressiveHTTPSLoader else { return }
        loader.queue.async { [weak loader] in loader?.warmCursor = nil }
    }
    func resourceLoader(_ resourceLoader: AVAssetResourceLoader,
                        shouldWaitForLoadingOfRequestedResource request: AVAssetResourceLoadingRequest) -> Bool {
        pending.append(request); pump(); return true
    }
    func resourceLoader(_ resourceLoader: AVAssetResourceLoader,
                        didCancel request: AVAssetResourceLoadingRequest) {
        pending.removeAll { $0 === request }
    }
    private func cache(_ data: Data, at offset: Int64) {
        blocks[offset] = data
        order.removeAll { $0 == offset }; order.append(offset)
        while order.count > Self.maximumBlocks { blocks.removeValue(forKey: order.removeFirst()) }
    }
    private func fail(_ error: Error) {
        failure = error; warmCursor = nil
        let waiting = pending; pending.removeAll()
        for request in waiting where !request.isCancelled { request.finishLoading(with: error) }
    }
    private func fetch(_ offset: Int64) {
        guard transfer == nil else { return }
        let end = offset + Int64(Self.blockSize) - 1
        var request = URLRequest(url: url, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 30)
        request.allHTTPHeaderFields = headers
        request.setValue("identity", forHTTPHeaderField: "Accept-Encoding")
        request.setValue("bytes=\(offset)-\(end)", forHTTPHeaderField: "Range")
        if let validator { request.setValue(validator, forHTTPHeaderField: "If-Range") }
        let work = ProgressiveRangeTransfer(origin: origin, request: request, start: offset, end: end) { [weak self] result in
            guard let self else { return }
            self.transfer = nil
            switch result {
            case let .success((data, length, validator)):
                if let total = self.total, total != length { self.fail(URLError(.badServerResponse)); return }
                if let old = self.validator, validator != old { self.fail(URLError(.badServerResponse)); return }
                if offset == 0 && self.contentType == nil {
                    guard let ext = AuraAudioContainer.fileExtension(Data(data.prefix(12))),
                          let type = UTType(filenameExtension: ext) else {
                        self.fail(URLError(.cannotDecodeContentData)); return
                    }
                    self.contentType = type.identifier
                }
                self.total = length; self.validator = validator
                self.cache(data, at: offset); self.pump()
            case let .failure(error): self.fail(error)
            }
        }
        transfer = work; work.begin(on: callbacks)
    }
    private func pump() {
        pending.removeAll { $0.isCancelled }
        if let failure { fail(failure); return }
        while let request = pending.first {
            guard let total, let contentType else { fetch(0); return }
            if let info = request.contentInformationRequest {
                info.contentType = contentType; info.contentLength = total
                info.isByteRangeAccessSupported = true
            }
            if let data = request.dataRequest {
                let start = max(data.requestedOffset, data.currentOffset)
                guard start >= 0, start <= total, data.requestedOffset >= 0,
                      data.requestedOffset <= total, data.requestedLength >= 0 else {
                    pending.removeFirst(); request.finishLoading(with: URLError(.badServerResponse)); continue
                }
                let end = data.requestsAllDataToEndOfResource ? total :
                    data.requestedOffset + min(Int64(data.requestedLength), total - data.requestedOffset)
                if start < end {
                    let block = (start / Int64(Self.blockSize)) * Int64(Self.blockSize)
                    guard let bytes = blocks[block] else { fetch(block); return }
                    let from = Int(start - block), count = min(bytes.count - from, Int(end - start))
                    guard count > 0 else { fail(URLError(.badServerResponse)); return }
                    lastRead = start + Int64(count)
                    order.removeAll { $0 == block }; order.append(block)
                    data.respond(with: bytes.subdata(in: from..<(from + count)))
                    // respond advances currentOffset; yield if the decoder
                    // cancels while processing a large all-data request.
                    if lastRead < end {
                        queue.async { [weak self] in self?.pump() }
                        return
                    }
                }
            }
            pending.removeFirst()
            if !request.isCancelled { request.finishLoading() }
        }
        guard transfer == nil else { return }
        while let cursor = warmCursor, cursor < warmEnd, cursor < (total ?? Int64.max) {
            if blocks[cursor] != nil { warmCursor = cursor + Int64(Self.blockSize); continue }
            fetch(cursor); return
        }
        warmCursor = nil
    }
}
