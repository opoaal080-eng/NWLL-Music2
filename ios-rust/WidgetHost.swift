import Foundation
import WidgetKit
import ActivityKit
import UIKit

private let snapshots = DispatchQueue(label: "fun.nightwell.music.widgets", qos: .utility)

// Copy the Rust strings before returning. Serialize cover changes with snapshots.
@_cdecl("nw_widget_snapshot")
public func widgetSnapshot(_ id: UnsafePointer<CChar>, _ title: UnsafePointer<CChar>,
                           _ artist: UnsafePointer<CChar>, _ path: UnsafePointer<CChar>,
                           _ playing: Int32, _ vice: Int32) {
    let track = String(cString: id), name = String(cString: title)
    let by = String(cString: artist), file = String(cString: path)
    snapshots.async {
        guard let group = NWWidgetStorage.sharedGroup else { return }
        let defaults = UserDefaults(suiteName: group)
        let theme = vice == 1 ? "vice" : "standard"
        let changed = defaults?.string(forKey: "nw-widget-theme") != theme
        defaults?.set(theme, forKey: "nw-widget-theme")
        var coverID: String?
        if !track.isEmpty, let image = UIImage(contentsOfFile: file),
           let thumb = image.preparingThumbnail(of: CGSize(width: 440, height: 440)),
           let data = thumb.jpegData(compressionQuality: 0.82), NWWidgetStorage.saveCover(data) {
            coverID = track
        }
        let snapshot = NWWidgetState(trackID: track, title: name, artist: by,
                                     playing: playing != 0, coverID: coverID, updated: Date())
        if NWWidgetStorage.write(snapshot) {
            if changed { NWWidgetConfiguration.reload() }
            else { NWWidgetConfiguration.reloadNowPlaying() }
        }
    }
}

@_cdecl("nw_widget_reload")
public func widgetReload() { NWWidgetConfiguration.reload() }

private typealias Download = Activity<NWDownloadActivityAttributes>
private var previous: Task<Void, Never>?

// Invoked by the main run loop. Keep the final update behind the last active one.
@_cdecl("nw_widget_download")
public func widgetDownload(_ total: Int32, _ saved: Int32, _ failed: Int32) {
    let earlier = previous
    previous = Task { @MainActor in
        await earlier?.value
        let active = total > saved + failed
        let state = NWDownloadActivityAttributes.ContentState(active: active, total: Int(total),
            saved: Int(saved), failed: Int(failed), pendingFraction: 0)
        let content = ActivityContent(state: state, staleDate: Date().addingTimeInterval(180))
        if !active {
            for item in Download.activities {
                await item.end(content, dismissalPolicy: total == 0 ? .immediate : .after(Date().addingTimeInterval(8)))
            }
        } else if let item = Download.activities.first {
            await item.update(content)
        } else if ActivityAuthorizationInfo().areActivitiesEnabled {
            _ = try? Download.request(attributes: NWDownloadActivityAttributes(), content: content, pushType: nil)
        }
    }
}
