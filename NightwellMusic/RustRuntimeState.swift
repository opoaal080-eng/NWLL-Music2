#if NW_RUST_CORE
import Foundation
import NightwellCore

/// NativePlayer owns this state on its existing serialized execution context.
/// The pointer never escapes to UI views or asynchronous tasks.
final class RustPlaybackState {
    let handle: UnsafeMutableRawPointer
    init(savedShuffle: Int) { handle = nw_player_state_new(Int64(savedShuffle))! }
    deinit { nw_player_state_free(handle) }
    func integer(_ field: UInt32) -> Int { Int(nw_player_state_get(handle, field)) }
    func set(_ field: UInt32, _ value: Int) { nw_player_state_set(handle, field, Int64(value)) }
    func flag(_ field: UInt32) -> Bool { integer(field) != 0 }
    func setFlag(_ field: UInt32, _ value: Bool) { set(field, value ? 1 : 0) }
}

/// MusicStore remains the MainActor adapter for server requests and publication.
final class RustLiveState {
    let handle: UnsafeMutableRawPointer
    init() { handle = nw_live_new(Date.distantPast.timeIntervalSince1970)! }
    deinit { nw_live_free(handle) }
}
#endif
