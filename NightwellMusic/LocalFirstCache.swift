import Foundation
import SQLite3

/// Bounded, account-scoped snapshots. SQLite serializes changes atomically.
/// The database contains no credentials or audio; it can be rebuilt from the API.
final class LocalFirstCache: @unchecked Sendable {
    static let shared = LocalFirstCache()
    // Preserve read/write ordering without holding the UI thread on SQLite.
    static let playlistIO = DispatchQueue(label: "fun.nightwell.playlist-cache", qos: .userInitiated)
    static let playlists = LocalFirstCache(file: FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)
        .first?.appendingPathComponent("NightwellLocalFirst", isDirectory: true).appendingPathComponent("playlists.sqlite"),
        maxPayload: 16_000_000, maxEntries: 64, maxTotal: 128_000_000)
    private let file: URL?
    private let maxPayload: Int
    private let maxEntries: Int
    private let maxTotal: Int
    private let lock = NSLock()
    private let transient = unsafeBitCast(-1, to: sqlite3_destructor_type.self)
    init(file: URL? = nil, maxPayload: Int = 4_000_000, maxEntries: Int = 16, maxTotal: Int = 64_000_000) {
        self.maxPayload = maxPayload; self.maxEntries = maxEntries; self.maxTotal = maxTotal
        if let file { self.file = file }
        else {
            self.file = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)
                .first?.appendingPathComponent("NightwellLocalFirst", isDirectory: true)
                .appendingPathComponent("library.sqlite")
        }
    }
    private func withDatabase<T>(_ body: (OpaquePointer) -> T?) -> T? {
        lock.lock(); defer { lock.unlock() }
        guard let file else { return nil }
        do {
            let folder = file.deletingLastPathComponent()
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            var noBackup = folder
            var values = URLResourceValues()
            values.isExcludedFromBackup = true
            try? noBackup.setResourceValues(values)
        } catch { return nil }
        var database: OpaquePointer?
        let status = sqlite3_open_v2(file.path, &database, SQLITE_OPEN_READWRITE | SQLITE_OPEN_CREATE | SQLITE_OPEN_FULLMUTEX, nil)
        guard status == SQLITE_OK, let database else {
            if let database { sqlite3_close(database) }
            return nil
        }
        defer { sqlite3_close(database) }
        sqlite3_busy_timeout(database, 1500)
        guard sqlite3_exec(database, "CREATE TABLE IF NOT EXISTS snapshot (key TEXT PRIMARY KEY NOT NULL, payload BLOB NOT NULL, updated REAL NOT NULL)", nil, nil, nil) == SQLITE_OK else { return nil }
        return body(database)
    }
    func read(_ key: String) -> Data? {
        withDatabase { db in
            var statement: OpaquePointer?
            guard sqlite3_prepare_v2(db, "SELECT payload FROM snapshot WHERE key = ?", -1, &statement, nil) == SQLITE_OK,
                  let statement else { return nil }
            defer { sqlite3_finalize(statement) }
            guard sqlite3_bind_text(statement, 1, key, -1, transient) == SQLITE_OK,
                  sqlite3_step(statement) == SQLITE_ROW else { return nil }
            let length = Int(sqlite3_column_bytes(statement, 0))
            guard length > 0, length <= maxPayload, let bytes = sqlite3_column_blob(statement, 0) else { return nil }
            return Data(bytes: bytes, count: length)
        }
    }
    @discardableResult
    func write(_ data: Data, key: String) -> Bool {
        guard !data.isEmpty, data.count <= maxPayload else { return false }
        return withDatabase { db -> Bool? in
            var statement: OpaquePointer?
            guard sqlite3_prepare_v2(db, "INSERT OR REPLACE INTO snapshot(key,payload,updated) VALUES(?,?,?)", -1, &statement, nil) == SQLITE_OK,
                  let statement else { return false }
            defer { sqlite3_finalize(statement) }
            guard sqlite3_bind_text(statement, 1, key, -1, transient) == SQLITE_OK,
                  data.withUnsafeBytes({ sqlite3_bind_blob(statement, 2, $0.baseAddress, Int32($0.count), transient) }) == SQLITE_OK,
                  sqlite3_bind_double(statement, 3, Date().timeIntervalSince1970) == SQLITE_OK,
                  sqlite3_step(statement) == SQLITE_DONE else { return false }
            _ = sqlite3_exec(db, "DELETE FROM snapshot WHERE key NOT IN (SELECT key FROM snapshot ORDER BY updated DESC LIMIT \(maxEntries))", nil, nil, nil)
            _ = sqlite3_exec(db, "DELETE FROM snapshot WHERE key IN (SELECT key FROM (SELECT key,SUM(length(payload)) OVER (ORDER BY updated DESC,key) AS running_total FROM snapshot) WHERE running_total > \(maxTotal))", nil, nil, nil)
            return true
        } ?? false
    }
    func remove(_ key: String) {
        _ = withDatabase { db -> Bool? in
            var statement: OpaquePointer?
            guard sqlite3_prepare_v2(db, "DELETE FROM snapshot WHERE key = ?", -1, &statement, nil) == SQLITE_OK,
                  let statement else { return false }
            defer { sqlite3_finalize(statement) }
            return sqlite3_bind_text(statement, 1, key, -1, transient) == SQLITE_OK && sqlite3_step(statement) == SQLITE_DONE
        }
    }
}
