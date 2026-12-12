#if NW_RUST_CORE
import NightwellCore
#endif

// Manual requests sit ahead of the remaining source playlist. These edits
// never replace the current entry or reorder the unrequested source tracks.
enum PlaybackQueueInsertion {
    struct Edit<Element> {
        let tracks: [Element]
        let index: Int
        let queuedIDs: Set<String>
    }

    static func inserting<Element>(
        _ track: Element, into tracks: [Element], currentIndex: Int,
        queuedIDs: Set<String>, next: Bool = false, limit: Int = 1000,
        id: (Element) -> String
    ) -> Edit<Element>? {
        #if NW_RUST_CORE
        guard tracks.indices.contains(currentIndex), limit >= 0, !id(track).isEmpty else { return nil }
        var map = RustLogicTokens()
        let rows = tracks.enumerated().map { entry in
            NWQueueRow(id: map.token(id(entry.element)), manual: queuedIDs.contains(id(entry.element)) ? 1 : 0, offset: entry.offset)
        }
        let requested = map.token(id(track))
        var out = [NWQueueRow](repeating: NWQueueRow(id: 0, manual: 0, offset: 0), count: rows.count + 1)
        var index = currentIndex
        let count = rows.withUnsafeBufferPointer { input in
            out.withUnsafeMutableBufferPointer { result in
                nw_queue_insert(input.baseAddress, input.count, currentIndex, requested, next, limit,
                    result.baseAddress, result.count, &index)
            }
        }
        guard count > 0, count <= out.count else { return nil }
        let entries = out.prefix(count)
        let result = entries.map { $0.offset == tracks.count ? track : tracks[$0.offset] }
        let manual = Set(entries.dropFirst(index + 1).filter { $0.manual != 0 }.compactMap { map.name($0.id) })
        return Edit(tracks: result, index: index, queuedIDs: manual)
        #else
        guard tracks.indices.contains(currentIndex) else { return nil }
        let requestedID = id(track)
        guard !requestedID.isEmpty, id(tracks[currentIndex]) != requestedID else { return nil }
        let alreadyPresent = tracks.contains { id($0) == requestedID }
        guard alreadyPresent || tracks.count < limit else { return nil }

        // Move an existing occurrence rather than creating duplicate IDs: queue
        // selection, metadata and restoration identify entries by track ID.
        let removedBeforeCurrent = tracks.prefix(currentIndex).filter { id($0) == requestedID }.count
        let remaining = tracks.filter { id($0) != requestedID }
        let index = currentIndex - removedBeforeCurrent
        let historyAndCurrent = Array(remaining.prefix(index + 1))
        let future = remaining.dropFirst(index + 1)
        var manual = future.filter { queuedIDs.contains(id($0)) }
        let source = future.filter { !queuedIDs.contains(id($0)) }
        if next { manual.insert(track, at: 0) }
        else { manual.append(track) }
        return Edit(tracks: historyAndCurrent + manual + source, index: index,
                    queuedIDs: Set(manual.map(id)))
        #endif

    }

    static func removing<Element>(ids: Set<String>, from tracks: [Element],
        currentIndex: Int, queuedIDs: Set<String>, id: (Element) -> String
    ) -> Edit<Element>? {
        #if NW_RUST_CORE
        guard tracks.indices.contains(currentIndex), !ids.isEmpty else { return nil }
        var map = RustLogicTokens()
        let rows = tracks.enumerated().map { entry in
            NWQueueRow(id: map.token(id(entry.element)), manual: queuedIDs.contains(id(entry.element)) ? 1 : 0, offset: entry.offset)
        }
        let removed = map.tokens(Array(ids))
        var out = [NWQueueRow](repeating: NWQueueRow(id: 0, manual: 0, offset: 0), count: rows.count)
        let count = rows.withUnsafeBufferPointer { input in
            removed.withUnsafeBufferPointer { removal in
                out.withUnsafeMutableBufferPointer { result in
                    nw_queue_remove(input.baseAddress, input.count, currentIndex, removal.baseAddress,
                        removal.count, result.baseAddress, result.count)
                }
            }
        }
        guard count > 0, count <= out.count else { return nil }
        let entries = out.prefix(count)
        return Edit(tracks: entries.map { tracks[$0.offset] }, index: currentIndex,
                    queuedIDs: Set(entries.dropFirst(currentIndex + 1).filter { $0.manual != 0 }.compactMap { map.name($0.id) }))
        #else
        guard tracks.indices.contains(currentIndex), !ids.isEmpty else { return nil }
        let prefix = Array(tracks.prefix(currentIndex + 1))
        let future = tracks.dropFirst(currentIndex + 1).filter { !ids.contains(id($0)) }
        guard prefix.count + future.count != tracks.count else { return nil }
        return Edit(tracks: prefix + future, index: currentIndex,
                    queuedIDs: queuedIDs.intersection(Set(future.map(id))))
        #endif

    }

    // Manual requests remain first even when the source playlist is shuffled.
    static func nextQueuedIndex<Element>(
        in tracks: [Element], after index: Int, queuedIDs: Set<String>,
        id: (Element) -> String
    ) -> Int? {
        #if NW_RUST_CORE
        guard tracks.indices.contains(index) else { return nil }
        let rows = tracks.enumerated().map { entry in
            NWQueueRow(id: 0, manual: queuedIDs.contains(id(entry.element)) ? 1 : 0, offset: entry.offset)
        }
        let offset = rows.withUnsafeBufferPointer { nw_queue_next_manual($0.baseAddress, $0.count, index) }
        return tracks.indices.contains(offset) ? offset : nil
        #else
        guard tracks.indices.contains(index) else { return nil }
        return tracks.indices.first { $0 > index && queuedIDs.contains(id(tracks[$0])) }
        #endif

    }
}
