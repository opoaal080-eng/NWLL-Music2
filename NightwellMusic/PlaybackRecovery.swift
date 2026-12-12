import Foundation
#if NW_RUST_CORE
import NightwellCore
#endif

// Owned by the main queue, like NativePlayer. A token also invalidates callbacks
// that have already been submitted to the queue when playback is cancelled.
final class PlaybackRecovery {
    private let delays: [TimeInterval]
    private let enqueue: (TimeInterval, @escaping () -> Void) -> Void
    #if NW_RUST_CORE
    private let core = nw_recovery_new()!
    deinit { nw_recovery_free(core) }
    var attempts: Int { nw_recovery_attempts(core) }
    var pending: Bool { nw_recovery_pending(core) }
    #else
    private var token = UUID()
    private(set) var attempts = 0
    private(set) var pending = false
    #endif

    init(delays: [TimeInterval] = [1, 2, 4],
         enqueue: @escaping (TimeInterval, @escaping () -> Void) -> Void = { delay, action in
             DispatchQueue.main.asyncAfter(deadline: .now() + delay, execute: action)
         }) {
        self.delays = delays; self.enqueue = enqueue
    }

    @discardableResult func schedule(_ action: @escaping () -> Void) -> Bool {
        #if NW_RUST_CORE
        var ticket: UInt64 = 0
        var offset = 0
        let decision = nw_recovery_schedule(core, delays.count, &ticket, &offset)
        if decision == 1 { return true }
        guard decision == 2, delays.indices.contains(offset) else { return false }
        enqueue(delays[offset]) { [weak self] in
            guard let self, nw_recovery_fire(self.core, ticket) else { return }
            action()
        }
        return true
        #else
        if pending { return true }
        guard attempts < delays.count else { return false }
        let delay = delays[attempts]
        attempts += 1; pending = true
        let expected = token
        enqueue(delay) { [weak self] in
            guard let self, self.token == expected, self.pending else { return }
            self.pending = false; action()
        }
        return true
        #endif
    }

    func cancel(resetBudget: Bool = false) {
        #if NW_RUST_CORE
        nw_recovery_cancel(core, resetBudget)
        #else
        token = UUID(); pending = false
        if resetBudget { attempts = 0 }
        #endif
    }

    static func isTransient(_ error: Error?) -> Bool {
        guard let error else { return false }
        var next: NSError? = error as NSError
        for _ in 0..<8 {
            guard let value = next else { break }
            #if NW_RUST_CORE
            if value.domain == NSURLErrorDomain && nw_network_transient(Int64(value.code), true) { return true }
            #else
            if value.domain == NSURLErrorDomain &&
                [NSURLErrorTimedOut, NSURLErrorCannotFindHost,
                 NSURLErrorCannotConnectToHost, NSURLErrorNetworkConnectionLost,
                 NSURLErrorDNSLookupFailed, NSURLErrorNotConnectedToInternet,
                 NSURLErrorInternationalRoamingOff, NSURLErrorDataNotAllowed].contains(value.code) {
                return true
            }
    
        #endif
            // AVFoundation may wrap a transient network failure in another
            // NSError. Continue looking even if an outer URL error is not retryable.
            next = value.userInfo[NSUnderlyingErrorKey] as? NSError
        }
        return false
    }
}
