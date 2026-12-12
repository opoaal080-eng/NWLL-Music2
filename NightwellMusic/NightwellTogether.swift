import Foundation
import SwiftUI
import UIKit
#if NW_RUST_CORE
import NightwellCore
#endif

// Mirrors the existing Nightwell "together" room protocol used by Windows.
struct TogetherMember: Decodable {
    init(from decoder: Decoder) throws {}
}

struct TogetherRoomState: Decodable {
    let code: String
    let members: [TogetherMember]
    let queue: [Track]
    let track: Track?
    let playing: Bool
    let position_ms: Double
    let server_time_ms: Double
    let updated_at_ms: Double
    let allow_control: Bool?
}

private struct TogetherRoomResponse: Decodable {
    let room: TogetherRoomState
}

enum TogetherRhythm {
    static func diverse(_ tracks: [Track], excluding: Set<String> = [], limit: Int = 5) -> [Track] {
        #if NW_RUST_CORE
        guard limit > 0 else { return [] }
        var tokens = RustLogicTokens()
        let excluded = tokens.tokens(Array(excluding))
        let rows = tracks.enumerated().map { entry -> NWTogetherRow in
            let track = entry.element
            let artist = RecommendationOrder.key(track.artist)
            return NWTogetherRow(id: tokens.token(track.id),
                artist: artist.isEmpty ? 0 : tokens.token(artist),
                offset: entry.offset, invalid: track.id.isEmpty || track.id.hasPrefix("local_"))
        }
        var result = [Int](repeating: 0, count: min(limit, rows.count))
        let count = rows.withUnsafeBufferPointer { input in
            excluded.withUnsafeBufferPointer { skip in
                result.withUnsafeMutableBufferPointer { output in
                    nw_together_diverse(input.baseAddress, input.count, skip.baseAddress, skip.count,
                        output.baseAddress, output.count)
                }
            }
        }
        return result.prefix(count).map { tracks[$0] }
        #else
        var seen = excluding
        let available = tracks.filter {
            !$0.id.isEmpty && !$0.id.hasPrefix("local_") && seen.insert($0.id).inserted
        }
        var artists = Set<String>()
        var first: [Track] = [], rest: [Track] = []
        for track in available {
            let artist = RecommendationOrder.key(track.artist)
            if !artist.isEmpty && artists.insert(artist).inserted { first.append(track) }
            else { rest.append(track) }
        }
        return Array((first + rest).prefix(max(0, limit)))
        #endif
    }

    static func seedArtists(_ tracks: [Track]) -> [String] {
        #if NW_RUST_CORE
        let names = tracks.reversed().map(\.artist).map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
        var tokens = RustLogicTokens()
        let ids = names.map { name in name.isEmpty ? 0 : tokens.token(RecommendationOrder.key(name)) }
        var out = [Int](repeating: 0, count: min(5, names.count))
        let count = ids.withUnsafeBufferPointer { input in
            out.withUnsafeMutableBufferPointer { output in
                nw_together_seeds(input.baseAddress, input.count, output.baseAddress, output.count)
            }
        }
        return out.prefix(count).map { names[$0] }
        #else
        var seen = Set<String>()
        return Array(tracks.reversed().map(\.artist)
            .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
            .filter { !$0.isEmpty && seen.insert(RecommendationOrder.key($0)).inserted }.prefix(5))
        #endif
    }
}

@MainActor final class NightwellTogetherSession: ObservableObject {
    @Published private(set) var room: TogetherRoomState?
    @Published private(set) var busy = false
    @Published private(set) var status = "Нет активной комнаты"
    @Published var error: String?
    @Published private(set) var rhythmBusy = false
    @Published private(set) var rhythmNotice = ""
    private var rhythmGeneration = UUID()

    private var pollTask: Task<Void, Never>?
    private var roomOwnerID: String?

    var code: String { room?.code ?? "" }
    var joined: Bool { room != nil }

    static func invitationCode(from raw: String, origin: URL) -> String? {
        let value = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        let candidate: String
        if let components = URLComponents(string: value), let scheme = components.scheme {
            if scheme == "https", components.host?.lowercased() == origin.host?.lowercased() {
                candidate = components.queryItems?.first(where: { $0.name == "together" })?.value ?? ""
            } else if scheme == "nightwell", components.host == "together" {
                candidate = components.path.trimmingCharacters(in: CharacterSet(charactersIn: "/"))
            } else {
                return nil
            }
        } else {
            candidate = value
        }
        #if NW_RUST_CORE
        let codeBytes = Array(candidate.utf8)
        guard codeBytes.withUnsafeBufferPointer({ nw_together_code($0.baseAddress, $0.count) }) else { return nil }
        #else
        guard candidate.count == 24,
              candidate.allSatisfy({ $0.isASCII && ($0.isLetter || $0.isNumber || $0 == "-" || $0 == "_") })
        else { return nil }
        #endif
        return candidate
    }

    func invitationURL(origin: URL) -> URL? {
        guard !code.isEmpty,
              var components = URLComponents(url: origin, resolvingAgainstBaseURL: false) else { return nil }
        components.path = "/"
        components.queryItems = [URLQueryItem(name: "together", value: code)]
        return components.url
    }

    func create(store: MusicStore) async {
        guard let account = store.account else { store.authPresented = true; return }
        busy = true
        defer { busy = false }
        do {
            let response: TogetherRoomResponse = try await store.api.request(
                "/api/together/rooms", method: "POST", timeout: 12
            )
            activate(response.room, accountID: account.id, store: store)
            if !store.clock.id.isEmpty {
                await command("track", trackID: store.clock.id, store: store)
            }
        } catch {
            self.error = "Не удалось создать комнату: " + error.localizedDescription
        }
    }

    func join(_ input: String, store: MusicStore) async {
        guard let account = store.account else { store.authPresented = true; return }
        guard let nextCode = Self.invitationCode(from: input, origin: store.origin) else {
            error = "Вставь ссылку приглашения или код комнаты из 24 символов."
            return
        }
        busy = true
        defer { busy = false }
        do {
            let response: TogetherRoomResponse = try await store.api.request(
                "/api/together/rooms/" + nextCode + "/join", method: "POST", timeout: 12
            )
            activate(response.room, accountID: account.id, store: store)
        } catch {
            self.error = "Не удалось подключиться: " + error.localizedDescription
        }
    }

    private func activate(_ newRoom: TogetherRoomState, accountID: String, store: MusicStore) {
        pollTask?.cancel()
        rhythmGeneration = UUID(); rhythmBusy = false; rhythmNotice = ""
        roomOwnerID = accountID
        apply(newRoom, store: store)
        let expectedCode = newRoom.code
        pollTask = Task { [weak self, weak store] in
            guard let self, let store else { return }
            while !Task.isCancelled && self.code == expectedCode {
                do { try await Task.sleep(nanoseconds: 1_500_000_000) }
                catch { return }
                guard !Task.isCancelled, self.code == expectedCode,
                      store.account?.id == accountID else { break }
                await self.refresh(store: store)
            }
            if store.account?.id != accountID { self.clearLocalRoom() }
        }
    }

    func refresh(store: MusicStore) async {
        guard !code.isEmpty else { return }
        do {
            let response: TogetherRoomResponse = try await store.api.request(
                "/api/together/rooms/" + code, timeout: 8
            )
            guard response.room.code == code else { return }
            apply(response.room, store: store)
        } catch {
            status = "Связь с комнатой потеряна. Переподключаемся."
        }
    }

    private func apply(_ next: TogetherRoomState, store: MusicStore) {
        guard roomOwnerID == store.account?.id else { return }
        room = next
        status = "Участников: \(next.members.count)"
        guard let track = next.track else { return }

        #if NW_RUST_CORE
        let positionMS = nw_together_position(next.position_ms, next.server_time_ms, next.updated_at_ms, next.playing)
        #else
        let base = next.position_ms.isFinite ? min(86_400_000, max(0, next.position_ms)) : 0
        let difference = next.server_time_ms - next.updated_at_ms
        let elapsed = next.playing && difference.isFinite ? min(86_400_000, max(0, difference)) : 0
        let positionMS = min(86_400_000, base + elapsed)
        #endif
        let expectedSeconds = positionMS / 1000.0
        if store.clock.id != track.id {
            var allTracks = next.queue
            if !allTracks.contains(where: { $0.id == track.id }) {
                allTracks.insert(track, at: 0)
            }
            NativePlayer.shared.prepare([
                "id": track.id,
                "queue": allTracks.map(\.dictionary),
                "account": store.account?.id ?? "device",
                "position": positionMS,
                "wave": false
            ], origin: store.origin, cookies: HTTPCookieStorage.shared.cookies(for: store.origin) ?? [])
            if next.playing { NativePlayer.shared.play() }
        } else {
            // Do not seek on small fluctuations: constant seeking causes stutters.
            #if NW_RUST_CORE
            let needsSeek = nw_together_seek(store.clock.position, expectedSeconds)
            #else
            let needsSeek = abs(store.clock.position - expectedSeconds) > 1.5
            #endif
            if needsSeek {
                NativePlayer.shared.seek(expectedSeconds)
            }
            if next.playing && !store.clock.playing {
                NativePlayer.shared.play()
            } else if !next.playing && store.clock.playing {
                NativePlayer.shared.pause()
            }
        }
    }

    func command(_ action: String, trackID: String? = nil, positionSeconds: Double? = nil,
                 store: MusicStore) async {
        guard !code.isEmpty else { return }
        var payload: [String: Any] = ["action": action]
        if let trackID { payload["track_id"] = trackID }
        if let positionSeconds, positionSeconds.isFinite {
            payload["position_ms"] = Int64(min(86_400, max(0, positionSeconds)) * 1000)
        }
        do {
            let _: OK = try await store.api.request(
                "/api/together/rooms/" + code + "/command",
                method: "POST", body: payload, timeout: 9
            )
            await refresh(store: store)
        } catch {
            self.error = "Не удалось управлять комнатой: " + error.localizedDescription
        }
    }

    func addCurrent(store: MusicStore) async {
        await add(trackID: store.clock.id, store: store)
    }

    /// Adds the selected track, not necessarily the one playing locally.
    func add(trackID: String, store: MusicStore) async {
        guard joined, !trackID.isEmpty else { return }
        do {
            let _: OK = try await store.api.request(
                "/api/together/rooms/" + code + "/queue", method: "POST",
                body: ["track_id": trackID], timeout: 10
            )
            await refresh(store: store)
        } catch {
            self.error = "Не удалось добавить трек: " + error.localizedDescription
        }
    }

    func tastePreview(store: MusicStore) -> [Track] {
        guard let owner = store.account?.id, let room else { return [] }
        let history = MusicIdentityHistory.shared.snapshot(origin: store.origin, owner: owner)
        let favorites = store.favoriteDisplayTracks
        let known = Dictionary((favorites + store.catalog + store.clock.queue).map { ($0.id, $0) },
                               uniquingKeysWith: { first, _ in first })
        let ranked = ListeningLibrary.ranked(history, days: 30).compactMap {
            ListeningLibrary.track($0, known: known, downloaded: [:], online: true)
        }
        let existing = Set(room.queue.map(\.id) + [room.track?.id ?? ""])
        return TogetherRhythm.diverse((ranked + favorites).filter {
            !store.isRecommendationHidden($0) && !store.isArtistHidden($0)
        }, excluding: existing, limit: 3)
    }

    func contributeTaste(_ selected: [Track], store: MusicStore) async {
        guard joined, !rhythmBusy, let owner = store.account?.id else { return }
        let token = UUID(), expectedCode = code, origin = store.origin
        rhythmGeneration = token; rhythmBusy = true; rhythmNotice = ""
        defer { if rhythmGeneration == token { rhythmBusy = false } }
        let tracks = TogetherRhythm.diverse(selected, limit: 3)
        await appendRhythm(tracks, code: expectedCode, owner: owner, origin: origin, token: token, store: store)
    }

    func generateTogetherRhythm(store: MusicStore) async {
        guard let room, room.members.count >= 2, !rhythmBusy, let owner = store.account?.id else { return }
        let token = UUID(), expectedCode = code, origin = store.origin
        let seeds = room.queue + (room.track.map { [$0] } ?? [])
        let artists = TogetherRhythm.seedArtists(seeds)
        guard !artists.isEmpty else { rhythmNotice = "Сначала добавьте любимые треки в комнату."; return }
        rhythmGeneration = token; rhythmBusy = true; rhythmNotice = ""
        defer { if rhythmGeneration == token { rhythmBusy = false } }
        let excluded = Set(seeds.map(\.id))
        var query = URLComponents()
        query.path = "/api/wave"
        query.queryItems = [URLQueryItem(name: "artists", value: artists.joined(separator: ",")),
                            URLQueryItem(name: "exclude", value: seeds.suffix(100).map(\.id).joined(separator: ","))]
        guard let path = query.string else { return }
        do {
            let response: TrackResult = try await store.api.request(path, timeout: 15)
            guard rhythmGeneration == token, code == expectedCode, store.account?.id == owner, store.origin == origin else { return }
            let candidates = TogetherRhythm.diverse(response.tracks.filter {
                !store.isRecommendationHidden($0) && !store.isArtistHidden($0)
            }, excluding: excluded, limit: 10)
            guard !candidates.isEmpty else { rhythmNotice = "Новых треков пока не найдено."; return }
            await appendRhythm(candidates, code: expectedCode, owner: owner, origin: origin, token: token, store: store)
        } catch {
            if rhythmGeneration == token { rhythmNotice = "Не удалось получить общую подборку: " + error.localizedDescription }
        }
    }

    private func appendRhythm(_ tracks: [Track], code expectedCode: String, owner: String, origin: URL,
                              token: UUID, store: MusicStore) async {
        func current() -> Bool {
            rhythmGeneration == token && code == expectedCode && store.account?.id == owner && store.origin == origin
        }
        let client = store.api
        let path = "/api/together/rooms/" + expectedCode + "/queue"
        let existing = Set((room?.queue ?? []).map(\.id) + [room?.track?.id ?? ""])
        let wanted = tracks.filter { !existing.contains($0.id) }
        guard !wanted.isEmpty else { rhythmNotice = "Эти треки уже в комнате."; return }
        for track in wanted {
            guard current(), !Task.isCancelled else { return }
            do {
                let _: OK = try await client.request(path, method: "POST", body: ["track_id": track.id], timeout: 10)
            } catch { break }
        }
        guard current() else { return }
        do {
            let verified: TogetherRoomResponse = try await client.request("/api/together/rooms/" + expectedCode, timeout: 8)
            guard current(), verified.room.code == expectedCode else { return }
            apply(verified.room, store: store)
            let confirmed = Set(verified.room.queue.map(\.id) + [verified.room.track?.id ?? ""])
            let count = wanted.filter { confirmed.contains($0.id) }.count
            rhythmNotice = "В общей очереди: " + String(count) + " из " + String(wanted.count)
        } catch {
            if current() { rhythmNotice = "Не удалось подтвердить добавление. Проверь общую очередь." }
        }
    }

    func allowGuestControl(_ enabled: Bool, store: MusicStore) async {
        guard !code.isEmpty else { return }
        do {
            let _: OK = try await store.api.request(
                "/api/together/rooms/" + code + "/settings", method: "POST",
                body: ["allow_control": enabled], timeout: 9
            )
            await refresh(store: store)
        } catch {
            self.error = "Не удалось изменить права: " + error.localizedDescription
        }
    }

    func leave(store: MusicStore) async {
        let oldCode = code
        clearLocalRoom()
        guard !oldCode.isEmpty else { return }
        do {
            let _: OK = try await store.api.request(
                "/api/together/rooms/" + oldCode + "/leave", method: "POST", timeout: 8
            )
        } catch {
            self.error = "Не удалось уведомить сервер о выходе: " + error.localizedDescription
        }
    }

    func clearLocalRoom() {
        pollTask?.cancel()
        pollTask = nil
        rhythmGeneration = UUID(); rhythmBusy = false; rhythmNotice = ""
        room = nil
        roomOwnerID = nil
        status = "Нет активной комнаты"
    }
}

struct NightwellTogetherSheet: View {
    @Environment(\.nightwellAppearance) private var appearance
    @ObservedObject var session: NightwellTogetherSession
    @ObservedObject var store: MusicStore
    @Environment(\.dismiss) private var dismiss
    @State private var inviteInput = ""
    @State private var tasteExpanded = false
    @State private var tasteCandidates: [Track] = []
    @State private var tasteSelected = Set<String>()

    private func action(_ title: String, icon: String, busy: Bool = false,
                        run: @escaping () async -> Void) -> some View {
        Button {
            Task { await run() }
        } label: {
            HStack(spacing: 12) {
                Image(systemName: icon).frame(width: 24)
                Text(title)
                Spacer(minLength: 4)
                if busy { ProgressView().tint(appearance.accent) }
            }
            .font(.system(size: 15, weight: .semibold))
            .padding(16)
            .foregroundStyle(.white)
            .nightwellFeatureCard(16)
        }
        .buttonStyle(.plain)
        .disabled(busy)
    }

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    Text("Музыка в синхроне с друзьями, без чата. Пригласи по ссылке или присоединись к комнате.")
                        .font(.subheadline)
                        .foregroundStyle(.white.opacity(0.68))

                    if store.account == nil {
                        action("Войти, чтобы слушать вместе", icon: "person.crop.circle") {
                            dismiss()
                            store.authPresented = true
                        }
                    } else if !session.joined {
                        action("Создать комнату", icon: "plus.circle.fill", busy: session.busy) {
                            await session.create(store: store)
                        }
                        TextField("Ссылка приглашения или код комнаты", text: $inviteInput)
                            .textInputAutocapitalization(.never)
                            .autocorrectionDisabled()
                            .textFieldStyle(.plain)
                            .font(.system(size: 15))
                            .padding(16)
                            .nightwellFeatureCard(16)
                        action("Присоединиться", icon: "person.2.fill", busy: session.busy) {
                            await session.join(inviteInput, store: store)
                        }
                    } else {
                        HStack {
                            Image(systemName: "person.2.wave.2")
                            Text(session.status)
                            Spacer(minLength: 0)
                        }
                        .font(.subheadline)
                        .foregroundStyle(.white.opacity(0.80))

                        Text("Комната \(session.code)")
                            .font(.system(size: 12, design: .monospaced))
                            .foregroundStyle(.white.opacity(0.48))
                            .textSelection(.enabled)

                        if let url = session.invitationURL(origin: store.origin) {
                            ShareLink(item: url) {
                                Label("Пригласить по ссылке", systemImage: "square.and.arrow.up")
                                    .frame(maxWidth: .infinity, alignment: .leading)
                                    .padding(16)
                                    .nightwellFeatureCard(16)
                            }
                            .tint(appearance.accent)
                            action("Скопировать приглашение", icon: "doc.on.doc") {
                                UIPasteboard.general.url = url
                            }
                        }

                        if let track = session.room?.track {
                            VStack(alignment: .leading, spacing: 5) {
                                Text("Сейчас звучит").font(.caption).foregroundStyle(.secondary)
                                NightwellMarquee(track.title).font(.headline)
                                NightwellMarquee(track.artist).font(.subheadline).foregroundStyle(.secondary)
                            }
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .padding(16)
                            .nightwellFeatureCard(16)
                        }
                        HStack(spacing: 12) {
                            Button {
                                Task { await session.command("previous", store: store) }
                            } label: {
                                Image(systemName: "backward.end.fill")
                                    .frame(maxWidth: .infinity, minHeight: 52)
                            }
                            Button {
                                Task { await session.command(session.room?.playing == true ? "pause" : "play", store: store) }
                            } label: {
                                Image(systemName: session.room?.playing == true ? "pause.fill" : "play.fill")
                                    .frame(maxWidth: .infinity, minHeight: 52)
                            }
                            Button {
                                Task { await session.command("next", store: store) }
                            } label: {
                                Image(systemName: "forward.end.fill")
                                    .frame(maxWidth: .infinity, minHeight: 52)
                            }
                        }
                        .buttonStyle(.plain)
                        .font(.system(size: 19))
                        .nightwellFeatureCard(16)

                        DisclosureGroup(isExpanded: $tasteExpanded) {
                            VStack(alignment: .leading, spacing: 10) {
                                Text("Каждый участник может поделиться тремя любимыми треками. Общая подборка строится по музыке в комнате, а не по чужой личной истории.")
                                    .font(.caption).foregroundStyle(.secondary)
                                Button {
                                    tasteCandidates = session.tastePreview(store: store)
                                    tasteSelected = Set(tasteCandidates.map(\.id))
                                } label: { Label("Подобрать мои треки", systemImage: "heart") }
                                    .disabled(session.rhythmBusy)
                                ForEach(tasteCandidates) { track in
                                    Button {
                                        if tasteSelected.contains(track.id) { tasteSelected.remove(track.id) }
                                        else { tasteSelected.insert(track.id) }
                                    } label: {
                                        HStack {
                                            Image(systemName: tasteSelected.contains(track.id) ? "checkmark.circle.fill" : "circle").foregroundStyle(tasteSelected.contains(track.id) ? appearance.accent : Color.white.opacity(0.45))
                                            VStack(alignment: .leading, spacing: 3) {
                                                NightwellMarquee(track.title)
                                                NightwellMarquee(track.artist).font(.caption).foregroundStyle(.secondary)
                                            }
                                            Spacer()
                                        }.padding(.vertical, 4)
                                    }.buttonStyle(.plain).disabled(session.rhythmBusy)
                                }
                                Button("Добавить выбранные в комнату") {
                                    let selected = tasteCandidates.filter { tasteSelected.contains($0.id) }
                                    Task { await session.contributeTaste(selected, store: store) }
                                }.disabled(tasteSelected.isEmpty || session.rhythmBusy)
                                action("Создать совместный ритм", icon: "waveform.path", busy: session.rhythmBusy) {
                                    await session.generateTogetherRhythm(store: store)
                                }.disabled((session.room?.members.count ?? 0) < 2)
                                if !session.rhythmNotice.isEmpty {
                                    Text(session.rhythmNotice).font(.caption).foregroundStyle(.secondary)
                                }
                            }.padding(.top, 12)
                        } label: {
                            Label("Совместный ритм", systemImage: "waveform.path")
                                .font(.headline).foregroundStyle(appearance.accent)
                        }.padding(16).nightwellFeatureCard(16)
                        .onChange(of: session.code) { _, _ in
                            tasteCandidates = []; tasteSelected = []; tasteExpanded = false
                        }
                        action("Добавить текущий трек в общую очередь", icon: "text.badge.plus") {
                            await session.addCurrent(store: store)
                        }
                        if let entries = session.room?.queue, !entries.isEmpty {
                            Text("Общая очередь").font(.headline).padding(.top, 6)
                            ForEach(entries) { track in
                                Button {
                                    Task { await session.command("track", trackID: track.id, store: store) }
                                } label: {
                                    HStack(spacing: 10) {
                                        Image(systemName: "music.note")
                                        VStack(alignment: .leading, spacing: 3) {
                                            NightwellMarquee(track.title)
                                            NightwellMarquee(track.artist).font(.caption).foregroundStyle(.secondary)
                                        }
                                        Spacer(minLength: 0)
                                    }
                                    .padding(12)
                                    .nightwellFeatureCard(12)
                                }
                                .buttonStyle(.plain)
                            }
                        }
                        action("Разрешить управление участникам", icon: "person.2") {
                            await session.allowGuestControl(true, store: store)
                        }
                        action("Управляет только ведущий", icon: "lock") {
                            await session.allowGuestControl(false, store: store)
                        }
                        action("Выйти из комнаты", icon: "rectangle.portrait.and.arrow.right") {
                            await session.leave(store: store)
                        }
                    }
                }
                .padding(20)
            }
            .nightwellFeatureBackdrop()
            .toolbarBackground(.hidden, for: .navigationBar)
            .navigationTitle("Слушать вместе")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    Button("Закрыть") { dismiss() }.foregroundStyle(.white)
                }
            }
            .alert("Слушать вместе", isPresented: Binding(
                get: { session.error != nil },
                set: { if !$0 { session.error = nil } }
            )) {
                Button("Понятно") { session.error = nil }
            } message: {
                Text(session.error ?? "")
            }
        }
        .preferredColorScheme(.dark)
        .tint(appearance.accent)
        .presentationDetents([.large])
        .presentationDragIndicator(.visible)
    }
}
