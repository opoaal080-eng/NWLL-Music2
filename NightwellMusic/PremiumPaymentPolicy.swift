import Foundation
#if NW_RUST_CORE
import NightwellCore
#endif

// Browser redirects cannot grant access. Close checkout only when this account
// has a new, unexpired entitlement confirmed by the authenticated server API.
enum PremiumPaymentPolicy {
    static func shouldClose(expectedAccount: String, currentAccount: String?, premium: Bool,
                            expiry: Double?, previousExpiry: Double, now: Double) -> Bool {
        #if NW_RUST_CORE
        guard let expiry else { return false }
        return nw_payment_confirmed(!expectedAccount.isEmpty && currentAccount == expectedAccount,
            premium, expiry, previousExpiry, now)
        #else
        guard !expectedAccount.isEmpty, currentAccount == expectedAccount, premium,
              let expiry, expiry.isFinite, previousExpiry.isFinite, now.isFinite else { return false }
        return expiry > now && expiry > previousExpiry
        #endif
    }
}
