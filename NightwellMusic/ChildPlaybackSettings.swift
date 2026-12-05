import SwiftUI
import LocalAuthentication

/// Device-local, manually approved recordings. Unknown content is never presumed clean.
struct ChildPlaybackPolicy: Codable, Equatable {
    var enabled = false
    var server = ""
    var owner = ""
    var approved: Set<String> = []
    private static let key = "nw-child-playback-policy-v1"

    static func read(defaults: UserDefaults = .standard) -> Self {
        guard let data = defaults.data(forKey: key) else { return Self() }
        // A corrupt saved policy must not silently unlock restricted playback.
        return (try? JSONDecoder().decode(Self.self, from: data)) ?? Self(enabled: true)
    }
    func save(defaults: UserDefaults = .standard) {
        if let data = try? JSONEncoder().encode(self) { defaults.set(data, forKey: Self.key) }
    }
    func allows(id: String, origin: URL?, owner: String) -> Bool {
        !enabled || (origin?.absoluteString == server && self.owner == owner && approved.contains(id))
    }
}

struct ChildPlaybackSettings: View {
    @EnvironmentObject private var store: MusicStore
    @Environment(\.nightwellAppearance) private var appearance
    @State private var policy = ChildPlaybackPolicy.read()
    @State private var selected = Set<String>()
    @State private var unlocked = false
    @State private var busy = false
    @State private var query = ""
    @State private var message = ""
    @Environment(\.scenePhase) private var scenePhase
    private var owner: String { store.account?.id ?? "device" }
    private var scope: String { store.origin.absoluteString + "|" + owner }
    private var candidates: [Track] {
        var seen = Set<String>()
        return (store.favoriteDisplayTracks + store.offline + store.catalog + store.clock.queue + store.results)
            .filter { seen.insert($0.id).inserted }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Image(systemName: "lock.shield")
                .font(.system(size: 30, weight: .medium))
                .foregroundStyle(appearance.accent)
                .accessibilityHidden(true)
            Text(policy.enabled ? "Включён: только одобренные треки" : "Выключен")
                .font(.subheadline.weight(.semibold))
            Text("Возрастной маркировки в каталоге пока нет. Поэтому режим разрешает только вручную выбранные записи. Это локальное ограничение воспроизведения, не полноценный родительский контроль.")
                .font(.caption).foregroundStyle(.secondary)
            if !unlocked {
                Button {
                    authenticate()
                } label: {
                    Label("Изменить настройки", systemImage: "lock.open")
                        .frame(maxWidth: .infinity, minHeight: 44)
                }.buttonStyle(NightwellFeatureButtonStyle()).disabled(busy)
            } else {
                if policy.enabled {
                    Button("Выключить детский режим", role: .destructive) {
                        apply(ChildPlaybackPolicy())
                    }.buttonStyle(.plain).foregroundStyle(.red).frame(minHeight: 44)
                }
                Text("Одобрено: " + String(selected.count)).font(.subheadline)
                NightwellFeatureSearchField(text: $query, placeholder: "Найти трек для одобрения")
                let matching = CollectionTrackFilter.matching(candidates, query: query)
                ForEach(Array(matching.prefix(60))) { track in
                    Button {
                        if selected.contains(track.id) { selected.remove(track.id) }
                        else { selected.insert(track.id) }
                    } label: {
                        HStack(spacing: 10) {
                            Image(systemName: selected.contains(track.id) ? "checkmark.circle.fill" : "circle").foregroundStyle(selected.contains(track.id) ? appearance.accent : Color.white.opacity(0.45))
                            VStack(alignment: .leading, spacing: 3) {
                                Text(track.title).lineLimit(1)
                                Text(track.artist).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                            }
                            Spacer()
                        }.frame(minHeight: 42).contentShape(Rectangle())
                    }.buttonStyle(.plain)
                }
                if matching.count > 60 {
                    Text("Показано 60 треков. Уточни поиск.").font(.caption).foregroundStyle(.secondary)
                }
                Button(policy.enabled ? "Сохранить список" : "Включить детский режим") {
                    apply(ChildPlaybackPolicy(enabled: true, server: store.origin.absoluteString,
                                              owner: owner, approved: selected))
                }.buttonStyle(NightwellFeatureButtonStyle(primary: true)).disabled(selected.isEmpty)
                Button("Закрыть настройки") { unlocked = false; selected = []; query = "" }
                    .buttonStyle(.plain)
                    .frame(minHeight: 44)
            }
            if !message.isEmpty { Text(message).font(.caption).foregroundStyle(.secondary) }
            Text("Режим действует на этом iPhone и привязан к текущему аккаунту и серверу. Он не скрывает весь контент интерфейса и не защищает другие приложения, браузеры или устройства. Не сообщай ребёнку код устройства.")
                .font(.caption).foregroundStyle(.secondary)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .onChange(of: scope) { _, _ in unlocked = false; selected = []; query = "" }
        .onChange(of: scenePhase) { _, phase in
            if phase == .background { unlocked = false; selected = []; query = "" }
        }
    }

    private func authenticate() {
        busy = true; message = ""
        let context = LAContext()
        let expected = scope
        var error: NSError?
        guard context.canEvaluatePolicy(.deviceOwnerAuthentication, error: &error) else {
            busy = false; message = "Настрой код-пароль iPhone для защиты режима."; return
        }
        Task {
            let accepted = (try? await context.evaluatePolicy(.deviceOwnerAuthentication,
                localizedReason: "Изменить ограничения Nightwell Music")) ?? false
            busy = false
            guard accepted, scope == expected else { message = "Подтверждение не получено."; return }
            policy = ChildPlaybackPolicy.read()
            selected = policy.owner == owner && policy.server == store.origin.absoluteString ? policy.approved : []
            unlocked = true
        }
    }

    private func apply(_ value: ChildPlaybackPolicy) {
        // Stop the old decoder and cancel any already prewarmed unapproved item
        // before publishing the new restrictions.
        value.save()
        NativePlayer.shared.stop()
        store.clock.sync()
        store.savePlayback(force: true)
        policy = value
        unlocked = false; selected = []; query = ""
        message = value.enabled ? "Ограничение включено." : "Ограничение отключено."
    }
}
