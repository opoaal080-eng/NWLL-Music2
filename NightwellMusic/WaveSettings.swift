import Foundation
import SwiftUI

struct WaveSettings: Codable, Equatable {
    static let keys = ["character", "mood", "language"]
    static let titles = ["Характер", "Настроение", "Язык"]
    static let values = [["balanced", "discover", "favorites"], ["any", "energetic", "calm", "happy", "sad"], ["any", "ru", "foreign", "instrumental"]]
    static let labels = [["На мой вкус", "Открытия", "Избранное"], ["Любое", "Бодрое", "Спокойное", "Весёлое", "Грустное"], ["Любой", "Русский", "Иностранный", "Без слов"]]
    var character = "balanced"
    var mood = "any"
    var language = "any"
    // Optional for backwards-compatible decoding of existing saved presets.
    var holiday: Bool? = nil
    var holidayEnabled: Bool { holiday == true }
    init(_ raw: [String: Any] = [:]) {
        holiday = (raw["holiday"] as? String == "true" || raw["holiday"] as? Bool == true) ? true : nil
        for index in Self.keys.indices {
            if let value = raw[Self.keys[index]] as? String, Self.values[index].contains(value) { self[index] = value }
        }
    }
    subscript(index: Int) -> String {
        get { index == 0 ? character : index == 1 ? mood : language }
        set { if index == 0 { character = newValue } else if index == 1 { mood = newValue } else { language = newValue } }
    }
    var dictionary: [String: String] {
        var result = ["character": character, "mood": mood, "language": language]
        if holidayEnabled { result["holiday"] = "true" }
        return result
    }
    var query: String { "&character=" + character + "&mood=" + mood + "&language=" + language }
    static func key(_ origin: URL, _ account: String) -> String { "wave-settings|" + origin.absoluteString + "|" + account }
    static func read(_ origin: URL, _ account: String) -> Self { Self(UserDefaults.standard.dictionary(forKey: key(origin, account)) ?? UserDefaults.standard.dictionary(forKey: key(origin, "device")) ?? [:]) }
    func save(_ origin: URL, _ account: String) { UserDefaults.standard.set(dictionary, forKey: Self.key(origin, account)) }
}

// Conservative seasonal matching: never accept a result merely because the
// provider returned it for a holiday search or because the album is festive.
enum HolidayWave {
    static let queries = ["новогодние песни", "christmas songs", "новый год", "jingle bells",
                          "happy new year", "рождественские песни", "last christmas",
                          "all i want for christmas is you", "в лесу родилась елочка",
                          "новогодняя дискотека", "let it snow", "winter wonderland"]

    static func normalized(_ value: String) -> String {
        value.folding(options: [.caseInsensitive, .diacriticInsensitive], locale: Locale(identifier: "ru_RU"))
            .replacingOccurrences(of: "ё", with: "е")
            .split(whereSeparator: { !$0.isLetter && !$0.isNumber }).joined(separator: " ")
    }

    static func matches(title: String, artist: String = "") -> Bool {
        let name = normalized(title)
        let performer = normalized(artist)
        let words = name.split(separator: " ").map(String.init)
        if words.contains(where: {
            $0.hasPrefix("новогод") || $0.hasPrefix("рождеств") ||
            ["christmas", "xmas", "christmastime", "noel", "navidad", "weihnachten"].contains($0)
        }) { return true }
        let phrases = ["новый год", "новым годом", "нового года", "новому году",
                       "new year", "new years", "jingle bells", "jingle bell rock",
                       "let it snow", "winter wonderland", "santa claus", "santa baby",
                       "silent night", "holy night", "deck the halls", "sleigh ride",
                       "little drummer boy", "carol of the bells", "auld lang syne",
                       "снегурочка", "дед мороз", "деда мороза", "в лесу родилась елочка",
                       "маленькой елочке холодно зимой", "елочка гори", "елки шарики хлопушки",
                       "кабы не было зимы", "три белых коня", "снежинка песенка",
                       "have yourself a merry little christmas", "we wish you a merry christmas",
                       "rockin around the christmas tree", "do they know its christmas",
                       "feliz navidad", "rudolph the red nosed reindeer",
                       "frosty the snowman", "santa tell me", "звенит январская вьюга",
                       "новый год к нам мчится", "расскажи снегурочка"]
        let padded = " " + name + " "
        if phrases.contains(where: { padded.contains(" " + normalized($0) + " ") }) { return true }
        if name.hasPrefix(normalized("пять минут")) && performer.contains(normalized("гурченко")) { return true }
        if name.hasPrefix(normalized("расскажи снегурочка")) { return true }
        return false
    }

    static func matches(_ track: Track) -> Bool {
        matches(title: track.title, artist: track.artist)
    }
}

// Named rhythm presets are local and isolated by server and account.
struct WavePreset: Codable, Equatable, Identifiable {
    var id = UUID()
    var name: String
    var settings: WaveSettings
}

enum WavePresets {
    static let limit = 8
    static func key(_ origin: URL, _ account: String) -> String {
        "nw-wave-presets-v1|" + origin.absoluteString + "|" + account
    }
    static func normalized(_ name: String) -> String {
        String(name.trimmingCharacters(in: .whitespacesAndNewlines).prefix(40))
    }
    static func adding(name: String, settings: WaveSettings, to presets: [WavePreset]) -> [WavePreset] {
        let name = normalized(name)
        guard !name.isEmpty else { return presets }
        var result = presets
        let validated = WaveSettings(settings.dictionary)
        if let index = result.firstIndex(where: { $0.name.compare(name, options: [.caseInsensitive, .diacriticInsensitive]) == .orderedSame }) {
            result[index].name = name
            result[index].settings = validated
        } else {
            guard result.count < limit else { return presets }
            result.append(WavePreset(name: name, settings: validated))
        }
        return result
    }
    static func read(_ origin: URL, _ account: String, defaults: UserDefaults = .standard) -> [WavePreset] {
        guard let data = defaults.data(forKey: key(origin, account)),
              let values = try? JSONDecoder().decode([WavePreset].self, from: data) else { return [] }
        return Array(values.filter { !normalized($0.name).isEmpty }.prefix(limit)).map { value in
            var preset = value
            preset.name = normalized(value.name)
            preset.settings = WaveSettings(value.settings.dictionary)
            return preset
        }
    }
    static func save(_ presets: [WavePreset], _ origin: URL, _ account: String, defaults: UserDefaults = .standard) {
        if let data = try? JSONEncoder().encode(Array(presets.prefix(limit))) {
            defaults.set(data, forKey: key(origin, account))
        }
    }
}

// Local intent mapping uses only the filters already supported by the server.
enum WaveScenario: String, CaseIterable, Identifiable {
    case morning, night, road, workout, study, rest
    var id: String { rawValue }
    var title: String {
        switch self {
        case .morning: return "Утро"
        case .night: return "Ночь"
        case .road: return "В дороге"
        case .workout: return "Тренировка"
        case .study: return "Учёба"
        case .rest: return "Отдых"
        }
    }
    var icon: String {
        switch self {
        case .morning: return "sunrise"
        case .night: return "moon.stars"
        case .road: return "car"
        case .workout: return "figure.run"
        case .study: return "book"
        case .rest: return "cup.and.saucer"
        }
    }
    func applying(to base: WaveSettings) -> WaveSettings {
        var next = base
        next.mood = [.morning, .road, .workout].contains(self) ? "energetic" : "calm"
        if self == .study { next.language = "instrumental" }
        return next
    }
    static func suggested(hour: Int) -> Self {
        switch hour {
        case 5..<11: return .morning
        case 11..<17: return .study
        case 17..<22: return .rest
        default: return .night
        }
    }
}

enum WaveTextIntent {
    static func parse(_ text: String, base: WaveSettings) -> WaveSettings? {
        let input = text.lowercased().replacingOccurrences(of: "ё", with: "е")
        func has(_ terms: [String]) -> Bool { terms.contains { input.contains($0) } }
        var result = base
        var recognized = false
        if has(["трениров", "спорт", "бег", "бодр", "энерг", "дорог", "поездк", "workout", "energetic", "drive"]) {
            result.mood = "energetic"; recognized = true
        }
        if has(["ноч", "вечер", "спокой", "расслаб", "отдых", "сон", "чил", "calm", "relax", "night"]) {
            result.mood = "calm"; recognized = true
        }
        if has(["весел", "радост", "happy"]) { result.mood = "happy"; recognized = true }
        if has(["без груст", "не груст", "без печал"]) { result.mood = "happy"; recognized = true }
        else if has(["груст", "печал", "sad"]) { result.mood = "sad"; recognized = true }
        if has(["учеб", "работ", "концентрац", "без слов", "инструмент", "focus", "instrumental"]) {
            result.language = "instrumental"; result.mood = "calm"; recognized = true
        }
        if has(["русск", "на русском", "russian"]) { result.language = "ru"; recognized = true }
        if has(["иностран", "англий", "зарубеж", "foreign", "english"]) { result.language = "foreign"; recognized = true }
        if has(["новое", "новую", "открыт", "discover"]) { result.character = "discover"; recognized = true }
        if has(["избран", "любим", "favorites"]) { result.character = "favorites"; recognized = true }
        return recognized ? result : nil
    }
}

struct WaveOptionsResponse: Decodable { let version: Int }
struct NativeWaveSettingsView: View {
    @Environment(\.nightwellAppearance) private var appearance
    @EnvironmentObject var store: MusicStore
    let close: () -> Void
    @State private var draft = WaveSettings()
    @State private var applying = false
    @State private var applyTask: Task<Void, Never>?
    @State private var message = ""
    @State private var prompt = ""
    @State private var activeScenario: WaveScenario?
    @State private var presets: [WavePreset] = []
    @State private var presetName = ""
    @State private var namingPreset = false

    var body: some View {
        VStack(spacing: 0) {
            sheetHeader
            ScrollView(showsIndicators: false) {
                VStack(alignment: .leading, spacing: 22) {
                    holidaySection
                    if !draft.holidayEnabled {
                        promptSection
                        scenarioSection
                        ForEach(WaveSettings.keys.indices, id: \.self) { section in
                            filterSection(section)
                        }
                    }
                    presetSection
                }
                .padding(.horizontal, 22)
                .padding(.vertical, 16)
                .disabled(applying)
            }
            applyFooter
        }
        .padding(.top, 14)
        .nightwellFeatureBackdrop()
        .onDisappear {
            if applying {
                applyTask?.cancel()
                store.cancelWaveSettingsApplication()
            }
        }
        .onAppear { reloadPresets() }
        .onChange(of: store.account?.id) { _, _ in reloadPresets() }
        .onChange(of: store.origin) { _, _ in reloadPresets() }
        .alert("Сохранить настройки ритма", isPresented: $namingPreset) {
            TextField("Название", text: $presetName)
            Button("Отмена", role: .cancel) {}
            Button("Сохранить") {
                let updated = WavePresets.adding(name: presetName, settings: draft, to: presets)
                if WavePresets.normalized(presetName).isEmpty {
                    message = "Введи название набора."
                } else if updated == presets && presets.count >= WavePresets.limit &&
                            !presets.contains(where: { $0.name.compare(WavePresets.normalized(presetName), options: [.caseInsensitive, .diacriticInsensitive]) == .orderedSame }) {
                    message = "Удалить один набор перед добавлением нового."
                } else {
                    presets = updated
                    savePresets()
                    message = "Настройки сохранены."
                }
            }
        } message: {
            Text("Сохраняются выбранные фильтры и режим подборки.")
        }
    }
    private var sheetHeader: some View {
        HStack(alignment: .center, spacing: 14) {
            VStack(alignment: .leading, spacing: 4) {
                Text("Твой ритм").font(.system(size: 27, weight: .bold, design: .rounded))
                Text("Настрой свою подборку").font(.subheadline).foregroundStyle(.secondary)
            }
            Spacer(minLength: 4)
            Button {
                draft = WaveSettings(); activeScenario = nil; prompt = ""; message = ""
            } label: {
                Image(systemName: "arrow.counterclockwise")
                    .font(.system(size: 16, weight: .medium))
                    .frame(width: 42, height: 42)
                    .nightwellFeatureCard(21)
            }.buttonStyle(.plain).disabled(applying).accessibilityLabel("Сбросить")
            Button {
                if applying {
                    applyTask?.cancel()
                    store.cancelWaveSettingsApplication()
                }
                close()
            } label: {
                Image(systemName: "xmark")
                    .font(.system(size: 15, weight: .semibold))
                    .frame(width: 42, height: 42)
                    .nightwellFeatureCard(21)
            }.buttonStyle(.plain).accessibilityLabel("Закрыть")
        }
        .padding(.horizontal, 22)
        .padding(.vertical, 12)
    }

    private var holidaySection: some View {
        Button {
            withAnimation(.easeInOut(duration: 0.22)) {
                draft.holiday = draft.holidayEnabled ? nil : true
                activeScenario = nil
                message = ""
            }
        } label: {
            HStack(spacing: 13) {
                Image(systemName: "snowflake")
                    .font(.system(size: 23, weight: .medium))
                    .foregroundStyle(appearance.accent)
                    .frame(width: 44, height: 44)
                    .nightwellFeatureCard(22, selected: draft.holidayEnabled)
                VStack(alignment: .leading, spacing: 4) {
                    Text("Новогодняя подборка")
                        .font(.system(size: 16, weight: .semibold))
                        .foregroundStyle(.white)
                    Text("Только новогодние и рождественские треки")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
                Spacer(minLength: 4)
                Image(systemName: draft.holidayEnabled ? "checkmark.circle.fill" : "circle")
                    .font(.system(size: 24))
                    .foregroundStyle(draft.holidayEnabled ? appearance.accent : .white.opacity(0.35))
            }
            .padding(14)
            .nightwellFeatureCard(22, selected: draft.holidayEnabled)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(draft.holidayEnabled ? .isSelected : [])
    }

    private var promptSection: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("Что хочется услышать?").font(.headline)
            HStack(spacing: 10) {
                Image(systemName: "sparkles").foregroundStyle(appearance.accent)
                TextField("Например, спокойное на вечер", text: $prompt)
                    .font(.subheadline).submitLabel(.search)
                    .onSubmit { interpretPrompt() }
                    .accessibilityLabel("Текстовый запрос для подборки")
                Button { interpretPrompt() } label: {
                    Image(systemName: "arrow.up.circle.fill")
                        .font(.system(size: 27))
                        .foregroundStyle(appearance.accent)
                }.buttonStyle(.plain)
                    .disabled(prompt.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            }
            .padding(14).nightwellFeatureCard(20)
        }
    }

    private var scenarioSection: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("Под занятие").font(.headline)
            let suggestion = WaveScenario.suggested(hour: Calendar.current.component(.hour, from: Date()))
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 8) {
                    ForEach(WaveScenario.allCases) { scenario in
                        Button {
                            draft = scenario.applying(to: draft)
                            activeScenario = scenario
                            message = ""
                        } label: {
                            VStack(spacing: 7) {
                                Image(systemName: scenario.icon).font(.system(size: 21, weight: .medium))
                                Text(scenario.title).font(.caption.weight(.medium)).lineLimit(1)
                            }
                            .frame(width: 89, height: 72)
                            .foregroundStyle(activeScenario == scenario ? appearance.accent : .white)
                            .nightwellFeatureCard(18, selected: activeScenario == scenario)
                        }.buttonStyle(.plain)
                         .accessibilityAddTraits(activeScenario == scenario ? .isSelected : [])
                    }
                }
            }
            Text("Сейчас можно попробовать: " + suggestion.title)
                .font(.caption).foregroundStyle(.secondary)
        }
    }

    private func filterSection(_ section: Int) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(WaveSettings.titles[section]).font(.headline)
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 106), spacing: 8)], spacing: 8) {
                ForEach(WaveSettings.values[section].indices, id: \.self) { option in
                    filterChip(section: section, option: option)
                }
            }
        }
    }

    private func filterChip(section: Int, option: Int) -> some View {
        let selected = draft[section] == WaveSettings.values[section][option]
        return Button {
            draft[section] = WaveSettings.values[section][option]
            activeScenario = nil
            message = ""
        } label: {
            HStack(spacing: 5) {
                if selected { Image(systemName: "checkmark").font(.caption.weight(.semibold)) }
                Text(WaveSettings.labels[section][option])
                    .font(.subheadline.weight(.medium))
                    .lineLimit(1).minimumScaleFactor(0.72)
            }
            .padding(.horizontal, 8)
            .frame(maxWidth: .infinity, minHeight: 44)
            .foregroundStyle(selected ? Color.black : Color.white.opacity(0.9))
            .background {
                Capsule().fill(selected ? appearance.accent : Color.white.opacity(0.075))
            }
            .contentShape(Capsule())
        }.buttonStyle(.plain)
         .accessibilityAddTraits(selected ? .isSelected : [])
    }

    private var presetSection: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text("Мои настройки ритма").font(.headline)
                Spacer(minLength: 4)
                Button {
                    presetName = ""
                    namingPreset = true
                } label: {
                    Image(systemName: "plus").font(.system(size: 16, weight: .semibold))
                        .frame(width: 40, height: 40).nightwellFeatureCard(20)
                }.buttonStyle(.plain).accessibilityLabel("Сохранить текущие фильтры")
            }
            if presets.isEmpty {
                Text("Сохрани любимое сочетание фильтров, чтобы быстро вернуться к нему.")
                    .font(.caption).foregroundStyle(.secondary)
            }
            ForEach(presets) { preset in
                HStack(spacing: 8) {
                    Button {
                        draft = preset.settings
                        activeScenario = nil
                        prompt = ""
                        message = ""
                    } label: {
                        HStack(spacing: 10) {
                            Image(systemName: "bookmark")
                            Text(preset.name).lineLimit(1)
                            Spacer()
                            if draft == preset.settings {
                                Image(systemName: "checkmark.circle.fill").foregroundStyle(appearance.accent)
                            }
                        }.frame(minHeight: 40).contentShape(Rectangle())
                    }.buttonStyle(.plain)
                    Menu {
                        Button("Удалить", role: .destructive) {
                            presets.removeAll { $0.id == preset.id }
                            savePresets()
                        }
                    } label: {
                        Image(systemName: "ellipsis").frame(width: 38, height: 40)
                    }.accessibilityLabel("Действия: " + preset.name)
                }
                .padding(.horizontal, 12)
                .nightwellFeatureCard(16, selected: draft == preset.settings)
            }
        }
    }

    private var applyFooter: some View {
        VStack(spacing: 8) {
            if !message.isEmpty {
                Text(message).font(.caption).foregroundStyle(appearance.accent)
                    .multilineTextAlignment(.center)
            }
            Button {
                guard !applying, !store.loading else { return }
                applying = true
                let selected = draft
                applyTask = Task {
                    do {
                        try await store.applyWaveSettings(selected)
                        try Task.checkCancellation()
                        applying = false
                        close()
                    } catch is CancellationError {
                        applying = false
                    } catch {
                        message = error.localizedDescription
                        applying = false
                    }
                    applyTask = nil
                }
            } label: {
                HStack(spacing: 8) {
                    if applying { ProgressView().tint(.black) }
                    else { Image(systemName: "waveform") }
                    Text(applying ? "Подбираем…" : (draft.holidayEnabled ? "Включить новогоднюю подборку" : "Включить подборку"))
                }
                .frame(minHeight: 12)
            }
            .buttonStyle(NightwellFeatureButtonStyle(primary: true))
            .disabled(applying || store.loading)
        }
        .padding(.horizontal, 22)
        .padding(.vertical, 12)
        .background(.ultraThinMaterial)
    }

    private func reloadPresets() {
        let account = store.account?.id ?? "device"
        draft = WaveSettings.read(store.origin, account)
        presets = WavePresets.read(store.origin, account)
        activeScenario = nil
        prompt = ""
        message = ""
        namingPreset = false
    }
    private func savePresets() {
        WavePresets.save(presets, store.origin, store.account?.id ?? "device")
    }
    private func interpretPrompt() {
        guard let next = WaveTextIntent.parse(prompt, base: draft) else {
            message = "Не удалось подобрать фильтры. Укажи настроение, занятие или язык."
            return
        }
        draft = next; activeScenario = nil
        message = "Фильтры подобраны. Проверь их и включи подборку."
    }
}
