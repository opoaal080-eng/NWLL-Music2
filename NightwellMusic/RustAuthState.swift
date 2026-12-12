#if NW_RUST_CORE
import Foundation
import NightwellCore

/// Owned by MusicAPI's actor. Secrets are never logged or written by Rust;
/// durable credentials continue to use the existing protected Keychain vault.
final class RustAuthState {
    let handle = nw_auth_new()!
    deinit { nw_auth_free(handle) }
    func string(_ field: UInt32) -> String {
        guard let value = nw_auth_string(handle, field) else { return "" }
        return String(cString: value)
    }
    func set(_ field: UInt32, _ value: String) {
        value.withCString { nw_auth_set(handle, field, $0) }
    }
}
#endif
