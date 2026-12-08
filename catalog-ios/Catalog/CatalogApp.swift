import SwiftUI
import PhotosUI
import UIKit

struct CatalogError: LocalizedError {
    var message: String
    var errorDescription: String? { message }
}
struct Card: Identifiable {
    let track: [String: Any]
    let original: [String: Any]
    let overrides: [String: Any]
    let revision: Int
    var id: String { track["id"] as? String ?? "" }
    init(_ json: [String: Any]) {
        track = json["track"] as? [String: Any] ?? [:]
        original = json["original"] as? [String: Any] ?? [:]
        overrides = json["override"] as? [String: Any] ?? [:]
        revision = json["revision"] as? Int ?? 0
    }
    var title: String { track["title"] as? String ?? "Без названия" }
    var artist: String { track["artist"] as? String ?? "" }
    var explicit: Bool { track["explicit"] as? Bool == true }
}
@MainActor final class CatalogAPI: ObservableObject {
    private let origin = URL(string: "https://music.nightwell.fun")!
    private var session = URLSession(configuration: .ephemeral)
    private var csrf = ""
    @Published var loggedIn = false
    @Published var challenge: String?
    let prefix = "/api/admin/catalog-cms"
    func request(_ path: String, method: String = "GET", body: [String: Any]? = nil, query: [URLQueryItem] = [], upload: Data? = nil) async throws -> [String: Any] {
        var components = URLComponents(url: origin, resolvingAgainstBaseURL: false)!
        components.path = path; components.queryItems = query.isEmpty ? nil : query
        guard let url = components.url else { throw CatalogError(message: "Некорректный адрес") }
        var r = URLRequest(url: url); r.httpMethod = method; r.timeoutInterval = 45
        r.setValue(csrf, forHTTPHeaderField: "X-CSRF-Token")
        if let upload {
            let boundary = UUID().uuidString
            r.setValue("multipart/form-data; boundary=\(boundary)", forHTTPHeaderField: "Content-Type")
            var data = Data("--\(boundary)\r\nContent-Disposition: form-data; name=\"image\"; filename=\"photo.jpg\"\r\nContent-Type: image/jpeg\r\n\r\n".utf8)
            data.append(upload); data.append(Data("\r\n--\(boundary)--\r\n".utf8)); r.httpBody = data
        } else if let body {
            r.setValue("application/json", forHTTPHeaderField: "Content-Type")
            r.httpBody = try JSONSerialization.data(withJSONObject: body)
        }
        let (data, response) = try await session.data(for: r)
        guard let http = response as? HTTPURLResponse else { throw CatalogError(message: "Нет ответа сервера") }
        let json = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] ?? [:]
        guard (200..<300).contains(http.statusCode) else {
            if http.statusCode == 401 && loggedIn { loggedIn = false; csrf = "" }
            throw CatalogError(message: json["detail"] as? String ?? json["error"] as? String ?? "HTTP \(http.statusCode)")
        }
        return json
    }
    func login(email: String, password: String, code: String) async throws {
        let body: [String: Any]
        if let challenge { body = ["challenge_id": challenge, "code": code] }
        else { body = ["email": email, "password": password, "supports_email_codes": true] }
        let result = try await request("/api/login", method: "POST", body: body)
        if let c = result["challenge"] as? [String: Any], let id = c["id"] as? String { challenge = id; return }
        let identity = try await request("/api/me")
        guard let user = identity["user"] as? [String: Any], user["is_admin"] as? Bool == true, let token = identity["csrf"] as? String else {
            session.invalidateAndCancel(); session = URLSession(configuration: .ephemeral); challenge = nil
            throw CatalogError(message: "Нужны права администратора Nightwell Music")
        }
        csrf = token; challenge = nil; loggedIn = true
    }
    func logout() async {
        _ = try? await request("/api/logout", method: "POST", body: [:]); session.invalidateAndCancel(); session = URLSession(configuration: .ephemeral); csrf = ""; loggedIn = false; challenge = nil
    }
    func image(_ item: PhotosPickerItem) async throws -> String {
        guard let data = try await item.loadTransferable(type: Data.self), let image = UIImage(data: data), image.size.width > 0, image.size.height > 0 else { throw CatalogError(message: "Не удалось открыть фото") }
        let scale = min(1, 1500 / max(image.size.width, image.size.height))
        let size = CGSize(width: image.size.width * scale, height: image.size.height * scale)
        let format = UIGraphicsImageRendererFormat(); format.scale = 1
        let resized = UIGraphicsImageRenderer(size: size, format: format).image { _ in image.draw(in: CGRect(origin: .zero, size: size)) }
        guard let jpeg = resized.jpegData(compressionQuality: 0.88) else { throw CatalogError(message: "Ошибка обработки фото") }
        let result = try await request(prefix + "/image/upload", method: "POST", upload: jpeg)
        guard let url = result["url"] as? String else { throw CatalogError(message: "Фото не сохранено") }; return url
    }
}
@main struct NightwellCatalogApp: App {
    @StateObject private var api = CatalogAPI()
    var body: some Scene { WindowGroup { Group { if api.loggedIn { CatalogHome() } else { LoginView() } }.environmentObject(api).preferredColorScheme(.dark).tint(.purple) } }
}
struct LoginView: View {
    @EnvironmentObject var api: CatalogAPI
    @State private var email = ""
    @State private var password = ""
    @State private var code = ""
    @State private var error = ""
    @State private var busy = false
    var body: some View {
        VStack(spacing: 20) {
            Spacer(); Image(systemName: "waveform").font(.system(size: 65, weight: .light)).foregroundStyle(.purple)
            Text("Nightwell Catalog").font(.largeTitle.bold()); Text("Управление музыкальным каталогом").foregroundStyle(.secondary)
            if api.challenge == nil { TextField("Электронная почта", text: $email).keyboardType(.emailAddress).textInputAutocapitalization(.never); SecureField("Пароль", text: $password) }
            else { TextField("Код из письма", text: $code).keyboardType(.numberPad).textContentType(.oneTimeCode) }
            Button(busy ? "Вход…" : "Войти") { Task { busy = true; defer { busy = false }; do { try await api.login(email: email, password: password, code: code); password = ""; error = "" } catch { self.error = error.localizedDescription } } }.buttonStyle(.borderedProminent).disabled(busy)
            Text(error).font(.footnote).foregroundStyle(.red); Spacer()
        }.textFieldStyle(.roundedBorder).padding(28)
    }
}
struct CatalogHome: View {
    @EnvironmentObject var api: CatalogAPI
    @State private var cards: [Card] = []
    @State private var selection = Set<String>()
    @State private var q = ""
    @State private var error = ""
    @State private var more = false
    @State private var busy = false
    @State private var bulk = false
    @State private var alias = false
    @State private var editing: Card?
    var body: some View {
        NavigationStack {
            List {
                if !error.isEmpty { Text(error).foregroundStyle(.red) }
                if busy { ProgressView() }
                ForEach(cards) { c in
                    trackRow(c)
                }
                if more { Button("Загрузить ещё") { Task { await load(reset: false) } }.disabled(busy) }
                if !q.isEmpty { Button("Искать также у поставщиков") { Task { await remoteSearch() } }.disabled(busy) }
            }.navigationTitle("Каталог").searchable(text: $q, prompt: "Трек или исполнитель").onSubmit(of: .search) { Task { await load() } }.refreshable { await load() }
                .toolbar { ToolbarItem(placement: .topBarLeading) { Button("Выйти") { Task { await api.logout() } } }; ToolbarItem(placement: .topBarTrailing) { Menu { Button(bulk ? "Отменить выбор" : "Выбрать треки") { bulk.toggle(); selection.removeAll() }; Button("Объединить исполнителей") { alias = true }; Button("Обновить") { Task { await load() } } } label: { Image(systemName: "ellipsis.circle") } } }
                .safeAreaInset(edge: .bottom) { if bulk { HStack { Text("Выбрано: \(selection.count)"); Spacer(); Menu("Изменить") { Button("Explicit: E") { applyBulk(["explicit": true]) }; Button("Explicit: нет") { applyBulk(["explicit": false]) }; Button("Скрыть из поиска") { applyBulk(["hidden_search": true]) }; Button("Скрыть из рекомендаций") { applyBulk(["hidden_recommendations": true]) }; Button("Вернуть видимость") { applyBulk(["hidden_search": false, "hidden_recommendations": false]) } }.disabled(selection.isEmpty || busy) }.padding().background(.ultraThinMaterial) } }
                .sheet(item: $editing, onDismiss: { Task { await load() } }) { Editor(card: $0).environmentObject(api) }
                .sheet(isPresented: $alias, onDismiss: { Task { await load() } }) { ArtistEditor().environmentObject(api) }
                .task { if cards.isEmpty { await load() } }
        }
    }
    private func trackRow(_ c: Card) -> some View {
        Button { if bulk { if selection.contains(c.id) { selection.remove(c.id) } else if selection.count < 30 { selection.insert(c.id) } } else { editing = c } } label: {
                        HStack {
                            if bulk { Image(systemName: selection.contains(c.id) ? "checkmark.circle.fill" : "circle") }
                            VStack(alignment: .leading, spacing: 5) { HStack { Text(c.title).font(.headline); if c.explicit { Text("E").font(.caption2.bold()).padding(3).background(.gray.opacity(0.35), in: RoundedRectangle(cornerRadius: 3)) } }; Text(c.artist).font(.subheadline).foregroundStyle(.secondary); Text(c.original["source"] as? String ?? "local").font(.caption2).foregroundStyle(.tertiary) }; Spacer(); if c.revision > 0 { Image(systemName: "checkmark.seal").foregroundStyle(.purple) }
                        }.contentShape(Rectangle())
                    }.buttonStyle(.plain)
    }
    func load(reset: Bool = true) async {
        guard !busy else { return }; busy = true; defer { busy = false }
        do { let j = try await api.request(api.prefix + "/tracks", query: [.init(name: "q", value: q), .init(name: "offset", value: String(reset ? 0 : cards.count))]); let next = (j["items"] as? [[String: Any]] ?? []).map(Card.init); if reset { cards = next; selection.removeAll() } else { cards += next }; more = j["has_more"] as? Bool == true; error = "" } catch { self.error = error.localizedDescription }
    }
    func remoteSearch() async { busy = true; do { _ = try await api.request("/api/tracks", query: [.init(name: "q", value: q)]) } catch { self.error = error.localizedDescription }; busy = false; await load() }
    func applyBulk(_ patch: [String: Any]) { Task { busy = true; defer { busy = false }; do { let entries = cards.filter { selection.contains($0.id) }.map { ["id": $0.id, "revision": $0.revision, "patch": patch] as [String: Any] }; _ = try await api.request(api.prefix + "/bulk", method: "POST", body: ["entries": entries]); selection.removeAll(); bulk = false; busy = false; await load() } catch { self.error = error.localizedDescription } } }
}
struct Editor: View {
    @EnvironmentObject var api: CatalogAPI
    @Environment(\.dismiss) var dismiss
    @State var card: Card
    @State private var fields: [String: String] = [:]
    @State private var initial: [String: String] = [:]
    @State private var flags: [String: Int] = [:]
    @State private var initialFlags: [String: Int] = [:]
    @State private var photo: PhotosPickerItem?
    @State private var artistPhoto: PhotosPickerItem?
    @State private var error = ""
    @State private var preview = ""
    @State private var pending: [String: Any] = [:]
    @State private var confirm = false
    @State private var busy = false
    @State private var history = false
    @State private var mergeConfirm = false
    @State private var mergeMessage = ""
    @State private var mergeTarget = ""
    @State private var targetPicker: String?
    @State private var candidateQuery = ""
    @State private var candidates: [Card] = []
    @State private var events: [[String: Any]] = []
    let keys = ["title", "artist", "album", "genre", "year", "cover_url", "artist_image_url", "duplicate_of", "audio_track_id"]
    var body: some View {
        NavigationStack {
            Form {
                Section("Оригинал · \(card.original["source"] as? String ?? "local")") { Text(card.original["title"] as? String ?? ""); Text(card.original["artist"] as? String ?? "").foregroundStyle(.secondary); Text(card.id).font(.caption).textSelection(.enabled) }
                Section("Метаданные") { input("Название", "title"); input("Исполнитель", "artist"); input("Альбом", "album"); input("Жанр", "genre"); input("Год", "year").keyboardType(.numberPad); flag("Explicit", "explicit") }
                Section("Изображения") { PhotosPicker("Загрузить обложку", selection: $photo, matching: .images); if !(fields["cover_url"] ?? "").isEmpty { Text(fields["cover_url"] ?? "").font(.caption); Button("Сбросить обложку") { fields["cover_url"] = "" } }; PhotosPicker("Фото исполнителя", selection: $artistPhoto, matching: .images); if !(fields["artist_image_url"] ?? "").isEmpty { Button("Сбросить фото") { fields["artist_image_url"] = "" } } }
                Section("Текст песни") { TextEditor(text: binding("plain")).frame(minHeight: 100); Text("Синхронизация: 12.50|Строка текста").font(.caption).foregroundStyle(.secondary); TextEditor(text: binding("synced")).frame(minHeight: 100) }
                Section("Видимость и дубликаты") { flag("Скрыть из поиска", "hidden_search"); flag("Скрыть из рекомендаций", "hidden_recommendations"); input("ID основной версии", "duplicate_of").textInputAutocapitalization(.never); Button("Найти основную запись") { candidateQuery = card.artist + " " + card.title; targetPicker = "duplicate_of" }; if card.overrides["duplicate_of"] is String { Button("Объединить избранное и плейлисты") { Task { await previewMerge() } }.disabled(busy) }; Text("После публикации связи можно перенести ссылки из избранного и плейлистов. Исходная запись и аудиофайл сохраняются.").font(.caption).foregroundStyle(.secondary) }
                Section("Аудиоисточник") { input("ID записи с нужным аудио", "audio_track_id").textInputAutocapitalization(.never); Button("Выбрать запись") { candidateQuery = card.artist + " " + card.title; targetPicker = "audio_track_id" }; Text("Выбирай ту же композицию из опубликованного каталога. Пустое поле возвращает исходное аудио. Ранее скачанные копии нужно обновить.").font(.caption).foregroundStyle(.secondary) }
                Section { Button("Предложить исправления") { Task { await suggest() } }; Button("История изменений") { Task { await loadHistory() } }; Button("Сбросить все правки") { for k in keys + ["plain", "synced"] { fields[k] = "" }; for k in ["explicit", "hidden_search", "hidden_recommendations"] { flags[k] = 0 } }; if !error.isEmpty { Text(error).foregroundStyle(.red) } }
            }.navigationTitle("Редактирование").navigationBarTitleDisplayMode(.inline).toolbar { ToolbarItem(placement: .cancellationAction) { Button("Закрыть") { dismiss() } }; ToolbarItem(placement: .confirmationAction) { Button("Проверить") { Task { await prepare() } }.disabled(busy) } }
                .onAppear { reset() }.onChange(of: photo) { _, item in if let item { Task { await upload(item,"cover_url") } } }.onChange(of: artistPhoto) { _, item in if let item { Task { await upload(item,"artist_image_url") } } }
                .alert("Опубликовать изменения?", isPresented: $confirm) { Button("Отмена", role: .cancel) {}; Button("Опубликовать") { Task { await publish() } } } message: { Text(preview) }
                .confirmationDialog("Объединение записей", isPresented: $mergeConfirm, titleVisibility: .visible) { Button("Перенести ссылки", role: .destructive) { Task { await mergeRecords() } }; Button("Отмена", role: .cancel) {} } message: { Text(mergeMessage) }
                .sheet(isPresented: Binding(get: { targetPicker != nil }, set: { if !$0 { targetPicker = nil } })) { candidateSheet }
                .sheet(isPresented: $history) { historySheet }
        }
    }
    private var candidateSheet: some View {
        NavigationStack {
            List {
                ForEach(candidates.filter { $0.id != card.id }) { candidate in
                    Button {
                        if let key = targetPicker { fields[key] = candidate.id }
                        targetPicker = nil
                    } label: {
                        VStack(alignment: .leading) {
                            Text(candidate.title)
                            Text(candidate.artist + " · " + (candidate.original["source"] as? String ?? "local")).font(.caption).foregroundStyle(.secondary)
                        }
                    }
                }
            }
            .searchable(text: $candidateQuery)
            .onSubmit(of: .search) { Task { await searchCandidates() } }
            .task { await searchCandidates() }
            .navigationTitle("Выбор записи")
            .toolbar { Button("Закрыть") { targetPicker = nil } }
        }
    }
    private var historySheet: some View {
        NavigationStack {
            List {
                ForEach(events.indices, id: \.self) { i in
                    let e = events[i]
                    VStack(alignment: .leading) {
                        Text("Версия \(e["revision"] as? Int ?? 0)")
                        Text(Date(timeIntervalSince1970: e["timestamp"] as? Double ?? 0), style: .date).font(.caption)
                        Button("Отменить эту правку") { Task { await rollback(e) } }.disabled(busy)
                    }
                }
            }
            .navigationTitle("История")
            .toolbar { Button("Закрыть") { history = false } }
        }
    }
    func searchCandidates() async { do { let j = try await api.request(api.prefix + "/tracks", query: [.init(name: "q", value: candidateQuery), .init(name: "limit", value: "50")]); candidates = (j["items"] as? [[String: Any]] ?? []).map(Card.init) } catch { self.error = error.localizedDescription } }
    func previewMerge() async { busy = true; defer { busy = false }; do { let j = try await api.request(api.prefix + "/merge-preview", method: "POST", body: ["id": card.id]); guard let target = j["target"] as? String else { throw CatalogError(message: "Основная запись не найдена") }; mergeTarget = target; mergeMessage = "Избранное: \(j["favorites"] as? Int ?? 0), плейлисты: \(j["playlists"] as? Int ?? 0). Исходная запись сохранится. Откат ссылок требует резервной копии."; mergeConfirm = true } catch { self.error = error.localizedDescription } }
    func mergeRecords() async { busy = true; defer { busy = false }; do { _ = try await api.request(api.prefix + "/merge", method: "POST", body: ["id": card.id, "target": mergeTarget]); error = "Ссылки объединены" } catch { self.error = error.localizedDescription } }
    func binding(_ key: String) -> Binding<String> { Binding(get: { fields[key] ?? "" }, set: { fields[key] = $0 }) }
    func input(_ title: String, _ key: String) -> some View { TextField(title, text: binding(key)) }
    func flag(_ title: String, _ key: String) -> some View { Picker(title, selection: Binding(get: { flags[key] ?? 0 }, set: { flags[key] = $0 })) { Text("Как в источнике").tag(0); Text("Да").tag(1); Text("Нет").tag(2) } }
    func reset() { for k in keys { let v = card.overrides[k]; fields[k] = v as? String ?? (v as? Int).map(String.init) ?? "" }; let l = card.overrides["lyrics"] as? [String: Any]; fields["plain"] = l?["plain"] as? String ?? ""; fields["synced"] = (l?["lines"] as? [[String: Any]] ?? []).map { "\($0["time"] ?? 0)|\($0["text"] ?? "")" }.joined(separator: "\n"); for k in ["explicit", "hidden_search", "hidden_recommendations"] { flags[k] = (card.overrides[k] as? Bool).map { $0 ? 1 : 2 } ?? 0 }; initial = fields; initialFlags = flags }
    func patch() throws -> [String: Any] { var p: [String: Any] = [:]; for k in keys where fields[k] != initial[k] { let v = fields[k] ?? ""; if v.isEmpty { p[k] = NSNull() } else if k == "year" { guard let n = Int(v) else { throw CatalogError(message: "Неверный год") }; p[k] = n } else { p[k] = v } }; for (k,v) in flags where v != initialFlags[k] { p[k] = v == 0 ? NSNull() as Any : (v == 1) as Any }; if fields["plain"] != initial["plain"] || fields["synced"] != initial["synced"] { let plain = fields["plain"] ?? "", sync = fields["synced"] ?? ""; var lines: [[String: Any]] = []; for line in sync.split(separator: "\n") { let parts = line.split(separator: "|", maxSplits: 1); guard parts.count == 2, let time = Double(parts[0]), time.isFinite else { throw CatalogError(message: "Синхронизация: секунды|текст") }; lines.append(["time": time,"text": String(parts[1])]) }; p["lyrics"] = plain.isEmpty && lines.isEmpty ? NSNull() as Any : ["plain": plain,"lines": lines] as Any }; return p }
    func entry(_ p: [String: Any]) -> [String: Any] { ["id": card.id,"revision":card.revision,"patch":p] }
    func prepare() async { busy = true; defer { busy = false }; do { pending = try patch(); guard !pending.isEmpty else { throw CatalogError(message: "Нет изменений") }; _ = try await api.request(api.prefix + "/preview", method: "POST", body: entry(pending)); preview = pending.keys.sorted().map { key in let value = pending[key]; return "\(key): \(value is NSNull ? "сброс" : key == "lyrics" ? "текст изменён" : String(describing: value ?? ""))" }.joined(separator: "\n"); confirm = true; error = "" } catch { self.error = error.localizedDescription } }
    func publish() async { busy = true; defer { busy = false }; do { card = Card(try await api.request(api.prefix + "/publish", method: "POST", body: entry(pending))); reset(); error = "" } catch { self.error = error.localizedDescription } }
    func suggest() async { do { let j = try await api.request(api.prefix + "/suggestions/" + card.id); let p = j["patch"] as? [String: String] ?? [:]; for (k,v) in p { fields[k] = v }; error = p.isEmpty ? "Исправлений не найдено" : "Проверь предложенные значения перед публикацией" } catch { self.error = error.localizedDescription } }
    func upload(_ item: PhotosPickerItem, _ key: String) async { busy = true; defer { busy = false }; do { fields[key] = try await api.image(item) } catch { self.error = error.localizedDescription } }
    func loadHistory() async { do { let j = try await api.request(api.prefix + "/history/" + card.id); events = j["events"] as? [[String: Any]] ?? []; history = true } catch { self.error = error.localizedDescription } }
    func rollback(_ event: [String: Any]) async { guard let rev = event["revision"] as? Int else { return }; busy = true; defer { busy = false }; do { card = Card(try await api.request(api.prefix + "/rollback", method: "POST", body: ["id":card.id,"revision":card.revision,"event_revision":rev])); reset(); history = false } catch { self.error = error.localizedDescription; history = false } }
}
struct ArtistEditor: View {
    @EnvironmentObject var api: CatalogAPI
    @Environment(\.dismiss) var dismiss
    @State private var original = ""
    @State private var name = ""
    @State private var image = ""
    @State private var error = ""
    @State private var photo: PhotosPickerItem?
    @State private var busy = false
    var body: some View { NavigationStack { Form { Section("Объединение страниц") { TextField("Старое имя", text: $original); TextField("Основное имя", text: $name); PhotosPicker("Фото исполнителя", selection: $photo, matching: .images); if !image.isEmpty { Text("Фото загружено").foregroundStyle(.secondary) }; Text("Меняется отображаемое имя; ID треков остаются прежними.").font(.caption) }; Text(error).foregroundStyle(.red) }.navigationTitle("Исполнитель").toolbar { ToolbarItem(placement: .cancellationAction) { Button("Отмена") { dismiss() } }; ToolbarItem(placement: .confirmationAction) { Button("Сохранить") { Task { busy = true; defer { busy = false }; do { var p = ["original":original,"name":name]; if !image.isEmpty { p["artist_image_url"] = image }; _ = try await api.request(api.prefix + "/artist", method: "POST", body: p); dismiss() } catch { self.error = error.localizedDescription } } }.disabled(busy || original.isEmpty || name.isEmpty) } }.onChange(of: photo) { _, item in if let item { Task { busy = true; defer { busy = false }; do { image = try await api.image(item) } catch { self.error = error.localizedDescription } } } } } }
}
