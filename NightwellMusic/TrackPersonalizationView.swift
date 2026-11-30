import SwiftUI

struct TrackPersonalizationView: View {
    @EnvironmentObject private var store: MusicStore
    @Environment(\.dismiss) private var dismiss
    let track: Track
    var playlist: Playlist? = nil
    @State private var sound = TrackSoundProfile()
    @State private var total = 3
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
    private func startIfNeeded() {
        guard !isCurrent else { return }
        let queue = store.clock.queue.contains(where: { $0.id == track.id }) ? store.clock.queue :
            (store.favoriteDisplayTracks.contains(where: { $0.id == track.id }) ? store.favoriteDisplayTracks : [track])
        store.play(track, in: queue)
    }
    private var owner: String { store.account?.id ?? "device" }
    private var duration: Double {
        let value = track.duration ?? 0
        let live = store.clock.id == track.id ? store.clock.duration : 0
        return max(1, value.isFinite ? value : 0, live.isFinite ? live : 0)
    }
    private var isCurrent: Bool { store.clock.id == track.id }

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    Text(track.title).font(.headline)
                    Text(track.artist).foregroundStyle(.secondary)
                }
                Section("Sound Customization") {
                    Toggle("Индивидуальная настройка", isOn: $sound.enabled)
                    if sound.enabled {
                        ForEach(0..<5, id: \.self) { i in
                            VStack(alignment: .leading) {
                                Text(["60 Гц", "250 Гц", "1 кГц", "4 кГц", "12 кГц"][i] + " · " + String(format: "%+.1f дБ", sound.bands[i]))
                                Slider(value: $sound.bands[i], in: -6...6, step: 0.5)
                            }
                        }
                        Text("Скорость " + String(format: "%.2f×", sound.speed))
                        Slider(value: $sound.speed, in: 0.5...2, step: 0.05)
                        HStack {
                            Button("Slowed") { sound.speed = 0.8; sound.pitch = -2 }.buttonStyle(.borderless)
                            Spacer()
                            Button("Speed Up") { sound.speed = 1.25; sound.pitch = 2 }.buttonStyle(.borderless)
                        }
                        Text("Тон " + String(format: "%+.0f", sound.pitch) + " полутонов")
                        Slider(value: $sound.pitch, in: -12...12, step: 1)
                        Text("Громкость " + String(Int(sound.volume * 100)) + "%")
                        Slider(value: $sound.volume, in: 0...1)
                    }
                    Button("Сохранить параметры") { saveSound() }
                    Button("Сбросить параметры") { sound = TrackSoundProfile(); saveSound() }
                    Text("Эквалайзер и тон применяются через аудиодвижок после подготовки файла. Скорость и громкость доступны сразу.").font(.caption).foregroundStyle(.secondary)
                }
                Section("Smart Repeat") {
                    Stepper("Всего воспроизведений: \(total)", value: $total, in: 1...99)
                    Button("Применить умный повтор") {
                        startIfNeeded()
                        NativePlayer.shared.setSmartRepeat(trackID: track.id, total: total)
                        notice = "Повтор настроен для текущего трека"
                    }
                    Button("Отключить умный повтор") {
                        NativePlayer.shared.setSmartRepeat(trackID: track.id, total: 1)
                    }.disabled(!isCurrent)
                }
                Section("Moment") {
                    Text("Начало: " + formatTime(start))
                    Slider(value: $start, in: 0...max(0.1, duration - 1), step: 0.1)
                        .onChange(of: start) { value in end = min(duration, max(end, value + 1)) }
                    Text("Конец: " + formatTime(end))
                    Slider(value: $end, in: 1...max(1.1, duration), step: 0.1)
                        .onChange(of: end) { value in start = max(0, min(start, value - 1)) }
                    TextField("Название момента", text: $name)
                    Toggle("Зацикливать фрагмент", isOn: $loop)
                    Button("Сохранить момент") {
                        let value = TrackMoment(name: name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? "Момент " + formatTime(start) : name, start: start, end: end)
                        guard value.valid else { return }
                        moments.insert(value, at: 0); moments = Array(moments.prefix(50)); saveMoments(); name = ""
                    }.disabled(end - start < 1 || duration <= 1)
                    ForEach(moments) { moment in
                        VStack(alignment: .leading, spacing: 8) {
                            Button {
                                startIfNeeded()
                                NativePlayer.shared.playMoment(moment, trackID: track.id, loop: loop)
                            } label: {
                                Label(moment.name + " · " + formatTime(moment.start) + "–" + formatTime(moment.end), systemImage: "play.circle")
                            }
                            Button("Удалить момент", role: .destructive) {
                                moments.removeAll { $0.id == moment.id }; saveMoments()
                            }.font(.caption)
                        }
                    }
                    Button("Воспроизводить трек целиком") {
                        NativePlayer.shared.clearMoment(trackID: track.id)
                    }.disabled(!isCurrent)
                }
                Section("Smart Replace") {
                    Button(busy ? "Ищем…" : "Найти другую запись") {
                        busy = true; notice = ""
                        Task {
                            candidates = await store.findReplacement(for: track)
                            busy = false
                            if candidates.isEmpty { notice = "Подходящих записей пока нет." }
                        }
                    }.disabled(busy)
                    ForEach(candidates) { candidate in
                        VStack(alignment: .leading, spacing: 8) {
                            Text(candidate.title).font(.headline)
                            Text(candidate.artist + " · " + (candidate.source ?? "Каталог")).font(.caption)
                            Button("Послушать") { store.play(candidate, in: [candidate]) }.buttonStyle(.borderless)
                            if store.likes.contains(track.id) {
                                Button("Заменить в избранном") { replacingPlaylist = false; replacement = candidate }.buttonStyle(.borderless)
                            }
                            if let playlist {
                                Button("Заменить в «" + playlist.name + "»") { replacingPlaylist = true; replacement = candidate }.buttonStyle(.borderless)
                            }
                        }
                    }
                    Text("Замена только после подтверждения. Скачанные файлы и остальные плейлисты не изменяются.").font(.caption).foregroundStyle(.secondary)
                }
                if !notice.isEmpty { Section { Text(notice).font(.caption) } }
            }
            .navigationTitle("Настройки трека")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Готово") { dismiss() } } }
            .preferredColorScheme(.dark)
            .confirmationDialog(replacingPlaylist ? "Заменить запись в плейлисте?" : "Заменить запись в избранном?", isPresented: Binding(get: { replacement != nil }, set: { if !$0 { replacement = nil } }), titleVisibility: .visible) {
                Button("Заменить") {
                    guard let next = replacement else { return }
                    replacement = nil
                    Task {
                        let ok: Bool
                        if replacingPlaylist, let playlist {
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
        }
    }
    private func saveSound() {
        TrackPersonalization.save(sound, origin: store.origin, owner: owner, id: track.id)
        NativePlayer.shared.setTrackSound(sound, trackID: track.id)
        notice = "Параметры сохранены"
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
