import Foundation

enum SigningProfile {
    // Read only the expiration date from the embedded plist. Never transmit
    // the profile or infer a new seven-day term from the install date.
    static func expiry(_ data: Data) -> Date? {
        guard let start = data.range(of: Data("<?xml".utf8))?.lowerBound,
              let end = data.range(of: Data("</plist>".utf8), in: start..<data.endIndex)?.upperBound,
              let plist = try? PropertyListSerialization.propertyList(
                from: data[start..<end], options: [], format: nil) as? [String: Any]
        else { return nil }
        return plist["ExpirationDate"] as? Date
    }

    static func deadline(in bundle: URL) -> Date? {
        ["embedded.mobileprovision", "PlugIns/NightwellWidgets.appex/embedded.mobileprovision"]
            .compactMap { path -> Date? in
                guard let data = try? Data(contentsOf: bundle.appendingPathComponent(path)) else { return nil }
                return expiry(data)
            }.min()
    }

    // Returning after both thresholds should produce only the urgent alert.
    static func next(deadline: Date, now: Date, last: String?) -> (date: Date, id: String)? {
        guard now < deadline else { return nil }
        let key = String(Int(deadline.timeIntervalSince1970))
        guard last != key + "-2" else { return nil }
        let urgent = deadline.addingTimeInterval(-2 * 3600)
        if now >= urgent || last == key + "-24" { return (urgent, key + "-2") }
        return (deadline.addingTimeInterval(-24 * 3600), key + "-24")
    }
}

#if canImport(UIKit)
import UIKit

private let signatureEnd = SigningProfile.deadline(in: Bundle.main.bundleURL)

@_cdecl("nw_signature_expiry")
public func signatureExpiry() -> Double { signatureEnd?.timeIntervalSince1970 ?? 0 }

@MainActor
private enum SignatureReminder {
    static var timer: Timer?
    static let key = "nw.signature.lastReminder"

    static func check(_ window: UIWindow, _ url: URL) {
        timer?.invalidate()
        timer = nil
        let now = Date()
        guard window.windowScene?.activationState == .foregroundActive,
              let deadline = signatureEnd,
              let next = SigningProfile.next(deadline: deadline, now: now,
                                             last: UserDefaults.standard.string(forKey: key)) else { return }

        func retry(_ seconds: TimeInterval) {
            timer = Timer.scheduledTimer(withTimeInterval: seconds, repeats: false) { [weak window] _ in
                Task { @MainActor in
                    if let window { check(window, url) }
                }
            }
        }
        if next.date > now { retry(next.date.timeIntervalSince(now)); return }
        guard let root = window.rootViewController, root.viewIfLoaded?.window === window,
              root.presentedViewController == nil, !root.isBeingDismissed else {
            retry(30)
            return
        }
        let formatter = DateFormatter()
        formatter.locale = Locale(identifier: "ru_RU")
        formatter.dateFormat = "d MMMM 'в' HH:mm"
        let end = formatter.string(from: deadline)
        let alert = UIAlertController(title: "Скоро истечёт подпись",
            message: "Подпись Nightwell Music действует до \(end). Чтобы приложение продолжало открываться, повтори установку на сайте Nightwell. Если появится выбор, нажми «Обновить через Apple ID».",
            preferredStyle: .alert)
        alert.addAction(UIAlertAction(title: "Позже", style: .cancel))
        alert.addAction(UIAlertAction(title: "Продлить подпись", style: .default) { _ in
            UIApplication.shared.open(url)
        })
        root.present(alert, animated: true) {
            UserDefaults.standard.set(next.id, forKey: key)
            if let later = SigningProfile.next(deadline: deadline, now: Date(), last: next.id) {
                retry(max(1, later.date.timeIntervalSinceNow))
            }
        }
    }
}

// Called by sceneDidBecomeActive on the main thread. Wait until UIKit finishes activation.
@MainActor
@_cdecl("nw_signature_active")
public func signatureActive(_ raw: UnsafeRawPointer, _ link: UnsafePointer<CChar>) {
    let window = Unmanaged<UIWindow>.fromOpaque(raw).takeUnretainedValue()
    guard let url = URL(string: String(cString: link)) else { return }
    DispatchQueue.main.async { [weak window] in
        if let window { SignatureReminder.check(window, url) }
    }
}
#endif
