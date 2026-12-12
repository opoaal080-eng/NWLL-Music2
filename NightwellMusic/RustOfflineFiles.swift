#if NW_RUST_CORE
import Foundation
import NightwellCore

enum RustOfflineFiles {
    static func scan(_ root: URL, allAccounts: Bool) -> [URL] {
        var count = 0
        guard let list = root.path.withCString({ nw_offline_scan($0, allAccounts, &count) }) else { return [] }
        defer { nw_offline_scan_free(list) }
        return (0..<count).compactMap { index in
            guard let path = nw_offline_scan_path(list, index) else { return nil }
            return URL(fileURLWithPath: String(cString: path))
        }
    }
    static func metadata(_ file: URL) -> Data? {
        var count = 0
        guard let bytes = file.path.withCString({ nw_offline_metadata($0, &count) }) else { return nil }
        defer { nw_offline_metadata_free(bytes, count) }
        return Data(bytes: bytes, count: count)
    }
    static func copy(_ source: URL, to staging: URL, expected: Int) -> Bool {
        source.path.withCString { src in staging.path.withCString { dst in
            nw_offline_copy(src, dst, Int64(expected))
        } }
    }
    static func stage(_ source: URL, to staging: URL, expected: Int, consumeSource: Bool) -> Bool {
        source.path.withCString { src in staging.path.withCString { dst in
            nw_offline_stage(src, dst, Int64(expected), consumeSource)
        } }
    }
    static func remove(_ dir: URL, id: String) -> Bool {
        dir.path.withCString { path in id.withCString { nw_offline_remove(path, $0) } }
    }
}
#endif
