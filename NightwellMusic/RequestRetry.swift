import Foundation
#if NW_RUST_CORE
import NightwellCore
#endif

enum RequestRetry {
    struct HTTPFailure: LocalizedError {
        let status: Int
        let message: String
        let code: String?
        init(status: Int, message: String, code: String? = nil) {
            self.status = status; self.message = message; self.code = code
        }
        var deviceLimit: Bool { status == 409 && code == "device_limit" }
        var errorDescription: String? { message }
    }

    static func transient(_ error: Error) -> Bool {
        #if NW_RUST_CORE
        if let response = error as? HTTPFailure { return nw_http_transient(Int64(response.status)) }
        guard let network = error as? URLError else { return false }
        return nw_network_transient(Int64(network.code.rawValue), false)
        #else
        if let response = error as? HTTPFailure {
            return [408, 500, 502, 503, 504].contains(response.status)
        }
        guard let network = error as? URLError else { return false }
        return [.timedOut, .networkConnectionLost, .cannotConnectToHost,
                .cannotFindHost, .dnsLookupFailed].contains(network.code)
        #endif

    }

    // Retry reads only: a payment, login or other mutation may already have succeeded.
    // Bound recovery attempts to avoid keeping the loading indicator up indefinitely.
    static func run<T>(readOnly: Bool,
                       pause: () async throws -> Void = { try await Task.sleep(nanoseconds: 500_000_000) },
                       operation: () async throws -> T) async throws -> T {
        for attempt in 0..<3 {
            try Task.checkCancellation()
            do {
                let result = try await operation()
                try Task.checkCancellation()
                return result
            } catch {
                try Task.checkCancellation()
                #if NW_RUST_CORE
                guard nw_should_retry(readOnly, Int64(attempt), transient(error)) else { throw error }
                #else
                guard readOnly, attempt < 2, transient(error) else { throw error }
        
        #endif
                try await pause()
            }
        }
        throw CancellationError() // Unreachable: the final attempt returns or throws.
    }
}
