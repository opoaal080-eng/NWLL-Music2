import SwiftUI
import UIKit

enum TrackTool: String, Identifiable {
    case sound, moments, replacement
    var id: String { rawValue }
    var title: String {
        switch self {
        case .sound: return "Звук трека"
        case .moments: return "Моменты"
        case .replacement: return "Найти замену"
        }
    }
    var symbol: String {
        switch self {
        case .sound: return "slider.vertical.3"
        case .moments: return "bookmark"
        case .replacement: return "arrow.triangle.2.circlepath"
        }
    }
}

struct TrackToolSelection: Identifiable {
    let track: Track
    let tool: TrackTool
    var id: String { track.id + "|" + tool.rawValue }
}

/// Anchored to the repeat icon, not a full-height track settings sheet.
struct SmartRepeatPopover: View {
    @Environment(\.nightwellAppearance) private var appearance
    @State private var countText: String
    @FocusState private var editing: Bool
    let apply: (Int) -> Void
    let cancel: () -> Void
    init(initial: Int, apply: @escaping (Int) -> Void, cancel: @escaping () -> Void) {
        _countText = State(initialValue: String(min(99, max(1, initial))))
        self.apply = apply; self.cancel = cancel
    }
    private var count: Int { min(99, max(1, Int(countText) ?? 1)) }
    private var valid: Bool { (Int(countText).map { (1...99).contains($0) }) ?? false }
    var body: some View {
        VStack(spacing: 12) {
            HStack {
                Text("Умный повтор").font(.headline)
                Spacer()
                Button(action: cancel) {
                    Image(systemName: "xmark.circle.fill").font(.title3).foregroundStyle(.secondary)
                }.buttonStyle(.plain).accessibilityLabel("Закрыть")
            }
            Text("Сколько раз сыграть трек?").font(.caption).foregroundStyle(.secondary)
            HStack(spacing: 16) {
                counterButton("minus", disabled: count <= 1) { countText = String(count - 1) }
                TextField("3", text: $countText)
                    .keyboardType(.numberPad)
                    .focused($editing)
                    .font(.system(size: 36, weight: .semibold, design: .rounded).monospacedDigit())
                    .multilineTextAlignment(.center)
                    .frame(width: 76)
                    .padding(.vertical, 4)
                    .nightwellFeatureCard(13, selected: editing)
                    .accessibilityLabel("Количество воспроизведений")
                    .onChange(of: countText) { _, value in
                        let cleaned = String(value.filter { $0.isASCII && $0.isNumber }.prefix(2))
                        if cleaned != value { countText = cleaned }
                    }
                counterButton("plus", disabled: count >= 99) { countText = String(count + 1) }
            }
            Button {
                editing = false
                apply(count)
            } label: {
                Text(count == 1 ? "Без повтора" : "Готово")
                    .font(.subheadline.weight(.semibold))
                    .frame(maxWidth: .infinity).padding(.vertical, 10)
                    .background(appearance.accent, in: Capsule()).foregroundStyle(.black)
            }.buttonStyle(.plain).disabled(!valid).opacity(valid ? 1 : 0.4)
        }
        .padding(16).frame(width: 258)
        .nightwellFeatureBackdrop().foregroundStyle(.white).preferredColorScheme(.dark)
        .presentationCompactAdaptation(.popover)
    }
    private func counterButton(_ icon: String, disabled: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: icon).font(.system(size: 19, weight: .medium))
                .frame(width: 44, height: 44)
                .nightwellLiquidGlass(22)
        }.buttonStyle(.plain).disabled(disabled).opacity(disabled ? 0.35 : 1)
        .accessibilityLabel(icon == "plus" ? "Увеличить" : "Уменьшить")
    }
}

struct TrackPersonalizationView: View {
    @EnvironmentObject private var store: MusicStore
    @Environment(\.dismiss) private var dismiss
    @Environment(\.nightwellAppearance) private var appearance
    let track: Track
    var playlist: Playlist? = nil
    let tool: TrackTool
    @State private var sound = TrackSoundProfile()
    @State private var moments: [TrackMoment] = []
    @State private var start = 0.0
    @State private var end = 15.0
    @State private var name = ""
    @State private var loop = true
    @State private var candidates: [Track] = []
    @State private var busy = false
    @State private var notice = ""
    @State private var replacement: Track?
    private enum ReplacementTarget {
        case queue, favorites, playlist(Playlist)
        var title: String {
            switch self {
            case .queue: return "В очереди воспроизведения"
            case .favorites: return "В избранном"
            case .playlist(let playlist): return "В «" + playlist.name + "»"
            }
        }
    }
    @State private var replacementTarget: ReplacementTarget = .queue
    @State private var matchingPlaylists: [Playlist] = []
    @State private var checkingPlaylists = false
    @State private var replacing = false
    @State private var confirmReplacement = false

    private var replacementDestinations: [ReplacementTarget] {
        var targets: [ReplacementTarget] = []
        if store.clock.queue.contains(where: { $0.id == track.id }) || isCurrent {
            targets.append(.queue)
        }
        if store.likes.contains(track.id) { targets.append(.favorites) }
        var seen = Set<String>()
        for item in ([playlist].compactMap { $0 } + matchingPlaylists) {
            if seen.insert(item.id).inserted { targets.append(.playlist(item)) }
        }
        return targets
    }

    private func chooseReplacement(_ candidate: Track, target: ReplacementTarget) {
        replacement = candidate
        replacementTarget = target
        confirmReplacement = true
    }
    private var owner: String { store.account?.id ?? "device" }
    private var isCurrent: Bool { store.clock.id == track.id }
    private var duration: Double {
        let value = track.duration ?? 0
        let live = isCurrent ? store.clock.duration : 0
        return max(1, min(604800, max(value.isFinite ? value : 0, live.isFinite ? live : 0)))
    }
    private func startIfNeeded() {
        guard !isCurrent else { return }
        let queue = store.clock.queue.contains(where: { $0.id == track.id }) ? store.clock.queue :
            (store.favoriteDisplayTracks.contains(where: { $0.id == track.id }) ? store.favoriteDisplayTracks : [track])
        store.play(track, in: queue)
    }
    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Text(tool.title).font(.title2.bold())
                Spacer()
                Button { dismiss() } label: {
                    Image(systemName: "xmark").font(.system(size: 14, weight: .semibold))
                        .frame(width: 34, height: 34)
                        .background(.white.opacity(0.10), in: Circle())
                }.buttonStyle(.plain).accessibilityLabel("Закрыть")
            }.padding(.horizontal, 22).padding(.top, 24).padding(.bottom, 16)
            ScrollView(showsIndicators: false) {
                VStack(alignment: .leading, spacing: 18) {
                    HStack(spacing: 12) {
                        Cover(track: track, origin: store.origin, pixelWidth: 200)
                            .frame(width: 48, height: 48).clipShape(RoundedRectangle(cornerRadius: 11))
                        VStack(alignment: .leading, spacing: 3) {
                            NightwellMarquee(track.title).font(.subheadline.weight(.semibold)).lineLimit(1)
                            NightwellMarquee(track.artist).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                        }
                        Spacer(minLength: 0)
                    }
                    switch tool {
                    case .sound: soundPanel
                    case .moments: momentPanel
                    case .replacement: replacementPanel
                    }
                    if !notice.isEmpty {
                        Text(notice).font(.caption).foregroundStyle(.secondary)
                    }
                }.padding(.horizontal, 22).padding(.bottom, 28)
            }.scrollDismissesKeyboard(.interactively)
        }
        .foregroundStyle(.white)
        .nightwellFeatureBackdrop()
        .tint(appearance.accent)
        .preferredColorScheme(.dark)
        .presentationDetents(tool == .sound ? [.large] : [.medium, .large])
        .presentationDragIndicator(.visible)
        .presentationCornerRadius(30)
        .alert("Заменить трек?", isPresented: $confirmReplacement) {
            Button("Заменить") { confirmSelectedReplacement() }
            Button("Отмена", role: .cancel) { replacement = nil }
        } message: {
            Text(replacementConfirmationText)
        }
        .interactiveDismissDisabled(replacing)
        .onAppear {
            sound = TrackPersonalization.sound(origin: store.origin, owner: owner, id: track.id)
            moments = TrackPersonalization.moments(origin: store.origin, owner: owner, id: track.id)
            end = min(15, duration)
        }
        .task {
            if tool == .replacement {
                checkingPlaylists = true
                async let search: Void = searchReplacement()
                matchingPlaylists = await store.replacementPlaylists(containing: track)
                checkingPlaylists = false
                await search
            }
        }
    }

    private var replacementConfirmationText: String {
        let name = replacement?.title ?? ""
        return "«\(track.title)» → «\(name)». \(replacementTarget.title)."
    }

    private func confirmSelectedReplacement() {
        guard let next = replacement, !replacing else { return }
        let target = replacementTarget
        replacing = true
        notice = ""
        Task {
            let ok: Bool
            switch target {
            case .queue: ok = store.replaceQueuedTrack(track, with: next)
            case .favorites: ok = await store.replaceFavorite(track, with: next)
            case .playlist(let item): ok = await store.replacePlaylistTrack(track, with: next, playlist: item)
            }
            replacing = false
            replacement = nil
            notice = ok ? "Трек заменён. " + target.title : "Не удалось подтвердить замену. Проверь подключение и повтори."
            if ok {
                UIImpactFeedbackGenerator(style: .soft).impactOccurred()
                if case .playlist(let item) = target { matchingPlaylists.removeAll { $0.id == item.id } }
            }
        }
    }

    private var soundPanel: some View {
        VStack(alignment: .leading, spacing: 18) {
            Toggle("Индивидуальный звук", isOn: $sound.enabled).font(.subheadline.weight(.medium))
            if sound.enabled {
                HStack(spacing: 8) {
                    preset("Оригинал", speed: 1, pitch: 0)
                    preset("Slowed", speed: 0.8, pitch: -2)
                    preset("Speed Up", speed: 1.25, pitch: 2)
                }
                VStack(alignment: .leading, spacing: 13) {
                    parameter("Скорость", String(format: "%.2f×", sound.speed), value: $sound.speed, range: 0.5...2, step: 0.05)
                    parameter("Тональность", String(format: "%+.0f", sound.pitch) + " пт", value: $sound.pitch, range: -12...12, step: 1)
                    parameter("Громкость", String(Int(sound.volume * 100)) + "%", value: $sound.volume, range: 0...1, step: 0.01)
                }
                Divider().overlay(.white.opacity(0.08))
                Text("Пространство").font(.subheadline.weight(.semibold))
                HStack(spacing: 8) {
                    Button {
                        sound.acousticMix = 0
                    } label: {
                        Text("Без эффекта").font(.caption.weight(.medium))
                            .frame(maxWidth: .infinity).padding(.vertical, 10)
                            .nightwellFeatureCard(20, selected: !sound.acousticSelected)
                    }.buttonStyle(.plain)
                    Button {
                        sound.applyAcoustic()
                    } label: {
                        HStack(spacing: 6) {
                            Image(systemName: "waveform")
                            Text("Acoustic")
                        }
                        .font(.caption.weight(.medium))
                        .frame(maxWidth: .infinity).padding(.vertical, 10)
                        .nightwellFeatureCard(20, selected: sound.acousticSelected)
                    }
                    .buttonStyle(.plain)
                    .accessibilityAddTraits(sound.acousticSelected ? .isSelected : [])
                }
                if sound.acousticSelected {
                    Text("Эффект огромного пустого ангара: отражения от стен и длинный объёмный хвост.")
                        .font(.caption).foregroundStyle(.secondary)
                    parameter("Глубина", String(Int(sound.acousticAmount)) + "%",
                        value: Binding(get: { sound.acousticAmount }, set: { sound.acousticMix = $0 }),
                        range: 0...70, step: 1)
                }
                Divider().overlay(.white.opacity(0.08))
                HStack {
                    Text("Эквалайзер").font(.subheadline.weight(.semibold))
                    Spacer()
                    Button("Нейтральный") { sound.bands = [0, 0, 0, 0, 0] }
                        .font(.caption).foregroundStyle(.secondary)
                        .buttonStyle(.plain)
                }
                ForEach(0..<5, id: \.self) { i in
                    HStack(spacing: 12) {
                        Text(["60", "250", "1k", "4k", "12k"][i]).font(.caption.monospacedDigit())
                            .foregroundStyle(.secondary).frame(width: 30, alignment: .leading)
                        Slider(value: $sound.bands[i], in: -6...6, step: 0.5)
                        Text(String(format: "%+.1f", sound.bands[i])).font(.caption.monospacedDigit())
                            .frame(width: 40, alignment: .trailing)
                    }
                }
            }
            primary("Сохранить") { saveSound(); dismiss() }
            Button("Сбросить настройки") { sound = TrackSoundProfile(); saveSound() }
                .font(.subheadline).foregroundStyle(.secondary).frame(maxWidth: .infinity)
        }
    }
    private func parameter(_ title: String, _ detail: String, value: Binding<Double>, range: ClosedRange<Double>, step: Double) -> some View {
        VStack(spacing: 4) {
            HStack { Text(title); Spacer(); Text(detail).monospacedDigit().foregroundStyle(.secondary) }.font(.subheadline)
            Slider(value: value, in: range, step: step)
        }
    }
    private func preset(_ title: String, speed: Double, pitch: Double) -> some View {
        let selected = abs(sound.speed - speed) < 0.001 && abs(sound.pitch - pitch) < 0.001
        return Button {
            sound.speed = speed; sound.pitch = pitch
        } label: {
            Text(title).font(.caption.weight(.medium)).frame(maxWidth: .infinity).padding(.vertical, 10)
                .nightwellFeatureCard(20, selected: selected)
        }.buttonStyle(.plain)
    }

    private var momentPanel: some View {
        VStack(alignment: .leading, spacing: 16) {
            VStack(spacing: 8) {
                parameter("Начало", formatTime(start), value: $start, range: 0...max(0.1, duration - 1), step: 0.1)
                    .onChange(of: start) { _, value in end = min(duration, max(end, value + 1)) }
                parameter("Конец", formatTime(end), value: $end, range: 1...max(1.1, duration), step: 0.1)
                    .onChange(of: end) { _, value in start = max(0, min(start, value - 1)) }
                HStack {
                    Text("Фрагмент").foregroundStyle(.secondary)
                    Spacer()
                    Text(formatTime(max(0, end - start))).monospacedDigit()
                }.font(.caption)
            }.padding(14).terminalPanel(.white.opacity(0.05),radius:18)
            TextField("Название момента (необязательно)", text: $name)
                .font(.subheadline).padding(12)
                .terminalPanel(.white.opacity(0.06),radius:12)
            Toggle("Зацикливать", isOn: $loop).font(.subheadline)
            primary("Сохранить момент") {
                let value = TrackMoment(name: name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? "Момент " + formatTime(start) : name, start: start, end: end)
                guard value.valid else { return }
                moments.insert(value, at: 0); moments = Array(moments.prefix(50)); saveMoments(); name = ""
            }.disabled(end - start < 1 || duration <= 1)
            if !moments.isEmpty {
                Text("Сохранённые").font(.headline)
                ForEach(moments) { moment in
                    HStack(spacing: 12) {
                        Button {
                            startIfNeeded()
                            NativePlayer.shared.playMoment(moment, trackID: track.id, loop: loop)
                            dismiss()
                        } label: {
                            HStack(spacing: 10) {
                                Image(systemName: "play.circle").font(.title2)
                                VStack(alignment: .leading, spacing: 3) {
                                    Text(moment.name).font(.subheadline.weight(.medium)).lineLimit(1)
                                    Text(formatTime(moment.start) + " – " + formatTime(moment.end)).font(.caption).foregroundStyle(.secondary)
                                }
                                Spacer()
                            }
                        }.buttonStyle(.plain)
                        Button(role: .destructive) {
                            moments.removeAll { $0.id == moment.id }; saveMoments()
                        } label: { Image(systemName: "trash").foregroundStyle(.secondary) }
                            .buttonStyle(.plain).accessibilityLabel("Удалить " + moment.name)
                    }.padding(.vertical, 5)
                }
            }
            if isCurrent {
                Button("Играть трек целиком") {
                    NativePlayer.shared.clearMoment(trackID: track.id); dismiss()
                }.font(.subheadline).foregroundStyle(.secondary)
            }
        }
    }

    private var replacementPanel: some View {
        VStack(alignment: .leading, spacing: 14) {
            if busy {
                HStack { ProgressView(); Text("Ищем другую запись…").font(.subheadline).foregroundStyle(.secondary) }
                    .frame(maxWidth: .infinity).padding(.vertical, 18)
            }
            Text("Выбери другую запись и нажми «Заменить». Прослушивание само по себе не изменяет избранное или плейлисты.")
                .font(.caption).foregroundStyle(.secondary)
            if checkingPlaylists {
                HStack { ProgressView(); Text("Проверяем плейлисты…").font(.caption) }
                    .foregroundStyle(.secondary)
            }
            if replacing {
                HStack { ProgressView(); Text("Заменяем трек…").font(.subheadline) }
            }
            ForEach(candidates) { candidate in
                VStack(alignment: .leading, spacing: 10) {
                    HStack(spacing: 10) {
                        Cover(track: candidate, origin: store.origin, pixelWidth: 120)
                            .frame(width: 44, height: 44).clipShape(RoundedRectangle(cornerRadius: 9))
                        VStack(alignment: .leading, spacing: 3) {
                            NightwellMarquee(candidate.title).font(.subheadline.weight(.medium)).lineLimit(1)
                            NightwellMarquee(candidate.artist).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                        }
                        Spacer(minLength: 0)
                        Button { store.previewReplacement(candidate) } label: {
                            Image(systemName: "play.circle").font(.title2)
                                .frame(width: 40, height: 44)
                        }.buttonStyle(.plain).accessibilityLabel("Послушать")
                    }
                    let destinations = replacementDestinations
                    if destinations.count == 1, let target = destinations.first {
                        Button { chooseReplacement(candidate, target: target) } label: {
                            Label("Заменить", systemImage: "arrow.triangle.2.circlepath")
                        }.buttonStyle(NightwellFeatureButtonStyle(primary: true))
                    } else if !destinations.isEmpty {
                        Menu {
                            ForEach(destinations.indices, id: \.self) { index in
                                Button(destinations[index].title) { chooseReplacement(candidate, target: destinations[index]) }
                            }
                        } label: {
                            Label("Заменить", systemImage: "arrow.triangle.2.circlepath")
                                .font(.subheadline.weight(.semibold))
                                .frame(maxWidth: .infinity, minHeight: 44)
                                .foregroundStyle(.black)
                                .background(appearance.accent, in: Capsule())
                        }
                    } else {
                        Text(checkingPlaylists ? "Проверяем, где сохранён трек" : "Трек не найден в очереди, избранном или доступных плейлистах")
                            .font(.caption).foregroundStyle(.secondary)
                    }
                }
                .padding(12)
                .nightwellFeatureCard(18)
                .disabled(replacing)
            }
            if !busy {
                Button("Повторить поиск") { Task { await searchReplacement() } }
                    .font(.subheadline).foregroundStyle(.secondary)
            }
        }
    }
    private func searchReplacement() async {
        guard !busy else { return }
        busy = true; notice = ""
        let found = await store.findReplacement(for: track)
        busy = false
        guard !Task.isCancelled else { return }
        candidates = found
        if found.isEmpty { notice = "Подходящих записей пока нет." }
    }
    private func primary(_ title: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(title).font(.subheadline.weight(.semibold)).frame(maxWidth: .infinity)
                .padding(.vertical, 13).background(appearance.accent, in: Capsule()).foregroundStyle(.black)
        }.buttonStyle(.plain)
    }
    private func saveSound() {
        TrackPersonalization.save(sound, origin: store.origin, owner: owner, id: track.id)
        NativePlayer.shared.setTrackSound(sound, trackID: track.id)
    }
    private func saveMoments() {
        TrackPersonalization.save(moments, origin: store.origin, owner: owner, id: track.id)
    }
}

struct MusicIdentityView: View {
    @Environment(\.nightwellAppearance) private var appearance
    @EnvironmentObject private var store: MusicStore
    @Environment(\.dismiss) private var dismiss
    @ObservedObject private var premium = PremiumFeatureState.shared
    @State private var period = 0
    @State private var history: [MusicIdentityEntry] = []
    @State private var showAccountHistory = false
    @State private var accountHistory: PremiumStatistics?
    @State private var historyOwner: String?
    @State private var historyOrigin: URL?
    @State private var loadingAccount = false
    @State private var accountError = ""
    @State private var showStories = false
    private var scope: String { store.origin.absoluteString + "|" + (store.account?.id ?? "device") }
    private var accountAllowed: Bool {
        premium.hasVerifiedPremium(for: store.account?.id)
    }
    private var visibleAccountHistory: PremiumStatistics? {
        #if DEBUG
        if ProcessInfo.processInfo.arguments.contains("--native-smoke-statistics") { return accountHistory }
        #endif
        guard accountAllowed, historyOwner == store.account?.id, historyOrigin == store.origin else { return nil }
        return accountHistory
    }
    private var selected: [MusicIdentityEntry] {
        guard period != 0 else { return history }
        let date = Calendar.current.date(byAdding: period == 1 ? .month : .year, value: -1, to: Date()) ?? .distantPast
        return history.filter { $0.day >= Calendar.current.startOfDay(for: date) }
    }
    private var seconds: Double { selected.reduce(0) { $0 + $1.seconds } }
    private var artists: [(String, Double)] {
        Dictionary(grouping: selected, by: \.artist).map { ($0.key, $0.value.reduce(0) { $0 + $1.seconds }) }.sorted { $0.1 > $1.1 }
    }
    var body: some View {
        ZStack {
            statisticsContent
                .opacity(showStories ? 0 : 1)
                .allowsHitTesting(!showStories)
                .accessibilityHidden(showStories)
            if showStories {
                MusicIdentityStories(history: history, onClose: { showStories = false })
                    .nightwellLiveFeatureTheme()
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .zIndex(1)
            }
        }
        .presentationDetents([.large])
    }

    private var statisticsContent: some View {
        NavigationStack {
            ScrollView(showsIndicators: false) {
                LazyVStack(alignment: .leading, spacing: 16) {
                if store.account != nil || showAccountHistory {
                    NightwellFeatureSegments(selection: $showAccountHistory, options: [("На устройстве", false), ("Аккаунт", true)])
                }
                if showAccountHistory {
                    accountSections
                } else {
                NightwellFeatureSegments(selection: $period, options: [("Всё время", 0), ("Месяц", 1), ("Год", 2)])
                Button { showStories = true } label: {
                    HStack(spacing: 12) {
                        Image(systemName: "sparkles.rectangle.stack").font(.title2)
                            .foregroundStyle(appearance.accent)
                        VStack(alignment: .leading, spacing: 4) {
                            Text("Music Identity Stories").font(.headline)
                            Text("Твои музыкальные итоги").font(.caption).foregroundStyle(.secondary)
                        }
                        Spacer(minLength: 4)
                        Image(systemName: "chevron.right").font(.caption)
                    }
                    .padding(14)
                    .padding(.vertical, 8)
                    .frame(maxWidth: .infinity, minHeight: 64, alignment: .leading)
                    .nightwellFeatureCard(18)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityIdentifier("music-identity-stories-open")
                NightwellFeatureSection("Твоя музыка") {
                    LabeledContent("Время", value: String(format: "%.1f ч", seconds / 3600))
                    LabeledContent("Прослушивания", value: String(selected.reduce(0) { $0 + $1.plays }))
                    LabeledContent("Разные треки", value: String(Set(selected.map(\.trackID)).count))
                }
                NightwellFeatureSection("Активность за последние 7 дней") {
                    ForEach(0..<7, id: \.self) { day in
                        let date = Calendar.current.date(byAdding: .day, value: day - 6, to: Calendar.current.startOfDay(for: Date())) ?? Date()
                        let amount = selected.filter { Calendar.current.isDate($0.day, inSameDayAs: date) }.reduce(0) { $0 + $1.seconds }
                        HStack {
                            Text(date.formatted(.dateTime.weekday(.abbreviated).locale(Locale(identifier: "ru_RU"))))
                                .frame(width: 42, alignment: .leading)
                            ProgressView(value: min(1, amount / 3600)).tint(appearance.progressTint)
                            Text(String(PlaybackProgressPresentation.displaySeconds(amount / 60)) + " мин").font(.caption)
                        }
                    }
                }
                NightwellFeatureSection("Любимые исполнители") {
                    ForEach(Array(artists.prefix(10)), id: \.0) { item in
                        LabeledContent(item.0, value: String(PlaybackProgressPresentation.displaySeconds(item.1 / 60)) + " мин")
                    }
                    if artists.isEmpty { Text("Пока нет данных") }
                }
                NightwellFeatureSection("Любимые треки") {
                    ForEach(Array(Dictionary(grouping: selected, by: \.trackID).values
                        .compactMap { group -> MusicIdentityEntry? in
                            guard var item = group.first else { return nil }
                            item.seconds = group.reduce(0) { $0 + $1.seconds }
                            return item
                        }.sorted { $0.seconds > $1.seconds }.prefix(10))) { entry in
                        VStack(alignment: .leading) {
                            NightwellMarquee(entry.title)
                            NightwellMarquee(entry.artist + " · " + String(PlaybackProgressPresentation.displaySeconds(entry.seconds / 60)) + " мин")
                                .font(.caption).foregroundStyle(.secondary)
                        }
                    }
                }
                NightwellFeatureSection("Достижения") {
                    Label("Первый час", systemImage: seconds >= 3600 ? "checkmark.seal.fill" : "lock")
                    Label("100 треков", systemImage: Set(selected.map(\.trackID)).count >= 100 ? "checkmark.seal.fill" : "lock")
                }
                Text("История этого устройства, включая офлайн. Не суммируется с историей аккаунта.").font(.caption).foregroundStyle(.secondary)
                }
                }.padding(.horizontal, 20).padding(.vertical, 16)
            }
            .nightwellFeatureBackdrop()
            .toolbarBackground(.hidden, for: .navigationBar)
            .navigationBarTitleDisplayMode(.inline)
            .navigationTitle("Music Identity")
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button("Готово") { dismiss() } } }
            .preferredColorScheme(.dark)
            .task(id: scope) {
                history = MusicIdentityHistory.shared.snapshot(origin: store.origin, owner: store.account?.id ?? "device")
                accountHistory = nil; historyOwner = nil; historyOrigin = nil; accountError = ""; loadingAccount = false
                #if DEBUG
                if ProcessInfo.processInfo.arguments.contains("--native-smoke-statistics") {
                    showAccountHistory = true
                    accountHistory = PremiumStatistics(seconds: 247740, sessions: 8034,
                        months: [.init(month: "2026-10", seconds: 247740)],
                        artists: [.init(artist: "Три дня дождя", seconds: 31140)], tracks: [])
                    return
                }
                #endif
                if store.account == nil { showAccountHistory = false }
                else if showAccountHistory { await loadAccountHistory() }
            }
            .onChange(of: showAccountHistory) { _, value in
                if value && accountHistory == nil { Task { await loadAccountHistory() } }
            }
        }
    }

    @ViewBuilder private var accountSections: some View {
        if let statistics = visibleAccountHistory {
            NightwellFeatureSection("Последние 90 дней · аккаунт") {
                LabeledContent("Время", value: String(format: "%.1f ч", statistics.seconds / 3600))
                LabeledContent("Сессии", value: String(statistics.sessions))
            }
            NightwellFeatureSection("По месяцам") {
                ForEach(statistics.months.indices, id: \.self) { i in
                    LabeledContent(statistics.months[i].month, value: String(format: "%.0f мин", statistics.months[i].seconds / 60))
                }
            }
            NightwellFeatureSection("Любимые исполнители") {
                ForEach(statistics.artists.indices, id: \.self) { i in
                    LabeledContent(statistics.artists[i].artist, value: String(format: "%.0f мин", statistics.artists[i].seconds / 60))
                }
            }
            NightwellFeatureSection("Любимые треки") {
                ForEach(statistics.tracks.indices, id: \.self) { i in
                    LabeledContent(statistics.tracks[i].title, value: String(format: "%.0f мин", statistics.tracks[i].seconds / 60))
                }
            }
            Text("Серверная история за 90 дней. Месяцы считаются по UTC.").font(.caption).foregroundStyle(.secondary)
        } else if loadingAccount {
            ProgressView("Загружаем историю аккаунта…")
        } else if !accountError.isEmpty {
            Text(accountError).foregroundStyle(.secondary)
        } else {
            Text("История аккаунта доступна с Premium. Статистика устройства доступна бесплатно.").foregroundStyle(.secondary)
        }
        Button("Обновить") { Task { await loadAccountHistory() } }.disabled(loadingAccount)
    }

    private func loadAccountHistory() async {
        guard !loadingAccount, let owner = store.account?.id else { return }
        let origin = store.origin
        loadingAccount = true; accountError = ""
        defer { if owner == store.account?.id && origin == store.origin { loadingAccount = false } }
        if !accountAllowed { await premium.refresh(store) }
        guard !Task.isCancelled, owner == store.account?.id, origin == store.origin else { return }
        guard accountAllowed else {
            accountError = "История аккаунта доступна с подтверждённым Premium."
            return
        }
        do {
            let response: PremiumStatistics = try await store.api.request("api/premium/statistics")
            guard !Task.isCancelled, owner == store.account?.id, origin == store.origin, accountAllowed else { return }
            accountHistory = response; historyOwner = owner; historyOrigin = origin
        } catch {
            if owner == store.account?.id && origin == store.origin { accountError = "Не удалось загрузить историю. Повторите попытку." }
        }
    }
}


private struct MusicIdentityStories: View {
    @Environment(\.nightwellAppearance) private var appearance
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    let history: [MusicIdentityEntry]
    let onClose: () -> Void
    @State private var period = 7
    @State private var page = 0
    @State private var animate = false
    @State private var sharedImages: StoryImages?
    @State private var choosingCards = false
    @State private var selectedCards: Set<Int> = []
    @State private var pendingExport: [Int]?
    @State private var exporting = false
    @State private var exportFailed = false

    private struct StoryImages: Identifiable {
        let id = UUID()
        let directory: URL
        let urls: [URL]
    }

    private struct StoryPage {
        let title: String
        let value: String
        let icon: String
        let colors: [Color]
    }
    private var entries: [MusicIdentityEntry] {
        let today = Calendar.current.startOfDay(for: Date())
        let since = Calendar.current.date(byAdding: .day, value: 1 - period, to: today) ?? today
        return history.filter { $0.day >= since }
    }
    private var total: Double { entries.reduce(0) { $0 + max(0, $1.seconds) } }
    private var topArtist: String {
        Dictionary(grouping: entries, by: \.artist).max { a, b in
            a.value.reduce(0) { $0 + $1.seconds } < b.value.reduce(0) { $0 + $1.seconds }
        }?.key ?? "Пока нет данных"
    }
    private var topTrack: String {
        Dictionary(grouping: entries, by: \.trackID).values.max { a, b in
            a.reduce(0) { $0 + $1.seconds } < b.reduce(0) { $0 + $1.seconds }
        }?.first?.title ?? "Пока нет данных"
    }
    private var pages: [StoryPage] {
        [
            StoryPage(title: "Время с музыкой", value: String(format: "%.1f ч", total / 3600), icon: "waveform", colors: [.purple, .black]),
            StoryPage(title: "Твой исполнитель", value: topArtist, icon: "person.crop.circle", colors: [.blue, .black]),
            StoryPage(title: "Твой трек", value: topTrack, icon: "music.note", colors: [.pink, .black]),
            StoryPage(title: "Твой музыкальный мир", value: String(Set(entries.map(\.trackID)).count) + " треков", icon: "sparkles", colors: [.indigo, .black])
        ]
    }
    var body: some View {
        VStack(spacing: 18) {
            HStack {
                Text("Music Identity").font(.headline)
                Spacer()
                Button(action: onClose) {
                    Image(systemName: "xmark.circle.fill").font(.title2)
                        .frame(width: 44, height: 44)
                        .contentShape(Rectangle())
                }.buttonStyle(.plain)
                    .accessibilityLabel("Закрыть")
                    .accessibilityIdentifier("music-identity-stories-close")
            }
            NightwellFeatureSegments(selection: $period, options: [("Неделя", 7), ("Месяц", 30), ("Год", 365)])
            HStack(spacing: 5) {
                ForEach(0..<4, id: \.self) { i in
                    Capsule().fill(i <= page ? appearance.progressTint : Color.white.opacity(0.24)).frame(height: 3)
                }
            }
            TabView(selection: $page) {
                ForEach(Array(pages.enumerated()), id: \.offset) { index, item in
                    story(item, animated: true).tag(index)
                }
            }.tabViewStyle(.page(indexDisplayMode: .never))
            HStack {
                Button { changePage(-1) } label: { Image(systemName: "chevron.left").frame(width: 44, height: 44) }.disabled(page == 0)
                Spacer()
                Button {
                    selectedCards = [page]
                    pendingExport = nil
                    choosingCards = true
                } label: {
                    if exporting { ProgressView() }
                    else { Label("Поделиться", systemImage: "square.and.arrow.up").font(.subheadline.weight(.semibold)) }
                }.disabled(exporting)
                Spacer()
                Button { changePage(1) } label: { Image(systemName: "chevron.right").frame(width: 44, height: 44) }.disabled(page == 3)
            }
            Text("По истории прослушиваний этого устройства").font(.caption).foregroundStyle(.secondary)
        }.padding(22).nightwellFeatureBackdrop().preferredColorScheme(.dark)
        .onChange(of: period) { _, _ in page = 0 }
        .sheet(isPresented: $choosingCards, onDismiss: {
            guard let selection = pendingExport else { return }
            pendingExport = nil
            exportStories(selection)
        }) {
            cardPicker
                .nightwellFeatureSheet()
                .presentationDetents([.medium, .large])
        }
        .sheet(item: $sharedImages) { images in
            ShareSheet(items: images.urls.map { $0 as Any })
                .onDisappear {
                    // Keep all exported images until the activity controller closes.
                    try? FileManager.default.removeItem(at: images.directory)
                }
        }
        .alert("Не удалось создать изображения", isPresented: $exportFailed) {
            Button("OK", role: .cancel) {}
        } message: { Text("Попробуй поделиться выбранными карточками ещё раз.") }
    }
    private func changePage(_ offset: Int) {
        withAnimation(reduceMotion ? nil : .easeInOut(duration: 0.25)) { page = min(3, max(0, page + offset)) }
    }
    private var cardPicker: some View {
        ScrollView(showsIndicators: false) {
            VStack(alignment: .leading, spacing: 12) {
                HStack {
                    Text("Выбрать карточки").font(.title3.weight(.semibold))
                    Spacer()
                    Button { choosingCards = false } label: {
                        Image(systemName: "xmark")
                            .font(.system(size: 14, weight: .semibold))
                            .frame(width: 38, height: 38)
                            .nightwellLiquidGlass(19)
                    }.buttonStyle(.plain).accessibilityLabel("Закрыть")
                }
                HStack {
                    Text(period == 7 ? "Неделя" : period == 30 ? "Месяц" : "Год")
                        .font(.subheadline).foregroundStyle(.secondary)
                    Spacer()
                    Button(selectedCards.count == pages.count ? "Снять выбор" : "Выбрать все") {
                        selectedCards = selectedCards.count == pages.count ? [] : Set(pages.indices)
                    }.font(.subheadline.weight(.semibold)).foregroundStyle(appearance.accent)
                }
                ForEach(Array(pages.enumerated()), id: \.offset) { index, item in
                    cardPickerRow(index: index, item: item)
                }
                Button {
                    pendingExport = selectedCards.sorted()
                    choosingCards = false
                } label: {
                    Label("Поделиться · " + String(selectedCards.count), systemImage: "square.and.arrow.up")
                }
                .buttonStyle(NightwellFeatureButtonStyle(primary: true))
                .disabled(selectedCards.isEmpty)
                Text("Каждая карточка отправляется отдельным изображением.")
                    .font(.caption).foregroundStyle(.secondary)
                    .frame(maxWidth: .infinity, alignment: .center)
            }.padding(20)
        }
        .nightwellFeatureBackdrop()
    }

    private func cardPickerRow(index: Int, item: StoryPage) -> some View {
        let selected = selectedCards.contains(index)
        return Button {
            if selected { selectedCards.remove(index) }
            else { selectedCards.insert(index) }
        } label: {
            HStack(spacing: 12) {
                Image(systemName: item.icon)
                    .font(.system(size: 19, weight: .medium))
                    .frame(width: 38, height: 46)
                    .foregroundStyle(appearance.progressTint)
                    .nightwellFeatureCard(10, selected: selected)
                VStack(alignment: .leading, spacing: 4) {
                    Text(item.title).font(.subheadline.weight(.semibold))
                    Text(item.value).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                }
                Spacer(minLength: 4)
                Image(systemName: selected ? "checkmark.circle.fill" : "circle")
                    .font(.title3)
                    .foregroundStyle(selected ? appearance.accent : Color.white.opacity(0.35))
            }
            .padding(9)
            .frame(maxWidth: .infinity, alignment: .leading)
            .nightwellFeatureCard(14, selected: selected)
            .contentShape(Rectangle())
        }.buttonStyle(.plain)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }

    @MainActor private func exportStories(_ selection: [Int]) {
        let items = pages
        let indices = Set(selection).filter { items.indices.contains($0) }.sorted()
        guard !indices.isEmpty, !exporting else { return }
        exporting = true
        defer { exporting = false }
        let directory = FileManager.default.temporaryDirectory
            .appendingPathComponent("Nightwell-Music-Identity-" + UUID().uuidString, isDirectory: true)
        do {
            try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
            var urls: [URL] = []
            for index in indices {
                // Render each original story in display order at 1080 × 1920.
                let card = story(items[index], animated: false)
                    .frame(width: 360, height: 640)
                    .background(Color.black)
                    .environment(\.nightwellAppearance, appearance)
                    .environment(\.terminalPalette, TerminalPalette.persisted)
                    .environment(\.colorScheme, .dark)
                    .environment(\.dynamicTypeSize, .large)
                let renderer = ImageRenderer(content: card)
                renderer.scale = 3
                renderer.proposedSize = ProposedViewSize(width: 360, height: 640)
                guard let data = renderer.uiImage?.pngData() else {
                    throw CocoaError(.fileWriteUnknown)
                }
                let url = directory.appendingPathComponent("Nightwell-Music-Identity-" + String(index + 1) + ".png")
                try data.write(to: url, options: .atomic)
                urls.append(url)
            }
            sharedImages = StoryImages(directory: directory, urls: urls)
        } catch {
            // Do not share a partial selection if any image could not be generated.
            try? FileManager.default.removeItem(at: directory)
            exportFailed = true
        }
    }

    private func story(_ item: StoryPage, animated: Bool) -> some View {
        VStack(spacing: 16) {
            Spacer()
            Image(systemName: item.icon).font(.system(size: 82, weight: .light))
                .scaleEffect(animated && animate && !reduceMotion ? 1.08 : 1)
            Text(item.title).font(.headline).foregroundStyle(.white.opacity(0.75))
            Text(item.value).font(.system(size:42,weight:.bold,design:appearance == .terminal ? .monospaced : .rounded))
                .multilineTextAlignment(.center).minimumScaleFactor(0.45).lineLimit(4)
            Spacer()
            Text("NIGHTWELL MUSIC").font(.caption.weight(.bold)).tracking(3).padding(.bottom, 26)
        }.padding(24).frame(maxWidth: .infinity, maxHeight: .infinity)
        .background {
            if appearance == .vice {
                NightwellViceBackdrop().overlay {
                    LinearGradient(colors: [item.colors.first?.opacity(0.20) ?? .clear, .black.opacity(0.30)],
                                   startPoint: .topLeading, endPoint: .bottomTrailing)
                }
            } else if appearance == .winter {
                NightwellWinterBackdrop()
                    .overlay { NightwellWinterSnow(animated: false) }
            } else if appearance == .terminal {
                TerminalBackdrop(animated: animated)
            } else {
                LinearGradient(colors: [Color(white: 0.22), Color(white: 0.065), .black],
                               startPoint: .topLeading, endPoint: .bottomTrailing)
            }
        }
        .clipShape(RoundedRectangle(cornerRadius: 32)).nightwellThemeChrome(32)
        .onAppear {
            if animated && !reduceMotion { withAnimation(.easeInOut(duration: 2).repeatForever(autoreverses: true)) { animate = true } }
        }
    }
}
