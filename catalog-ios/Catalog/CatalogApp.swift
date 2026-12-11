import SwiftUI
import PhotosUI
import CoreTransferable
import UniformTypeIdentifiers
import ImageIO
import UIKit
import Security

struct CatalogError: LocalizedError {
    var message: String
    var status: Int = 0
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
    var artwork: String? { track["cover_url"] as? String }
    var isPreview: Bool { track["_catalog_preview"] as? Bool == true }
    static func preview(_ raw: [String: Any]) -> Card {
        var item = raw; item["_catalog_preview"] = true
        return Card(["track":item,"original":raw,"override":[:],"revision":0])
    }
}
@MainActor final class CatalogAPI: ObservableObject {
    private let origin = URL(string: "https://music.nightwell.fun")!
    private var session = URLSession(configuration: .ephemeral)
    private var csrf = ""
    private var accountID = ""
    private var deviceToken = ""
    private var registration: Task<Void, Error>?
    @Published var loggedIn = false
    @Published var challenge: String?
    let prefix = "/api/admin/catalog-cms"
    func request(_ path: String, method: String = "GET", body: [String: Any]? = nil, query: [URLQueryItem] = [], upload: Data? = nil, rawImage: Data? = nil, allowDeviceRecovery: Bool = true) async throws -> [String: Any] {
        var components = URLComponents(url: origin, resolvingAgainstBaseURL: false)!
        components.path = path; components.queryItems = query.isEmpty ? nil : query
        guard let url = components.url else { throw CatalogError(message: "Некорректный адрес") }
        var r = URLRequest(url: url); r.httpMethod = method; r.timeoutInterval = 45; r.cachePolicy = .reloadIgnoringLocalCacheData
        r.setValue("application/json", forHTTPHeaderField: "Accept")
        r.setValue(csrf, forHTTPHeaderField: "X-CSRF-Token")
        if !deviceToken.isEmpty { r.setValue(deviceToken, forHTTPHeaderField: "X-NW-Device-Token") }
        r.setValue("ios", forHTTPHeaderField: "X-NW-Device-Platform")
        if let rawImage {
            r.setValue("image/jpeg", forHTTPHeaderField:"Content-Type")
            r.httpBody = rawImage
        } else if let upload {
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
        let json = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
        guard (200..<300).contains(http.statusCode) else {
            let code = json?["code"] as? String ?? ""
            if http.statusCode == 401 && code == "device_required" && loggedIn && (method == "GET" || path == prefix + "/artist-avatar" || path == prefix + "/artist-avatar/chunk") && allowDeviceRecovery {
                try await confirmDevice()
                return try await self.request(path, method:method, body:body, query:query, upload:upload, rawImage:rawImage, allowDeviceRecovery:false)
            }
            if http.statusCode == 401 && loggedIn && (code.isEmpty || code == "session_revoked") { loggedIn = false; csrf = ""; accountID = ""; deviceToken = "" }
            if code == "device_limit" { throw CatalogError(message:"Лимит устройств исчерпан. Освободи место в настройках аккаунта Nightwell Music и повтори поиск.",status:409) }
            if code == "invalid_device_token" || code == "device_token_required" || code == "device_session_mismatch" { throw CatalogError(message:"Подтверждение устройства отклонено сервером. Проверь список устройств Nightwell Music.",status:http.statusCode) }
            throw CatalogError(message: json?["detail"] as? String ?? json?["error"] as? String ?? "HTTP \(http.statusCode)", status: http.statusCode)
        }
        guard let json else { throw CatalogError(message: "Сервер вернул не JSON. Проверь адрес и обновление сервера.") }
        return json
    }
    private func keychainQuery(_ owner:String) -> [String:Any] {
        [kSecClass as String:kSecClassGenericPassword,kSecAttrService as String:"fun.nightwell.catalog.device",kSecAttrAccount as String:owner]
    }
    private func loadToken(_ owner:String) -> String {
        var q=keychainQuery(owner); q[kSecReturnData as String]=true; q[kSecMatchLimit as String]=kSecMatchLimitOne
        var item:CFTypeRef?
        guard SecItemCopyMatching(q as CFDictionary,&item)==errSecSuccess,let data=item as? Data else { return "" }
        return String(data:data,encoding:.utf8) ?? ""
    }
    private func saveToken(_ token:String,owner:String) throws {
        var q=keychainQuery(owner)
        let data=Data(token.utf8)
        let result=SecItemUpdate(q as CFDictionary,[kSecValueData as String:data] as CFDictionary)
        if result==errSecItemNotFound {
            q[kSecValueData as String]=data; q[kSecAttrAccessible as String]=kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
            guard SecItemAdd(q as CFDictionary,nil)==errSecSuccess else { throw CatalogError(message:"Не удалось сохранить ключ устройства") }
        } else if result != errSecSuccess { throw CatalogError(message:"Не удалось сохранить ключ устройства") }
    }
    private func confirmDevice() async throws {
        if let registration { return try await registration.value }
        let owner=accountID
        guard !owner.isEmpty else { throw CatalogError(message:"Войди в аккаунт") }
        let job=Task { @MainActor () throws -> Void in
            var body:[String:Any]=["platform":"ios","name":"Nightwell Catalog · iPhone"]
            if !self.deviceToken.isEmpty { body["device_token"]=self.deviceToken }
            let result=try await self.request("/api/devices/register",method:"POST",body:body,allowDeviceRecovery:false)
            guard self.accountID==owner,let token=result["device_token"] as? String,!token.isEmpty else { throw CatalogError(message:"Сервер не подтвердил устройство") }
            self.deviceToken=token
            try self.saveToken(token,owner:owner)
        }
        registration=job
        defer { registration=nil }
        try await job.value
    }
    private let artworkCache: NSCache<NSString, UIImage> = {
        let cache = NSCache<NSString, UIImage>()
        cache.totalCostLimit = 20 * 1024 * 1024
        cache.countLimit = 80
        return cache
    }()
    private var coverTasks: [URL: Task<UIImage?, Never>] = [:]
    private var coverGeneration = UUID()

    private func cacheArtwork(_ image: UIImage, url: URL) {
        let cost = image.cgImage.map { $0.bytesPerRow * $0.height } ?? 0
        artworkCache.setObject(image, forKey:url.absoluteString as NSString,cost:cost)
    }
    private func clearArtwork() {
        coverGeneration = UUID()
        for task in coverTasks.values { task.cancel() }
        coverTasks.removeAll()
        artworkCache.removeAllObjects()
    }
    nonisolated private static func thumbnail(_ data: Data, maxPixel: Int) -> UIImage? {
        guard let source = CGImageSourceCreateWithData(data as CFData, [kCGImageSourceShouldCache:false] as CFDictionary),
              let image = CGImageSourceCreateThumbnailAtIndex(source, 0, [
                kCGImageSourceCreateThumbnailFromImageAlways:true,
                kCGImageSourceCreateThumbnailWithTransform:true,
                kCGImageSourceThumbnailMaxPixelSize:maxPixel,
                kCGImageSourceShouldCacheImmediately:true
              ] as CFDictionary) else { return nil }
        return UIImage(cgImage:image)
    }
    func cover(_ path: String) async -> UIImage? {
        guard !Task.isCancelled,let url = URL(string:path,relativeTo:origin)?.absoluteURL,
              url.scheme == "https",url.host == origin.host,url.port == origin.port,
              url.user == nil,url.password == nil else { return nil }
        if let image = artworkCache.object(forKey:url.absoluteString as NSString) { return image }
        if let pending = coverTasks[url] { return await pending.value }
        guard coverTasks.count < 6 else { return nil }
        let generation = coverGeneration
        let client = session
        var request=URLRequest(url:url)
        request.timeoutInterval=10
        if !deviceToken.isEmpty { request.setValue(deviceToken,forHTTPHeaderField:"X-NW-Device-Token") }
        request.setValue("ios",forHTTPHeaderField:"X-NW-Device-Platform")
        let task = Task<UIImage?,Never> {
            guard let (file,response) = try? await client.download(for:request) else { return nil }
            defer { try? FileManager.default.removeItem(at:file) }
            guard !Task.isCancelled, (response as? HTTPURLResponse)?.statusCode == 200,
                  let length=try? file.resourceValues(forKeys:[.fileSizeKey]).fileSize,
                  length>0,length<=8*1024*1024 else { return nil }
            return await Task.detached(priority:.utility) {
                guard let data=try? Data(contentsOf:file) else { return nil as UIImage? }
                return Self.thumbnail(data,maxPixel:512)
            }.value
        }
        coverTasks[url]=task
        let image=await task.value
        guard generation==coverGeneration else { return nil }
        coverTasks[url]=nil
        if let image { cacheArtwork(image,url:url) }
        return Task.isCancelled ? nil : image
    }
    func page(_ query: String, offset: Int = 0) async throws -> ([Card], Bool, Int) {
        let j = try await request(prefix + "/tracks", query: [.init(name:"q",value:query),.init(name:"offset",value:String(offset)),.init(name:"limit",value:"50")])
        guard let items = j["items"] as? [[String:Any]] else { throw CatalogError(message:"Несовместимый ответ Catalog API. Обнови сервер.") }
        return (items.map(Card.init).filter { !$0.id.isEmpty }, j["has_more"] as? Bool == true, j["total"] as? Int ?? items.count)
    }
    func detail(_ id: String) async throws -> Card {
        let j = try await request(prefix + "/tracks/" + id)
        let card = Card(j); guard card.id == id else { throw CatalogError(message:"Сервер не подтвердил запись каталога") }; return card
    }
    func searchRemote(_ query: String) async throws -> ([Card], Bool, Double, String) {
        let j = try await request("/api/tracks", query:[.init(name:"q",value:query)])
        guard let raw = j["tracks"] as? [[String:Any]] else { throw CatalogError(message:"Неизвестный формат ответа поиска") }
        let messages = ["search_message","soundcloud_message","audius_message"].compactMap { j[$0] as? String }.filter { !$0.isEmpty }.joined(separator:" · ")
        return (raw.map(Card.preview).filter { !$0.id.isEmpty },j["search_pending"] as? Bool == true,j["search_retry_after"] as? Double ?? 2,messages)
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
        guard let owner = user["id"] as? String, !owner.isEmpty else { throw CatalogError(message:"Сервер не вернул ID аккаунта") }
        accountID=owner; deviceToken=loadToken(owner); csrf = token; challenge = nil; loggedIn = true
    }
    func logout() async {
        _ = try? await request("/api/logout", method: "POST", body: [:]); session.invalidateAndCancel(); session = URLSession(configuration: .ephemeral); csrf = ""; loggedIn = false; challenge = nil; accountID = ""; deviceToken = ""; registration?.cancel(); registration = nil; clearArtwork()
    }
    func artistAvatar(_ name: String, method: String = "GET", jpeg: Data? = nil) async throws -> [String:Any] {
        let result: [String:Any]
        if method == "PUT", let jpeg {
            let capability = try await request(prefix + "/artist-avatar",query:[.init(name:"name",value:name)])
            guard capability["avatar_chunks"] as? Bool == true else {
                throw CatalogError(message:"Для загрузки аватарок без ограничения исходного веса установи серверный модуль 2.4.2 и перезапусти сервер.")
            }
            result = try await uploadAvatarChunks(name, jpeg:jpeg)
        } else {
            result = try await request(prefix + "/artist-avatar", method: method,
                                       query: [.init(name:"name",value:name)])
        }
        guard result["avatar_api"] as? Int == 2, result["avatar_route"] as? Int == 3 else {
            throw CatalogError(message:"На сервере установлена старая версия модуля аватарок. Обнови artist_catalog.py и перезапусти сервер.")
        }
        return result
    }
    private func uploadAvatarChunks(_ name:String, jpeg:Data) async throws -> [String:Any] {
        let path = prefix + "/artist-avatar/chunk"
        let token = UUID().uuidString.replacingOccurrences(of:"-",with:"").lowercased()
        let owner = accountID
        let base: [URLQueryItem] = [.init(name:"name",value:name),.init(name:"upload_id",value:token)]
        var offset = 0
        var chunkSize = 24 * 1024
        do {
            while offset < jpeg.count {
                try Task.checkCancellation()
                guard loggedIn, accountID == owner else { throw CancellationError() }
                let end = min(jpeg.count,offset+chunkSize)
                let chunk = jpeg.subdata(in:offset..<end)
                do {
                    let result = try await request(path,method:"POST",query:base+[.init(name:"offset",value:String(offset))],rawImage:chunk)
                    guard result["offset"] as? Int == end else {
                        throw CatalogError(message:"Сервер не подтвердил часть аватарки")
                    }
                    offset = end
                } catch let error as CatalogError {
                    let reason = error.message.lowercased()
                    if chunkSize > 2048 && (error.status == 413 || reason.contains("лимит веса") || reason.contains("слишком больш") || reason.contains("payload too large")) {
                        chunkSize = max(2048,chunkSize/2)
                        continue
                    }
                    throw error
                }
            }
            try Task.checkCancellation()
            guard loggedIn, accountID == owner else { throw CancellationError() }
            return try await request(path,method:"POST",query:base+[
                .init(name:"offset",value:String(offset)),.init(name:"finish",value:"true")],rawImage:Data())
        } catch {
            if loggedIn, accountID == owner {
                _ = try? await request(path,method:"DELETE",query:[.init(name:"upload_id",value:token)])
            }
            if let error = error as? CatalogError {
                throw CatalogError(message:"Загрузка аватарки: \(error.message) (HTTP \(error.status), отправлено \(offset) из \(jpeg.count) байт)",status:error.status)
            }
            throw error
        }
    }
    func verifyAvatar(_ name:String, expected:String) async throws -> UIImage {
        let reply: [String:Any]
        do {
            reply = try await request("/api/artist-avatars/v3", query:[.init(name:"name",value:name)])
        } catch {
            throw CatalogError(message:"Фото записано. Ошибка проверки API аватарок: \(error.localizedDescription). Проверь обновление сервера.")
        }
        guard reply["image_url"] as? String == expected,
              let url = URL(string:expected,relativeTo:origin)?.absoluteURL,
              url.host == origin.host, url.scheme == "https", url.port == origin.port else {
            throw CatalogError(message:"Аватарка сохранена, но API слушателей не подтвердил её публикацию.")
        }
        var r = URLRequest(url:url); r.cachePolicy = .reloadIgnoringLocalCacheData
        r.setValue("no-cache",forHTTPHeaderField:"Cache-Control")
        if !deviceToken.isEmpty { r.setValue(deviceToken,forHTTPHeaderField:"X-NW-Device-Token") }
        r.setValue("ios",forHTTPHeaderField:"X-NW-Device-Platform")
        let (file,response) = try await session.download(for:r)
        defer { try? FileManager.default.removeItem(at:file) }
        guard let http = response as? HTTPURLResponse, http.statusCode == 200,
              let length = try? file.resourceValues(forKeys:[.fileSizeKey]).fileSize,
              length > 0, length <= 8*1024*1024,
              let image = await Task.detached(priority:.utility,operation: {
                  guard let data = try? Data(contentsOf:file) else { return nil as UIImage? }
                  return Self.thumbnail(data,maxPixel:512)
              }).value else {
            throw CatalogError(message:"Аватарка сохранена, но сервер не отдаёт изображение (HTTP \((response as? HTTPURLResponse)?.statusCode ?? 0)).")
        }
        cacheArtwork(image,url:url)
        return image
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

private let catalogBackground = Color(red: 0.045, green: 0.047, blue: 0.058)
private let catalogPanel = Color.white.opacity(0.065)
private let catalogAccent = Color(red: 0.75, green: 0.64, blue: 1)
struct CatalogSurface: ViewModifier {
    func body(content: Content) -> some View {
        content.padding(15).background(catalogPanel, in: RoundedRectangle(cornerRadius: 19))
    }
}
extension View {
    func catalogSurface() -> some View { modifier(CatalogSurface()) }
}
struct CatalogCover: View {
    @EnvironmentObject private var api: CatalogAPI
    let card: Card
    var size: CGFloat = 56
    @State private var image: UIImage?
    var body: some View {
        ZStack {
            RoundedRectangle(cornerRadius: 12).fill(Color.white.opacity(0.09))
            if let image { Image(uiImage: image).resizable().scaledToFill() }
            else { Image(systemName: "music.note").font(.system(size: size * 0.36, weight: .medium)).foregroundStyle(.white.opacity(0.35)) }
        }.frame(width:size,height:size).clipShape(RoundedRectangle(cornerRadius:12))
        .task(id:card.artwork) { image = nil; if let path = card.artwork { let loaded = await api.cover(path); if !Task.isCancelled { image = loaded } } }
    }
}
struct CatalogAction: View {
    let title: String
    var icon: String = "arrow.right"
    var prominent = false
    let action: () -> Void
    var body: some View {
        Button(action:action) {
            HStack(spacing:10) { Image(systemName:icon); Text(title).fontWeight(.semibold); Spacer(minLength:0) }
                .font(.subheadline).padding(14).foregroundStyle(prominent ? .black : .white)
                .background(prominent ? Color.white : catalogPanel, in: RoundedRectangle(cornerRadius:14))
        }.buttonStyle(.plain)
    }
}
struct CatalogGroup<Content: View>: View {
    let title: String
    @ViewBuilder var content: Content
    var body: some View {
        VStack(alignment:.leading,spacing:12) {
            if !title.isEmpty { Text(title.uppercased()).font(.caption.weight(.semibold)).tracking(1).foregroundStyle(.secondary) }
            content
        }.frame(maxWidth:.infinity,alignment:.leading).catalogSurface()
    }
}
struct LoginView: View {
    @EnvironmentObject var api: CatalogAPI
    @State private var email = ""
    @State private var password = ""
    @State private var code = ""
    @State private var error = ""
    @State private var busy = false
    var body: some View {
        ScrollView {
            VStack(alignment:.leading,spacing:22) {
                Image(systemName:"waveform").font(.system(size:48,weight:.medium)).foregroundStyle(catalogAccent).padding(.top,64)
                VStack(alignment:.leading,spacing:6) {
                    Text("Nightwell").font(.system(size:42,weight:.bold,design:.rounded))
                    Text("Catalog").font(.system(size:42,weight:.light,design:.rounded)).foregroundStyle(catalogAccent)
                    Text("Панель управления музыкой").font(.subheadline).foregroundStyle(.secondary)
                }
                VStack(spacing:12) {
                    if api.challenge == nil {
                        TextField("Электронная почта",text:$email).keyboardType(.emailAddress).textInputAutocapitalization(.never).autocorrectionDisabled().catalogSurface()
                        SecureField("Пароль",text:$password).catalogSurface()
                    } else { TextField("Код из письма",text:$code).keyboardType(.numberPad).textContentType(.oneTimeCode).catalogSurface() }
                    CatalogAction(title:busy ? "Вход…" : "Войти",icon:"arrow.right",prominent:true) { Task { busy=true; defer { busy=false }; do { try await api.login(email:email,password:password,code:code); password=""; error="" } catch { self.error=error.localizedDescription } } }.disabled(busy)
                }
                if !error.isEmpty { Text(error).font(.footnote).foregroundStyle(.orange).catalogSurface() }
                Text("Доступ только для администраторов").font(.caption).foregroundStyle(.secondary)
            }.padding(26)
        }.background(catalogBackground.ignoresSafeArea())
    }
}
struct CatalogHome: View {
    @EnvironmentObject var api: CatalogAPI
    @State private var cards: [Card] = []
    @State private var selection = Set<String>()
    @State private var q = ""
    @State private var error = ""
    @State private var status = ""
    @State private var more = false
    @State private var busy = false
    @State private var bulk = false
    @State private var alias = false
    @State private var editing: Card?
    @State private var generation = UUID()
    @State private var reload = 0
    @State private var localOffset = 0
    @State private var total = 0
    @State private var cmsAvailable = true
    @FocusState private var searchFocused: Bool
    private var query: String { String(q.trimmingCharacters(in:.whitespacesAndNewlines).prefix(200)) }
    private var searchKey: String { query + "|" + String(reload) }
    var body: some View {
        VStack(spacing:0) {
            header
            searchBar.padding(.horizontal,18).padding(.bottom,12)
            summary.padding(.horizontal,20).padding(.bottom,8)
            ScrollView {
                LazyVStack(spacing:8) {
                    if !error.isEmpty { Text(error).font(.subheadline).foregroundStyle(.orange).frame(maxWidth:.infinity,alignment:.leading).catalogSurface() }
                    if !status.isEmpty { Text(status).font(.caption).foregroundStyle(.secondary).frame(maxWidth:.infinity,alignment:.leading) }
                    if cards.isEmpty && busy { ProgressView().padding(40) }
                    if cards.isEmpty && !busy && error.isEmpty { emptyState }
                    ForEach(cards) { trackRow($0) }
                    if more { CatalogAction(title:"Загрузить ещё",icon:"chevron.down") { Task { await loadMore() } }.disabled(busy) }
                }.padding(.horizontal,18).padding(.bottom,24)
            }.scrollDismissesKeyboard(.interactively).refreshable { reload += 1 }
            if bulk { bulkBar }
            else { footer }
        }
        .background(catalogBackground.ignoresSafeArea())
        .sheet(item:$editing,onDismiss:{reload += 1}) { Editor(card:$0).environmentObject(api) }
        .sheet(isPresented:$alias,onDismiss:{reload += 1}) { ArtistEditor().environmentObject(api) }
        .task(id:searchKey) {
            if !query.isEmpty { do { try await Task.sleep(nanoseconds:350_000_000) } catch { return } }
            await search()
        }
    }
    private var header: some View {
        HStack(alignment:.center) {
            VStack(alignment:.leading,spacing:3) {
                Text("NIGHTWELL STUDIO").font(.system(size:10,weight:.semibold)).tracking(2).foregroundStyle(catalogAccent)
                Text("Каталог").font(.system(size:34,weight:.bold,design:.rounded))
            }
            Spacer()
            Button { bulk.toggle(); selection.removeAll() } label: { Image(systemName:bulk ? "xmark" : "checkmark.circle").font(.system(size:21)).frame(width:44,height:44).background(catalogPanel,in:Circle()) }.buttonStyle(.plain).accessibilityLabel("Массовый выбор")
            Menu {
                Button("Обновить",systemImage:"arrow.clockwise") { reload += 1 }
                Button("Исполнители",systemImage:"person.2") { alias = true }.disabled(!cmsAvailable)
                Button(role:.destructive) { Task { await api.logout() } } label: { Label("Выйти",systemImage:"rectangle.portrait.and.arrow.right") }
            } label: { Image(systemName:"ellipsis").font(.system(size:21,weight:.medium)).frame(width:44,height:44).background(catalogPanel,in:Circle()) }.accessibilityLabel("Меню")
        }.padding(.horizontal,20).padding(.top,15).padding(.bottom,18)
    }
    private var searchBar: some View {
        HStack(spacing:12) {
            Image(systemName:"magnifyingglass").foregroundStyle(.secondary)
            TextField("Трек, исполнитель или альбом",text:$q).focused($searchFocused).autocorrectionDisabled().submitLabel(.search).onSubmit { searchFocused=false; reload += 1 }
            if busy { ProgressView().controlSize(.small) }
            if !q.isEmpty { Button { q="" } label: { Image(systemName:"xmark.circle.fill").foregroundStyle(.secondary) }.buttonStyle(.plain) }
        }.padding(14).background(catalogPanel,in:RoundedRectangle(cornerRadius:16))
    }
    private var summary: some View {
        HStack {
            Text(query.isEmpty ? "ВСЕ ТРЕКИ" : "РЕЗУЛЬТАТЫ").font(.caption.weight(.semibold)).tracking(1).foregroundStyle(.secondary)
            Spacer()
            Text("\(cards.count)" + (total > cards.count ? " / \(total)" : "")).font(.caption.monospacedDigit()).foregroundStyle(.secondary)
        }
    }
    private var emptyState: some View {
        VStack(spacing:10) {
            Image(systemName:query.isEmpty ? "music.note.list" : "magnifyingglass").font(.system(size:34)).foregroundStyle(catalogAccent)
            Text(query.isEmpty ? "Каталог пуст" : "Ничего не найдено").font(.headline)
            Text(query.isEmpty ? "Введи название композиции или исполнителя." : "Попробуй другое написание или повтори поиск.").font(.subheadline).foregroundStyle(.secondary).multilineTextAlignment(.center)
            CatalogAction(title:"Повторить",icon:"arrow.clockwise") { reload += 1 }
        }.padding(25).frame(maxWidth:.infinity).catalogSurface()
    }
    private var footer: some View {
        HStack(spacing:12) {
            Image(systemName:"waveform").foregroundStyle(catalogAccent)
            Text(cmsAvailable ? "Nightwell Catalog" : "Каталог · просмотр").font(.caption.weight(.medium))
            Spacer()
            Text("ADMIN").font(.system(size:10,weight:.semibold)).tracking(1).foregroundStyle(.secondary)
        }.padding(.horizontal,24).padding(.vertical,13).background(catalogPanel)
    }
    private var bulkBar: some View {
        HStack {
            Text("Выбрано: \(selection.count)").font(.subheadline.weight(.semibold)); Spacer()
            Menu("Изменить") {
                Button("Explicit: E") { applyBulk(["explicit":true]) }
                Button("Explicit: нет") { applyBulk(["explicit":false]) }
                Button("Скрыть из поиска") { applyBulk(["hidden_search":true]) }
                Button("Скрыть из рекомендаций") { applyBulk(["hidden_recommendations":true]) }
                Button("Вернуть видимость") { applyBulk(["hidden_search":false,"hidden_recommendations":false]) }
            }.disabled(selection.isEmpty || busy || !cmsAvailable)
        }.padding(18).background(catalogPanel)
    }
    private func trackRow(_ c: Card) -> some View {
        Button {
            searchFocused=false
            if bulk { if !c.isPreview { if selection.contains(c.id) { selection.remove(c.id) } else if selection.count<30 { selection.insert(c.id) } } }
            else { Task { await open(c) } }
        } label: {
            HStack(spacing:12) {
                if bulk { Image(systemName:selection.contains(c.id) ? "checkmark.circle.fill":"circle").foregroundStyle(catalogAccent) }
                CatalogCover(card:c)
                VStack(alignment:.leading,spacing:5) {
                    HStack(spacing:5) {
                        Text(c.title).font(.system(size:15,weight:.semibold)).lineLimit(2)
                        if c.explicit { Text("E").font(.system(size:9,weight:.bold)).padding(4).background(.white.opacity(0.16),in:RoundedRectangle(cornerRadius:4)) }
                    }
                    Text(c.artist).font(.subheadline).foregroundStyle(.secondary).lineLimit(1)
                    Text(c.original["source"] as? String ?? "local").font(.system(size:10,weight:.medium)).foregroundStyle(.secondary)
                }
                Spacer(minLength:0)
                Image(systemName:c.revision>0 ? "checkmark.seal":"chevron.right").font(.system(size:13,weight:.medium)).foregroundStyle(c.revision>0 ? catalogAccent : .secondary)
            }.padding(11).frame(maxWidth:.infinity,alignment:.leading).background(catalogPanel,in:RoundedRectangle(cornerRadius:17)).contentShape(Rectangle())
        }.buttonStyle(.plain)
    }
    private func merge(_ incoming:[Card]) {
        var positions=Dictionary(uniqueKeysWithValues:cards.enumerated().map { ($0.element.id,$0.offset) })
        for card in incoming {
            if let i=positions[card.id] { if cards[i].isPreview && !card.isPreview { cards[i]=card } }
            else { positions[card.id]=cards.count; cards.append(card) }
        }
    }
    private func search() async {
        let term=query, ticket=UUID()
        generation=ticket; cards=[]; selection.removeAll(); more=false; localOffset=0; total=0; error=""; status=""; busy=true
        defer { if generation==ticket { busy=false } }
        do {
            let (page,hasMore,count)=try await api.page(term)
            guard !Task.isCancelled, generation==ticket,query==term else { return }
            cards=[]; merge(page); localOffset=page.count; more=hasMore; total=count; cmsAvailable=true
        } catch {
            guard !Task.isCancelled,generation==ticket,query==term else { return }
            if let failure=error as? CatalogError, failure.status==404 {
                cmsAvailable=false
                self.error="Модуль Catalog API не найден. Обнови сервер. Поиск доступен, сохранение правок недоступно."
                if term.isEmpty {
                    do {
                        let j=try await api.request("/api/admin/tracks",query:[.init(name:"limit",value:"50")])
                        guard !Task.isCancelled,generation==ticket else { return }
                        cards=(j["tracks"] as? [[String:Any]] ?? []).map(Card.preview).filter{ !$0.id.isEmpty }; total=j["total"] as? Int ?? cards.count
                    } catch { if !Task.isCancelled { status=error.localizedDescription } }
                }
            } else { self.error="Каталог: "+error.localizedDescription }
        }
        guard !term.isEmpty,!Task.isCancelled,generation==ticket,query==term else { return }
        status="Ищем в музыкальных источниках…"
        for attempt in 0..<4 {
            do {
                let (found,pending,retry,message)=try await api.searchRemote(term)
                guard !Task.isCancelled,generation==ticket,query==term else { return }
                merge(found)
                if !pending { status=message; return }
                status="Источники продолжают поиск…"
                if attempt<3 { try await Task.sleep(nanoseconds:UInt64(max(1,min(4,retry))*1_000_000_000)) }
            } catch {
                if !Task.isCancelled,generation==ticket { status="Поиск источников: "+error.localizedDescription }; return
            }
        }
        status="Часть источников ещё отвечает. Нажми обновить для продолжения."
    }
    private func loadMore() async {
        guard !busy,more else { return }; let ticket=generation,term=query; busy=true
        defer { if generation==ticket { busy=false } }
        do {
            let (page,hasMore,count)=try await api.page(term,offset:localOffset)
            guard generation==ticket,query==term else { return }
            localOffset += page.count; merge(page); more=hasMore; total=count
        } catch { if generation==ticket { self.error=error.localizedDescription } }
    }
    private func open(_ c:Card) async {
        guard cmsAvailable else { error="Сначала установи серверный модуль Catalog."; return }
        do { editing=try await api.detail(c.id) }
        catch { self.error="Не удалось открыть запись: "+error.localizedDescription }
    }
    private func applyBulk(_ patch:[String:Any]) {
        Task { busy=true; defer { busy=false }; do {
            let entries=cards.filter{selection.contains($0.id) && !$0.isPreview}.map{["id":$0.id,"revision":$0.revision,"patch":patch] as [String:Any]}
            _ = try await api.request(api.prefix+"/bulk",method:"POST",body:["entries":entries]); selection.removeAll(); bulk=false; reload += 1
        } catch { self.error=error.localizedDescription } }
    }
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
    @State private var artistAvatarEditor = false
    @State private var error = ""
    @State private var preview = ""
    @State private var publishedMessage = ""
    @State private var initialized = false
    @State private var showTimedLyrics = false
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
            ScrollView {
              VStack(alignment: .leading, spacing: 14) {
                HStack(spacing:16) { CatalogCover(card:card,size:82); VStack(alignment:.leading,spacing:5) { Text(card.title).font(.title2.bold()); Text(card.artist).foregroundStyle(.secondary) }; Spacer(minLength:0) }.catalogSurface()
                if !publishedMessage.isEmpty { Label(publishedMessage, systemImage: "checkmark.circle.fill").font(.subheadline).foregroundStyle(.green).frame(maxWidth: .infinity, alignment: .leading).catalogSurface() }
                if !error.isEmpty { Text(error).font(.subheadline).foregroundStyle(.orange).frame(maxWidth: .infinity, alignment: .leading).catalogSurface() }
                CatalogGroup(title:"Оригинал · \(card.original["source"] as? String ?? "local")") { Text(card.original["title"] as? String ?? ""); Text(card.original["artist"] as? String ?? "").foregroundStyle(.secondary); Text(card.id).font(.caption).textSelection(.enabled) }
                CatalogGroup(title: "Метаданные") { input("Название", "title"); input("Исполнитель", "artist"); input("Альбом", "album"); input("Жанр", "genre"); input("Год", "year").keyboardType(.numberPad); flag("Explicit", "explicit") }
                CatalogGroup(title: "Изображения") { PhotosPicker("Загрузить обложку", selection: $photo, matching: .images); if !(fields["cover_url"] ?? "").isEmpty { Text(fields["cover_url"] ?? "").font(.caption); Button("Сбросить обложку") { fields["cover_url"] = "" } }; Button("Изменить аватарку исполнителя") { artistAvatarEditor = true }.disabled(busy); Text("Аватарка общая для всех треков артиста.").font(.caption).foregroundStyle(.secondary) }
                lyricsEditor
                CatalogGroup(title: "Видимость и дубликаты") { flag("Скрыть из поиска", "hidden_search"); flag("Скрыть из рекомендаций", "hidden_recommendations"); input("ID основной версии", "duplicate_of").textInputAutocapitalization(.never); Button("Найти основную запись") { candidateQuery = card.artist + " " + card.title; targetPicker = "duplicate_of" }; if card.overrides["duplicate_of"] is String { Button("Объединить избранное и плейлисты") { Task { await previewMerge() } }.disabled(busy) }; Text("После публикации связи можно перенести ссылки из избранного и плейлистов. Исходная запись и аудиофайл сохраняются.").font(.caption).foregroundStyle(.secondary) }
                CatalogGroup(title: "Аудиоисточник") { input("ID записи с нужным аудио", "audio_track_id").textInputAutocapitalization(.never); Button("Выбрать запись") { candidateQuery = card.artist + " " + card.title; targetPicker = "audio_track_id" }; Text("Выбирай ту же композицию из опубликованного каталога. Пустое поле возвращает исходное аудио. Ранее скачанные копии нужно обновить.").font(.caption).foregroundStyle(.secondary) }
                CatalogGroup(title: "Управление") { Button("Предложить исправления") { Task { await suggest() } }; Button("История изменений") { Task { await loadHistory() } }; Button("Сбросить все правки") { for k in keys + ["plain", "synced"] { fields[k] = "" }; for k in ["explicit", "hidden_search", "hidden_recommendations"] { flags[k] = 0 } }; }
              }.padding(18)
            }.scrollDismissesKeyboard(.interactively)
                .safeAreaInset(edge:.bottom, spacing:0) { publicationBar }
                .overlay { if confirm { confirmationPanel } }
                .background(catalogBackground.ignoresSafeArea()).navigationTitle("Редактирование").navigationBarTitleDisplayMode(.inline)
                .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Закрыть") { dismiss() }.disabled(busy || confirm) }; ToolbarItem(placement: .confirmationAction) { Button("Проверить") { beginReview() }.disabled(busy || confirm) } }
                .onAppear { if !initialized { reset(); initialized = true } }.onChange(of: photo) { _, item in if let item { Task { await upload(item,"cover_url") } } }.sheet(isPresented:$artistAvatarEditor) { ArtistEditor(initialArtist: (fields["artist"] ?? "").isEmpty ? card.artist : (fields["artist"] ?? card.artist)).environmentObject(api) }
                .confirmationDialog("Объединение записей", isPresented: $mergeConfirm, titleVisibility: .visible) { Button("Перенести ссылки", role: .destructive) { Task { await mergeRecords() } }; Button("Отмена", role: .cancel) {} } message: { Text(mergeMessage) }
                .sheet(isPresented: Binding(get: { targetPicker != nil }, set: { if !$0 { targetPicker = nil } })) { candidateSheet }
                .sheet(isPresented: $history) { historySheet }
        }
    }
    private var lyricsEditor: some View {
        CatalogGroup(title:"Текст песни") {
            Text("Обычный текст").font(.subheadline.weight(.semibold))
            Text("Вставь текст песни без таймкодов.").font(.caption).foregroundStyle(.secondary)
            TextEditor(text:binding("plain")).scrollContentBackground(.hidden).frame(minHeight:190).padding(5)
                .background(.black.opacity(0.22),in:RoundedRectangle(cornerRadius:12))
            HStack {
                Text("\((fields["plain"] ?? "").count) символов").font(.caption.monospacedDigit()).foregroundStyle(.secondary)
                Spacer()
                Button("Вставить") {
                    if let copied=UIPasteboard.general.string { fields["plain"]=copied; error=""; publishedMessage="" }
                }.font(.subheadline.weight(.medium))
            }
            Button { showTimedLyrics.toggle() } label:{
                HStack { Text("Синхронизация текста (необязательно)"); Spacer(); Image(systemName:showTimedLyrics ? "chevron.up":"chevron.down") }.font(.subheadline.weight(.medium))
            }.buttonStyle(.plain)
            if showTimedLyrics {
                Text("Обычный LRC или Enhanced LRC: [00:12.50]<00:12.50>Первое <00:13.10>слово. Таймкоды слов сохраняются отдельно.").font(.caption).foregroundStyle(.secondary)
                TextEditor(text:binding("synced")).scrollContentBackground(.hidden).frame(minHeight:140).padding(5)
                    .background(.black.opacity(0.22),in:RoundedRectangle(cornerRadius:12))
            }
        }
    }
    private func beginReview() {
        guard !busy,!confirm else { return }
        UIApplication.shared.sendAction(#selector(UIResponder.resignFirstResponder),to:nil,from:nil,for:nil)
        Task { await prepare() }
    }
    private var publicationBar: some View {
        VStack(alignment:.leading,spacing:9) {
            if !error.isEmpty { Text(error).font(.caption).foregroundStyle(.orange).fixedSize(horizontal:false,vertical:true) }
            if !publishedMessage.isEmpty { Text(publishedMessage).font(.caption).foregroundStyle(.green).fixedSize(horizontal:false,vertical:true) }
            CatalogAction(title:busy ? "Обработка…" : "Проверить изменения",icon:"checkmark.circle",prominent:true) { beginReview() }.disabled(busy || confirm)
        }.padding(.horizontal,18).padding(.vertical,12).frame(maxWidth:.infinity,alignment:.leading).background(catalogBackground)
    }
    private var confirmationPanel: some View {
        ZStack {
            Color.black.opacity(0.7).ignoresSafeArea()
            VStack(alignment:.leading,spacing:14) {
                Text("Опубликовать изменения?").font(.title2.bold())
                Text(card.title + " · " + card.artist).font(.subheadline).foregroundStyle(.secondary)
                ScrollView {
                    Text(preview).font(.subheadline).frame(maxWidth:.infinity,alignment:.leading)
                }.frame(maxHeight:230)
                CatalogAction(title:"Опубликовать",icon:"checkmark",prominent:true) {
                    confirm=false
                    Task { await publish() }
                }.disabled(busy)
                CatalogAction(title:"Вернуться к редактированию",icon:"arrow.uturn.backward") { confirm=false }.disabled(busy)
            }.padding(20).background(catalogBackground,in:RoundedRectangle(cornerRadius:24))
                .overlay(RoundedRectangle(cornerRadius:24).stroke(Color.white.opacity(0.14),lineWidth:1))
                .padding(22)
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
    func searchCandidates() async { do { let (local,_,_)=try await api.page(candidateQuery); candidates=local; if !candidateQuery.isEmpty { let (remote,_,_,_)=try await api.searchRemote(candidateQuery); let known=Set(local.map(\.id)); candidates += remote.filter{!known.contains($0.id)} } } catch { self.error = error.localizedDescription } }
    func previewMerge() async { busy = true; defer { busy = false }; do { let j = try await api.request(api.prefix + "/merge-preview", method: "POST", body: ["id": card.id]); guard let target = j["target"] as? String else { throw CatalogError(message: "Основная запись не найдена") }; mergeTarget = target; mergeMessage = "Избранное: \(j["favorites"] as? Int ?? 0), плейлисты: \(j["playlists"] as? Int ?? 0). Исходная запись сохранится. Откат ссылок требует резервной копии."; mergeConfirm = true } catch { self.error = error.localizedDescription } }
    func mergeRecords() async { busy = true; defer { busy = false }; do { _ = try await api.request(api.prefix + "/merge", method: "POST", body: ["id": card.id, "target": mergeTarget]); error = "Ссылки объединены" } catch { self.error = error.localizedDescription } }
    func binding(_ key: String) -> Binding<String> { Binding(get: { fields[key] ?? "" }, set: { fields[key] = $0 }) }
    func input(_ title: String, _ key: String) -> some View { VStack(alignment:.leading,spacing:6) { Text(title).font(.caption).foregroundStyle(.secondary); TextField(card.track[key] as? String ?? title,text:binding(key)).padding(11).background(.black.opacity(0.22),in:RoundedRectangle(cornerRadius:10)) } }
    func flag(_ title: String, _ key: String) -> some View { HStack { Text(title); Spacer(); Menu(["Как в источнике","Да","Нет"][flags[key] ?? 0]) { Button("Как в источнике") { flags[key]=0 }; Button("Да") { flags[key]=1 }; Button("Нет") { flags[key]=2 } } }.padding(10).background(.black.opacity(0.2),in:RoundedRectangle(cornerRadius:10)) }
    func reset() { for k in keys { let v = card.overrides[k]; fields[k] = v as? String ?? (v as? Int).map(String.init) ?? "" }; let l = card.overrides["lyrics"] as? [String: Any]; fields["plain"] = l?["plain"] as? String ?? ""; fields["synced"] = CatalogLyricsInput.editorText(l?["lines"] as? [[String: Any]] ?? []); for k in ["explicit", "hidden_search", "hidden_recommendations"] { flags[k] = (card.overrides[k] as? Bool).map { $0 ? 1 : 2 } ?? 0 }; initial = fields; initialFlags = flags }
    func patch() throws -> [String: Any] {
        var p: [String: Any] = [:]
        for k in keys where fields[k] != initial[k] {
            let v=fields[k] ?? ""
            if v.isEmpty { p[k]=NSNull() }
            else if k=="year" {
                guard let n=Int(v) else { throw CatalogError(message:"Неверный год") }
                p[k]=n
            } else { p[k]=v }
        }
        for (k,v) in flags where v != initialFlags[k] { p[k] = v==0 ? NSNull() as Any : (v==1) as Any }
        if fields["plain"] != initial["plain"] || fields["synced"] != initial["synced"] {
            p["lyrics"] = try CatalogLyricsInput.payload(plain:fields["plain"] ?? "",timed:fields["synced"] ?? "")
        }
        return p
    }
    func entry(_ p: [String: Any]) -> [String: Any] { ["id": card.id,"revision":card.revision,"patch":p] }
    func prepare() async {
        guard !busy,!confirm else { return }
        busy=true; error=""; publishedMessage=""; pending=[:]
        defer { busy=false }
        do {
            let changes=try patch()
            guard !changes.isEmpty else { throw CatalogError(message:"Нет изменений. Вставь или отредактируй текст.") }
            let response=try await api.request(api.prefix+"/preview",method:"POST",body:entry(changes))
            guard response["proposed_override"] is [String:Any] else { throw CatalogError(message:"Сервер не подтвердил проверку правок.") }
            pending=changes
            preview=changes.keys.sorted().map { key in
                let value=changes[key]
                if key=="lyrics" {
                    if let lyrics=value as? [String:Any] {
                        let plain=lyrics["plain"] as? String ?? ""
                        let lines=lyrics["lines"] as? [[String:Any]] ?? []
                        let words=lines.reduce(0){$0+(($1["words"] as? [[String:Any]])?.count ?? 0)}
                        let previewText=plain.isEmpty ? lines.compactMap{$0["text"] as? String}.joined(separator:"\n") : plain
                        return "Текст песни: \(previewText.count) символов, \(lines.count) строк с временем, \(words) слов с отдельными таймкодами\n\n"+String(previewText.prefix(1200))
                    }
                    return "Текст песни: вернуть исходный"
                }
                let names=["title":"Название","artist":"Исполнитель","album":"Альбом","genre":"Жанр","year":"Год","explicit":"Explicit","hidden_search":"Скрытие из поиска","hidden_recommendations":"Скрытие из рекомендаций","cover_url":"Обложка","artist_image_url":"Фото исполнителя","duplicate_of":"Дубликат","audio_track_id":"Аудиоисточник"]
                return "\(names[key] ?? key): \(value is NSNull ? "сброс" : String(describing:value ?? ""))"
            }.joined(separator:"\n\n")
            confirm=true
        } catch { self.error="Проверка не пройдена: "+error.localizedDescription }
    }
    func publish() async {
        guard !busy else { return }
        busy = true; publishedMessage = ""; error = ""
        defer { busy = false }
        let id = card.id, previousRevision = card.revision
        let requestedLyrics = pending["lyrics"]
        do {
            let response = Card(try await api.request(api.prefix + "/publish", method: "POST", body: entry(pending)))
            guard response.id == id, response.revision >= previousRevision else {
                throw CatalogError(message: "Сервер не подтвердил новую версию. Обнови карточку и проверь историю.")
            }
            card = response
            reset()
            do {
                let saved = try await api.detail(id)
                guard saved.id == id, saved.revision == response.revision else {
                    throw CatalogError(message: "Версия записи изменилась после публикации.")
                }
                card = saved; reset()
                if let requestedLyrics {
                    if requestedLyrics is NSNull {
                        guard saved.overrides["lyrics"] == nil else { throw CatalogError(message:"Сброс текста не подтверждён") }
                    } else if let submitted=requestedLyrics as? [String:Any] {
                        let lyrics=try await api.request("/api/lyrics/"+id)
                        let actual=lyrics["plain"] as? String ?? ""
                        let expected=submitted["plain"] as? String ?? ""
                        let lines=submitted["lines"] as? [[String:Any]] ?? []
                        let expectedText=expected.isEmpty ? lines.compactMap{$0["text"] as? String}.joined(separator:"\n") : expected
                        guard actual==expectedText, CatalogLyricsInput.matchesPublished(lines,lyrics["lines"] as? [[String:Any]] ?? []) else {
                            publishedMessage="Текст сохранён в каталоге, но музыкальный API вернул другой текст."
                            return
                        }
                    }
                    publishedMessage="Текст опубликован · версия \(saved.revision)."
                    return
                }
                publishedMessage = "Правки сохранены · версия \(saved.revision). Проверяем выдачу музыки…"
                let result = try await api.request("/api/shared-track/" + id)
                let tracks = result["tracks"] as? [[String:Any]] ?? []
                guard let track = tracks.first(where: { $0["id"] as? String == id }),
                      (track["catalog_revision"] as? Int ?? 0) >= saved.revision else {
                    publishedMessage = "Правки сохранены, но музыкальный API возвращает старую версию."
                    return
                }
                let keys = ["title","artist","album","explicit","cover_url"]
                let equal = keys.allSatisfy { key in
                    NSDictionary(dictionary:["v":track[key] ?? NSNull()]).isEqual(NSDictionary(dictionary:["v":saved.track[key] ?? NSNull()]))
                }
                publishedMessage = equal
                    ? "Опубликовано · версия \(saved.revision). Музыкальный API подтвердил изменения."
                    : "Правки сохранены, но музыкальный API возвращает другие метаданные."
            } catch {
                publishedMessage = "Сервер принял изменения · версия \(response.revision)."
                self.error = "Повторная проверка не удалась: " + error.localizedDescription
            }
        } catch { self.error = error.localizedDescription }
    }
    func suggest() async { do { let j = try await api.request(api.prefix + "/suggestions/" + card.id); let p = j["patch"] as? [String: String] ?? [:]; for (k,v) in p { fields[k] = v }; error = p.isEmpty ? "Исправлений не найдено" : "Проверь предложенные значения перед публикацией" } catch { self.error = error.localizedDescription } }
    func upload(_ item: PhotosPickerItem, _ key: String) async { busy = true; defer { busy = false }; do { fields[key] = try await api.image(item) } catch { self.error = error.localizedDescription } }
    func loadHistory() async { do { let j = try await api.request(api.prefix + "/history/" + card.id); events = j["events"] as? [[String: Any]] ?? []; history = true } catch { self.error = error.localizedDescription } }
    func rollback(_ event: [String: Any]) async { guard let rev = event["revision"] as? Int else { return }; busy = true; defer { busy = false }; do { card = Card(try await api.request(api.prefix + "/rollback", method: "POST", body: ["id":card.id,"revision":card.revision,"event_revision":rev])); reset(); history = false } catch { self.error = error.localizedDescription; history = false } }
}
/// File-based import avoids loading the entire original photograph into memory.
private struct AvatarOriginalFile: Transferable {
    let url: URL

    static var transferRepresentation: some TransferRepresentation {
        FileRepresentation(importedContentType: .image) { received in
            let directory = FileManager.default.temporaryDirectory
                .appendingPathComponent("NightwellAvatar-" + UUID().uuidString, isDirectory: true)
            try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
            let destination = directory.appendingPathComponent("original")
            do {
                try FileManager.default.copyItem(at: received.file, to: destination)
                return Self(url: destination)
            } catch {
                try? FileManager.default.removeItem(at: directory)
                throw error
            }
        }
    }
}

private enum AvatarPreparation {
    static func jpeg(from url: URL) throws -> Data {
        guard let source = CGImageSourceCreateWithURL(url as CFURL,
            [kCGImageSourceShouldCache: false] as CFDictionary),
              let thumbnail = CGImageSourceCreateThumbnailAtIndex(source, 0, [
                kCGImageSourceCreateThumbnailFromImageAlways: true,
                kCGImageSourceCreateThumbnailWithTransform: true,
                kCGImageSourceThumbnailMaxPixelSize: 2048,
                kCGImageSourceShouldCacheImmediately: true
              ] as CFDictionary) else {
            throw CatalogError(message:"Не удалось открыть фото")
        }

        let image = UIImage(cgImage: thumbnail)
        let side = min(image.size.width, image.size.height)
        guard side.isFinite, side > 0 else { throw CatalogError(message:"Некорректное фото") }
        let format = UIGraphicsImageRendererFormat(); format.scale = 1; format.opaque = true
        // No size check on the original. Preserve the selected resolution up
        // to 1024px; the upload protocol splits the encoded JPEG into parts.
        var out = min(1024, side)
        for _ in 0..<4 {
            let scale = out / side
            let square = UIGraphicsImageRenderer(size:CGSize(width:out,height:out),format:format).image { context in
                UIColor.black.setFill()
                context.fill(CGRect(x:0,y:0,width:out,height:out))
                let w=image.size.width*scale,h=image.size.height*scale
                image.draw(in:CGRect(x:(out-w)/2,y:(out-h)/2,width:w,height:h))
            }
            if let data = square.jpegData(compressionQuality:0.96), !data.isEmpty { return data }
            out = max(64, floor(out * 0.75))
        }
        throw CatalogError(message:"Не удалось обработать фото")
    }
}

struct ArtistEditor: View {
    @EnvironmentObject var api: CatalogAPI
    @Environment(\.dismiss) var dismiss
    @State private var original = ""
    @State private var name = ""
    @State private var selected = ""
    @State private var matches: [String] = []
    @State private var imageURL: String?
    @State private var currentImage: UIImage?
    @State private var picked: UIImage?
    @State private var jpeg: Data?
    @State private var managed = false
    @State private var loaded = false
    @State private var message = ""
    @State private var photo: PhotosPickerItem?
    @State private var busy = false
    @State private var confirmRemove = false
    private var artistName: String { selected.trimmingCharacters(in:.whitespacesAndNewlines) }
    init(initialArtist: String = "") {
        _selected = State(initialValue:initialArtist)
    }
    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(spacing:16) {
                    CatalogGroup(title:"Аватарка исполнителя") {
                        TextField("Имя исполнителя",text:$selected).textFieldStyle(.roundedBorder)
                            .disabled(busy)
                            .onChange(of:selected) { _,_ in loaded=false; managed=false; currentImage=nil; imageURL=nil; picked=nil; jpeg=nil; matches=[]; message="" }
                        CatalogAction(title:"Найти исполнителя",icon:"magnifyingglass") { Task { await searchArtists() } }.disabled(busy || artistName.count < 2)
                        ForEach(matches,id:\.self) { value in
                            Button(value) { selected=value; Task { await loadAvatar() } }.disabled(busy)
                        }
                        CatalogAction(title:"Открыть по точному имени",icon:"person.crop.circle") { Task { await loadAvatar() } }.disabled(busy || artistName.isEmpty)
                        if loaded {
                            HStack {
                                Spacer()
                                ZStack {
                                    Circle().fill(Color.white.opacity(0.06))
                                    if let image = picked ?? currentImage {
                                        Image(uiImage:image).resizable().scaledToFill()
                                    } else if let imageURL,let url=URL(string:imageURL),url.scheme=="https" {
                                        AsyncImage(url:url) { phase in
                                            if let image=phase.image { image.resizable().scaledToFill() }
                                            else { Image(systemName:"person.crop.circle").font(.system(size:44)).foregroundStyle(.secondary) }
                                        }
                                    } else {
                                        Image(systemName:"person.crop.circle").font(.system(size:44)).foregroundStyle(.secondary)
                                    }
                                }.frame(width:144,height:144).clipShape(Circle())
                                Spacer()
                            }
                            Text(picked != nil ? "Новое фото · предпросмотр" : managed ? "Фото хранится на сервере" : "Фото из источника или не задано")
                                .font(.caption).foregroundStyle(.secondary)
                            PhotosPicker(selection:$photo,matching:.images) { Label("Выбрать новое фото",systemImage:"photo.on.rectangle") }.disabled(busy)
                            CatalogAction(title:"Сохранить аватарку",icon:"checkmark",prominent:true) { Task { await saveAvatar() } }.disabled(busy || jpeg == nil)
                            if managed {
                                Button("Вернуть фото из источника",role:.destructive) { confirmRemove=true }.disabled(busy)
                            }
                        }
                    }
                    if busy { ProgressView() }
                    if !message.isEmpty { Text(message).font(.subheadline).foregroundStyle(.secondary).frame(maxWidth:.infinity,alignment:.leading) }
                    CatalogGroup(title:"Объединение страниц") {
                        TextField("Старое имя",text:$original).textFieldStyle(.roundedBorder)
                        TextField("Основное имя",text:$name).textFieldStyle(.roundedBorder)
                        Text("Меняется отображаемое имя; ID треков остаются прежними. Аватарка редактируется отдельно.").font(.caption).foregroundStyle(.secondary)
                        CatalogAction(title:"Объединить страницы",icon:"arrow.triangle.merge") { Task { await mergeArtist() } }.disabled(busy || original.isEmpty || name.isEmpty)
                    }
                }.padding(18)
            }.background(catalogBackground.ignoresSafeArea())
            .navigationTitle("Исполнители")
            .toolbar { ToolbarItem(placement:.cancellationAction) { Button("Готово") { dismiss() }.disabled(busy) } }
            .confirmationDialog("Удалить серверную замену?",isPresented:$confirmRemove,titleVisibility:.visible) {
                Button("Вернуть фото из источника",role:.destructive) { Task { await removeAvatar() } }
                Button("Отмена",role:.cancel) {}
            }
            .onChange(of:photo) { _,item in if let item { Task { await prepare(item) } } }
            .task { if !artistName.isEmpty && !loaded { await loadAvatar() } }
        }
    }
    @MainActor private func searchArtists() async {
        busy=true; defer { busy=false }; message=""
        do {
            let value=try await api.request("/api/artists",query:[.init(name:"q",value:artistName),.init(name:"limit",value:"30")])
            matches=(value["artists"] as? [[String:Any]] ?? []).compactMap { $0["name"] as? String }
            if matches.isEmpty { message="Не найдено. Можно открыть по точному имени." }
        } catch { message=error.localizedDescription }
    }
    @MainActor private func apply(_ value:[String:Any]) async {
        imageURL=value["image_url"] as? String
        managed=value["managed"] as? Bool == true
        currentImage=nil; picked=nil; jpeg=nil; loaded=true
        if let imageURL { currentImage=await api.cover(imageURL) }
    }
    @MainActor private func loadAvatar() async {
        busy=true; defer { busy=false }; message=""
        do { await apply(try await api.artistAvatar(artistName)) }
        catch { message=error.localizedDescription }
    }
    @MainActor private func prepare(_ item:PhotosPickerItem) async {
        busy=true; defer { busy=false; photo=nil }
        picked=nil; jpeg=nil
        message="Подготавливаем фото…"
        do {
            let bytes: Data
            if let original = try? await item.loadTransferable(type: AvatarOriginalFile.self) {
                let url = original.url
                defer { try? FileManager.default.removeItem(at:url.deletingLastPathComponent()) }
                bytes = try await Task.detached(priority:.userInitiated) {
                    try AvatarPreparation.jpeg(from:url)
                }.value
            } else {
                // Some Photos providers only export a data representation.
                guard let data=try await item.loadTransferable(type:Data.self) else {
                    throw CatalogError(message:"Не удалось получить фото из галереи")
                }
                let folder=FileManager.default.temporaryDirectory.appendingPathComponent("NightwellAvatar-"+UUID().uuidString,isDirectory:true)
                try FileManager.default.createDirectory(at:folder,withIntermediateDirectories:true)
                defer { try? FileManager.default.removeItem(at:folder) }
                let url=folder.appendingPathComponent("original")
                try data.write(to:url,options:.atomic)
                bytes = try await Task.detached(priority:.userInitiated) {
                    try AvatarPreparation.jpeg(from:url)
                }.value
            }
            guard let preview=UIImage(data:bytes) else { throw CatalogError(message:"Не удалось подготовить фото") }
            picked=preview; jpeg=bytes; message="Проверь фото и нажми «Сохранить аватарку»"
        } catch { message=error.localizedDescription }
    }
    @MainActor private func saveAvatar() async {
        guard let jpeg else { return }
        busy=true;defer { busy=false }
        do {
            let value=try await api.artistAvatar(artistName,method:"PUT",jpeg:jpeg)
            guard value["managed"] as? Bool == true else { throw CatalogError(message:"Сервер не подтвердил сохранение") }
            guard let published=value["image_url"] as? String else { throw CatalogError(message:"Сервер не вернул ссылку на аватарку") }
            await apply(value)
            message="Аватарка записана. Проверяем выдачу…"
            let verified = try await api.verifyAvatar(artistName, expected:published)
            currentImage=verified;message="Аватарка сохранена и доступна музыкальным клиентам"
        } catch { message=error.localizedDescription }
    }
    @MainActor private func removeAvatar() async {
        busy=true;defer { busy=false }
        do {
            let value=try await api.artistAvatar(artistName,method:"DELETE")
            guard value["managed"] as? Bool == false else { throw CatalogError(message:"Сервер не подтвердил удаление") }
            await apply(value);message="Серверная замена удалена"
        } catch { message=error.localizedDescription }
    }
    @MainActor private func mergeArtist() async {
        busy=true;defer { busy=false }
        do { _ = try await api.request(api.prefix+"/artist",method:"POST",body:["original":original,"name":name]);message="Страницы объединены";original="";name="" }
        catch { message=error.localizedDescription }
    }
}
