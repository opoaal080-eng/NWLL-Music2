import SwiftUI
import UniformTypeIdentifiers
import QuickLook
import PhotosUI
import UIKit

private struct SupportPreviewItem: Identifiable { let id = UUID(); let url: URL }
private struct SupportFilePreview: UIViewControllerRepresentable {
    let url: URL
    func makeCoordinator() -> Coordinator { Coordinator(url: url) }
    func makeUIViewController(context: Context) -> QLPreviewController {
        let controller = QLPreviewController()
        controller.dataSource = context.coordinator
        return controller
    }
    func updateUIViewController(_ controller: QLPreviewController, context: Context) {}
    final class Coordinator: NSObject, QLPreviewControllerDataSource {
        let url: URL
        init(url: URL) { self.url = url }
        func numberOfPreviewItems(in controller: QLPreviewController) -> Int { 1 }
        func previewController(_ controller: QLPreviewController, previewItemAt index: Int) -> QLPreviewItem { url as NSURL }
    }
}
private struct TicketList: Decodable { let tickets: [SupportTicket] }
private struct SupportAttachment: Identifiable, Decodable {
    let id: String
    let name: String
    let size: Int
}
private struct SupportTicket: Identifiable, Decodable {
    let id: String
    let subject: String
    let status: String
    let messages: [SupportMessage]?
    let attachments: [SupportAttachment]?
}
private struct SupportMessage: Identifiable, Decodable {
    let id: String
    let author_role: String
    let body: String
}
private struct TicketCreated: Decodable { let id: String }

struct NativeSupportView: View {
    @Environment(\.nightwellAppearance) private var appearance
    @EnvironmentObject private var store: MusicStore
    let close: () -> Void
    @State private var adminMode = false
    @State private var composing = false
    @State private var loadingTickets = false
    @State private var openingTicket = false
    @State private var replyDraft = ""
    @FocusState private var replyFocused: Bool
    @State private var tickets: [SupportTicket] = []
    @State private var selected: SupportTicket?
    @State private var subject = ""
    @State private var message = ""
    @State private var kind = "question"
    @State private var error = ""
    @State private var busy = false
    @State private var importFile = false
    @State private var uploading = false
    @State private var previewItem: SupportPreviewItem?
    @State private var showAttachmentSources = false
    @State private var selectedPhoto: PhotosPickerItem?
    @State private var showGallery = false
    @State private var attachmentStatus = ""
    private let statuses = ["new", "in_progress", "waiting_user", "resolved", "closed"]
    private let statusNames = ["new": "Новое", "in_progress": "В работе", "waiting_user": "Ожидает ответа", "resolved": "Решено", "closed": "Закрыто"]
    private var isAdmin: Bool { store.account?.is_admin == true }
    private func path(_ id: String) -> String {
        "/api/support/" + (adminMode ? "admin/" : "") + "tickets/" + id
    }
    private let categories = [("Вопрос", "question", "questionmark.circle"), ("Ошибка", "bug", "exclamationmark.triangle"), ("Предложение", "suggestion", "lightbulb"), ("Аккаунт", "account", "person.crop.circle"), ("Другое", "other", "ellipsis.circle")]
    private var canCreate: Bool {
        subject.trimmingCharacters(in: .whitespacesAndNewlines).count >= 4 &&
        message.trimmingCharacters(in: .whitespacesAndNewlines).count >= 5 && !busy
    }
    private var categoryName: String { categories.first { $0.1 == kind }?.0 ?? "Другое" }
    private var categoryIcon: String { categories.first { $0.1 == kind }?.2 ?? "ellipsis.circle" }

    var body: some View {
        VStack(spacing: 0) {
            header
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 16) {
                    if !error.isEmpty { notice(error, icon: "exclamationmark.circle") }
                    if let ticket = selected {
                        conversation(ticket)
                    } else if composing && !adminMode {
                        newTicket
                    } else {
                        ticketList
                    }
                }
                .padding(.horizontal, 20)
                .padding(.top, 8)
                .padding(.bottom, 24)
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .scrollDismissesKeyboard(.interactively)
            .refreshable {
                if let ticket = selected { await open(ticket.id) }
                else { await refresh() }
            }
        }
        .foregroundStyle(.white)
        .tint(appearance.accent)
        .sheet(item: $previewItem) { item in
            NavigationStack {
                SupportFilePreview(url: item.url)
                    .navigationTitle("Вложение")
                    .navigationBarTitleDisplayMode(.inline)
                    .toolbar {
                        ToolbarItem(placement: .topBarTrailing) {
                            Button { previewItem = nil } label: { Image(systemName: "xmark").fontWeight(.semibold) }
                                .accessibilityLabel("Закрыть вложение")
                                .tint(appearance.accent)
                        }
                    }
            }
            .presentationDetents([.large])
        }
        .confirmationDialog("Откуда прикрепить?", isPresented: $showAttachmentSources) {
            Button("Выбрать из файлов") { importFile = true }
            Button("Выбрать из галереи") { showGallery = true }
        }
        .photosPicker(isPresented: $showGallery, selection: $selectedPhoto, matching: .images)
        .onChange(of: selectedPhoto) { _, item in
            guard let item, let ticket = selected else { return }
            Task {
                uploading = true
                attachmentStatus = "Загрузка изображения…"
                defer { uploading = false; selectedPhoto = nil }
                do {
                    guard let data = try await item.loadTransferable(type: Data.self) else {
                        throw APIError(message: "Не удалось получить фотографию")
                    }
                    guard let image = UIImage(data: data), let jpeg = image.jpegData(compressionQuality: 0.85) else {
                        throw APIError(message: "Не удалось обработать изображение")
                    }
                    try await store.api.uploadSupportAttachment(ticketID: ticket.id, name: UUID().uuidString + ".jpg", data: jpeg)
                    await open(ticket.id)
                    attachmentStatus = "Фото прикреплено"
                } catch { attachmentStatus = "Ошибка: " + error.localizedDescription }
            }
        }
        .fileImporter(isPresented: $importFile, allowedContentTypes: [.item], allowsMultipleSelection: true) { result in
            guard let ticket = selected else { return }
            Task {
                uploading = true
                defer { uploading = false }
                do {
                    let files = try result.get()
                    guard !files.isEmpty else { return }
                    var completed = 0
                    for (index, file) in files.enumerated() {
                        attachmentStatus = "Загрузка \(index + 1) из \(files.count)…"
                        let accessed = file.startAccessingSecurityScopedResource()
                        defer { if accessed { file.stopAccessingSecurityScopedResource() } }
                        var coordinationError: NSError?
                        var readError: Error?
                        var data: Data?
                        let coordinator = NSFileCoordinator(filePresenter: nil)
                        coordinator.coordinate(readingItemAt: file, options: [], error: &coordinationError) { readableURL in
                            do { data = try Data(contentsOf: readableURL) }
                            catch { readError = error }
                        }
                        if let coordinationError { throw coordinationError }
                        if let readError { throw readError }
                        guard let data else { throw APIError(message: "Не удалось прочитать выбранный файл") }
                        guard data.count <= 10 * 1024 * 1024 else {
                            throw APIError(message: "Файл \(file.lastPathComponent) больше 10 МБ")
                        }
                        try await store.api.uploadSupportAttachment(ticketID: ticket.id, name: file.lastPathComponent, data: data)
                        completed += 1
                    }
                    await open(ticket.id)
                    attachmentStatus = "Прикреплено файлов: \(completed)"
                } catch {
                    attachmentStatus = "Ошибка загрузки: " + error.localizedDescription
                }
            }
        }
        .background(Color.clear)
        .clipShape(RoundedRectangle(cornerRadius: 32, style: .continuous))
        .task { await refresh() }
    }
    private var header: some View {
        NightwellPanelHeader(
            title: selected != nil ? "Обращение" : (composing ? "Новое обращение" : "Поддержка"),
            showsBack: selected != nil || composing,
            backLabel: "К списку обращений", closeLabel: "Закрыть поддержку",
            backDisabled: busy || uploading,
            onBack: {
                selected = nil
                composing = false
                replyDraft = ""
                error = ""
                attachmentStatus = ""
                replyFocused = false
            }, onClose: close
        )
    }

    private var ticketList: some View {
        VStack(alignment: .leading, spacing: 16) {
            NightwellPanelIntro(icon: "bubble.left.and.bubble.right",
                               title: "Мы на связи", subtitle: "Вопросы, ошибки и предложения",
                               tint: appearance.accent)
            if isAdmin {
                NightwellFeatureSegments(selection: $adminMode, options: [("Мои", false), ("Администрирование", true)])
                    .onChange(of: adminMode) { _, _ in
                        selected = nil; composing = false; error = ""; replyDraft = ""
                        Task { await refresh() }
                    }
            }
            if !adminMode {
                Button {
                    composing = true; error = ""
                } label: {
                    Label("Создать обращение", systemImage: "plus")
                }
                .buttonStyle(NightwellFeatureButtonStyle(primary: true))
            }
            HStack {
                Text(adminMode ? "Все обращения" : "Мои обращения")
                    .font(.headline)
                    .accessibilityAddTraits(.isHeader)
                Spacer()
                Text(String(tickets.count))
                    .font(.caption.monospacedDigit())
                    .foregroundStyle(.secondary)
                Button { Task { await refresh() } } label: {
                    Image(systemName: "arrow.clockwise")
                        .font(.system(size: 17, weight: .medium))
                        .frame(width: 44, height: 44)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .disabled(loadingTickets || openingTicket)
                .accessibilityLabel("Обновить обращения")
            }
            if loadingTickets && tickets.isEmpty {
                ProgressView().frame(maxWidth: .infinity, minHeight: 80)
            } else if tickets.isEmpty {
                VStack(spacing: 9) {
                    Image(systemName: "tray")
                        .font(.system(size: 28, weight: .light))
                        .foregroundStyle(.secondary)
                    Text("Нет обращений").font(.subheadline.weight(.semibold))
                    Text(adminMode ? "Новые обращения появятся здесь" : "Твои обращения появятся здесь")
                        .font(.caption).foregroundStyle(.secondary)
                }
                .multilineTextAlignment(.center)
                .frame(maxWidth: .infinity)
                .padding(.vertical, 30)
            } else {
                LazyVStack(spacing: 2) {
                    ForEach(tickets) { item in
                        Button {
                            replyDraft = ""; attachmentStatus = ""
                            Task {
                                openingTicket = true
                                await open(item.id)
                                openingTicket = false
                            }
                        } label: {
                            NightwellPanelRow(icon: statusIcon(item.status), title: item.subject,
                                              subtitle: statusNames[item.status] ?? item.status,
                                              tint: statusColor(item.status), subtitleTint: statusColor(item.status))
                        }
                        .buttonStyle(.plain)
                        .disabled(openingTicket || loadingTickets)
                    }
                }
            }
        }
    }

    private var newTicket: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("Расскажи, чем помочь").font(.title2.bold())
            Text("После создания обращения можно прикрепить изображения и документы до 10 МБ.")
                .font(.subheadline).foregroundStyle(.secondary)
            Text("Тема").font(.caption.weight(.medium)).foregroundStyle(.secondary)
            TextField("Кратко опиши вопрос", text: $subject)
                .font(.subheadline)
                .padding(14).frame(minHeight: 48)
                .nightwellFeatureCard(14)
            Text("Категория").font(.caption.weight(.medium)).foregroundStyle(.secondary)
            Menu {
                ForEach(categories.indices, id: \.self) { index in
                    let category = categories[index]
                    Button { kind = category.1 } label: {
                        Label(category.0, systemImage: kind == category.1 ? "checkmark" : category.2)
                    }
                }
            } label: {
                HStack(spacing: 10) {
                    Image(systemName: categoryIcon).foregroundStyle(appearance.accent)
                    Text(categoryName)
                    Spacer()
                    Image(systemName: "chevron.down").font(.caption.weight(.medium))
                        .foregroundStyle(.secondary)
                }
                .font(.subheadline)
                .padding(14).frame(minHeight: 48)
                .nightwellFeatureCard(14)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Категория: " + categoryName)
            Text("Описание").font(.caption.weight(.medium)).foregroundStyle(.secondary)
            TextField("Что произошло?", text: $message, axis: .vertical)
                .font(.subheadline)
                .lineLimit(4...9)
                .padding(14).frame(minHeight: 108, alignment: .topLeading)
                .nightwellFeatureCard(14)
            Button {
                Task {
                    await create()
                    if selected != nil { composing = false }
                }
            } label: {
                HStack(spacing: 8) {
                    if busy { ProgressView().tint(.black) }
                    Text("Отправить обращение")
                }
            }
            .buttonStyle(NightwellFeatureButtonStyle(primary: true))
            .disabled(!canCreate)
        }
    }

    private func conversation(_ ticket: SupportTicket) -> some View {
        VStack(alignment: .leading, spacing: 16) {
            VStack(alignment: .leading, spacing: 8) {
                Text(ticket.subject)
                    .font(.title2.bold())
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityAddTraits(.isHeader)
                Label(statusNames[ticket.status] ?? ticket.status, systemImage: statusIcon(ticket.status))
                    .font(.caption.weight(.medium))
                    .foregroundStyle(statusColor(ticket.status))
            }
            if adminMode {
                Menu {
                    ForEach(statuses, id: \.self) { status in
                        Button {
                            Task { await updateStatus(ticket.id, status) }
                        } label: {
                            Label(statusNames[status] ?? status, systemImage: ticket.status == status ? "checkmark" : statusIcon(status))
                        }
                    }
                } label: {
                    HStack {
                        Label("Изменить статус", systemImage: "slider.horizontal.3")
                        Spacer()
                        Image(systemName: "chevron.down").font(.caption)
                    }
                    .font(.subheadline)
                    .frame(minHeight: 44)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            }
            Text("Переписка").font(.headline).accessibilityAddTraits(.isHeader)
            if (ticket.messages ?? []).isEmpty {
                Text("Сообщений пока нет").font(.subheadline).foregroundStyle(.secondary)
                    .frame(maxWidth: .infinity).padding(.vertical, 18)
            }
            ForEach(ticket.messages ?? []) { entry in
                messageBubble(entry)
            }
            if !(ticket.attachments ?? []).isEmpty {
                Text("Вложения").font(.headline).accessibilityAddTraits(.isHeader)
                ForEach(ticket.attachments ?? []) { attachment in
                    Button { Task { await preview(ticket.id, attachment) } } label: {
                        HStack(spacing: 12) {
                            Image(systemName: "doc")
                                .font(.system(size: 22, weight: .medium))
                                .foregroundStyle(appearance.accent)
                                .frame(width: 36, height: 44)
                            VStack(alignment: .leading, spacing: 4) {
                                Text(attachment.name).font(.subheadline).lineLimit(2)
                                Text(ByteCountFormatter.string(fromByteCount: Int64(attachment.size), countStyle: .file))
                                    .font(.caption).foregroundStyle(.secondary)
                            }
                            Spacer(minLength: 0)
                            Image(systemName: "arrow.down.to.line")
                                .font(.system(size: 15, weight: .medium))
                                .foregroundStyle(.secondary)
                        }
                        .frame(minHeight: 48)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                }
            }
            if !attachmentStatus.isEmpty { notice(attachmentStatus, icon: "paperclip") }
            if ticket.status != "closed" {
                VStack(alignment: .leading, spacing: 8) {
                    TextField(adminMode ? "Ответ пользователю" : "Дополнить обращение", text: $replyDraft, axis: .vertical)
                        .font(.subheadline)
                        .focused($replyFocused)
                        .lineLimit(2...7)
                        .padding(14)
                        .nightwellFeatureCard(14)
                    HStack(spacing: 8) {
                        Button { showAttachmentSources = true } label: {
                            if uploading {
                                ProgressView().frame(width: 44, height: 44)
                            } else {
                                Image(systemName: "paperclip")
                                    .font(.system(size: 21, weight: .medium))
                                    .frame(width: 44, height: 44)
                            }
                        }
                        .buttonStyle(.plain)
                        .disabled(uploading || busy)
                        .accessibilityLabel("Прикрепить файл до 10 МБ")
                        Text("До 10 МБ").font(.caption).foregroundStyle(.secondary)
                        Spacer(minLength: 4)
                        Button {
                            replyFocused = false
                            Task { await reply(ticket.id) }
                        } label: {
                            Image(systemName: "arrow.up")
                                .font(.system(size: 19, weight: .semibold))
                                .frame(width: 44, height: 44)
                                .foregroundStyle(.black)
                                .background(appearance.primaryFill, in: Circle())
                                .opacity(replyDraft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || busy ? 0.35 : 1)
                        }
                        .buttonStyle(.plain)
                        .disabled(replyDraft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || busy || uploading)
                        .accessibilityLabel("Отправить сообщение")
                    }
                }
            } else {
                notice("Обращение закрыто", icon: "lock")
            }
        }
    }

    private func messageBubble(_ entry: SupportMessage) -> some View {
        let own = adminMode ? entry.author_role == "admin" : entry.author_role != "admin"
        return HStack(alignment: .top, spacing: 0) {
            if own { Spacer(minLength: 24) }
            VStack(alignment: .leading, spacing: 6) {
                Text(entry.author_role == "admin" ? "Поддержка" : (adminMode ? "Пользователь" : "Ты"))
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(own ? appearance.accent : .secondary)
                Text(entry.body)
                    .font(.subheadline)
                    .textSelection(.enabled)
                    .fixedSize(horizontal: false, vertical: true)
            }
            .padding(12)
            .background(own ? appearance.accent.opacity(0.12) : .white.opacity(0.055),
                        in: RoundedRectangle(cornerRadius: 16, style: .continuous))
            if !own { Spacer(minLength: 24) }
        }
        .frame(maxWidth: .infinity)
    }

    private func notice(_ value: String, icon: String) -> some View {
        Label(value, systemImage: icon)
            .font(.caption)
            .foregroundStyle(.secondary)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.vertical, 5)
    }

    private func statusIcon(_ status: String) -> String {
        switch status {
        case "new": return "envelope"
        case "in_progress": return "clock"
        case "waiting_user": return "bubble.left"
        case "resolved": return "checkmark.circle"
        case "closed": return "lock"
        default: return "questionmark.circle"
        }
    }

    private func statusColor(_ status: String) -> Color {
        switch status {
        case "new", "in_progress", "waiting_user": return appearance.accent
        case "resolved": return .green
        default: return .secondary
        }
    }

    private func preview(_ id: String, _ attachment: SupportAttachment) async {
        do {
            let downloaded = try await store.api.downloadSupportAttachment(ticketID: id, attachmentID: attachment.id)
            let destination = downloaded.deletingLastPathComponent().appendingPathComponent(UUID().uuidString + "-" + attachment.name)
            try FileManager.default.moveItem(at: downloaded, to: destination)
            previewItem = SupportPreviewItem(url: destination)
        } catch { self.error = error.localizedDescription }
    }
    private func refresh() async {
        loadingTickets = true
        defer { loadingTickets = false }
        #if DEBUG
        if ProcessInfo.processInfo.arguments.contains("--native-smoke-support") {
            tickets = [SupportTicket(id: "preview", subject: "1тмлмьмб", status: "closed", messages: [], attachments: [])]
            return
        }
        #endif
        do {
            let result: TicketList = try await store.api.request("/api/support/" + (adminMode ? "admin/" : "") + "tickets")
            tickets = result.tickets
            error = ""
        } catch { self.error = error.localizedDescription }
    }
    private func open(_ id: String) async {
        do {
            let item: SupportTicket = try await store.api.request(path(id))
            selected = item
            error = ""
        } catch { self.error = error.localizedDescription }
    }
    private func create() async {
        busy = true; defer { busy = false }
        do {
            let result: TicketCreated = try await store.api.request("/api/support/tickets", method: "POST",
                body: ["subject": subject, "kind": kind, "body": message])
            subject = ""; message = ""
            await refresh(); await open(result.id)
        } catch { self.error = error.localizedDescription }
    }
    private func reply(_ id: String) async {
        busy = true; defer { busy = false }
        do {
            let _: OK = try await store.api.request(path(id) + "/messages", method: "POST", body: ["body": replyDraft])
            replyDraft = ""; await open(id); await refresh()
        } catch { self.error = error.localizedDescription }
    }
    private func updateStatus(_ id: String, _ status: String) async {
        do {
            let _: OK = try await store.api.request(path(id) + "/status", method: "PATCH", body: ["status": status])
            await open(id); await refresh()
        } catch { self.error = error.localizedDescription }
    }
}

 // Shared presentation primitives keep support and settings visually identical.
struct NightwellPanelHeader: View {
    @Environment(\.nightwellAppearance) private var appearance
    let title: String
    let showsBack: Bool
    let backLabel: String
    let closeLabel: String
    var backDisabled = false
    let onBack: () -> Void
    let onClose: () -> Void

    var body: some View {
        HStack(spacing: 4) {
            if showsBack {
                Button(action: onBack) {
                    Image(systemName: "chevron.left")
                        .font(.system(size: 19, weight: .medium))
                        .frame(width: 44, height: 44)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .disabled(backDisabled)
                .accessibilityLabel(backLabel)
            }
            Text(appearance == .terminal ? "> " + title : title)
                .font(.system(size:21,weight:.bold,design:appearance == .terminal ? .monospaced : .default))
                .foregroundStyle(appearance == .terminal ? appearance.accent : Color.white)
                .lineLimit(1)
                .minimumScaleFactor(0.75)
                .accessibilityAddTraits(.isHeader)
            Spacer(minLength: 4)
            Button(action: onClose) {
                Image(systemName: "xmark")
                    .font(.system(size: 17, weight: .medium))
                    .frame(width: 44, height: 44)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel(closeLabel)
        }
        .padding(.leading, showsBack ? 10 : 20)
        .padding(.trailing, 12)
        .padding(.top, 12)
        .padding(.bottom, 8)
    }
}

struct NightwellPanelIntro: View {
    @Environment(\.nightwellAppearance) private var appearance
    let icon: String
    let title: String
    let subtitle: String
    let tint: Color

    var body: some View {
        HStack(alignment: .center, spacing: 14) {
            Image(systemName: icon)
                .font(.system(size: 35, weight: .medium))
                .foregroundStyle(tint)
                .frame(width: 64, height: 70)
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 5) {
                Text(title).font(appearance == .terminal ? .system(.title2,design:.monospaced).bold() : .title2.bold())
                Text(subtitle).font(.subheadline).foregroundStyle(.secondary)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
    }
}

struct NightwellPanelRow: View {
    @Environment(\.nightwellAppearance) private var appearance
    let icon: String
    let title: String
    let subtitle: String
    let tint: Color
    var subtitleTint: Color? = nil

    var body: some View {
        HStack(spacing: 12) {
            Image(systemName: icon)
                .font(.system(size: 21, weight: .medium))
                .foregroundStyle(tint)
                .frame(width: 44, height: 44)
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 5) {
                Text(title).font(appearance == .terminal ? .system(.subheadline,design:.monospaced).weight(.semibold) : .subheadline.weight(.semibold))
                    .lineLimit(2)
                if let subtitleTint {
                    Text(subtitle).font(.caption).foregroundStyle(subtitleTint)
                } else {
                    Text(subtitle).font(.caption).foregroundStyle(.secondary)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            Image(systemName: "chevron.right")
                .font(.system(size: 12, weight: .semibold))
                .foregroundStyle(.secondary)
                .accessibilityHidden(true)
        }
        .padding(.vertical, 8)
        .padding(.trailing, 4)
        .frame(minHeight: 60)
        .background { if appearance == .terminal { TerminalSurface() } }
        .contentShape(Rectangle())
    }
}
