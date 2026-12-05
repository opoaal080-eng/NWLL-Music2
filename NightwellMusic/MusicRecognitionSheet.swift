import SwiftUI
import UIKit
import AVFoundation
import ShazamKit

struct MusicRecognitionMatch: Equatable {
    let title: String
    let artist: String
    var searchQuery: String {
        [artist, title].map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
            .filter { !$0.isEmpty }.joined(separator: " ")
    }
}

// One explicitly initiated microphone session at a time. Never store raw audio.
@MainActor private final class MusicRecognitionController: ObservableObject {
    @Published private(set) var listening = false
    @Published private(set) var match: MusicRecognitionMatch?
    @Published private(set) var message = ""
    @Published private(set) var permissionDenied = false

    private var session: SHManagedSession?
    private var task: Task<Void, Never>?
    private var timeout: Task<Void, Never>?
    private var generation = UUID()

    func start() {
        guard !listening else { return }
        cancel()
        listening = true
        match = nil
        message = "Разреши доступ к микрофону, если появится запрос."
        permissionDenied = false
        let token = generation
        task = Task { [weak self] in
            let granted: Bool = await withCheckedContinuation { continuation in
                AVAudioApplication.requestRecordPermission { allowed in
                    continuation.resume(returning: allowed)
                }
            }
            guard let self, self.generation == token, !Task.isCancelled else { return }
            guard granted else {
                self.permissionDenied = true
                self.finish(token, message: "Нет доступа к микрофону. Разреши его в настройках iPhone.")
                return
            }
            // Avoid recognizing Nightwell's own speaker output or competing
            // with its playback audio session. Resume only on user command.
            NativePlayer.shared.pause()
            let active = SHManagedSession()
            self.session = active
            self.message = "Слушаем музыку рядом…"
            self.timeout = Task { [weak self] in
                do { try await Task.sleep(nanoseconds: 25_000_000_000) } catch { return }
                guard let self, self.generation == token else { return }
                self.cancel()
                self.message = "Не удалось распознать за 25 секунд. Попробуй ещё раз."
            }
            let result = await active.result()
            guard self.generation == token, !Task.isCancelled else { return }
            switch result {
            case .match(let found):
                guard let item = found.mediaItems.first else {
                    self.finish(token, message: "Совпадение без названия. Попробуй ещё раз.")
                    return
                }
                let match = MusicRecognitionMatch(title: item.title ?? "", artist: item.artist ?? "")
                guard !match.searchQuery.isEmpty else {
                    self.finish(token, message: "Не удалось получить название песни.")
                    return
                }
                self.match = match
                self.finish(token, message: "Музыка распознана")
            case .noMatch:
                self.finish(token, message: "Песня не найдена. Поднеси телефон ближе к источнику музыки.")
            case .error(let error, _):
                self.finish(token, message: "Распознавание недоступно: " + error.localizedDescription)
            @unknown default:
                self.finish(token, message: "Неизвестный ответ сервиса распознавания.")
            }
        }
    }

    private func finish(_ token: UUID, message: String) {
        guard token == generation else { return }
        timeout?.cancel(); timeout = nil
        session?.cancel(); session = nil
        task = nil
        listening = false
        self.message = message
    }

    func cancel() {
        generation = UUID()
        task?.cancel(); task = nil
        timeout?.cancel(); timeout = nil
        session?.cancel(); session = nil
        listening = false
    }
}

struct MusicRecognitionSheet: View {
    @Environment(\.dismiss) private var dismiss
    @Environment(\.nightwellAppearance) private var appearance
    @Environment(\.scenePhase) private var scenePhase
    @StateObject private var model = MusicRecognitionController()
    let openSearch: (String) -> Void

    var body: some View {
        ScrollView(showsIndicators: false) {
        VStack(spacing: 14) {
            HStack {
                Text("Распознать музыку").font(.title3.weight(.semibold))
                Spacer()
                Button("Готово") { dismiss() }
            }
            ZStack {
                Circle().fill(appearance.accent.opacity(0.10)).frame(width: 112, height: 112)
                Circle().strokeBorder(appearance.progressTint.opacity(0.30), lineWidth: 1).frame(width: 112, height: 112)
                if model.listening {
                    ProgressView().tint(appearance.progressTint).scaleEffect(1.7)
                } else {
                    Image(systemName: model.match == nil ? "waveform" : "checkmark")
                        .font(.system(size: 40, weight: .medium))
                        .foregroundStyle(appearance.accent)
                }
            }
            if let match = model.match {
                VStack(spacing: 6) {
                    Text(match.title.isEmpty ? "Распознано" : match.title)
                        .font(.title2.bold()).multilineTextAlignment(.center)
                    if !match.artist.isEmpty { Text(match.artist).foregroundStyle(.secondary) }
                }
                Button {
                    openSearch(match.searchQuery)
                    dismiss()
                } label: {
                    Label("Найти в Nightwell Music", systemImage: "magnifyingglass")
                        .frame(maxWidth: .infinity, minHeight: 44)
                }.buttonStyle(NightwellFeatureButtonStyle(primary: true))
            } else {
                Text(model.message.isEmpty ? "Услышь песню рядом и найди её в Nightwell Music." : model.message)
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
                    .multilineTextAlignment(.center)
                    .fixedSize(horizontal: false, vertical: true)
            }
            if model.permissionDenied {
                Button("Открыть настройки iPhone") {
                    if let url = URL(string: UIApplication.openSettingsURLString) {
                        UIApplication.shared.open(url)
                    }
                }
            }
            Button {
                if model.listening { model.cancel() }
                else { model.start() }
            } label: {
                Label(model.listening ? "Остановить" : (model.match == nil ? "Распознать" : "Распознать другую песню"),
                      systemImage: model.listening ? "stop.fill" : "mic.fill")
                    .frame(maxWidth: .infinity, minHeight: 44)
            }.buttonStyle(NightwellFeatureButtonStyle(primary: model.match == nil && !model.listening))
            Text("Powered by Shazam. Нужен интернет. При распознавании текущая музыка ставится на паузу. Микрофон включается только по нажатию.")
                .font(.caption).foregroundStyle(.secondary).multilineTextAlignment(.center)
        }
        .padding(22)
        }.frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .nightwellFeatureBackdrop()
        .preferredColorScheme(.dark)
        .onDisappear { model.cancel() }
        .onChange(of: scenePhase) { _, phase in
            if phase == .background { model.cancel() }
        }
    }
}
