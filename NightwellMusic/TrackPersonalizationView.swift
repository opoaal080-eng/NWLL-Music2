import SwiftUI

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
                    .background(.white.opacity(0.06), in: RoundedRectangle(cornerRadius: 13))
                    .accessibilityLabel("Количество воспроизведений")
                    .onChange(of: countText) { value in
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
                    .background(.white, in: Capsule()).foregroundStyle(.black)
            }.buttonStyle(.plain).disabled(!valid).opacity(valid ? 1 : 0.4)
        }
        .padding(16).frame(width: 258)
        .foregroundStyle(.white).preferredColorScheme(.dark)
        .presentationCompactAdaptation(.popover)
    }
    private func counterButton(_ icon: String, disabled: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: icon).font(.system(size: 19, weight: .medium))
                .frame(width: 44, height: 44)
                .background(.white.opacity(0.10), in: Circle())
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
    @State private var replacingPlaylist = false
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
                            Text(track.title).font(.subheadline.weight(.semibold)).lineLimit(1)
                            Text(track.artist).font(.caption).foregroundStyle(.secondary).lineLimit(1)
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
        .background {
            NightwellThemedBackground { Color(white: 0.075) }.ignoresSafeArea()
        }
        .tint(appearance.accent)
        .preferredColorScheme(.dark)
        .presentationDetents(tool == .sound ? [.large] : [.medium, .large])
        .presentationDragIndicator(.visible)
        .presentationCornerRadius(30)
        .confirmationDialog(replacingPlaylist ? "Заменить запись в плейлисте?" : "Заменить запись в избранном?", isPresented: Binding(get: { replacement != nil }, set: { if !$0 { replacement = nil } }), titleVisibility: .visible) {
            Button("Заменить") {
                guard let next = replacement else { return }
                replacement = nil
                let inPlaylist = replacingPlaylist
                Task {
                    let ok: Bool
                    if inPlaylist, let playlist {
                        ok = await store.replacePlaylistTrack(track, with: next, playlist: playlist)
                    } else { ok = await store.replaceFavorite(track, with: next) }
                    notice = ok ? "Запись заменена" : "Замена не подтверждена сервером"
                }
            }
            Button("Отмена", role: .cancel) { replacement = nil }
        }
        .onAppear {
            sound = TrackPersonalization.sound(origin: store.origin, owner: owner, id: track.id)
            moments = TrackPersonalization.moments(origin: store.origin, owner: owner, id: track.id)
            end = min(15, duration)
        }
        .task {
            if tool == .replacement { await searchReplacement() }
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
                Text("Эквалайзер").font(.subheadline.weight(.semibold))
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
                .background(.white.opacity(selected ? 0.20 : 0.06), in: Capsule())
        }.buttonStyle(.plain)
    }

    private var momentPanel: some View {
        VStack(alignment: .leading, spacing: 16) {
            VStack(spacing: 8) {
                parameter("Начало", formatTime(start), value: $start, range: 0...max(0.1, duration - 1), step: 0.1)
                    .onChange(of: start) { value in end = min(duration, max(end, value + 1)) }
                parameter("Конец", formatTime(end), value: $end, range: 1...max(1.1, duration), step: 0.1)
                    .onChange(of: end) { value in start = max(0, min(start, value - 1)) }
                HStack {
                    Text("Фрагмент").foregroundStyle(.secondary)
                    Spacer()
                    Text(formatTime(max(0, end - start))).monospacedDigit()
                }.font(.caption)
            }.padding(14).background(.white.opacity(0.05), in: RoundedRectangle(cornerRadius: 18))
            TextField("Название момента (необязательно)", text: $name)
                .font(.subheadline).padding(12)
                .background(.white.opacity(0.06), in: RoundedRectangle(cornerRadius: 12))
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
            ForEach(candidates) { candidate in
                HStack(spacing: 10) {
                    Cover(track: candidate, origin: store.origin, pixelWidth: 120)
                        .frame(width: 44, height: 44).clipShape(RoundedRectangle(cornerRadius: 9))
                    VStack(alignment: .leading, spacing: 3) {
                        Text(candidate.title).font(.subheadline.weight(.medium)).lineLimit(1)
                        Text(candidate.artist + " · " + (candidate.source ?? "Каталог")).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                    }
                    Spacer(minLength: 0)
                    Button { store.play(candidate, in: [candidate]) } label: {
                        Image(systemName: "play.circle").font(.title2)
                    }.buttonStyle(.plain).accessibilityLabel("Послушать")
                    if store.likes.contains(track.id) || playlist != nil {
                        Menu {
                            if store.likes.contains(track.id) {
                                Button("В избранном") { replacingPlaylist = false; replacement = candidate }
                            }
                            if let playlist {
                                Button("В «" + playlist.name + "»") { replacingPlaylist = true; replacement = candidate }
                            }
                        } label: { Image(systemName: "arrow.triangle.2.circlepath").font(.body).frame(width: 34, height: 44) }
                        .accessibilityLabel("Заменить")
                    }
                }.padding(.vertical, 5)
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
                .padding(.vertical, 13).background(.white, in: Capsule()).foregroundStyle(.black)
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
    @EnvironmentObject private var store: MusicStore
    @Environment(\.dismiss) private var dismiss
    @State private var period = 0
    @State private var history: [MusicIdentityEntry] = []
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
        NavigationStack {
            List {
                Picker("Период", selection: $period) {
                    Text("Всё время").tag(0); Text("Месяц").tag(1); Text("Год").tag(2)
                }.pickerStyle(.segmented)
                Section("Твоя музыка") {
                    LabeledContent("Время", value: String(format: "%.1f ч", seconds / 3600))
                    LabeledContent("Прослушивания", value: String(selected.reduce(0) { $0 + $1.plays }))
                    LabeledContent("Разные треки", value: String(Set(selected.map(\.trackID)).count))
                }
                Section("Активность за последние 7 дней") {
                    ForEach(0..<7, id: \.self) { day in
                        let date = Calendar.current.date(byAdding: .day, value: day - 6, to: Calendar.current.startOfDay(for: Date())) ?? Date()
                        let amount = selected.filter { Calendar.current.isDate($0.day, inSameDayAs: date) }.reduce(0) { $0 + $1.seconds }
                        HStack {
                            Text(date.formatted(.dateTime.weekday(.abbreviated))).frame(width: 42, alignment: .leading)
                            ProgressView(value: min(1, amount / 3600))
                            Text(String(Int(amount / 60)) + " мин").font(.caption)
                        }
                    }
                }
                Section("Любимые исполнители") {
                    ForEach(Array(artists.prefix(10)), id: \.0) { item in
                        LabeledContent(item.0, value: String(Int(item.1 / 60)) + " мин")
                    }
                    if artists.isEmpty { Text("Пока нет данных") }
                }
                Section("Любимые треки") {
                    ForEach(Array(Dictionary(grouping: selected, by: \.trackID).values
                        .compactMap { group -> MusicIdentityEntry? in
                            guard var item = group.first else { return nil }
                            item.seconds = group.reduce(0) { $0 + $1.seconds }
                            return item
                        }.sorted { $0.seconds > $1.seconds }.prefix(10))) { entry in
                        VStack(alignment: .leading) {
                            Text(entry.title)
                            Text(entry.artist + " · " + String(Int(entry.seconds / 60)) + " мин")
                                .font(.caption).foregroundStyle(.secondary)
                        }
                    }
                }
                Section("Достижения") {
                    Label("Первый час", systemImage: seconds >= 3600 ? "checkmark.seal.fill" : "lock")
                    Label("100 треков", systemImage: Set(selected.map(\.trackID)).count >= 100 ? "checkmark.seal.fill" : "lock")
                }
                Text("Статистика собирается на этом устройстве с момента установки обновления, включая офлайн.").font(.caption).foregroundStyle(.secondary)
            }
            .navigationTitle("Music Identity")
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button("Готово") { dismiss() } } }
            .preferredColorScheme(.dark)
            .onAppear { history = MusicIdentityHistory.shared.snapshot(origin: store.origin, owner: store.account?.id ?? "device") }
        }
    }
}
