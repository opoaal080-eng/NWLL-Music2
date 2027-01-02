import Foundation

@main
struct SignatureReminderTests {
    static func main() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        let widget = root.appendingPathComponent("PlugIns/NightwellWidgets.appex")
        try FileManager.default.createDirectory(at: widget, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: root) }
        precondition(SigningProfile.deadline(in: root) == nil)
        precondition(SigningProfile.expiry(Data("<?xml broken".utf8)) == nil)
        let end = Date(timeIntervalSince1970: 2_000_000_000)
        for (dir, date) in [(root, end.addingTimeInterval(600)), (widget, end)] {
            let plist = try PropertyListSerialization.data(fromPropertyList: ["ExpirationDate": date],
                                                            format: .xml, options: 0)
            try (Data([0x30, 0x82]) + plist + Data([0xff])).write(to: dir.appendingPathComponent("embedded.mobileprovision"))
        }
        precondition(SigningProfile.deadline(in: root) == end)
        let day = end.addingTimeInterval(-86400)
        let urgent = end.addingTimeInterval(-7200)
        let first = SigningProfile.next(deadline: end, now: day.addingTimeInterval(-1), last: nil)!
        precondition(first.date == day)
        let second = SigningProfile.next(deadline: end, now: day, last: first.id)!
        precondition(second.date == urgent)
        precondition(SigningProfile.next(deadline: end, now: urgent, last: nil)?.id == second.id)
        precondition(SigningProfile.next(deadline: end, now: urgent, last: second.id) == nil)
        precondition(SigningProfile.next(deadline: end, now: end, last: nil) == nil)
        precondition(SigningProfile.next(deadline: end.addingTimeInterval(604800), now: end, last: second.id) != nil)
    }
}
