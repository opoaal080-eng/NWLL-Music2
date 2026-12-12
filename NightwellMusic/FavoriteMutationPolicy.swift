import Foundation

// A confirmed replacement occupies the original entry's slot. The server
// still owns membership; the device stores only a presentation order.
enum ReplacementCollectionOrder {
    static func replacing(_ original: String, with replacement: String, in ids: [String]) -> [String] {
        #if NW_RUST_CORE
        return RustCollectionLogic.edit(0, ids, original: original, replacement: replacement)
        #else
        guard original != replacement, ids.contains(original) else { return ids }
        var seen = Set<String>()
        return ids.compactMap { id -> String? in
            if id == replacement { return nil }
            let value = id == original ? replacement : id
            return seen.insert(value).inserted ? value : nil
        }
        #endif

    }

    static func merge(canonical: [String], preferred: [String], newAtFront: Bool) -> [String] {
        #if NW_RUST_CORE
        return RustCollectionLogic.edit(1, canonical, preferred, front: newAtFront)
        #else
        guard !preferred.isEmpty else { return canonical }
        let membership = Set(canonical)
        var seen = Set<String>()
        let retained = preferred.filter { membership.contains($0) && seen.insert($0).inserted }
        let added = canonical.filter { seen.insert($0).inserted }
        return newAtFront ? added + retained : retained + added
        #endif

    }
}

enum FavoriteMutationPolicy {
    static func membership(server: [String], pending: [String: Bool]) -> Set<String> {
        #if NW_RUST_CORE
        return Set(RustCollectionLogic.edit(2, server,
            pending.filter { $0.value }.map { $0.key },
            pending.filter { !$0.value }.map { $0.key }))
        #else
        var result = Set(server)
        for (id, desired) in pending {
            if desired { result.insert(id) } else { result.remove(id) }
        }
        return result
        #endif

    }

    static func order(server: [String], membership: Set<String>, local: [String]) -> [String] {
        #if NW_RUST_CORE
        return RustCollectionLogic.edit(3, server, Array(membership), local)
        #else
        let serverSet = Set(server)
        var seen = Set<String>()
        let localOnly = local.filter { membership.contains($0) && !serverSet.contains($0) && seen.insert($0).inserted }
        let canonical = server.filter { membership.contains($0) && seen.insert($0).inserted }
        return localOnly + canonical + membership.subtracting(seen).sorted()
        #endif

    }
}
