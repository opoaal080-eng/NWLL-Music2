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
    init(_ raw: [String: Any] = [:]) {
        for index in Self.keys.indices {
            if let value = raw[Self.keys[index]] as? String, Self.values[index].contains(value) { self[index] = value }
        }
    }
    subscript(index: Int) -> String {
        get { index == 0 ? character : index == 1 ? mood : language }
        set { if index == 0 { character = newValue } else if index == 1 { mood = newValue } else { language = newValue } }
    }
    var dictionary: [String: String] { ["character": character, "mood": mood, "language": language] }
    var query: String { "&character=" + character + "&mood=" + mood + "&language=" + language }
    static func key(_ origin: URL, _ account: String) -> String { "wave-settings|" + origin.absoluteString + "|" + account }
    static func read(_ origin: URL, _ account: String) -> Self { Self(UserDefaults.standard.dictionary(forKey: key(origin, account)) ?? UserDefaults.standard.dictionary(forKey: key(origin, "device")) ?? [:]) }
    func save(_ origin: URL, _ account: String) { UserDefaults.standard.set(dictionary, forKey: Self.key(origin, account)) }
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
    @State private var message = ""
    @State private var prompt = ""
    @State private var activeScenario: WaveScenario?

    var body: some View {
        VStack(alignment: .leading, spacing: 18) {
            HStack(spacing: 8) {
                Button("Сбросить") { draft = WaveSettings(); activeScenario = nil; prompt = ""; message = "" }
                    .font(.system(size: 17, weight: .regular))
                    .foregroundStyle(appearance.accent)
                    .frame(width: 109, height: 42)
                    .nightwellLiquidGlass(20)
                    .disabled(applying)
                Spacer(minLength: 4)
                Text("Настроить подборку")
                    .font(.system(size: 17, weight: .semibold))
                    .lineLimit(1)
                    .minimumScaleFactor(0.8)
                Spacer(minLength: 4)
                Button(action: close) {
                    Image(systemName: "xmark")
                        .font(.system(size: 15, weight: .semibold))
                        .foregroundStyle(appearance.accent)
                        .frame(width: 40, height: 40)
                        .nightwellLiquidGlass(20)
                }
                .disabled(applying)
            }
            Text("Выбери, что хочется услышать сейчас")
                .font(.system(size: 15, weight: .medium))
                .foregroundStyle(.white.opacity(0.72))
                .padding(.horizontal, 2)

            ScrollView(showsIndicators: false) {
                VStack(alignment: .leading, spacing: 16) {
                    VStack(alignment: .leading, spacing: 10) {
                        Text("Под настроение и занятие").font(.headline)
                        let suggestion = WaveScenario.suggested(hour: Calendar.current.component(.hour, from: Date()))
                        Text("Сейчас можно попробовать: " + suggestion.title).font(.caption).foregroundStyle(.secondary)
                        LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible())], spacing: 8) {
                            ForEach(WaveScenario.allCases) { scenario in
                                Button {
                                    draft = scenario.applying(to: draft)
                                    activeScenario = scenario
                                    message = ""
                                } label: {
                                    Label(scenario.title, systemImage: scenario.icon)
                                        .font(.subheadline.weight(.medium))
                                        .frame(maxWidth: .infinity, minHeight: 40)
                                        .foregroundStyle(activeScenario == scenario ? appearance.accent : .white)
                                        .background(.white.opacity(activeScenario == scenario ? 0.14 : 0.06), in: Capsule())
                                }.buttonStyle(.plain)
                            }
                        }
                        HStack(spacing: 8) {
                            TextField("Что хочешь послушать?", text: $prompt)
                                .font(.subheadline).submitLabel(.search)
                                .onSubmit { interpretPrompt() }
                                .accessibilityLabel("Текстовый запрос для подборки")
                            Button { interpretPrompt() } label: { Image(systemName: "arrow.up.circle.fill").font(.title2) }
                                .buttonStyle(.plain).disabled(prompt.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                        }.padding(12).background(.white.opacity(0.06), in: RoundedRectangle(cornerRadius: 16))
                        Text("Например: спокойное на вечер, русская музыка, без слов. Запрос меняет фильтры ниже.")
                            .font(.caption).foregroundStyle(.secondary)
                    }
                    ForEach(0..<3, id: \.self) { section in
                        VStack(alignment: .leading, spacing: 10) {
                            Text(WaveSettings.titles[section])
                                .font(.system(size: 18, weight: .bold))
                                .foregroundStyle(.white)
                            LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible())], spacing: 9) {
                                ForEach(WaveSettings.values[section].indices, id: \.self) { option in
                                    let selected = draft[section] == WaveSettings.values[section][option]
                                    Button {
                                        draft[section] = WaveSettings.values[section][option]
                                        activeScenario = nil
                                    } label: {
                                        HStack(spacing: 8) {
                                            if selected { Image(systemName: "checkmark").font(.system(size: 14, weight: .bold)) }
                                            Text(WaveSettings.labels[section][option])
                                                .font(.system(size: 15, weight: .medium))
                                                .lineLimit(1)
                                        }
                                        .frame(maxWidth: .infinity, minHeight: 40)
                                        .foregroundStyle(selected ? pumpkin : .white.opacity(0.92))
                                        .background(Color(white: 0.10).opacity(0.65), in: Capsule())
                                        .overlay(RoundedRectangle(cornerRadius: 22, style: .continuous).stroke(selected ? pumpkin.opacity(0.9) : Color.white.opacity(0.20), lineWidth: 1.2))
                                    }
                                    .buttonStyle(.plain)

                                    .accessibilityAddTraits(selected ? .isSelected : [])
                                }
                            }
                        }
                    }

                    if !message.isEmpty {
                        Text(message)
                            .font(.footnote)
                            .foregroundStyle(appearance.accent)
                    }
                    Button {
                applying = true
                Task {
                    do { try await store.applyWaveSettings(draft); close() }
                    catch { message = error.localizedDescription }
                    applying = false
                }
            } label: {
                HStack(spacing: 10) {
                    if applying { ProgressView().tint(appearance.accent) }
                    Text("Готово")
                        .font(.system(size: 16, weight: .semibold))
                }
                .foregroundStyle(appearance.accent)
                .frame(maxWidth: .infinity, minHeight: 48)
            }
            .buttonStyle(.plain)
            .nightwellLiquidGlass(28)
            .padding(.horizontal, 0)
            .padding(.bottom, 6)
            .disabled(applying || store.loading)
            .background(Color.clear)
                }
            }

        }
        .padding(.horizontal, 18)
        .padding(.top, 10)
        .padding(.bottom, 2)
        .frame(maxHeight: .infinity, alignment: .top)
        .background(Color.clear)
        .onAppear { draft = WaveSettings.read(store.origin, store.account?.id ?? "device") }

    }
    private func interpretPrompt() {
        guard let next = WaveTextIntent.parse(prompt, base: draft) else {
            message = "Не удалось подобрать фильтры. Укажи настроение, занятие или язык."
            return
        }
        draft = next; activeScenario = nil
        message = "Фильтры подобраны. Проверь их и нажми «Готово»."
    }
}
