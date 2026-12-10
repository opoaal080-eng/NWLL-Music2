import Foundation

@main struct DeviceTransferMatcherTests {
    static func main() throws {
        let input = #"[{"title":"Звезда","artist":"Кино","duration":180},{"title":"Неведомая","artist":"Кино"},{"title":"Song","artist":"Artist","duration":180}]"#
        let catalog = #"[{"id":"one","title":"Кино - Звезда (Official Audio)","artist":"Uploader","duration":180},{"id":"two","title":"Song remix","artist":"Artist","duration":180},{"id":"three","title":"Song","artist":"Artist","duration":40}]"#
        let items = try DeviceTransferMatcher.match(prepared: input, catalogJSON: Data(catalog.utf8), mode: "wide")
        precondition(items.count == 3)
        precondition(items[0]["track_id"] as? String == "one")
        precondition(items[1]["track_id"] is NSNull)
        precondition(items[2]["track_id"] is NSNull)
        precondition(items[1]["reason"] as? String != nil)
        let screenshot = #"[{"title":"Офишлбывший.mp3","artist":"А4","duration":178}]"#
        let uploads = #"[{"id":"a","title":"A4–офишлбывший","artist":"Borea wd","duration":179},{"id":"b","title":"А4-Офишлбывший.mp3","artist":"Mari Grishina","duration":179},{"id":"speed","title":"A4–Офишлбывший speed up.mp3","artist":"Uploader","duration":179}]"#
        for mode in ["safe","balanced","wide"] {
            let result = try DeviceTransferMatcher.match(prepared:screenshot,catalogJSON:Data(uploads.utf8),mode:mode)
            precondition(result[0]["track_id"] as? String == "a", "Compact dash, extensions, version guards: \(result)")
        }
        let brackets = #"[{"id":"one","title":"Офишлбывший (А4).mp3","artist":"Uploader","duration":179},{"id":"cover","title":"Офишлбывший (А4) (Cover)","artist":"Uploader","duration":179}]"#
        for mode in ["safe","balanced","wide"] {
            let result = try DeviceTransferMatcher.match(prepared:screenshot,catalogJSON:Data(brackets.utf8),mode:mode)
            precondition(result[0]["track_id"] as? String == "one", "Bracketed artist: \(result)")
        }
        print("Device matching: composite performers, missing tracks, version/duration guards passed")
    }
}
