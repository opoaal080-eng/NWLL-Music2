import SwiftUI
import Foundation

struct StudioBackdrop: View {
    var body: some View {
        ZStack {
            Color(red: 0.027, green: 0.027, blue: 0.037)
            RadialGradient(colors: [Color(red: 0.33, green: 0.18, blue: 0.57).opacity(0.28), .clear], center: .topTrailing, startRadius: 0, endRadius: 340)
        }
    }
}
enum ModelStorage {
    static func bytes(at url: URL) -> Int64 {
        let keys: [URLResourceKey] = [.isRegularFileKey, .fileSizeKey]
        guard let items = FileManager.default.enumerator(at: url, includingPropertiesForKeys: keys, options: [.skipsHiddenFiles]) else { return 0 }
        var result: Int64 = 0
        for case let file as URL in items {
            if let v = try? file.resourceValues(forKeys: Set(keys)), v.isRegularFile == true {
                result += Int64(v.fileSize ?? 0)
            }
        }
        return result
    }
}
struct ModelDownloadPanel: View {
    let phase: String
    let fraction: Double
    let files: Int
    let total: Int
    let bytes: Int64
    let cancel: () -> Void
    private let tint = Color(red: 0.70, green: 0.54, blue: 0.98)
    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Image("BrandLogo").resizable().scaledToFit().frame(width: 25, height: 20)
                Text(phase).font(.subheadline.bold())
                Spacer()
                Text("\(Int(fraction * 100))%").font(.headline.monospacedDigit()).foregroundStyle(tint)
            }
            GeometryReader { geo in
                ZStack(alignment: .leading) {
                    Capsule().fill(.white.opacity(0.08))
                    Capsule().fill(LinearGradient(colors: [tint.opacity(0.65), tint], startPoint: .leading, endPoint: .trailing))
                        .frame(width: max(0, min(1, fraction)) * geo.size.width)
                }
            }.frame(height: 5)
            if total > 0 { Text("Файлы модели: \(files) / \(total)").font(.caption.monospacedDigit()).foregroundStyle(.secondary) }
            if bytes > 0 { Text("На устройстве: \(ByteCountFormatter.string(fromByteCount: bytes, countStyle: .file))").font(.caption).foregroundStyle(.secondary) }
            if phase != "Загрузка модели" { ProgressView().tint(tint) }
            Button("Отменить", action: cancel).font(.caption.weight(.medium)).foregroundStyle(tint).buttonStyle(.plain)
        }.padding(14).background(.black.opacity(0.28), in: RoundedRectangle(cornerRadius: 18))
    }
}
