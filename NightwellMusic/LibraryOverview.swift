import SwiftUI

/// The library's entry screen uses the already prepared favorites snapshot.
/// A preview changes only what is displayed, never the playback queue.
struct LibraryOverview: View {
    @Environment(\.nightwellAppearance) private var appearance
    @Environment(\.terminalPalette) private var terminalPalette
    @EnvironmentObject private var store: MusicStore
    @ObservedObject private var premium = PremiumFeatureState.shared
    @Environment(\.nightwellBottomContentInset) private var bottomContentInset
    @Environment(\.dynamicTypeSize) private var dynamicTypeSize
    @State private var showListeningLibrary = false
    @State private var showArtists = false
    @EnvironmentObject private var togetherSession: NightwellTogetherSession

    let favorites: [Track]
    let scrollPosition: Binding<String?>
    let openFavorites: () -> Void
    let openPlaylists: () -> Void
    let openOffline: () -> Void
    let openDailyPlaylists: () -> Void
    let openSmartPlaylists: () -> Void

    private var columns: [GridItem] {
        Array(repeating: GridItem(.flexible(minimum: 0), spacing: 12),
              count: dynamicTypeSize.isAccessibilitySize ? 1 : 2)
    }

    private var favoritesLayout: AnyLayout {
        dynamicTypeSize.isAccessibilitySize
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 14))
            : AnyLayout(HStackLayout(alignment: .center, spacing: 16))
    }

    var body: some View {
        GeometryReader { geometry in
            // The dock floats over this scroll view. Tighten the overview on
            // shorter phones so the last two tiles clear the mini-player.
            let compact = geometry.size.height - bottomContentInset < 650
            ScrollView {
            LazyVStack(alignment: .leading, spacing: compact ? 8 : 12) {
                favoritesEntry(compact: compact)
                    .id("library-favorites")

                ForEach(favorites.prefix(3)) { track in
                    NativeTrackRow(track: track, queue: favorites,
                                   status: store.clock.status, playlist: nil,
                                   libraryPreview: true)
                        .id("library-track-" + track.id)
                }

                Text(appearance == .terminal ? "// Медиатека" : "Ещё в медиатеке")
                    .font(appearance == .terminal ? .system(.title3,design:.monospaced).bold() : .title3.bold())
                    .foregroundStyle(appearance == .terminal ? terminalPalette.accent : Color.white)
                    .accessibilityAddTraits(.isHeader)
                    .padding(.top, compact ? 10 : 24)
                    .id("library-sections")

                LazyVGrid(columns: columns, alignment: .leading, spacing: compact ? 8 : 12) {
                    libraryTile("Плейлисты", icon: "music.note.list",
                                detail: countText(store.playlists.count,
                                                  one: "плейлист", few: "плейлиста", many: "плейлистов"),
                                compact: compact, action: openPlaylists)
                        .id("library-playlists")
                    libraryTile("Офлайн", icon: "arrow.down.to.line",
                                detail: countText(store.offline.count), compact: compact, action: openOffline)
                        .id("library-offline")
                    libraryTile("Подборки дня", icon: "sparkles",
                                detail: "Для тебя", compact: compact, action: openDailyPlaylists)
                        .id("library-daily")
                    libraryTile("Умные плейлисты", icon: "waveform.path",
                                detail: (premium.allowed || !premium.entitlementVerified) ? "Для тебя" : "Premium", compact: compact, action: openSmartPlaylists)
                        .id("library-smart")
                    libraryTile("История", icon: "clock.arrow.circlepath",
                                detail: "Недавнее и на повторе", compact: compact,
                                action: { showListeningLibrary = true })
                        .id("library-listening-history")
                    libraryTile("Исполнители", icon: "person.2",
                                detail: String(store.savedArtistNames.count), compact: compact,
                                action: { showArtists = true })
                        .id("library-artists")
                }
                .scrollTargetLayout()

            }
            .scrollTargetLayout()
            .padding(.horizontal, 20)
            .padding(.top, 4)
        }
        .scrollPosition(id: scrollPosition, anchor: .top)
        .contentMargins(.bottom, bottomContentInset, for: .scrollContent)
        .contentMargins(.bottom, bottomContentInset, for: .scrollIndicators)
        .scrollDismissesKeyboard(.interactively)
        }
        .sheet(isPresented: $showArtists) {
            SavedArtistLibrary(togetherSession: togetherSession)
                .environmentObject(store)
                .nightwellLiveFeatureTheme()
                .presentationBackground(.black)
                .presentationCornerRadius(30)
                .presentationDragIndicator(.visible)
        }
        .sheet(isPresented: $showListeningLibrary) {
            ListeningLibraryView()
                .environmentObject(store)
                .environmentObject(togetherSession)
                .nightwellFeatureSheet()
        }
    }

    private func favoritesEntry(compact: Bool) -> some View {
        Button(action: openFavorites) {
            favoritesLayout {
                NightwellFavoriteHeartArtwork(
                    width: compact ? 70 : 80,
                    height: compact ? 72 : 84
                )
                .accessibilityHidden(true)

                VStack(alignment: .leading, spacing: 7) {
                    Text("Избранное")
                        .font(.title2.bold())
                        .foregroundStyle(.white)
                        .fixedSize(horizontal: false, vertical: true)
                    Text(countText(favorites.count))
                        .font(.subheadline)
                        .foregroundStyle(.white.opacity(0.55))
                }
                .frame(maxWidth: .infinity, alignment: .leading)

                if !dynamicTypeSize.isAccessibilitySize {
                    Image(systemName: "chevron.right")
                        .font(.system(size: 14, weight: .semibold))
                        .foregroundStyle(.white.opacity(0.45))
                        .accessibilityHidden(true)
                }
            }
            .padding(.horizontal,appearance == .terminal ? 12 : 0)
            .frame(maxWidth: .infinity, minHeight: compact ? 96 : 112, alignment: .leading)
            .background { if appearance == .terminal { TerminalSurface() } }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Избранное")
        .accessibilityValue(countText(favorites.count))
        .accessibilityHint("Открывает все треки в избранном")
    }

    private func libraryTile(_ title: String, icon: String, detail: String,
                             compact: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 8) {
                Image(systemName: icon)
                    .font(.system(size: 24, weight: .regular))
                    .foregroundStyle(appearance == .terminal ? terminalPalette.accent : Color.white.opacity(0.9))
                    .frame(width: compact ? 44 : 48, height: compact ? 44 : 48)
                    .background { if appearance == .terminal { TerminalSurface() } else { RoundedRectangle(cornerRadius:12).fill(Color.white.opacity(0.045)) } }
                    .accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 4) {
                    Text(title)
                        .font(.subheadline.weight(.semibold))
                        .foregroundStyle(.white)
                        .fixedSize(horizontal: false, vertical: true)
                    Text(detail)
                        .font(.caption)
                        .foregroundStyle(.white.opacity(0.5))
                        .fixedSize(horizontal: false, vertical: true)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .padding(.vertical, compact ? 5 : 8)
            .padding(.horizontal,appearance == .terminal ? 5 : 0)
            .frame(maxWidth: .infinity, minHeight: compact ? 64 : 72, alignment: .leading)
            .background { if appearance == .terminal { TerminalSurface() } }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(title)
        .accessibilityValue(detail)
    }

    private func countText(_ count: Int, one: String = "трек",
                           few: String = "трека", many: String = "треков") -> String {
        let ending = count % 100
        let word = (11...14).contains(ending) ? many
            : count % 10 == 1 ? one : (2...4).contains(count % 10) ? few : many
        return "\(count) \(word)"
    }
}


/// The same gradient heart is used on the library tile and Favorites screen.
struct NightwellFavoriteHeartArtwork: View {
    @Environment(\.nightwellAppearance) private var appearance
    let width: CGFloat
    let height: CGFloat

    var body: some View {
        Image(systemName: "heart.fill")
            .resizable()
            .scaledToFit()
            .foregroundStyle(LinearGradient(
                colors: appearance == .terminal ? [appearance.accent,appearance.accent.opacity(0.42)] : appearance == .vice
                    ? [NightwellAppearance.gold, NightwellAppearance.pink,
                       Color(red: 0.42, green: 0.24, blue: 0.72)]
                    : [Color(red: 0.92, green: 0.79, blue: 1),
                       Color(red: 0.73, green: 0.48, blue: 0.96),
                       Color(red: 0.42, green: 0.27, blue: 0.75)],
                startPoint: .topLeading, endPoint: .bottomTrailing
            ))
            .frame(width: width, height: height)
            .rotationEffect(.degrees(-8))
            .shadow(color: .purple.opacity(0.18), radius: 16, y: 8)
    }
}


/// The daily history is already collected locally, including offline listening.
private struct ListeningLibraryView: View {
    @EnvironmentObject private var store: MusicStore
    @Environment(\.dismiss) private var dismiss
    @Environment(\.nightwellAppearance) private var appearance
    @Environment(\.dynamicTypeSize) private var dynamicTypeSize
    @AppStorage("nw-collection-track-cards") private var trackCards = false
    @State private var history: [MusicIdentityEntry] = []
    @State private var mode = 0
    @State private var query = ""
    @State private var searchExpanded = false
    @FocusState private var searchFocused: Bool

    private var scope: String { store.origin.absoluteString + "|" + (store.account?.id ?? "device") }
    private var online: Bool { store.account != nil && store.connectionStatus == "Онлайн" }
    private var entries: [MusicIdentityEntry] {
        let values = mode == 0 ? ListeningLibrary.latest(history) :
            ListeningLibrary.ranked(history, days: mode == 1 ? 7 : 30)
        return Array(values.filter { ListeningLibrary.matches($0, query: query) }.prefix(mode == 0 ? 150 : 50))
    }
    private var cardColumns: [GridItem] {
        Array(repeating: GridItem(.flexible(minimum: 0), spacing: 16, alignment: .top),
              count: dynamicTypeSize.isAccessibilitySize ? 1 : 2)
    }

    var body: some View {
        let downloaded = Dictionary(store.offline.map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
        let known = Dictionary((store.favoriteTrackDetails + store.catalog + store.clock.queue).map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
        let rows = entries
        let tracks = rows.compactMap { ListeningLibrary.track($0, known: known, downloaded: downloaded, online: online) }
        let queue = uniqueTracks(tracks)
        NavigationStack {
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 12) {
                    titleArtwork
                    periods
                    playbackControls(queue)
                    searchHeader
                    if searchExpanded { searchField }
                    if rows.isEmpty {
                        ContentUnavailableView(query.isEmpty ? "Пока нет прослушиваний" : "Ничего не найдено",
                                               systemImage: query.isEmpty ? "clock.arrow.circlepath" : "magnifyingglass")
                            .frame(maxWidth: .infinity)
                    } else if trackCards {
                        LazyVGrid(columns: cardColumns, alignment: .leading, spacing: 20) {
                            ForEach(rows) { item in
                                historyRow(item, track: ListeningLibrary.track(item, known: known, downloaded: downloaded, online: online),
                                           queue: queue, cards: true)
                            }
                        }
                    } else {
                        LazyVStack(spacing: 2) {
                            ForEach(rows) { item in
                                historyRow(item, track: ListeningLibrary.track(item, known: known, downloaded: downloaded, online: online),
                                           queue: queue, cards: false)
                            }
                        }
                    }
                    Text("История этого устройства, включая офлайн. Без интернета доступны только скачанные треки. Старые записи сгруппированы по дням.")
                        .font(.caption).foregroundStyle(.secondary)
                        .padding(.top, 8)
                }
                .padding(.horizontal, 20)
                .padding(.top, 8)
                .padding(.bottom, 28)
            }
            .scrollDismissesKeyboard(.interactively)
            .toolbar(.hidden, for: .navigationBar)
            .safeAreaInset(edge: .top, spacing: 0) {
                HStack {
                    Spacer()
                    Button { dismiss() } label: {
                        Text("Готово")
                            .font(.subheadline.weight(.semibold))
                            .foregroundStyle(appearance.accent)
                            .padding(.horizontal, 17)
                            .frame(minHeight: 44)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                }
                .padding(.horizontal, 16)
                .padding(.top, 8)
                .background {
                    LinearGradient(colors: [.black.opacity(0.35), .clear],
                                   startPoint: .top, endPoint: .bottom)
                        .ignoresSafeArea(edges: .top)
                        .allowsHitTesting(false)
                }
            }
            .background {
                NightwellThemedBackground {
                    LinearGradient(colors: [Color(red: 0.035, green: 0.04, blue: 0.055), .black, .black],
                                   startPoint: .topLeading, endPoint: .bottomTrailing)
                }
                .ignoresSafeArea()
            }
            .foregroundStyle(.white)
            .task(id: scope) {
                refreshHistory()
                query = ""
                searchExpanded = false
                searchFocused = false
            }
            .refreshable { refreshHistory() }
            .preferredColorScheme(.dark)
        }
    }

    private var titleArtwork: some View {
        HStack(spacing: 16) {
            Image(systemName: "clock.arrow.circlepath")
                .font(.system(size: 48, weight: .medium))
                .foregroundStyle(appearance.accent)
                .frame(width: 94, height: 96)
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 5) {
                Text("История")
                    .font(.system(size: 25, weight: .bold))
                    .accessibilityAddTraits(.isHeader)
                Text("Недавнее и на повторе")
                    .font(.system(size: 14))
                    .foregroundStyle(.white.opacity(0.60))
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
    }

    private var periods: some View {
        HStack(spacing: 4) {
            ForEach(0..<3) { index in
                Button { mode = index } label: {
                    Text(["Недавнее", "7 дней", "30 дней"][index])
                        .font(.subheadline.weight(mode == index ? .semibold : .medium))
                        .lineLimit(1)
                        .minimumScaleFactor(0.7)
                        .foregroundStyle(mode == index ? appearance.accent : .white.opacity(0.68))
                        .frame(maxWidth: .infinity, minHeight: 44)
                        .background(mode == index ? appearance.accent.opacity(0.12) : .clear,
                                    in: Capsule())
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityAddTraits(mode == index ? .isSelected : [])
            }
        }
    }

    private func playbackControls(_ queue: [Track]) -> some View {
        HStack(spacing: 10) {
            Button {
                if let first = queue.first { store.play(first, in: queue); dismiss() }
            } label: { CollectionPlayIcon(fill: appearance.primaryFill) }
                .disabled(queue.isEmpty)
                .accessibilityLabel(mode == 0 ? "Слушать историю" : "Слушать на повторе")
            Button {
                let shuffled = queue.shuffled()
                if let first = shuffled.first { store.play(first, in: shuffled); dismiss() }
            } label: { CollectionActionIcon(symbol: "shuffle") }
                .disabled(queue.isEmpty)
                .accessibilityLabel("Перемешать")
            Spacer(minLength: 0)
        }
        .buttonStyle(.plain)
        .foregroundStyle(.white.opacity(0.9))
    }

    private var searchHeader: some View {
        HStack(spacing: 2) {
            Text(mode == 0 ? "Недавние прослушивания" : "На повторе")
                .font(.headline)
                .accessibilityAddTraits(.isHeader)
            Spacer(minLength: 0)
            if !searchExpanded {
                Button {
                    searchExpanded = true
                    searchFocused = true
                } label: {
                    Image(systemName: "magnifyingglass")
                        .font(.system(size: 18, weight: .medium))
                        .frame(width: 44, height: 44)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Найти трек")
            }
        }
        .foregroundStyle(.white.opacity(0.9))
    }

    private var searchField: some View {
        HStack(spacing: 10) {
            Image(systemName: "magnifyingglass")
                .font(.system(size: 15, weight: .medium))
                .foregroundStyle(.secondary)
            TextField("Трек или исполнитель", text: $query)
                .font(.subheadline)
                .focused($searchFocused)
                .submitLabel(.search)
                .autocorrectionDisabled()
                .accessibilityLabel("Поиск по истории")
                .onSubmit { searchFocused = false }
            Button {
                query = ""
                searchFocused = false
                searchExpanded = false
            } label: {
                Image(systemName: "xmark")
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundStyle(.secondary)
                    .frame(width: 44, height: 44)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Закрыть поиск")
        }
        .padding(.leading, 12)
        .padding(.trailing, 2)
        .frame(minHeight: 44)
        .background(.white.opacity(0.055), in: RoundedRectangle(cornerRadius: 12, style: .continuous))
        .onAppear { searchFocused = true }
    }

    private func detail(for item: MusicIdentityEntry) -> String {
        if mode == 0 {
            return item.day.formatted(.dateTime.day().month(.abbreviated).year().locale(Locale(identifier: "ru_RU")))
        }
        return String(Int(item.seconds / 60)) + " мин · " + String(item.plays) + " просл."
    }

    @ViewBuilder private func historyRow(_ item: MusicIdentityEntry, track: Track?, queue: [Track], cards: Bool) -> some View {
        if let track {
            NativeTrackRow(track: track, queue: queue, status: store.clock.status, playlist: nil,
                           onPlay: { store.play(track, in: queue); dismiss() },
                           quiet: true, card: cards, detail: detail(for: item))
        } else if cards {
            VStack(alignment: .leading, spacing: 4) {
                Color.white.opacity(0.035)
                    .aspectRatio(1, contentMode: .fit)
                    .overlay { Image(systemName: "wifi.slash").font(.title2).foregroundStyle(.secondary) }
                    .clipShape(RoundedRectangle(cornerRadius: 18, style: .continuous))
                unavailableTitle(item)
                    .frame(minHeight: 44, alignment: .leading)
            }
            .frame(maxWidth: .infinity, alignment: .topLeading)
        } else {
            HStack(spacing: 12) {
                Image(systemName: "wifi.slash")
                    .font(.system(size: 18))
                    .foregroundStyle(.secondary)
                    .frame(width: 46, height: 46)
                    .background(.white.opacity(0.035), in: RoundedRectangle(cornerRadius: 8))
                unavailableTitle(item)
                Spacer(minLength: 0)
            }
            .padding(.leading, 8)
            .padding(.vertical, 5)
            .frame(minHeight: 60)
        }
    }

    private func unavailableTitle(_ item: MusicIdentityEntry) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            Text(item.title).font(.subheadline.weight(.medium)).lineLimit(1)
            Text(item.artist).font(.caption).foregroundStyle(.secondary).lineLimit(1)
            Text(detail(for: item)).font(.caption2).foregroundStyle(.secondary).lineLimit(1)
        }
        .foregroundStyle(.white.opacity(0.65))
        .accessibilityLabel(item.title + ", " + item.artist + ", " + detail(for: item) + ", недоступен")
    }

    private func refreshHistory() {
        history = MusicIdentityHistory.shared.snapshot(origin: store.origin, owner: store.account?.id ?? "device")
    }

    private func uniqueTracks(_ values: [Track]) -> [Track] {
        var ids = Set<String>()
        return values.filter { ids.insert($0.id).inserted }
    }
}


private struct SavedArtistLibrary: View {
    @EnvironmentObject private var store: MusicStore
    @Environment(\.dismiss) private var dismiss
    @Environment(\.nightwellAppearance) private var appearance
    @Environment(\.dynamicTypeSize) private var dynamicTypeSize
    let togetherSession: NightwellTogetherSession
    @State private var selected: ArtistSelection?

    private var columns: [GridItem] {
        Array(repeating: GridItem(.flexible(minimum: 0), spacing: 16, alignment: .top),
              count: dynamicTypeSize.isAccessibilitySize ? 1 : 2)
    }

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 22) {
                    Text("Исполнители")
                        .font(.largeTitle.bold())
                        .accessibilityAddTraits(.isHeader)
                    if store.savedArtistNames.isEmpty {
                        ContentUnavailableView("Нет исполнителей", systemImage: "person.2",
                            description: Text("Добавь исполнителя на его странице."))
                            .frame(maxWidth: .infinity)
                    } else {
                        LazyVGrid(columns: columns, alignment: .leading, spacing: 24) {
                            ForEach(store.savedArtistNames, id: \.self) { name in
                                let known = (store.artistResults + store.searchArtistSuggestions).first {
                                    ArtistNames.normalized($0.name) == ArtistNames.normalized(name) && $0.image_url != nil
                                }
                                Button { selected = ArtistSelection(name: name) } label: {
                                    VStack(alignment: .leading, spacing: 10) {
                                        Color.clear.aspectRatio(1, contentMode: .fit)
                                            .overlay {
                                                GeometryReader { proxy in
                                                    ArtistPortrait(name: name, imageURL: known?.image_url,
                                                                   size: proxy.size.width, square: true)
                                                }
                                            }
                                            .clipShape(RoundedRectangle(cornerRadius: 18))
                                            .nightwellThemeChrome(18)
                                        Text(name)
                                            .font(.headline.weight(.semibold))
                                            .foregroundStyle(.white)
                                            .lineLimit(2)
                                            .frame(maxWidth: .infinity, alignment: .leading)
                                    }
                                    .frame(maxWidth: .infinity, alignment: .topLeading)
                                    .contentShape(Rectangle())
                                }
                                .buttonStyle(.plain)
                                .accessibilityLabel(name)
                                .contextMenu { Button("Убрать из коллекции", role: .destructive) { store.toggleSavedArtist(name) } }
                            }
                        }
                    }
                }
                .padding(.horizontal, 20)
                .padding(.top, 8)
                .padding(.bottom, 28)
            }
            .toolbar(.hidden, for: .navigationBar)
            .safeAreaInset(edge: .top, spacing: 0) {
                HStack {
                    Spacer()
                    Button { dismiss() } label: {
                        Text("Готово")
                            .font(.subheadline.weight(.semibold))
                            .foregroundStyle(appearance.accent)
                            .padding(.horizontal, 17)
                            .frame(minHeight: 44)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                }
                .padding(.horizontal, 16)
                .padding(.top, 8)
                .background {
                    LinearGradient(colors: [.black.opacity(0.35), .clear],
                                   startPoint: .top, endPoint: .bottom)
                        .ignoresSafeArea(edges: .top)
                        .allowsHitTesting(false)
                }
            }
            .background {
                NightwellThemedBackground {
                    LinearGradient(colors: [Color(red: 0.035, green: 0.04, blue: 0.055), .black, .black],
                                   startPoint: .topLeading, endPoint: .bottomTrailing)
                }
                .ignoresSafeArea()
            }
        }
        .preferredColorScheme(.dark)
        .fullScreenCover(item: $selected) { artist in
            ArtistProfileView(name: artist.name, togetherSession: togetherSession).environmentObject(store)
        }
    }
}
