import Foundation
#if NW_RUST_CORE
import NightwellCore
#endif

/// Access is serialized by BackgroundDownloads' recursive state lock.
/// Only platform task objects and their delegate callbacks stay in Swift.
final class DownloadTaskRegistry {
    #if NW_RUST_CORE
    private let handle = nw_download_registry_new()!
    deinit { nw_download_registry_free(handle) }
    var count: Int { nw_download_registry_count(handle) }
    var isEmpty: Bool { count == 0 }
    var keys: [String] { Array(snapshot().keys) }
    subscript(key: String) -> Int? {
        get {
            let value = key.withCString { nw_download_registry_get(handle, $0) }
            return value < 0 ? nil : Int(value)
        }
        set {
            key.withCString { nw_download_registry_set(handle, $0, Int64(newValue ?? -1)) }
        }
    }
    func removeValue(forKey key: String) { self[key] = nil }
    func retire(_ task: Int) { nw_download_registry_retire(handle, Int64(task)) }
    func isRetired(_ task: Int) -> Bool { nw_download_registry_retired(handle, Int64(task)) }
    func owns(_ key: String, task: Int, jobExists: Bool) -> Bool {
        key.withCString { nw_download_registry_owns(handle, $0, Int64(task), jobExists) }
    }
    func snapshot() -> [String: Int] {
        var result: [String: Int] = [:]
        for index in 0..<count {
            guard let raw = nw_download_registry_key(handle, index) else { continue }
            let key = String(cString: raw)
            result[key] = self[key]
        }
        return result
    }
    #else
    private var active: [String: Int] = [:]
    private var retired = Set<Int>()
    var count: Int { active.count }
    var isEmpty: Bool { active.isEmpty }
    var keys: [String] { Array(active.keys) }
    subscript(key: String) -> Int? {
        get { active[key] }
        set { active[key] = newValue }
    }
    func removeValue(forKey key: String) { active.removeValue(forKey: key) }
    func retire(_ task: Int) { retired.insert(task) }
    func isRetired(_ task: Int) -> Bool { retired.contains(task) }
    func owns(_ key: String, task: Int, jobExists: Bool) -> Bool {
        guard !retired.contains(task) else { return false }
        if let current = active[key] { return current == task }
        guard jobExists else { return false }
        active[key] = task
        return true
    }
    func snapshot() -> [String: Int] { active }
    #endif
}
