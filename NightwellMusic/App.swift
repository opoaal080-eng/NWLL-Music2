import SwiftUI
import UIKit
import QuartzCore
import ImageIO
import UniformTypeIdentifiers

@main struct NightwellMusicApp: App {
    @UIApplicationDelegateAdaptor(DownloadAppDelegate.self) private var appDelegate
    @StateObject private var store = MusicStore()
    @AppStorage(NightwellAppearance.storageKey) private var themeID = NightwellAppearance.standard.rawValue
    @AppStorage("nw-first-run-completed-v1") private var firstRunCompleted = false
    @State private var firstSessionChecked = false
    @State private var firstAuthCompleted = false
    var body: some Scene {
        WindowGroup {
            Group {
                if firstRunCompleted { NativeRoot() }
                else if !firstSessionChecked {
                    ZStack {
                        Color.black.ignoresSafeArea()
                        ProgressView().tint(.white)
                    }
                    .task {
                        await store.start()
                        firstAuthCompleted = store.account != nil
                        if firstAuthCompleted { firstRunCompleted = true }
                        firstSessionChecked = true
                    }
                } else if !firstAuthCompleted {
                    AuthSheet(close: {}, required: true, onSuccess: { registered in
                        firstAuthCompleted = true
                        if !registered { firstRunCompleted = true }
                    })
                } else {
                    NightwellFirstLaunch { firstRunCompleted = true }
                }
            }
            .environmentObject(store)
            .nightwellLiveFeatureTheme()
            .modifier(NightwellStudioIntro())
        }
    }
}
enum DeepLink {
    static func trackID(from url: URL) -> String? {
        let host = url.host?.lowercased()
        guard (url.scheme == "https" && host == "music.nightwell.fun")
            || (url.scheme == "nightwell" && host == "track") else { return nil }
        let parts = url.pathComponents.filter { $0 != "/" }
        let id: String?
        if url.scheme == "nightwell" { id = parts.count == 1 ? parts[0] : nil }
        else { id = parts.count == 2 && parts[0] == "track" ? parts[1] : nil }
        guard let id, id.count == 32, id.allSatisfy({ $0.isHexDigit }) else { return nil }
        return id
    }
}
enum ServerAddress {
    static func sameOrigin(_ a: URL, _ b: URL) -> Bool { a.scheme == "https" && b.scheme == "https" && a.host == b.host && (a.port ?? 443) == (b.port ?? 443) && b.user == nil && b.password == nil }
    static func validated(_ value: String) -> URL? {
        guard var parts = URLComponents(string: value.trimmingCharacters(in: .whitespacesAndNewlines)), parts.scheme == "https", let host = parts.host, !host.isEmpty, parts.user == nil, parts.password == nil, parts.query == nil, parts.fragment == nil, parts.path.isEmpty || parts.path == "/" else { return nil }
        parts.path = "/"; return parts.url
    }
}
let pumpkin = Color.white
let nightwellViolet = Color(red: 0.075, green: 0.075, blue: 0.085)
let nightwellText = Color.white
extension View {
    func glass(_ radius: CGFloat = 30) -> some View {
        modifier(AdaptiveTerminalSurface(kind:.glass,radius:radius,bordered:true,intensity:1))
    }
    fileprivate func legacyGlass(_ radius: CGFloat) -> some View {
        self
            .padding(.horizontal, 0)
            .background {
                RoundedRectangle(cornerRadius: radius, style: .continuous)
                    .fill(.ultraThinMaterial)
                    .overlay(
                        LinearGradient(
                            colors: [Color.white.opacity(0.18), pumpkin.opacity(0.12), nightwellViolet.opacity(0.20)],
                            startPoint: .topLeading,
                            endPoint: .bottomTrailing
                        )
                        .clipShape(RoundedRectangle(cornerRadius: radius, style: .continuous))
                    )
            }
            .overlay(
                RoundedRectangle(cornerRadius: radius, style: .continuous).stroke(
                    LinearGradient(colors: [Color.white.opacity(0.45), pumpkin.opacity(0.30), nightwellText.opacity(0.18)], startPoint: .topLeading, endPoint: .bottomTrailing),
                    lineWidth: 1
                )
            )
            .clipShape(RoundedRectangle(cornerRadius: radius, style: .continuous))
            .nightwellThemeChrome(radius)
    }
}

// iOS 26+ system Liquid Glass, with a translucent fallback on older versions.
extension View {
    func nightwellLiquidGlass(_ radius: CGFloat = 30) -> some View {
        modifier(AdaptiveTerminalSurface(kind:.liquid,radius:radius,bordered:true,intensity:1))
    }
    @ViewBuilder fileprivate func legacyLiquidGlass(_ radius: CGFloat) -> some View {
        #if compiler(>=6.2)
        if #available(iOS 26.0, *) {
            self.glassEffect(.regular, in: .rect(cornerRadius: radius))
                .nightwellThemeChrome(radius)
        } else {
            self.legacyGlass(radius)
        }
        #else
        self.legacyGlass(radius)
        #endif
    }
}
// Shared with the mini-player: only the background is translucent.
struct NativeBackdropBlur: UIViewRepresentable {
    var intensity: CGFloat = 1
    var style: UIBlurEffect.Style = .systemUltraThinMaterialDark
    func makeCoordinator() -> Coordinator { Coordinator() }
    func makeUIView(context: Context) -> UIVisualEffectView {
        let view = UIVisualEffectView(effect: nil)
        view.backgroundColor = .clear
        view.contentView.backgroundColor = .clear
        view.isOpaque = false
        view.isUserInteractionEnabled = false
        return view
    }
    func updateUIView(_ view: UIVisualEffectView, context: Context) {
        guard context.coordinator.intensity != intensity || context.coordinator.style != style else { return }
        let coordinator = context.coordinator
        coordinator.intensity = intensity
        coordinator.style = style
        DispatchQueue.main.async { [weak view] in
            guard let view else { return }
            coordinator.apply(to: view)
        }
    }
    final class Coordinator {
        var intensity: CGFloat = -1
        var style: UIBlurEffect.Style = .systemUltraThinMaterialDark
        private var animator: UIViewPropertyAnimator?
        func apply(to view: UIVisualEffectView) {
            animator?.stopAnimation(true)
            let effect = UIBlurEffect(style: style)
            guard intensity < 1 else { view.effect = effect; animator = nil; return }
            view.effect = nil
            let animation = UIViewPropertyAnimator(duration: 1, curve: .linear) { view.effect = effect }
            animation.pausesOnCompletion = true
            animation.fractionComplete = min(1, max(0, intensity))
            animator = animation
        }
        deinit { animator?.stopAnimation(true) }
    }
}
struct FrostedSurface: View {
    @Environment(\.nightwellAppearance) private var appearance
    var radius: CGFloat = 30
    var intensity: CGFloat = 1
    var body: some View {
        NativeBackdropBlur(intensity: intensity)
            .overlay(
                LinearGradient(
                    colors: appearance == .vice
                        ? [NightwellAppearance.pink.opacity(0.18),
                           NightwellAppearance.cyan.opacity(0.09),
                           NightwellAppearance.pink.opacity(0.05)]
                        : [Color.white.opacity(0.06), nightwellViolet.opacity(0.12), pumpkin.opacity(0.04)],
                    startPoint: .topLeading,
                    endPoint: .bottomTrailing
                )
            )
            .clipShape(RoundedRectangle(cornerRadius: radius, style: .continuous))
    }
}

extension View {
    func frostedGlass(_ radius: CGFloat = 30, bordered: Bool = true, intensity: CGFloat = 1) -> some View {
        modifier(AdaptiveTerminalSurface(kind:.frosted,radius:radius,bordered:bordered,intensity:intensity))
    }
    fileprivate func legacyFrostedGlass(_ radius: CGFloat, bordered: Bool, intensity: CGFloat) -> some View {
        self
            .background { FrostedSurface(radius: radius, intensity: intensity) }
            .overlay {
                if bordered {
                    RoundedRectangle(cornerRadius: radius, style: .continuous).stroke(
                        LinearGradient(colors: [.white.opacity(0.36), pumpkin.opacity(0.28), .white.opacity(0.14)], startPoint: .topLeading, endPoint: .bottomTrailing),
                        lineWidth: 1
                    )
                }
            }
            .clipShape(RoundedRectangle(cornerRadius: radius, style: .continuous))
            .nightwellThemeChrome(radius)
    }
}

private struct AdaptiveTerminalSurface: ViewModifier {
    enum Kind { case glass, liquid, frosted }
    @Environment(\.nightwellAppearance) private var appearance
    @Environment(\.terminalPalette) private var palette
    let kind:Kind
    let radius:CGFloat
    let bordered:Bool
    let intensity:CGFloat
    @ViewBuilder func body(content:Content)->some View {
        if appearance == .terminal {
            content.background { TerminalSurface() }.clipShape(TerminalShape()).foregroundStyle(palette.accent)
        } else {
            switch kind {
            case .glass: content.legacyGlass(radius)
            case .liquid: content.legacyLiquidGlass(radius)
            case .frosted: content.legacyFrostedGlass(radius,bordered:bordered,intensity:intensity)
            }
        }
    }
}

struct NightwellPopup<Content: View>: View {
    @Environment(\.nightwellAppearance) private var appearance
    let title: String
    var maxHeight: CGFloat = 600
    var dimsBackground = true
    var centered = false
    var transparentSettings = false
    var handlesBackGesture = true
    let close: () -> Void
    let content: Content
    init(title: String, maxHeight: CGFloat = 560, dimsBackground: Bool = true, centered: Bool = false, transparentSettings: Bool = false, handlesBackGesture: Bool = true, close: @escaping () -> Void, @ViewBuilder content: () -> Content) {
        self.title = title
        self.maxHeight = maxHeight
        self.dimsBackground = dimsBackground
        self.centered = centered
        self.transparentSettings = transparentSettings
        self.handlesBackGesture = handlesBackGesture
        self.close = close
        self.content = content()
    }
    var body: some View {
        GeometryReader { proxy in
            ZStack(alignment: centered ? .center : .bottom) {
                Color.black.opacity(dimsBackground ? 0.18 : 0.001).ignoresSafeArea()
                    .onTapGesture(perform: close)
                content
                    .frame(width: min(
                        max(0, proxy.size.width - (proxy.size.width > proxy.size.height ? 28 : 40)),
                        proxy.size.width > proxy.size.height ? 760 : 600
                    ))
                    .frame(height: min(
                        maxHeight,
                        proxy.size.height * (proxy.size.width > proxy.size.height ? 0.94 : 0.88)
                    ))
                    .background {
                        if appearance == .vice { NightwellViceBackdrop() }
                        else if appearance == .winter { NightwellWinterBackdrop() }
                        else if appearance == .terminal { TerminalBackdrop(animated:false) }
                    }
                    .frostedGlass(32, bordered: !transparentSettings, intensity: transparentSettings ? 0.28 : 1)
                    .clipShape(RoundedRectangle(cornerRadius: appearance == .terminal ? 4 : 32, style: .continuous))
                    .overlay {
                        if appearance == .terminal { TerminalOutline() }
                        else if !transparentSettings {
                            RoundedRectangle(cornerRadius: 32, style: .continuous)
                                .stroke(.white.opacity(0.16), lineWidth: 1)
                        }
                    }
                    .shadow(color: nightwellViolet.opacity(transparentSettings ? 0 : 0.55), radius: 34, y: 14)
                    .padding(.bottom, centered ? 0 : 20)
            }
            .frame(width: proxy.size.width, height: proxy.size.height)
        }
        .transition(.opacity.combined(with: .scale(scale: 0.94)))
        .zIndex(100)
        .nightwellEdgeBack(enabled: handlesBackGesture, onBack: close)
    }
}


private enum StableNavigationAction {
    case screen(MusicStore.Screen)
    case backgroundOnly, premium, accountAccess, transfer, settings, waveSettings, support, together, profile, authentication
}

/// An independently presented, stable scroll view. Playback updates cannot
/// re-create the menu or send it back to its first item.
/// A stable two-level sheet for profile, settings and additional tools.
/// Main screens use the bottom navigation or this menu, as customized.
private struct StableNavigationSheet: View {
    let status: String
    let signedIn: Bool
    let libraryScreen: MusicStore.Screen
    let showsMainNavigation: Bool
    let opensAdditional: Bool
    let showsPremiumEntry: Bool
    let select: (StableNavigationAction) -> Void
    @Environment(\.dismiss) private var dismiss
    @EnvironmentObject private var store: MusicStore
    private var connectionMessage: String {
        switch status {
        case "Онлайн": return "API доступен. Подключено"
        case "Ограничен": return "API ограничен. Подключение нестабильно"
        case "Оффлайн": return "API недоступен. Нет подключения"
        default: return "Проверка API. Подключаемся"
        }
    }

    private func choose(_ action: StableNavigationAction) {
        // Parent dismisses this sheet and presents the destination afterward.
        select(action)
    }

    private func rowContent(_ title: String, icon: String) -> some View {
        HStack(spacing: 15) {
            Image(systemName: icon).font(.system(size: 18)).frame(width: 25)
            Text(title).font(.system(size: 16, weight: .medium))
            Spacer()
            Image(systemName: "chevron.right")
                .font(.caption)
                .foregroundStyle(.white.opacity(0.35))
        }
        .foregroundStyle(.white)
        .frame(minHeight: 49)
        .padding(.horizontal, 16)
        .nightwellMonochromeGlass(radius: 19)
    }

    private func entry(_ title: String, icon: String, action: StableNavigationAction) -> some View {
        Button { choose(action) } label: { rowContent(title, icon: icon) }
            .buttonStyle(.plain)
    }

    var body: some View {
        VStack(spacing: 14) {
            HStack(spacing: 10) {
                Group {
                    if status == "Загрузка…" || status == "Проверка…" {
                        ProgressView()
                            .progressViewStyle(.circular)
                            .tint(Color(red: 0.25, green: 0.60, blue: 1.0))
                            .scaleEffect(0.78)
                    } else {
                        Image(systemName: status == "Онлайн" ? "wifi" :
                              status == "Ограничен" ? "wifi.exclamationmark" : "wifi.slash")
                            .font(.system(size: 16, weight: .semibold))
                            .foregroundStyle(status == "Онлайн" ? Color.green :
                                             status == "Ограничен" ? Color.orange : Color.gray)
                    }
                }
                .frame(width: 24, height: 28)
                Text(connectionMessage)
                    .font(.system(size: 14, weight: .medium))
                    .foregroundStyle(.white.opacity(0.85))
                    .lineLimit(2)
                Spacer(minLength: 0)
            }
            .accessibilityElement(children: .combine)
            .accessibilityLabel("Подключение Nightwell: " + connectionMessage)
            .padding(.horizontal, 20).padding(.top, 24)

            ScrollView(.vertical, showsIndicators: false) {
                LazyVStack(alignment: .leading, spacing: 8) {
                    if showsMainNavigation {
                        entry("Главная", icon: "house", action: .screen(.home))
                        entry("Поиск", icon: "magnifyingglass", action: .screen(.search))
                        entry("Медиатека", icon: "square.stack", action: .screen(libraryScreen))
                        if showsPremiumEntry {
                            entry("Nightwell Premium", icon: "star", action: .premium)
                        }
                        entry("Настройки", icon: "gearshape", action: .settings)
                        if signedIn { entry("Устройства и семья", icon: "person.2", action: .accountAccess) }
                        Divider().overlay(.white.opacity(0.16)).padding(.vertical, 6)
                    }
                    if showsMainNavigation || opensAdditional {
                        entry("Слушать вместе", icon: "person.2.wave.2", action: .together)
                        if signedIn {
                            entry("Перенос плейлистов", icon: "square.and.arrow.down", action: .transfer)
                        }
                        entry("Обращения и поддержка", icon: "envelope", action: .support)
                    }
                    if showsMainNavigation || !opensAdditional {
                        Divider().overlay(.white.opacity(0.16)).padding(.vertical, 6)
                        entry(signedIn ? "Профиль" : "Войти", icon: "person.crop.circle",
                              action: signedIn ? .profile : .authentication)
                    }
                }
                .padding(.horizontal, 20).padding(.bottom, 24)
            }
        }
        .background { NightwellMonochromeGlassBackground() }
        .tint(.white)
        .preferredColorScheme(.dark)
        .presentationDetents([.height(430), .large])
        .presentationDragIndicator(.visible)
        .presentationBackground(.clear)
        .nightwellEdgeBack { dismiss() }
    }
}

private struct CollectionScrollOffsetKey: PreferenceKey {
    static let defaultValue: CGFloat = 0
    static func reduce(value: inout CGFloat, nextValue: () -> CGFloat) {
        value = nextValue()
    }
}

private struct NightwellLibraryScrollTracker: ViewModifier {
    @Binding var collapsed: Bool

    // iOS 18+: read the real UIScrollView geometry. A zero-height
    // GeometryReader/PreferenceKey alone can stay at 0 on recent SwiftUI.
    @ViewBuilder func body(content: Content) -> some View {
        if #available(iOS 18.0, *) {
            content.onScrollGeometryChange(for: CGFloat.self) { geometry in
                geometry.contentOffset.y + geometry.contentInsets.top
            } action: { _, offset in
                // Preserve the compact heading until the large one has fully
                // returned. Hysteresis avoids alternating headers at the top.
                if collapsed {
                    if offset <= 0.5 { collapsed = false }
                } else if offset >= 12 {
                    collapsed = true
                }
            }
        } else {
            content.onPreferenceChange(CollectionScrollOffsetKey.self) { value in
                if collapsed {
                    if value >= -0.5 { collapsed = false }
                } else if value <= -12 {
                    collapsed = true
                }
            }
        }
    }
}

// Anchors are supplied by NativeHome itself; no fixed screen coordinates.
struct NativeRoot: View {
    @Environment(\.terminalPalette) private var terminalPalette
    @AppStorage("nw-collection-track-cards") private var collectionCardsEnabled = false
    @State private var registrationSetupPresented = false
    @Environment(\.nightwellAppearance) private var appearance
    @EnvironmentObject var store: MusicStore
    @State private var feature: PremiumFeatureView.Kind?
    @State private var settings = false
    @State private var navigationMenuPresented = false
    @State private var initialSessionLoaded = false
    @State private var profilePresented = false
    @State private var widgetSetupPresented = false
    @State private var widgetLinkSetupPresented = false
    @State private var widgetIncomingCode: String?
    @State private var dailyPlaylistsPresented = false
    @State private var profileSigningOut = false
    @State private var pendingNavigation: StableNavigationAction?
    @State private var waveSettingsPresented = false
    @Environment(\.scenePhase) private var homeCoachScenePhase
    @AppStorage("nw-home-gesture-coach-disabled-v1") private var homeCoachDisabled = false
    @State private var homeCoachPending = true
    @State private var homeCoachStep: Int?
    @State private var supportPresented = false
    @State private var premiumPresented = false
    @State private var accountAccessPresented = false
    @State private var profileAccessPresented = false
    @State private var profilePremiumPresented = false
    @State private var profileStatisticsPresented = false
    @State private var libraryMenuStartsAdditional = false
    @State private var transferPresented = false
    @State private var togetherPresented = false
    @StateObject private var togetherSession = NightwellTogetherSession()
    @State private var favoriteSort = "recent"
    @State private var playlistOrganization = PlaylistOrganization()
    @State private var playlistOrganizationScope = ""
    @State private var playlistCopyInProgress: String?
    @StateObject private var librarySession = LibraryNavigationSession<MusicStore.Screen>(overview: .library)
    @AppStorage(NavigationLayout.storageKey) private var navigationLayout = NavigationLayout.belowPlayer
    @AppStorage("nw-ambient-lyrics") private var showHomeLyrics = true
    @State private var libraryScrollCollapsed: [String: Bool] = [:]
    @StateObject private var artworkPalette = NightwellArtworkPalette()
    @State private var remoteHomeCollapsed = false
    @State private var openThemesDirectly = false
    @ObservedObject private var favoritePremium = PremiumFeatureState.shared
    @State private var fullPlayer = false
    @State private var selectedArtist: ArtistSelection?
    @State private var sharedLinkID: String?
    @State private var backgroundOnly = false
    @State private var importFiles = false
    @State private var selectedPlaylist: Playlist?
    @State private var playlistDetailScrolled = false
    @State private var playlistName = ""
    @State private var createPlaylist = false
    @State private var playlistRenameTarget: Playlist?
    @State private var playlistDeleteTarget: Playlist?
    @State private var playlistNewName = ""
    @State private var playlistRenamePresented = false
    @State private var playlistDeletePresented = false
    @State private var shareText: String?
    @State private var showShare = false
    @State private var searchScrollCollapsed = false
    @State private var searchRevealRequest = 0
    // Direction only belongs to user-initiated screen navigation. Playback,
    // library refreshes and scroll-position restoration must not animate it.
    @State private var screenTransitionDirection: CGFloat = 1
    @State private var screenBackHistory: [MusicStore.Screen] = []
    @Environment(\.accessibilityReduceMotion) private var reducedMotion
    @ViewBuilder private var mainScene: some View {
        GeometryReader { viewport in
            let landscape = viewport.size.width > viewport.size.height * 1.12 &&
                viewport.size.height < 650
            let bottomInset = dockContentInset(landscape: landscape) + viewport.safeAreaInsets.bottom + 12
            ZStack {
            // Standard stays visually identical to the previous version.
            if appearance == .vice {
                // Keep tropical artwork only on the three top-level tabs.
                // Favorites, playlists, offline, sheets and background-only
                // use the clean color-only Vice Nights backdrop.
                if !backgroundOnly &&
                    (store.screen == .home || store.screen == .search || store.screen == .library) {
                    NightwellViceScenicBackdrop().ignoresSafeArea()
                } else {
                    NightwellViceBackdrop().ignoresSafeArea()
                }
            } else if appearance == .winter {
                NightwellWinterBackdrop().ignoresSafeArea()
            } else if appearance == .terminal {
                TerminalBackdrop(animated:!fullPlayer && !settings).ignoresSafeArea()
            } else {
                LinearGradient(
                    colors: [Color(red: 0.055, green: 0.062, blue: 0.074), Color(white: 0.025), .black],
                    startPoint: .topLeading,
                    endPoint: .bottomTrailing
                )
                .ignoresSafeArea()
            }
            if appearance != .terminal && !backgroundOnly && store.clock.current != nil {
                artworkEdgeGlow
            }
            if appearance == .winter && !backgroundOnly {
                NightwellWinterSnow(animated: !fullPlayer && !settings).ignoresSafeArea()
            }
            if backgroundOnly { BackgroundOnlyScene(clock: store.clock, lyrics: store.lyrics, flash: store.likeFlash) }
            if backgroundOnly {
                VStack { HStack { Button { backgroundOnly = false } label: { Image(systemName: "xmark").padding().glass() }; Spacer() }; Spacer() }.padding()
            } else {
                HStack(alignment: .top, spacing: 0) {
                VStack(spacing: landscape ? 6 : 18) {
                    if isLibraryScreen {
                        libraryHeader(landscape: landscape)
                    } else if store.screen == .search && searchScrollCollapsed {
                        compactSearchHeader(landscape: landscape)
                    } else {
                        header(landscape: landscape)
                    }
                    if !landscape && !isLibraryScreen && !(store.screen == .search && searchScrollCollapsed) && store.hasRemotePlayback && !remoteHomeCollapsed {
                        Button {
                            Task { await store.continuePlaybackHere() }
                        } label: {
                            HStack(spacing: 10) {
                                Image(systemName: "iphone.and.arrow.forward")
                                Text("Музыка играет на другом устройстве · Продолжить здесь")
                                    .font(.system(size: 13, weight: .medium))
                                Spacer(minLength: 0)
                                Image(systemName: "chevron.right")
                            }
                            .foregroundStyle(.white)
                            .padding(.horizontal, 16).padding(.vertical, 12)
                            .background(.white.opacity(0.10), in: RoundedRectangle(cornerRadius: 18))
                        }
                        .padding(.horizontal, 20)
                        .transition(.move(edge: .top).combined(with: .opacity))
                    }
                    content(bottomContentInset: bottomInset)
                        .environment(\.nightwellBottomContentInset, bottomInset)
                        .overlay(alignment: .bottom) {
                            playerDock(landscape: landscape)
                        }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                }
            }
        }
        }
    }

    private var glowPlacement: NightwellGlowPlacement {
        if fullPlayer { return .bottom }
        return store.screen == .home ? .perimeter : .top
    }

    private var artworkEdgeGlow: some View {
        NightwellArtworkEdgeGlow(
            clock: store.clock,
            active: !fullPlayer && !store.authPresented
        )
        .ignoresSafeArea()
        .allowsHitTesting(false)
    }

    private func dockContentInset(landscape: Bool) -> CGFloat {
        if navigationLayout.showsTabs { return landscape ? 102 : 118 }
        return landscape ? 54 : 70
    }

    private func playerDock(landscape: Bool) -> some View {
        VStack(spacing: navigationLayout.showsTabs ? (landscape ? 2 : 4) : 0) {
            MiniPlayer(clock: store.clock, open: { fullPlayer = true },
                       compactHeight: landscape, active: !fullPlayer && !settings && !profilePresented)
                .padding(.horizontal, landscape ? 18 : 16)
                .overlay(alignment: .bottom) {
                    if store.screen == .home && !landscape && showHomeLyrics {
                        HomeLyricLine(model: store.lyrics, clock: store.clock, active: !fullPlayer && !settings && !profilePresented)
                            .saturation(0)
                            .frame(height: 60)
                            .padding(.horizontal, 24)
                            .offset(y: -85)
                    }
                }
                .overlay(alignment: .top) {
                    if !store.queueNotice.isEmpty {
                        Text(store.queueNotice)
                            .font(.system(size: 13, weight: .medium))
                            .multilineTextAlignment(.center)
                            .padding(.horizontal, 16).padding(.vertical, 10)
                            .background(.regularMaterial, in: Capsule())
                            .padding(.horizontal, 20)
                            .offset(y: -52)
                            .allowsHitTesting(false)
                    }
                }
            if navigationLayout.showsTabs {
                bottomNavigation(landscape: landscape)
            }
        }
        .background {
            // Apply native backdrop blur at full strength, without a separate
            // translucent surface. Keep the controls in the sharp foreground layer.
            if appearance == .terminal {
                LinearGradient(colors:[.clear,terminalPalette.panel.opacity(0.92),terminalPalette.panel],startPoint:.top,endPoint:.bottom)
                    .padding(.top,-22).ignoresSafeArea(.container,edges:.bottom).allowsHitTesting(false)
            } else { NativeBackdropBlur(intensity: 1, style: .regular)
                .mask {
                    LinearGradient(gradient: NavigationDockAppearance.blurFade,
                                   startPoint: .top, endPoint: .bottom)
                }
                .padding(.top, -32)
                .ignoresSafeArea(.container, edges: .bottom)
                .allowsHitTesting(false) }
        }
    }

    @ViewBuilder private var modalScene: some View {
            if registrationSetupPresented {
                NightwellFirstLaunch { registrationSetupPresented = false }
                    .background(Color.black.ignoresSafeArea())
                    .zIndex(102)
            } else if store.authPresented {
                AuthSheet(close: { store.authPresented = false }, required: store.account == nil, onSuccess: { registered in
                    store.authPresented = false
                    registrationSetupPresented = registered
                })
                    .transition(.opacity)
                    .zIndex(101)
            } else if supportPresented {
                NightwellPopup(title: "", maxHeight: 618, dimsBackground: false, centered: true, close: { supportPresented = false }) {
                    NativeSupportView(close: { supportPresented = false })
                        .environmentObject(store)
                }
            } else if settings {
                NightwellPopup(title: "", maxHeight: 618, dimsBackground: false, centered: true, handlesBackGesture: false, close: { settings = false }) {
                    NativeSettings(close: {
                        settings = false
                        openThemesDirectly = false
                    }, startOnThemes: openThemesDirectly)
                }
            }
    }

    private var artworkRefreshKey: String {
        store.origin.absoluteString + "|" + (store.clock.current?.id ?? "")
    }

    // Keep the large root view-builder simple for the Swift type checker.
    private var artworkScene: some View {
        mainScene
            .overlayPreferenceValue(HomeCoachAnchors.self) { anchors in
                if let step = homeCoachStep, homeCoachCanPresent,
                   let play = anchors.play, let home = anchors.home {
                    GeometryReader { proxy in
                        HomeGestureCoach(step: step, play: proxy[play], home: proxy[home],
                                         next: { advanceHomeCoach() },
                                         dismiss: { finishHomeCoach(disable: false) },
                                         disable: { finishHomeCoach(disable: true) })
                    }
                    // Expand the coordinate space itself, so the anchors and
                    // the dimming cutout share the full-screen origin.
                    .ignoresSafeArea(.container, edges: .all)
                    .transition(.opacity)
                }
            }
            .overlay { modalScene }
            // Apply these to the entire composite, including the playlist
            // overlay. NativeTrackRow inside PlaylistScreen requires the
            // Together session; injecting only into mainScene crashes SwiftUI.
            .environmentObject(artworkPalette)
            .environmentObject(togetherSession)
            .task(id: artworkRefreshKey) {
                await artworkPalette.refresh(track: store.clock.current, origin: store.origin)
            }
            .onAppear {
                artworkPalette.setGlowPlacement(glowPlacement, animated: false)
            }
            .onChange(of: glowPlacement) { _, target in
                artworkPalette.setGlowPlacement(target, animated: !reducedMotion)
            }
    }

    private var waveSettingsScene: some View {
        artworkScene
            .sheet(isPresented: $waveSettingsPresented) {
                NativeWaveSettingsView(close: { waveSettingsPresented = false })
                    .environmentObject(store)
                    .nightwellFeatureSheet()
                    .presentationDetents([.large])
                    .nightwellEdgeBack { waveSettingsPresented = false }
            }
    }

    private var navigationSheetsScene: some View {
        waveSettingsScene
        .task(id: store.account?.id) {
            await favoritePremium.refresh(store)
        }
        .animation(.spring(response: 0.3, dampingFraction: 0.86), value: settings)
        .animation(.spring(response: 0.3, dampingFraction: 0.86), value: store.authPresented)
        .tint(appearance.accent)
        .sheet(isPresented: $navigationMenuPresented, onDismiss: {
            guard let destination = pendingNavigation else { return }
            pendingNavigation = nil
            openNavigation(destination)
        }) {
            StableNavigationSheet(status: store.connectionStatus, signedIn: store.account != nil,
                                  libraryScreen: libraryDestination,
                                  showsMainNavigation: !navigationLayout.showsTabs,
                                  opensAdditional: libraryMenuStartsAdditional,
                                  showsPremiumEntry: initialSessionLoaded && favoritePremium.shouldOfferPremium(for: store.account?.id)) { action in
                pendingNavigation = action
                navigationMenuPresented = false
            }
            .environmentObject(store)
        }
        .sheet(item: $feature) { kind in
            Group {
                if kind == .statistics { MusicIdentityView().nightwellFeatureSheet() }
                else { PremiumFeatureView(kind: kind) }
            }
            .environmentObject(store)
            .nightwellEdgeBack { feature = nil }
        }
        .sheet(isPresented: $dailyPlaylistsPresented) {
            DailyPublicPlaylistsScreen(store: store, togetherSession: togetherSession)
                .nightwellEdgeBack { dailyPlaylistsPresented = false }
        }
        .fullScreenCover(isPresented: $profilePresented) {
            NavigationStack {
                ScrollView(showsIndicators: false) {
                    VStack(spacing: 10) {
                        ProfileSettingsView()
                            .environmentObject(store)
                        if store.account != nil {
                            Button {
                                profileAccessPresented = true
                            } label: {
                                HStack(spacing: 12) {
                                    Image(systemName: "person.2")
                                    Text("Устройства и семья")
                                    Spacer()
                                    Image(systemName: "chevron.right")
                                }
                                .font(.system(size: 15, weight: .medium))
                                .foregroundStyle(.white)
                                .padding(.horizontal, 15)
                                .padding(.vertical, 13)
                                .frame(maxWidth: .infinity)
                                .nightwellMonochromeGlass(radius: 19)
                            }
                            .buttonStyle(.plain)
                        }
                        if store.account != nil {
                            Button {
                                widgetSetupPresented = true
                            } label: {
                                HStack(spacing: 12) {
                                    Image(systemName: "square.grid.2x2")
                                    Text("Виджеты")
                                    Spacer()
                                    Image(systemName: "chevron.right")
                                }
                                .font(.system(size: 15, weight: .medium))
                                .foregroundStyle(.white)
                                .padding(.horizontal, 15)
                                .padding(.vertical, 13)
                                .frame(maxWidth: .infinity)
                                .nightwellMonochromeGlass(radius: 19)
                            }
                            .buttonStyle(.plain)
                        }
                        Group {
                            Button {
                                profileStatisticsPresented = true
                            } label: {
                                HStack(spacing: 12) {
                                    Image(systemName: "chart.bar")
                                    Text("Music Identity")
                                    Spacer()
                                    Image(systemName: "chevron.right")
                                }
                                .font(.system(size: 15, weight: .medium))
                                .foregroundStyle(.white)
                                .padding(.horizontal, 15)
                                .padding(.vertical, 13)
                                .frame(maxWidth: .infinity)
                                .nightwellMonochromeGlass(radius: 19)
                            }
                            .buttonStyle(.plain)
                        }
                        if store.account != nil && favoritePremium.allowed {
                            Button {
                                profilePremiumPresented = true
                            } label: {
                                HStack(spacing: 12) {
                                    Image(systemName: "star.fill")
                                    Text("Nightwell Premium · Подписка активна")
                                    Spacer()
                                    Image(systemName: "chevron.right")
                                }
                                .font(.system(size: 15, weight: .medium))
                                .foregroundStyle(.white)
                                .padding(.horizontal, 15)
                                .padding(.vertical, 13)
                                .frame(maxWidth: .infinity)
                                .nightwellMonochromeGlass(radius: 19)
                            }
                            .buttonStyle(.plain)
                        }
                        if store.account != nil {
                            Button {
                                guard !profileSigningOut else { return }
                                profileSigningOut = true
                                Task {
                                    await store.logout()
                                    profileSigningOut = false
                                    // Keep the profile open on a network error
                                    // so the existing Nightwell error remains visible.
                                    if store.account == nil {
                                        profilePresented = false
                                    }
                                }
                            } label: {
                                HStack(spacing: 12) {
                                    Image(systemName: "rectangle.portrait.and.arrow.right")
                                    Text("Выйти из аккаунта")
                                    Spacer()
                                    if profileSigningOut {
                                        ProgressView().tint(.white)
                                    }
                                }
                                .font(.system(size: 16, weight: .medium))
                                .foregroundStyle(.white)
                                .padding(.horizontal, 15)
                                .padding(.vertical, 12)
                                .frame(maxWidth: .infinity)
                                .nightwellMonochromeGlass(radius: 19)
                            }
                            .buttonStyle(.plain)
                            .disabled(profileSigningOut)
                        }
                    }
                    .padding(.horizontal, 18)
                    .padding(.top, 10)
                    .padding(.bottom, 16)
                }
                // Keep the full-screen profile title centred independently
                // of the Done button. Native navigation bars truncate glass
                // toolbar controls on narrow iPhones and iOS 27.
                .safeAreaInset(edge: .top, spacing: 0) {
                    ZStack {
                        Text(appearance == .terminal ? "> Профиль" : "Профиль")
                            .font(.system(size:18,weight:.semibold,design:appearance == .terminal ? .monospaced : .default))
                            .foregroundStyle(appearance == .terminal ? appearance.accent : Color.white)
                        HStack {
                            Spacer(minLength: 0)
                            Button { profilePresented = false } label: {
                                Text("Готово")
                                    .font(.system(size: 15, weight: .semibold))
                                    .foregroundStyle(.white)
                                    .frame(width: 88, height: 44)
                                    .nightwellMonochromeGlass(radius: 22)
                            }
                            .buttonStyle(.plain)
                            .accessibilityLabel("Закрыть профиль")
                        }
                    }
                    .frame(height:54)
                    .padding(.horizontal,18)
                    .padding(.vertical,7)
                    .terminalPanelHeader()
                }
                .background { NightwellMonochromeGlassBackground() }
                .toolbar(.hidden, for: .navigationBar)
            }
            .nightwellLiveFeatureTheme()
            .nightwellEdgeBack { profilePresented = false }
            .sheet(isPresented: $profilePremiumPresented, onDismiss: {
                Task { await favoritePremium.refresh(store) }
            }) {
                PremiumView(api: store.api)
                    .nightwellEdgeBack { profilePremiumPresented = false }
            }
            .sheet(isPresented: $profileStatisticsPresented) {
                MusicIdentityView().environmentObject(store)
                    .nightwellFeatureSheet()
                    .nightwellEdgeBack { profileStatisticsPresented = false }
            }
            .fullScreenCover(isPresented: $profileAccessPresented) {
                AccountAccessView(api: store.api, accountID: store.account?.id,
                                      onDevicesChanged: { await store.recheckDeviceAccess() })
                    .nightwellEdgeBack { profileAccessPresented = false }
            }
            .sheet(isPresented: $widgetSetupPresented) {
                NWWidgetSetupView(api: store.api, initialCode: widgetIncomingCode)
                    .environmentObject(store)
                    .nightwellEdgeBack { widgetSetupPresented = false }
            }
        }
        .fullScreenCover(isPresented: $accountAccessPresented) {
            AccountAccessView(api: store.api, accountID: store.account?.id,
                                      onDevicesChanged: { await store.recheckDeviceAccess() })
                .nightwellEdgeBack { accountAccessPresented = false }
        }
        .sheet(isPresented: $widgetLinkSetupPresented) {
            NWWidgetSetupView(api: store.api, initialCode: widgetIncomingCode)
                .environmentObject(store)
                .nightwellEdgeBack { widgetLinkSetupPresented = false }
        }
        .sheet(isPresented: $premiumPresented, onDismiss: {
            Task { await favoritePremium.refresh(store) }
        }) {
            PremiumView(api: store.api)
                .nightwellEdgeBack { premiumPresented = false }
        }
        .sheet(isPresented: $togetherPresented) {
            NightwellTogetherSheet(session: togetherSession, store: store)
                .nightwellFeatureSheet()
                .nightwellEdgeBack { togetherPresented = false }
        }
    }

    private var homeCoachCanPresent: Bool {
        homeCoachScenePhase == .active && !homeCoachDisabled &&
        store.screen == .home && !backgroundOnly && !fullPlayer &&
        !settings && !waveSettingsPresented && !store.authPresented &&
        !supportPresented && !navigationMenuPresented && !profilePresented &&
        !widgetSetupPresented && !widgetLinkSetupPresented && !dailyPlaylistsPresented &&
        !accountAccessPresented && !profileAccessPresented && !profilePremiumPresented &&
        !profileStatisticsPresented && !premiumPresented && !togetherPresented &&
        !transferPresented && !importFiles && !showShare &&
        selectedArtist == nil && sharedLinkID == nil && feature == nil
    }

    private func advanceHomeCoach() {
        guard let step = homeCoachStep, step < 3 else { return }
        withAnimation(reducedMotion ? nil : .easeInOut(duration: 0.28)) {
            homeCoachStep = step + 1
        }
    }

    private func finishHomeCoach(disable: Bool) {
        withAnimation(reducedMotion ? nil : .easeOut(duration: 0.22)) {
            homeCoachStep = nil
            homeCoachPending = false
            if disable { homeCoachDisabled = true }
        }
    }

    var body: some View {
        playlistPresentationScene
    }

    private var startupScene: some View {
        navigationSheetsScene
        .task(id: homeCoachCanPresent && homeCoachPending) {
            guard homeCoachCanPresent, homeCoachPending else { return }
            #if DEBUG
            if ProcessInfo.processInfo.arguments.contains(where: {
                $0.hasPrefix("--native-smoke-") && $0 != "--native-smoke-home-coach"
            }) { return }
            #endif
            do { try await Task.sleep(nanoseconds: 350_000_000) }
            catch { return }
            guard !Task.isCancelled, homeCoachCanPresent, homeCoachPending else { return }
            withAnimation(reducedMotion ? nil : .easeOut(duration: 0.25)) {
                homeCoachStep = 1
                homeCoachPending = false
            }
        }
        // The pending flag belongs to this launch. Backgrounding only hides
        // the overlay temporarily; it must never arm a new walkthrough.
        // Collapse the remote-playback banner once per remote session, not
        // once per Home visit. Switching tabs must never expand it again.
        // Only losing remote playback resets the banner for the next session.
        .task(id: store.hasRemotePlayback) {
            guard store.hasRemotePlayback else {
                remoteHomeCollapsed = false
                return
            }
            remoteHomeCollapsed = false
            do { try await Task.sleep(nanoseconds: 8_000_000_000) }
            catch { return }
            guard !Task.isCancelled, store.hasRemotePlayback else { return }
            withAnimation(reducedMotion ? nil : .spring(response: 0.48, dampingFraction: 0.82)) {
                remoteHomeCollapsed = true
            }
        }
        .animation(reducedMotion ? nil : .spring(response: 0.48, dampingFraction: 0.82),
                   value: remoteHomeCollapsed)
        .onChange(of: store.account?.id) { _, _ in
            selectedPlaylist = nil
            playlistDetailScrolled = false
            togetherSession.clearLocalRoom()
            Task { await store.refreshProfile() }
        }
        .task { await store.start()
            initialSessionLoaded = true
            #if DEBUG
            if ProcessInfo.processInfo.arguments.contains("--native-smoke-focus") { backgroundOnly = true }
            if ProcessInfo.processInfo.arguments.contains("--native-smoke-settings") { settings = true }
            if ProcessInfo.processInfo.arguments.contains("--native-smoke-wave-settings") { waveSettingsPresented = true }
            if ProcessInfo.processInfo.arguments.contains("--native-smoke-support") { supportPresented = true }
            if ProcessInfo.processInfo.arguments.contains("--native-smoke-premium") { premiumPresented = true }
            if ProcessInfo.processInfo.arguments.contains("--native-smoke-statistics") { feature = .statistics }
            if ProcessInfo.processInfo.arguments.contains("--native-smoke-auth") { store.authPresented = true }
            if ProcessInfo.processInfo.arguments.contains("--native-smoke-playlist") {
                store.screen = .playlists
                openPlaylist(Playlist(id: "native-preview", name: "Твоя ночная подборка"))
            }
            #endif
        }
    }

    private var navigationLifecycleScene: some View {
        startupScene
        // Native-style leading-edge Back: interactive, reversible, and only
        // on navigable screens. The full player owns horizontal track swipes.
        .nightwellEdgeBack(enabled: canEdgeNavigateBack,
                           excludedBottom: navigationLayout.showsTabs ? 152 : 88) {
            returnFromEdge()
        }
        .onChange(of: appearance) { _, _ in
            // Theme changes are published even when music is paused.
            // All WidgetKit families get a refresh after server confirmation.
            NWWidgetServerPublisher.shared.update(
                track: store.clock.current,
                playing: store.clock.playing,
                account: store.account?.id, api: store.api,
                origin: store.origin, force: true)
            // Reload happens only after the server confirms the new theme.
            // An earlier reload could render the previous palette and cause
            // WidgetKit to coalesce the subsequent correct refresh.
        }
        .onChange(of: store.screen) { oldScreen, newScreen in
            if newScreen != .playlists {
                selectedPlaylist = nil
                playlistDetailScrolled = false
            }
            if isLibraryScreen && librarySession.lastVisited != newScreen { librarySession.remember(newScreen) }
            if oldScreen == .search { store.leaveSearch(); searchScrollCollapsed = false }
            if newScreen == .search { store.scheduleSearch() }
        }
    }

    private var externalNavigationScene: some View {
        navigationLifecycleScene
        .onOpenURL { url in
            if openWidgetURL(url) {
                // Widget navigation handled
            } else if let code = NightwellTogetherSession.invitationCode(from: url.absoluteString, origin: store.origin) {
                togetherPresented = true
                Task { await togetherSession.join(code, store: store) }
            } else {
                openSharedURL(url)
            }
        }
        .onContinueUserActivity(NSUserActivityTypeBrowsingWeb) { activity in
            if let url = activity.webpageURL { openSharedURL(url) }
        }
        .onChange(of: store.clock.id) { _, id in
            // Fire immediately when the player changes tracks, rather than
            // relying on the next periodic playback tick. If the app is still
            // executing in the background, WidgetKit can receive a reload
            // as soon as the server acknowledges this song.
            NWWidgetServerPublisher.shared.update(
                track: store.clock.current,
                playing: store.clock.playing,
                account: store.account?.id,
                api: store.api,
                origin: store.origin)
            if let expected = sharedLinkID, id.lowercased() == expected.lowercased() {
                sharedLinkID = nil
                fullPlayer = true
            }
        }
        .onChange(of: store.clock.playing) { _, _ in
            NWWidgetServerPublisher.shared.update(
                track: store.clock.current,
                playing: store.clock.playing,
                account: store.account?.id,
                api: store.api,
                origin: store.origin)
        }
    }

    private var playbackPresentationScene: some View {
        externalNavigationScene
        .fullScreenCover(isPresented: $fullPlayer) {
            FullPlayer(clock: store.clock)
                .environmentObject(togetherSession)
                .environmentObject(artworkPalette)
        }
        .fullScreenCover(item: $selectedArtist) { artist in
            ArtistProfileView(name: artist.name, togetherSession: togetherSession)
                .environmentObject(store)
                .nightwellEdgeBack { selectedArtist = nil }
        }

        .sheet(isPresented: $transferPresented) {
            NightwellNativeTransfer()
                .environmentObject(store)
                .nightwellEdgeBack { transferPresented = false }
        }
        .sheet(isPresented: $showShare) {
            if let shareText {
                ShareSheet(items: [shareText])
                    .nightwellEdgeBack { showShare = false }
            }
        }
        .fileImporter(isPresented: $importFiles, allowedContentTypes: [.audio], allowsMultipleSelection: true) { result in
            if case let .success(urls) = result { Task { await store.importFiles(urls) } }
        }
    }

    private var playlistPresentationScene: some View {
        playbackPresentationScene
        .alert("Переименовать плейлист", isPresented: $playlistRenamePresented, presenting: playlistRenameTarget) { target in
            TextField("Название", text: $playlistNewName)
            Button("Сохранить") {
                let name = playlistNewName
                Task { await store.renamePlaylist(target.id, name: name) }
            }
            Button("Отмена", role: .cancel) {}
        } message: { _ in Text("Треки и порядок сохранятся.") }
        .alert("Удалить плейлист?", isPresented: $playlistDeletePresented, presenting: playlistDeleteTarget) { target in
            Button("Удалить", role: .destructive) {
                Task { await store.deletePlaylist(target.id) }
            }
            Button("Отмена", role: .cancel) {}
        } message: { target in Text("Плейлист «\(target.name)» будет удалён из аккаунта.") }
        .onChange(of: store.playlists.map { $0.id + "|" + $0.name }) { _, _ in
            if let selected = selectedPlaylist,
               let updated = store.playlists.first(where: { $0.id == selected.id }),
               updated.name != selected.name {
                selectedPlaylist = updated
            }
        }
        .alert("Новый плейлист", isPresented: $createPlaylist) { TextField("Название", text: $playlistName); Button("Создать") { Task { await store.createPlaylist(playlistName); playlistName = "" } }; Button("Отмена", role: .cancel) {} }
        .alert("Nightwell Music", isPresented: Binding<Bool>(get: { store.error != nil }, set: { if !$0 { store.error = nil } })) { Button("Понятно") { store.error = nil } } message: { Text(store.error ?? "") }
    }
    private func openNavigation(_ action: StableNavigationAction) {
        switch action {
        case .screen(let screen): navigate(to: screen)
        case .backgroundOnly: backgroundOnly = true
        case .premium: premiumPresented = true
        case .accountAccess: accountAccessPresented = true
        case .transfer: transferPresented = true
        case .settings: settings = true
        case .profile: profilePresented = true
        case .waveSettings: waveSettingsPresented = true
        case .support: supportPresented = true
        case .together: togetherPresented = true
        case .authentication:
            if store.account == nil { store.authPresented = true }
            else { Task { await store.logout() } }
        }
    }
    private func openWidgetURL(_ url: URL) -> Bool {
        guard url.scheme?.lowercased() == "nightwell",
              url.host?.lowercased() == "open" else { return false }
        switch url.path.lowercased() {
        case "/home": navigate(to: .home)
        case "/likes": navigate(to: .likes)
        case "/search": navigate(to: .search)
        case "/offline": navigate(to: .offline)
        case "/widget-setup":
            if let supplied = URLComponents(url: url, resolvingAgainstBaseURL: false)?
                .queryItems?.first(where: { $0.name == "code" })?.value {
                let challenge = supplied.uppercased().filter { $0.isHexDigit }
                if challenge.count == 16 {
                    widgetIncomingCode = stride(from: 0, to: 16, by: 4)
                        .map { start in
                            let from = challenge.index(challenge.startIndex, offsetBy: start)
                            let to = challenge.index(from, offsetBy: 4)
                            return String(challenge[from..<to])
                        }.joined(separator: "-")
                    // Copy for convenience, but the connection form is
                    // already prefilled even if clipboard access is disabled.
                    UIPasteboard.general.string = widgetIncomingCode
                }
            }
            if profilePresented {
                widgetSetupPresented = true
            } else {
                widgetLinkSetupPresented = true
            }
        case "/player":
            if store.clock.current != nil { fullPlayer = true }
            else { navigate(to: .home) }
        default: return false
        }
        return true
    }
    private func openSharedURL(_ url: URL) {
        guard let id = DeepLink.trackID(from: url) else { return }
        sharedLinkID = id
        Task {
            await store.openSharedTrack(id)
            if store.clock.id.lowercased() == id.lowercased() {
                sharedLinkID = nil
                fullPlayer = true
            }
        }
    }
    private let libraryScreens: [MusicStore.Screen] = [.library, .likes, .playlists, .offline]

    private var isLibraryScreen: Bool { libraryScreens.contains(store.screen) }

    private var libraryDestination: MusicStore.Screen {
        isLibraryScreen ? .library : librarySession.lastVisited
    }

    private var collectionScrolled: Bool {
        libraryScrollCollapsed[store.screen.rawValue] ?? false
    }

    private func libraryScrollBinding(for screen: MusicStore.Screen) -> Binding<Bool> {
        let revision = librarySession.revision(for: screen)
        return Binding(get: { libraryScrollCollapsed[screen.rawValue] ?? false }, set: { collapsed in
            guard store.screen == screen, selectedPlaylist == nil,
                  revision == librarySession.revision(for: screen) else { return }
            if libraryScrollCollapsed[screen.rawValue] != collapsed {
                libraryScrollCollapsed[screen.rawValue] = collapsed
            }
        })
    }

    private func libraryScrollPosition(for screen: MusicStore.Screen) -> Binding<String?> {
        // A two-column lazy grid can report alternating IDs for the same row.
        // Do not feed those IDs back into ScrollView while the user is dragging.
        // Track rows are nested inside collection search and can disappear or
        // change identity when account data refreshes. Do not restore an old
        // row anchor into a newly mounted scroll view.
        if screen == .likes || screen == .offline { return .constant(nil) }
        let revision = librarySession.revision(for: screen)
        return Binding(get: { librarySession.scrollPosition(for: screen) }, set: { position in
            // Ignore removal callbacks and stale views from before a sort.
            guard store.screen == screen, selectedPlaylist == nil,
                  revision == librarySession.revision(for: screen) else { return }
            if librarySession.scrollPosition(for: screen) != position {
                librarySession.saveScrollPosition(position, for: screen, revision: revision)
            }
        })
    }

    private func changeFavoriteSort(_ sort: String) {
        var transaction = Transaction(animation: nil)
        transaction.disablesAnimations = true
        withTransaction(transaction) {
            librarySession.resetScroll(for: .likes)
            libraryScrollCollapsed[MusicStore.Screen.likes.rawValue] = false
            favoriteSort = sort
        }
    }

    private func navigationDepth(_ screen: MusicStore.Screen) -> Int {
        switch screen {
        case .home: return 0
        case .search: return 1
        case .library: return 2
        case .likes, .playlists, .offline: return 3
        }
    }

    private var screenChangeTransition: AnyTransition {
        if reducedMotion { return .opacity }
        return .asymmetric(
            insertion: .opacity.combined(with: .offset(x: screenTransitionDirection * 26)),
            removal: .opacity.combined(with: .offset(x: -screenTransitionDirection * 14))
        )
    }

    private var canEdgeNavigateBack: Bool {
        // Popup sheets and full-screen presentations handle their own Back
        // gestures. Never steal a horizontal swipe from either music player.
        guard !fullPlayer && !settings && !waveSettingsPresented &&
              !supportPresented && !store.authPresented &&
              !navigationMenuPresented &&
              !profilePresented && !accountAccessPresented &&
              !premiumPresented && !togetherPresented else { return false }
        return backgroundOnly || store.screen != .home
    }

    private func returnFromEdge() {
        if backgroundOnly {
            backgroundOnly = false
            return
        }
        if selectedPlaylist != nil {
            closePlaylist()
            return
        }
        if store.screen == .likes || store.screen == .playlists || store.screen == .offline {
            navigate(to: .library, recordHistory: false)
            return
        }
        // Back follows real navigation history, instead of always jumping
        // straight to Home (the previous gesture did that from every tab).
        while let last = screenBackHistory.popLast() {
            if last != store.screen {
                navigate(to: last, recordHistory: false)
                return
            }
        }
        if store.screen != .home { navigate(to: .home, recordHistory: false) }
    }

    private func openPlaylist(_ playlist: Playlist) {
        screenTransitionDirection = 1
        withAnimation(reducedMotion ? nil : .easeInOut(duration: 0.23)) {
            playlistDetailScrolled = false
            selectedPlaylist = playlist
        }
    }

    private func closePlaylist() {
        screenTransitionDirection = -1
        withAnimation(reducedMotion ? nil : .easeInOut(duration: 0.23)) {
            selectedPlaylist = nil
            playlistDetailScrolled = false
        }
    }

    private func navigate(to screen: MusicStore.Screen, recordHistory: Bool = true) {
        guard store.screen != screen else { return }
        if recordHistory {
            if screenBackHistory.last == screen {
                screenBackHistory.removeLast()
            } else {
                screenBackHistory.append(store.screen)
                if screenBackHistory.count > 20 { screenBackHistory.removeFirst() }
            }
        }
        let oldDepth = navigationDepth(store.screen)
        let newDepth = navigationDepth(screen)
        // Keep back navigation moving in the opposite direction. Avoid
        // springing the entire layout and reinitialising large music lists.
        screenTransitionDirection = newDepth < oldDepth ? -1 : 1
        let animation: Animation? = reducedMotion ? nil : .easeInOut(duration: 0.23)
        withTransaction(Transaction(animation: animation)) {
            selectedPlaylist = nil
            playlistDetailScrolled = false
            if screen == .likes || screen == .offline {
                libraryScrollCollapsed[screen.rawValue] = false
                librarySession.resetScroll(for: screen)
            }
            if libraryScreens.contains(screen) { librarySession.remember(screen) }
            store.screen = screen
        }
    }

    private func libraryHeader(landscape: Bool) -> some View {
        HStack(spacing: 2) {
            if store.screen != .library {
                Button {
                    if selectedPlaylist != nil { closePlaylist() }
                    else { navigate(to: .library) }
                } label: {
                    Image(systemName: "chevron.left")
                        .font(.system(size: 20, weight: .medium))
                        .frame(width: 44, height: 44)
                        .contentShape(Rectangle())
                }
                .accessibilityLabel(selectedPlaylist == nil ? "Назад в медиатеку" : "Назад к плейлистам")
            }
            Button { settings = true } label: {
                Image(systemName: "gearshape")
                    .font(.system(size: 21, weight: .regular))
                    .frame(width: 44, height: 44)
                    .contentShape(Rectangle())
            }
            .accessibilityLabel("Настройки")
            Spacer()
            Button {
                libraryMenuStartsAdditional = navigationLayout.showsTabs
                navigationMenuPresented = true
            } label: {
                Image(systemName: "line.3.horizontal")
                    .font(.system(size: 23, weight: .medium))
                    .frame(width: 44, height: 44)
                    .contentShape(Rectangle())
            }
            .accessibilityLabel("Дополнительно")
        }
        .buttonStyle(.plain)
        .foregroundStyle(.white)
        .overlay {
            if store.screen == .library || compactCollectionTitle != nil {
                Text(store.screen == .library ? "Медиатека" : (compactCollectionTitle ?? store.screen.rawValue))
                    .font(.system(size: 20, weight: .semibold))
                    .lineLimit(1).minimumScaleFactor(0.8)
                    .padding(.horizontal, 100)
                    .allowsHitTesting(false)
                    .accessibilityAddTraits(.isHeader)
            }
        }
        .padding(.horizontal, 20)
        .padding(.top, landscape ? 4 : 8)
    }

    private func bottomNavigation(landscape: Bool) -> some View {
        HStack(spacing: 0) {
            navigationTab("Главная", icon: "house", selected: store.screen == .home,
                          landscape: landscape) { navigate(to: .home) }
            navigationTab("Поиск", icon: "magnifyingglass", selected: store.screen == .search,
                          landscape: landscape) { navigate(to: .search) }
            navigationTab("Медиатека", icon: "nightwell.library", selected: isLibraryScreen,
                          landscape: landscape) { navigate(to: libraryDestination) }
            if initialSessionLoaded && favoritePremium.shouldOfferPremium(for: store.account?.id) {
                navigationTab("Premium", icon: "star", selected: false,
                              landscape: landscape) { premiumPresented = true }
            }
        }
        .padding(.horizontal, landscape ? 18 : 8)
        .padding(.bottom, landscape ? 2 : 0)
    }

    private func navigationTab(_ title: String, icon: String, selected: Bool,
                               landscape: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Group {
                if appearance == .terminal {
                    Text(icon == "house" ? "[RUN]" : icon == "magnifyingglass" ? "[FIND]" : icon == "nightwell.library" ? "[LIB]" : "[PRO]")
                        .font(.system(size:landscape ? 10 : 12,weight:.bold,design:.monospaced)).lineLimit(1).minimumScaleFactor(0.75)
                } else if icon == "nightwell.library" {
                    Path { path in
                        // Two upright volumes and a third leaning to the right.
                        path.addRoundedRect(in: CGRect(x: 2.0, y: 2.4, width: 3.8, height: 19.2),
                                            cornerSize: CGSize(width: 0.6, height: 0.6))
                        path.addRoundedRect(in: CGRect(x: 9.0, y: 2.4, width: 3.8, height: 19.2),
                                            cornerSize: CGSize(width: 0.6, height: 0.6))
                        let leaningVolume = Path(roundedRect: CGRect(x: 0, y: 0, width: 3.8, height: 16.3),
                                                 cornerRadius: 0.6)
                        let angle = -CGFloat.pi / 12
                        let transform = CGAffineTransform(a: cos(angle), b: sin(angle),
                                                          c: -sin(angle), d: cos(angle),
                                                          tx: 15.0, ty: 5.85)
                        path.addPath(leaningVolume, transform: transform)
                    }
                    .stroke(style: StrokeStyle(lineWidth: selected ? 1.8 : 1.55,
                                               lineCap: .round, lineJoin: .round))
                    .frame(width: 24, height: 24)
                    .scaleEffect(landscape ? 0.84 : 1)
                } else {
                    Image(systemName: selected && icon == "house" ? "house.fill" : icon)
                }
            }
                .font(.system(size: landscape ? 20 : 23, weight: selected ? .semibold : .regular))
                .foregroundStyle(appearance == .terminal ? terminalPalette.accent.opacity(selected ? 1 : 0.56) : Color.white.opacity(selected ? 1 : 0.46))
                .scaleEffect(selected && !reducedMotion ? 1.055 : 1)
                .animation(reducedMotion ? nil : .easeOut(duration: 0.2), value: selected)
                .offset(y: landscape ? 2 : 4)
                .frame(maxWidth: .infinity, minHeight: 44, alignment: .center)
                .background { if appearance == .terminal && selected { TerminalSurface(selected:true) } }
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(title)
        .accessibilityAddTraits(selected ? [.isSelected] : [])
    }

    private var compactCollectionTitle: String? {
        if let playlist = selectedPlaylist {
            return playlistDetailScrolled ? playlist.name : nil
        }
        guard collectionScrolled else { return nil }
        switch store.screen {
        case .likes: return "Избранное"
        case .playlists: return "Плейлисты"
        case .offline: return "Офлайн"
        default: return nil
        }
    }

    private var collectionScrollMarker: some View {
        GeometryReader { geometry in
            Color.clear.preference(
                key: CollectionScrollOffsetKey.self,
                value: geometry.frame(in: .named("nightwell-library-scroll")).minY
            )
        }
        .frame(height: 0)
        .accessibilityHidden(true)
    }

    // The colored mark is the actual dot in the lowercase i glyph, not
    // another circle drawn above the wordmark.
    private var connectionBrandName: AttributedString {
        let name = NSMutableAttributedString(string: "Nı\u{0307}ghtwell")
        let color: UIColor
        switch store.connectionStatus {
        case "Онлайн": color = .systemGreen
        case "Ограничен": color = .systemOrange
        case "Оффлайн": color = .systemGray
        default: color = .systemBlue
        }
        name.addAttribute(.foregroundColor, value: color, range: NSRange(location: 2, length: 1))
        return AttributedString(name)
    }

    private func compactSearchHeader(landscape: Bool) -> some View {
        HStack(spacing: 8) {
            Button { navigate(to: .home) } label: {
                Text("N").font(.system(size: 25, weight: .black, design: .rounded))
                    .frame(width: 38, height: 40)
            }
            .buttonStyle(.plain)
            .accessibilityLabel("На главную")
            Button { searchRevealRequest += 1 } label: {
                HStack(spacing: 8) {
                    Image(systemName: "magnifyingglass").font(.system(size: 14, weight: .medium))
                    Text(store.query.isEmpty ? "Поиск" : store.query)
                        .font(.system(size: 14, weight: .medium)).lineLimit(1)
                    Spacer(minLength: 0)
                    Image(systemName: "chevron.down").font(.system(size: 10, weight: .semibold))
                        .foregroundStyle(.white.opacity(0.55))
                }
                .padding(.horizontal, 12).frame(maxWidth: .infinity, minHeight: 40)
                .frostedGlass(20, bordered: false, intensity: 0.20)
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Развернуть поиск")
            .accessibilityValue(store.query)
            if !navigationLayout.showsTabs {
                Button { libraryMenuStartsAdditional = false; navigationMenuPresented = true } label: {
                    Image(systemName: "line.3.horizontal").font(.system(size: 18, weight: .medium))
                        .frame(width: 40, height: 44)
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Открыть меню навигации")
            }
            Button {
                if store.account == nil { store.authPresented = true }
                else { profilePresented = true }
            } label: {
                Group {
                    if let avatar = store.profileAvatar {
                        Image(uiImage: avatar).resizable().scaledToFill()
                    } else {
                        Image(systemName: "person.crop.circle").font(.system(size: 19, weight: .medium))
                    }
                }
                .frame(width: 40, height: 40).clipShape(Circle())
                .frostedGlass(20, bordered: false, intensity: 0.20)
            }
            .buttonStyle(.plain)
            .accessibilityLabel(store.account == nil ? "Войти в аккаунт" : "Открыть профиль")
        }
        .foregroundStyle(.white)
        .padding(.horizontal, 20).padding(.top, landscape ? 14 : 8)
        .transition(.opacity)
    }

    private func header(landscape: Bool) -> some View {
        HStack(spacing: landscape ? 5 : 7) {
            Button {
                navigate(to: .home)
            } label: {
                HStack(spacing: 9) {
                    Text(appearance == .terminal ? ">_" : "N")
                        .font(.system(size: appearance == .terminal ? 20 : 29, weight: .black, design: appearance == .terminal ? .monospaced : .rounded))
                        .foregroundStyle(.white)
                        .frame(width: 42, height: 42)
                        .background { if appearance == .terminal { TerminalSurface() } else { RoundedRectangle(cornerRadius:12).fill(Color(white:0.07)) } }
                        .overlay { if appearance != .terminal { RoundedRectangle(cornerRadius:12).strokeBorder(.white.opacity(0.20),lineWidth:0.8) } }
                    // Keep only the N icon when scrolling Favorites, Playlists or Offline.
                    if compactCollectionTitle == nil {
                        if landscape {
                            (Text(connectionBrandName) + Text(" Music"))
                                .font(.system(size: 16, weight: .semibold))
                                .lineLimit(1)
                                .minimumScaleFactor(0.8)
                        } else {
                            VStack(alignment: .leading, spacing: 1) {
                                Text(connectionBrandName).font(.system(size: 25, weight: .bold))
                                Text(appearance == .terminal ? "AUDIO // ENGINE" : "M U S I C").font(.caption).foregroundStyle(appearance == .terminal ? terminalPalette.accent : Color.white.opacity(0.65))
                            }
                        }
                    }
                }.contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .foregroundStyle(nightwellText)
            .accessibilityLabel("На главную")
            Spacer()
            if !navigationLayout.showsTabs {
                Button { navigate(to: store.screen == .search ? .home : .search) } label: {
                    Image(systemName: store.screen == .search ? "xmark" : "magnifyingglass")
                        .font(.system(size: 19, weight: .medium))
                        .foregroundStyle(.white)
                        .frame(width: 44, height: 44)
                        .frostedGlass(22, bordered: false, intensity: 0.20)
                }
                .accessibilityLabel(store.screen == .search ? "Закрыть поиск" : "Поиск")
                Button {
                    libraryMenuStartsAdditional = false
                    navigationMenuPresented = true
                } label: {
                    Image(systemName: "line.3.horizontal")
                        .font(.system(size: 20, weight: .medium))
                        .foregroundStyle(.white)
                        .frame(width: 44, height: 44)
                        .frostedGlass(22, bordered: false, intensity: 0.20)
                }
                .accessibilityLabel("Открыть меню навигации")
            }
            // Hide the compact handoff button while a collection is scrolled.
            if store.hasRemotePlayback && (remoteHomeCollapsed || landscape) && compactCollectionTitle == nil {
                Button {
                    Task { await store.continuePlaybackHere() }
                } label: {
                    Image(systemName: "iphone.and.arrow.forward")
                        .font(.system(size: 17, weight: .medium))
                        .foregroundStyle(.white)
                        .frame(width: 42, height: 44)
                        .frostedGlass(22, bordered: false, intensity: 0.20)
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Продолжить музыку с другого устройства")
                .transition(.asymmetric(insertion: .scale(scale: 0.68, anchor: .trailing).combined(with: .opacity),
                                        removal: .opacity))
            }
            // Keep the existing avatar menu for profile and additional tools.
            if !navigationMenuPresented {
                Button {
                    if store.account == nil { store.authPresented = true }
                    else { profilePresented = true }
                } label: {
                    Group {
                        if let avatar=store.profileAvatar {
                            Image(uiImage:avatar).resizable().scaledToFill()
                        } else {
                            Image(systemName:"person.crop.circle")
                                .font(.system(size:19,weight:.medium))
                        }
                    }
                        .clipShape(Circle())
                        .foregroundStyle(.white)
                        .frame(width: 44, height: 44)
                        .frostedGlass(22, bordered: false, intensity: 0.20)
                }
                .buttonStyle(.plain)
                .accessibilityLabel(store.account == nil ? "Войти в аккаунт" : "Открыть профиль")
                .transition(.asymmetric(
                    insertion: .scale(scale: 0.72, anchor: .trailing).combined(with: .opacity),
                    removal: .scale(scale: 0.72, anchor: .trailing).combined(with: .opacity)
                ))
            }
        }
        .animation(reducedMotion ? nil : .spring(response: 0.34, dampingFraction: 0.86),
                   value: navigationMenuPresented)
        .animation(reducedMotion || collectionCardsEnabled ? nil : .spring(response: 0.34, dampingFraction: 0.86),
                   value: collectionScrolled)
        .padding(.horizontal, landscape ? 20 : 20)
        .padding(.top, landscape ? 14 : 8)
        .overlay(alignment: .center) {
            if let title = compactCollectionTitle {
                Text(title)
                    .font(.system(size: 17, weight: .semibold))
                    .lineLimit(1)
                    .minimumScaleFactor(0.72)
                    .foregroundStyle(.white)
                    .padding(.horizontal, 108)
                    .padding(.top, 8)
                    .frame(maxWidth: .infinity)
                    .allowsHitTesting(false)
                    .accessibilityAddTraits(.isHeader)
            }
        }
    }
    private var favoriteTracks: [Track] {
        store.sortedFavoriteTracks(favoritePremium.allowed ? favoriteSort : "recent")
    }
    private var playlistScope: String { store.origin.absoluteString + "|" + (store.account?.id ?? "device") }
    private var activePlaylistOrganization: PlaylistOrganization {
        playlistOrganizationScope == playlistScope ? playlistOrganization : PlaylistOrganization()
    }
    private func reloadPlaylistOrganization() {
        playlistOrganization = PlaylistOrganization.read(scope: playlistScope)
        playlistOrganizationScope = playlistScope
    }
    private func changePlaylistOrganization(_ change: (inout PlaylistOrganization) -> Void) {
        if playlistOrganizationScope != playlistScope { reloadPlaylistOrganization() }
        change(&playlistOrganization)
        playlistOrganization.save(scope: playlistScope)
    }
    // Use monochrome SF Symbols until the playlist model exposes real artwork.
    private func playlistIcon(for name: String) -> String {
        let lowercased = name.lowercased()
        if lowercased.contains("нрав") || lowercased.contains("любим") ||
           lowercased.contains("favorite") || lowercased.contains("liked") {
            return "heart"
        }
        if lowercased.contains("перенос") || lowercased.contains("import") {
            return "arrow.left.arrow.right"
        }
        if lowercased.contains("новогод") || lowercased.contains("зимн") ||
           lowercased.contains("winter") || lowercased.contains("christmas") {
            return "snowflake"
        }
        return "music.note.list"
    }

    private func content(bottomContentInset: CGFloat) -> some View {
        // Animate the screen content only: the mini-player and tab bar stay
        // in place, so audio and artwork updates never jolt the whole layout.
        // Views from the outgoing screen are released after the brief fade.
        ZStack(alignment: .top) {
            if store.deviceLimitReached && store.screen != .offline {
                deviceLimitContent(bottomContentInset: bottomContentInset)
                    .transition(screenChangeTransition)
            } else if store.screen == .playlists, let playlist = selectedPlaylist {
                PlaylistScreen(close: { closePlaylist() }, playlist: playlist,
                               embedded: true, bottomInset: bottomContentInset,
                               collapsed: $playlistDetailScrolled)
                    .id("playlist-detail-" + playlist.id)
                    .transition(screenChangeTransition)
            } else {
                screenContent(for: store.screen, bottomContentInset: bottomContentInset)
                    .id(store.screen)
                    .transition(screenChangeTransition)
            }
        }
        .clipped()
        .ignoresSafeArea(.container, edges: .bottom)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
    }

    private func deviceLimitContent(bottomContentInset: CGFloat) -> some View {
        ScrollView {
            VStack(spacing: 16) {
                Image(systemName: "iphone.and.arrow.forward")
                    .font(.system(size: 45, weight: .light))
                    .foregroundStyle(appearance.accent)
                    .padding(.bottom, 4)
                Text("Лимит устройств достигнут")
                    .font(.title2.bold())
                    .multilineTextAlignment(.center)
                Text(store.deviceLimitMessage.isEmpty
                     ? "Удали неиспользуемое устройство, чтобы подключить этот iPhone."
                     : store.deviceLimitMessage)
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
                    .multilineTextAlignment(.center)
                Button { accountAccessPresented = true } label: {
                    Text("Мои устройства")
                        .frame(maxWidth: .infinity, minHeight: 48)
                }
                .buttonStyle(NightwellFeatureButtonStyle(primary: true))
                Button {
                    Task { await store.recheckDeviceAccess() }
                } label: {
                    HStack(spacing: 8) {
                        if store.deviceAccessChecking { ProgressView().tint(appearance.accent) }
                        Text(store.deviceAccessChecking ? "Проверяем доступ…" : "Проверить доступ")
                    }
                    .frame(maxWidth: .infinity, minHeight: 46)
                }
                .buttonStyle(NightwellFeatureButtonStyle())
                .disabled(store.deviceAccessChecking)
                Button("Офлайн-треки") { navigate(to: .offline) }
                    .font(.subheadline.weight(.medium))
                    .foregroundStyle(.secondary)
                    .padding(.vertical, 8)
            }
            .padding(.horizontal, 28)
            .padding(.top, 38)
            .padding(.bottom, max(24, bottomContentInset))
            .frame(maxWidth: 480)
            .frame(maxWidth: .infinity)
        }
        .scrollIndicators(.hidden)
    }

    @ViewBuilder private func screenContent(for screen: MusicStore.Screen, bottomContentInset: CGFloat) -> some View {
        switch screen {
        case .home:
            NativeHome(configureWave: {
                guard !fullPlayer && !settings && !store.authPresented &&
                    !supportPresented && selectedPlaylist == nil && !navigationMenuPresented else { return }
                waveSettingsPresented = true
            }, clock: store.clock)
        case .library:
            LibraryOverview(favorites: favoriteTracks, scrollPosition: libraryScrollPosition(for: .library),
                            openFavorites: { navigate(to: .likes) },
                            openPlaylists: { navigate(to: .playlists) },
                            openOffline: { navigate(to: .offline) },
                            openDailyPlaylists: { dailyPlaylistsPresented = true },
                            openSmartPlaylists: { feature = .smart })
        case .search:
            NightwellSearchScreen(collapsed: $searchScrollCollapsed, revealRequest: searchRevealRequest) { name in
                selectedArtist = ArtistSelection(name: name)
            }
        case .likes:
            let tracks = favoriteTracks
            ScrollView {
                // Keep the header and search container in the layout even
                // when the nested lazy list changes its estimated height.
                VStack(alignment: .leading, spacing: 12) {
                    collectionScrollMarker

                    // Match the opened-playlist layout, but display the actual
                    // gradient heart from the library instead of a cover mosaic.
                    HStack(alignment: .center, spacing: 16) {
                        NightwellFavoriteHeartArtwork(width: 78, height: 81)
                            .frame(width: 94, height: 96)
                            .accessibilityHidden(true)
                        VStack(alignment: .leading, spacing: 5) {
                            Text("Избранное")
                                .font(.system(size: 25, weight: .bold))
                                .foregroundStyle(.white)
                                .lineLimit(2)
                                .fixedSize(horizontal: false, vertical: true)
                                .accessibilityAddTraits(.isHeader)
                            Text(favoritesCountLabel(tracks.count))
                                .font(.system(size: 14, weight: .regular))
                                .foregroundStyle(.white.opacity(0.60))
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                    }
                    .padding(.top, 14)

                    HStack(spacing: 10) {
                        Button {
                            if let first = tracks.first { store.play(first, in: tracks) }
                        } label: { CollectionPlayIcon(fill: appearance.primaryFill) }
                            .disabled(tracks.isEmpty)
                            .accessibilityLabel("Слушать")
                        Button {
                            let queue = tracks.shuffled()
                            if let first = queue.first { store.play(first, in: queue) }
                        } label: { CollectionActionIcon(symbol: "shuffle") }
                            .disabled(tracks.isEmpty).accessibilityLabel("Перемешать")
                        Button {
                            Task { await store.rhythm(around: tracks) }
                        } label: { CollectionActionIcon(symbol: "waveform.path") }
                            .disabled(tracks.isEmpty || store.loading).accessibilityLabel("Твой ритм")
                        Spacer(minLength: 0)
                        Menu {
                            Button("Недавно добавленные", systemImage: favoriteSort == "recent" ? "checkmark" : "clock") {
                                changeFavoriteSort("recent")
                            }
                            if favoritePremium.allowed {
                                Button("По названию") { changeFavoriteSort("title") }
                                Button("По исполнителю") { changeFavoriteSort("artist") }
                            } else if favoritePremium.entitlementVerified {
                                Button("Другие виды сортировки · Premium") { premiumPresented = true }
                            }
                        } label: {
                            Image(systemName: "arrow.up.arrow.down")
                                .font(.system(size: 16))
                                .frame(width: 42, height: 42)
                                .contentShape(Rectangle())
                        }
                        .accessibilityLabel("Сортировка избранного")

                        Menu {
                            if !tracks.isEmpty && tracks.allSatisfy({ store.isDownloaded($0) }) {
                                Button("Удалить загрузки", systemImage: "trash", role: .destructive) {
                                    Task { for track in tracks { await store.removeDownload(track) } }
                                }
                            } else {
                                Button("Скачать всё", systemImage: "arrow.down.to.line") {
                                    Task { await store.download(tracks) }
                                }
                            }
                            Button("Поделиться", systemImage: "square.and.arrow.up") {
                                Task {
                                    shareText = await store.share(kind: "likes", title: "Избранное", tracks: tracks)
                                    showShare = shareText != nil
                                }
                            }
                        } label: {
                            Image(systemName: "ellipsis")
                                .font(.system(size: 18))
                                .frame(width: 42, height: 42)
                                .contentShape(Rectangle())
                        }
                        .accessibilityLabel("Действия с избранным")
                    }
                    .buttonStyle(.plain)
                    .foregroundStyle(.white.opacity(0.9))

                    if tracks.isEmpty && !store.likes.isEmpty {
                        VStack(spacing: 10) {
                            Text("Загружаем данные избранного")
                                .font(.subheadline)
                            Button("Обновить") { Task { await store.refresh() } }
                                .font(.subheadline.weight(.semibold))
                        }
                        .foregroundStyle(.secondary)
                        .frame(maxWidth: .infinity, minHeight: 100)
                    } else {
                        CollectionTrackSearch(tracks: tracks, quiet: true, heading: "Треки")
                    }
                }
                .padding(.horizontal, 20)
                .padding(.bottom, 12)
            }
            .coordinateSpace(name: "nightwell-library-scroll")
            .modifier(NightwellLibraryScrollTracker(collapsed: libraryScrollBinding(for: .likes)))
             .contentMargins(.bottom, bottomContentInset, for: .scrollContent)
            .contentMargins(.bottom, bottomContentInset, for: .scrollIndicators)
            .scrollDismissesKeyboard(.interactively)
            .id(librarySession.revision(for: .likes))
        case .playlists:
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 10) {
                    collectionScrollMarker

                    HStack(spacing: 12) {
                        Text("Плейлисты")
                            .font(.system(size: 30, weight: .bold))
                            .foregroundStyle(.white)
                            .accessibilityAddTraits(.isHeader)
                        Spacer(minLength: 0)
                        Button { createPlaylist = true } label: {
                            Image(systemName: "plus")
                                .font(.system(size: 19, weight: .medium))
                                .foregroundStyle(.white)
                                .frame(width: 44, height: 44)
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel("Новый плейлист")
                    }
                    .padding(.top, 6)

                    HStack(spacing: 10) {
                        Text("\(store.playlists.count) плейлистов")
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                        Spacer()
                        Menu {
                            Button("Исходный порядок", systemImage: activePlaylistOrganization.sort == .original ? "checkmark" : "list.bullet") {
                                changePlaylistOrganization { $0.sort = .original }
                            }
                            Button("По названию", systemImage: activePlaylistOrganization.sort == .name ? "checkmark" : "textformat.abc") {
                                changePlaylistOrganization { $0.sort = .name }
                            }
                        } label: {
                            Image(systemName: "arrow.up.arrow.down").frame(width: 40, height: 40)
                        }.accessibilityLabel("Сортировка плейлистов")
                    }
                    .padding(.top, 7)

                    LazyVStack(spacing: 8) {
                        ForEach(activePlaylistOrganization.ordered(store.playlists)) { playlist in
                            HStack(spacing: 0) {
                                Button { openPlaylist(playlist) } label: {
                                    HStack(spacing: 11) {
                                        Image(systemName: playlistIcon(for: playlist.name))
                                            .font(.system(size: 19, weight: .regular))
                                            .foregroundStyle(.white.opacity(0.9))
                                            .frame(width: 44, height: 44)
                                            .background(.white.opacity(0.045), in: RoundedRectangle(cornerRadius: 10))
                                            .overlay {
                                                PlaylistDownloadRing(playlistID: playlist.id)
                                            }
                                            .accessibilityHidden(true)
                                        VStack(alignment: .leading, spacing: 4) {
                                            NightwellMarquee(playlist.name)
                                                .font(.system(size: 15, weight: .semibold))
                                                .foregroundStyle(.white)
                                            if playlistCopyInProgress == playlist.id {
                                                Text("Копирование…").font(.caption).foregroundStyle(.secondary)
                                            }
                                        }.frame(maxWidth: .infinity, alignment: .leading)
                                        if activePlaylistOrganization.pinned.contains(playlist.id) {
                                            Image(systemName: "pin.fill").font(.caption).foregroundStyle(.secondary)
                                                .accessibilityLabel("Закреплён")
                                        }
                                        Spacer(minLength: 0)
                                    }
                                    .padding(.leading, 0)
                                    .padding(.vertical, 7)
                                    .contentShape(Rectangle())
                                }
                                .buttonStyle(.plain)
                                .accessibilityLabel("Открыть плейлист \(playlist.name)")

                                Menu {
                                    Button(activePlaylistOrganization.pinned.contains(playlist.id) ? "Открепить" : "Закрепить",
                                           systemImage: activePlaylistOrganization.pinned.contains(playlist.id) ? "pin.slash" : "pin") {
                                        changePlaylistOrganization { $0.togglePin(playlist.id) }
                                    }
                                    Button("Создать копию", systemImage: "plus.square.on.square") {
                                        guard playlistCopyInProgress == nil else { return }
                                        playlistCopyInProgress = playlist.id
                                        Task {
                                            defer { playlistCopyInProgress = nil }
                                            await store.duplicatePlaylist(playlist)
                                        }
                                    }.disabled(playlistCopyInProgress != nil || store.account == nil)
                                    Button("Твой ритм по плейлисту", systemImage: "waveform.path") {
                                        selectedPlaylist = nil
                                        Task { await store.rhythm(around: playlist) }
                                    }
                                    Button("Скачать", systemImage: "arrow.down.to.line") {
                                        Task {
                                            do { await store.download(try await store.playlistTracks(playlist.id)) }
                                            catch { store.error = error.localizedDescription }
                                        }
                                    }
                                    Button("Поделиться", systemImage: "square.and.arrow.up") {
                                        Task {
                                            shareText = await store.share(
                                                kind: "playlist", playlist: playlist.id, title: playlist.name)
                                            showShare = shareText != nil
                                        }
                                    }
                                    Button("Переименовать", systemImage: "pencil") {
                                        playlistRenameTarget = playlist
                                        playlistNewName = playlist.name
                                        playlistRenamePresented = true
                                    }
                                    Button("Удалить плейлист", systemImage: "trash", role: .destructive) {
                                        playlistDeleteTarget = playlist
                                        playlistDeletePresented = true
                                    }
                                } label: {
                                    Image(systemName: "ellipsis")
                                        .font(.system(size: 19, weight: .medium))
                                        .foregroundStyle(.white.opacity(0.78))
                                        .frame(width: 44, height: 60)
                                        .contentShape(Rectangle())
                                }
                                .accessibilityLabel("Действия с плейлистом \(playlist.name)")
                            }
                            .frame(maxWidth: .infinity, minHeight: 62)
                            .id(playlist.id)
                        }
                    }
                    .scrollTargetLayout()
                }
                .padding(.horizontal, 20)
            }
            .coordinateSpace(name: "nightwell-library-scroll")
            .modifier(NightwellLibraryScrollTracker(collapsed: libraryScrollBinding(for: .playlists)))
            .task(id: playlistScope) { reloadPlaylistOrganization() }
            .scrollPosition(id: libraryScrollPosition(for: .playlists), anchor: .top)
            .contentMargins(.bottom, bottomContentInset, for: .scrollContent)
            .contentMargins(.bottom, bottomContentInset, for: .scrollIndicators)
            .scrollDismissesKeyboard(.interactively)
        case .offline:
            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    collectionScrollMarker
                    HStack {
                        Text("Офлайн").font(.largeTitle.bold())
                        Spacer()
                        Button { importFiles = true } label: { Label("Файлы", systemImage: "folder") }
                    }
                    Text("Музыка на этом устройстве, доступная без интернета")
                        .font(.caption).foregroundStyle(.secondary)
                    if !store.damagedOffline.isEmpty {
                        VStack(alignment: .leading, spacing: 10) {
                            Text("Не удалось открыть файлы: \(store.damagedOffline.count)")
                                .font(.subheadline.weight(.semibold))
                            Text("Название и обложка сохранились, но сами аудиофайлы повреждены или отсутствуют.")
                                .font(.caption).foregroundStyle(.secondary)
                            if store.damagedOffline.contains(where: { !$0.id.hasPrefix("local_") }) {
                                Button {
                                    Task { await store.repairDamagedDownloads() }
                                } label: {
                                    Label("Скачать эти треки повторно", systemImage: "arrow.clockwise")
                                }
                                .disabled(store.downloading)
                            }
                            if store.damagedOffline.contains(where: { $0.id.hasPrefix("local_") }) {
                                Text("Аудиофайлы, добавленные вручную, нужно повторно импортировать через «Файлы».")
                                    .font(.caption).foregroundStyle(.secondary)
                            }
                        }
                        .padding(14)
                        .background(.white.opacity(0.06), in: RoundedRectangle(cornerRadius: 16))
                    }
                    CollectionTrackSearch(tracks: store.offline)
                }
                .padding(.horizontal, 20)
            }
            .coordinateSpace(name: "nightwell-library-scroll")
            .modifier(NightwellLibraryScrollTracker(collapsed: libraryScrollBinding(for: .offline)))
             .contentMargins(.bottom, bottomContentInset, for: .scrollContent)
            .contentMargins(.bottom, bottomContentInset, for: .scrollIndicators)
            .scrollDismissesKeyboard(.interactively)
        }
    }
    private func favoritesCountLabel(_ count: Int) -> String {
        let word: String
        if (11...14).contains(count % 100) { word = "треков" }
        else if count % 10 == 1 { word = "трек" }
        else if (2...4).contains(count % 10) { word = "трека" }
        else { word = "треков" }
        return "\(count) \(word)"
    }

    private func collectionHeading(_ title: String, tracks: [Track], kind: String) -> some View {
        HStack { Text(title).font(.largeTitle.bold()); Spacer(); Menu {
            if !tracks.isEmpty && tracks.allSatisfy({ store.isDownloaded($0) }) {
                Button("Удалить загрузки", systemImage: "trash", role: .destructive) {
                    Task { for track in tracks { await store.removeDownload(track) } }
                }
            } else {
                Button("Скачать всё", systemImage: "arrow.down.to.line") { Task { await store.download(tracks) } }
            }
            Button("Поделиться", systemImage: "square.and.arrow.up") { Task { shareText = await store.share(kind: kind, title: title, tracks: tracks); showShare = shareText != nil } }
        } label: { Image(systemName: "ellipsis").frame(width: 44, height: 44).glass() } }
    }
}

struct PlaylistOrganization: Codable, Equatable {
    enum Sort: String, Codable { case original, name }
    var pinned: [String] = []
    var sort: Sort = .original

    mutating func togglePin(_ id: String) {
        if pinned.contains(id) { pinned.removeAll { $0 == id } }
        else { pinned.insert(id, at: 0) }
    }
    func ordered(_ playlists: [Playlist]) -> [Playlist] {
        let rank = Dictionary(pinned.enumerated().map { ($0.element, $0.offset) }, uniquingKeysWith: { first, _ in first })
        return playlists.enumerated().sorted { a, b in
            let x = rank[a.element.id] ?? Int.max
            let y = rank[b.element.id] ?? Int.max
            if x != y { return x < y }
            if sort == .name {
                let order = a.element.name.localizedStandardCompare(b.element.name)
                if order != .orderedSame { return order == .orderedAscending }
            }
            return a.offset < b.offset
        }.map(\.element)
    }
    static func read(scope: String, defaults: UserDefaults = .standard) -> Self {
        guard let data = defaults.data(forKey: "nw-playlist-organization-v1|" + scope),
              let value = try? JSONDecoder().decode(Self.self, from: data) else { return Self() }
        return value
    }
    func save(scope: String, defaults: UserDefaults = .standard) {
        if let data = try? JSONEncoder().encode(self) {
            defaults.set(data, forKey: "nw-playlist-organization-v1|" + scope)
        }
    }
    static func copyName(_ name: String, existing: [String]) -> String {
        let used = Set(existing.map { $0.lowercased() })
        let base = String(name.prefix(70)) + " (копия"
        var candidate = base + ")"
        var index = 2
        while used.contains(candidate.lowercased()) {
            candidate = base + " " + String(index) + ")"
            index += 1
        }
        return candidate
    }
}

// Collection search is purely local: no catalogue requests or changes to saved order.
enum CollectionTrackFilter {
    static func matches(_ track: Track, query: String) -> Bool {
        let terms = query.split(whereSeparator: { $0.isWhitespace })
        let text = [track.title, track.artist, track.album ?? ""].joined(separator: " ")
        return terms.allSatisfy {
            text.range(of: String($0), options: [.caseInsensitive, .diacriticInsensitive]) != nil
        }
    }
    static func matching(_ tracks: [Track], query: String) -> [Track] {
        let terms = query.split(whereSeparator: { $0.isWhitespace }).map(String.init)
        guard !terms.isEmpty else { return tracks }
        var result: [Track] = []
        for (index, track) in tracks.enumerated() {
            if index.isMultiple(of: 128), Task.isCancelled { return [] }
            let text = [track.title, track.artist, track.album ?? ""].joined(separator: " ")
            if terms.allSatisfy({ text.range(of: $0, options: [.caseInsensitive, .diacriticInsensitive]) != nil }) {
                result.append(track)
            }
        }
        return result
    }
}

enum CollectionSelection {
    static func tracks(_ collection: [Track], ids: Set<String>) -> [Track] {
        var seen = Set<String>()
        return collection.filter { ids.contains($0.id) && seen.insert($0.id).inserted }
    }
    static func toggleVisible(_ ids: Set<String>, visible: [Track]) -> Set<String> {
        let visibleIDs = Set(visible.map(\.id))
        return visibleIDs.isSubset(of: ids) ? ids.subtracting(visibleIDs) : ids.union(visibleIDs)
    }
}

struct CollectionActionIcon: View {
    let symbol: String
    var body: some View {
        Image(systemName: symbol)
            .font(.system(size: 21, weight: .medium))
            .frame(width: 44, height: 48)
            .contentShape(Rectangle())
    }
}

struct CollectionPlayIcon: View {
    let fill: Color
    var body: some View {
        Image(systemName: "play.fill")
            .font(.system(size: 22, weight: .semibold))
            .frame(width: 54, height: 54)
            .background(fill, in: Circle())
            .foregroundStyle(.black)
    }
}

private struct CollectionTrackSearch: View {
    @EnvironmentObject private var store: MusicStore
    @Environment(\.nightwellAppearance) private var appearance
    let tracks: [Track]
    var playlist: Playlist? = nil
    var quiet = false
    var heading = "Треки"
    @AppStorage("nw-collection-track-cards") private var trackCards = false
    @State private var query = ""
    @State private var filtered: [Track] = []
    @State private var filteredRequest: FilterRequest?
    private struct FilterRequest: Equatable {
        let query: String
        let tracks: [Track]
    }
    @State private var expanded = false
    @State private var selecting = false
    @State private var selected = Set<String>()
    @State private var copying = false
    @State private var operation = UUID()
    @State private var selectionMessage = ""
    @FocusState private var focused: Bool
    private var scope: String { store.origin.absoluteString + "|" + (store.account?.id ?? "device") + "|" + (playlist?.id ?? "") }

    var body: some View {
        let text = query.trimmingCharacters(in: .whitespacesAndNewlines)
        let request = FilterRequest(query: text, tracks: text.isEmpty ? [] : tracks)
        let filtering = !text.isEmpty && filteredRequest != request
        let results = text.isEmpty ? tracks : (filtering ? [] : filtered)
        VStack(alignment: .leading, spacing: 10) {
            if quiet {
                quietSearchHeader(results: results)
                if expanded { quietSearchField }
            } else if !tracks.isEmpty {
                HStack(spacing: 8) {
                    if expanded {
                        Image(systemName: "magnifyingglass").foregroundStyle(.secondary)
                        TextField("Трек, исполнитель или альбом", text: $query)
                            .focused($focused)
                            .submitLabel(.search)
                            .autocorrectionDisabled()
                            .accessibilityLabel("Поиск по трекам")
                        Button(action: closeSearch) {
                            Image(systemName: "xmark.circle.fill").foregroundStyle(.secondary)
                                .frame(width: 32, height: 36)
                        }.buttonStyle(.plain).accessibilityLabel("Закрыть поиск")
                    } else {
                        Button(action: openSearch) {
                            Label("Найти трек", systemImage: "magnifyingglass")
                                .font(.subheadline)
                                .frame(maxWidth: .infinity, alignment: .leading)
                                .frame(minHeight: 40)
                        }.buttonStyle(.plain)
                    }
                    collectionMenu(results: results)
                }
                .padding(.horizontal, 10)
                .nightwellFeatureCard(18, selected: expanded)
            }
            if !text.isEmpty {
                Text(filtering ? "Ищем…" : "Найдено: " + String(results.count))
                    .font(.caption).foregroundStyle(.secondary)
            }
            if filtering {
                ProgressView().frame(maxWidth: .infinity, minHeight: 60)
            } else if selecting {
                selectionControls(visible: results)
                if !selectionMessage.isEmpty {
                    Text(selectionMessage).font(.caption).foregroundStyle(.secondary)
                }
                LazyVStack(spacing: 5) {
                    ForEach(results) { track in
                        Button {
                            if selected.contains(track.id) { selected.remove(track.id) }
                            else { selected.insert(track.id) }
                        } label: {
                            HStack(spacing: 12) {
                                Image(systemName: selected.contains(track.id) ? "checkmark.circle.fill" : "circle")
                                    .font(.title3)
                                    .foregroundStyle(selected.contains(track.id) ? appearance.accent : Color.white.opacity(0.45))
                                Cover(track: track, origin: store.origin, pixelWidth: 112)
                                    .frame(width: 44, height: 44)
                                    .clipShape(RoundedRectangle(cornerRadius: 9))
                                VStack(alignment: .leading, spacing: 4) {
                                    NightwellMarquee(track.displayTitle).font(.subheadline.weight(.medium))
                                    NightwellMarquee(track.artist).font(.caption).foregroundStyle(.secondary)
                                }
                                Spacer()
                            }.frame(minHeight: 52).contentShape(Rectangle())
                        }.buttonStyle(.plain)
                         .accessibilityAddTraits(selected.contains(track.id) ? .isSelected : [])
                         .disabled(copying)
                    }
                }
            } else if results.isEmpty && !tracks.isEmpty {
                Text("Ничего не найдено").font(.subheadline).foregroundStyle(.secondary)
                    .frame(maxWidth: .infinity, minHeight: 90)
            } else {
                TrackList(tracks: results, playlist: playlist, embedded: true, playbackQueue: tracks, quiet: quiet, cards: trackCards)
            }
        }
        .task(id: request) {
            guard !request.query.isEmpty else {
                filtered = []; filteredRequest = nil
                return
            }
            // Avoid dispatching a scan for every intermediate keystroke.
            if request.tracks.count > 300 {
                do { try await Task.sleep(nanoseconds: 65_000_000) } catch { return }
            }
            let worker = Task.detached(priority: .userInitiated) {
                CollectionTrackFilter.matching(request.tracks, query: request.query)
            }
            let matches = await withTaskCancellationHandler(operation: { await worker.value }, onCancel: { worker.cancel() })
            guard !Task.isCancelled else { return }
            filtered = matches
            filteredRequest = request
        }
        .onChange(of: scope) { _, _ in
            query = ""; expanded = false; focused = false
            selecting = false; selected = []; copying = false
            operation = UUID(); selectionMessage = ""
        }
    }

    private func openSearch() {
        expanded = true
        focused = true
    }

    private func closeSearch() {
        query = ""
        focused = false
        expanded = false
    }

    private func quietSearchHeader(results: [Track]) -> some View {
        HStack(spacing: 2) {
            Text(heading)
                .font(.headline)
                .accessibilityAddTraits(.isHeader)
            Spacer(minLength: 0)
            if !expanded {
                Button(action: openSearch) {
                    Image(systemName: "magnifyingglass")
                        .font(.system(size: 18, weight: .medium))
                        .frame(width: 44, height: 44)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Найти трек")
            }
            collectionMenu(results: results)
        }
        .foregroundStyle(.white.opacity(0.9))
    }

    private var quietSearchField: some View {
        HStack(spacing: 10) {
            Image(systemName: "magnifyingglass")
                .font(.system(size: 15, weight: .medium))
                .foregroundStyle(.secondary)
            TextField("Найти трек", text: $query)
                .font(.subheadline)
                .focused($focused)
                .submitLabel(.search)
                .autocorrectionDisabled()
                .accessibilityLabel("Поиск по трекам")
                .frame(maxWidth: .infinity)
                .onSubmit { focused = false }
            Button(action: closeSearch) {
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
        .onAppear { focused = true }
    }

    private func collectionMenu(results: [Track]) -> some View {
                    Menu {
                        Button("Выбрать треки", systemImage: "checkmark.circle") {
                            selecting = true; selected = []; selectionMessage = ""
                        }
                        Button("Перемешать все", systemImage: "shuffle") {
                            let queue = tracks.shuffled()
                            if let first = queue.first { store.play(first, in: queue) }
                        }
                        if !query.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && !results.isEmpty {
                            Button("Слушать найденное", systemImage: "play.fill") {
                                if let first = results.first { store.play(first, in: results) }
                            }
                            Button("Перемешать найденное", systemImage: "shuffle") {
                                let queue = results.shuffled()
                                if let first = queue.first { store.play(first, in: queue) }
                            }
                        }
                    } label: {
                        Image(systemName: quiet ? "ellipsis" : "shuffle")
                            .font(.system(size: 17, weight: .medium))
                            .frame(width: 44, height: 44)
                            .contentShape(Rectangle())
                    }.accessibilityLabel("Варианты воспроизведения")
    }

    private func selectionControls(visible: [Track]) -> some View {
        let chosen = CollectionSelection.tracks(tracks, ids: selected)
        let allVisible = !visible.isEmpty && Set(visible.map(\.id)).isSubset(of: selected)
        return VStack(alignment: .leading, spacing: 9) {
            HStack {
                Text("Выбрано: " + String(chosen.count)).font(.subheadline.weight(.semibold))
                Spacer()
                Button("Готово") { selecting = false; selected = []; selectionMessage = "" }
                    .disabled(copying)
            }
            HStack {
                Button(allVisible ? "Снять выбор" : "Выбрать видимые") {
                    selected = CollectionSelection.toggleVisible(selected, visible: visible)
                }.disabled(visible.isEmpty || copying)
                Spacer()
                Menu {
                    Button("Слушать выбранное", systemImage: "play.fill") {
                        if let first = chosen.first { store.play(first, in: chosen) }
                    }
                    Button("Перемешать", systemImage: "shuffle") {
                        let queue = chosen.shuffled()
                        if let first = queue.first { store.play(first, in: queue) }
                    }
                    Button("Скачать выбранное", systemImage: "arrow.down.to.line") {
                        Task { await store.download(chosen) }
                    }.disabled(chosen.allSatisfy { store.isDownloaded($0) })
                    Menu("Добавить в плейлист") {
                        ForEach(store.playlists.filter { $0.id != playlist?.id }) { target in
                            Button(target.name) { copy(chosen, to: target) }
                        }
                    }.disabled(store.account == nil || !store.playlists.contains(where: { $0.id != playlist?.id }))
                } label: {
                    if copying { ProgressView() }
                    else { Label("Действия", systemImage: "ellipsis.circle") }
                }.disabled(chosen.isEmpty || copying)
            }.font(.subheadline)
        }.padding(12)
         .nightwellFeatureCard(18)
    }

    private func copy(_ tracks: [Track], to target: Playlist) {
        guard !copying else { return }
        let token = UUID()
        operation = token; copying = true; selectionMessage = ""
        Task {
            let result = await store.addCollectionTracks(tracks, to: target)
            guard operation == token else { return }
            copying = false
            if let result {
                selectionMessage = "Подтверждено в плейлисте: " + String(result) + " из " + String(tracks.count)
            }
        }
    }
}

struct TrackList: View {
    @EnvironmentObject var store: MusicStore
    @Environment(\.nightwellBottomContentInset) private var bottomContentInset
    let tracks: [Track]
    var playlist: Playlist? = nil
    var embedded = false
    var playbackQueue: [Track]? = nil
    var quiet = false
    var cards = false
    @Environment(\.dynamicTypeSize) private var dynamicTypeSize

    private var cardColumns: [GridItem] {
        Array(repeating: GridItem(.flexible(minimum: 0), spacing: 16, alignment: .top),
              count: dynamicTypeSize.isAccessibilitySize ? 1 : 2)
    }

    private var cardGrid: some View {
        LazyVGrid(columns: cardColumns, alignment: .leading, spacing: 20) {
            ForEach(tracks) { track in
                NativeTrackRow(track: track, queue: playbackQueue ?? tracks,
                               status: store.clock.status, playlist: playlist,
                               quiet: quiet, card: true)
                    .id(track.id)
            }
        }
        // Cards scroll naturally; row-based restoration must not snap the grid.
    }

    @ViewBuilder private var collectionContent: some View {
        if cards && !tracks.isEmpty {
            cardGrid
        } else {
            rows
        }
    }

    private var rows: some View {
        LazyVStack(spacing: quiet ? 2 : 6) {
            if tracks.isEmpty {
                Text(store.account == nil && store.screen != .offline
                     ? "Войди в аккаунт или открой офлайн-файлы"
                     : "Здесь пока нет треков")
                    .foregroundStyle(.secondary)
                    .padding(.top, 30)
            }
            ForEach(tracks) { track in
                NativeTrackRow(track: track, queue: playbackQueue ?? tracks, status: store.clock.status, playlist: playlist, quiet: quiet)
                    .id(track.id)
            }
        }
        .scrollTargetLayout()
    }

    @ViewBuilder var body: some View {
        Group {
            if embedded {
                collectionContent
            } else {
                ScrollView { collectionContent }
                    .contentMargins(.bottom, bottomContentInset, for: .scrollContent)
                    .contentMargins(.bottom, bottomContentInset, for: .scrollIndicators)
                    .scrollDismissesKeyboard(.interactively)
            }
        }
        .task(id: tracks.prefix(6).map { $0.id }.joined(separator: "|")) {
            let urls = tracks.prefix(6).compactMap {
                CoverImagePipeline.coverURL(for: $0, origin: store.origin)
            }
            await CoverImagePipeline.shared.prefetch(urls)
        }
    }
}
struct NativeTrackRow: View {
    @Environment(\.nightwellAppearance) private var appearance
    @Environment(\.terminalPalette) private var terminalPalette
    @EnvironmentObject var store: MusicStore
    @EnvironmentObject private var togetherSession: NightwellTogetherSession
    let track: Track
    let queue: [Track]
    @ObservedObject var status: TrackStatus
    var playlist: Playlist?
    var onPlay: (() -> Void)? = nil
    var libraryPreview = false
    var quiet = false
    var card = false
    var detail: String? = nil
    var queueControlSlot = false
    var queueControlSymbol: String? = nil
    var queueControlLabel = ""
    var queueControlAction: (() -> Void)? = nil
    @State private var selectedArtist: ArtistSelection?
    @State private var showArtistChoices = false
    @State private var showPlaylistTrackActions = false
    @State private var trackTool: TrackTool?
    private var titleFont: Font {
        if appearance == .terminal { return .system(.subheadline,design:.monospaced).weight(.semibold) }
        if libraryPreview { return .body.weight(.medium) }
        return .subheadline.weight(quiet ? .medium : .semibold)
    }
    private var coverSize: CGFloat { libraryPreview ? 56 : 46 }
    private var coverRadius: CGFloat { appearance == .terminal ? 3 : (libraryPreview || quiet ? 8 : 12) }
    private var verticalInset: CGFloat { quiet ? 5 : (libraryPreview ? 8 : 9) }
    private var leadingInset: CGFloat { quiet ? 8 : (libraryPreview ? 0 : 12) }
    private var rowMinimumHeight: CGFloat { quiet ? 50 : (libraryPreview ? 56 : 54) }
    private var menuHeight: CGFloat { quiet ? 60 : (libraryPreview ? 72 : 70) }
    private var rowFill: Color {
        let active = status.id == track.id
        if quiet { return active ? appearance.accent.opacity(0.075) : .clear }
        if appearance == .vice {
            if active { return NightwellAppearance.pink.opacity(0.13) }
            return libraryPreview ? .clear : Color(red: 0.18, green: 0.075, blue: 0.28).opacity(0.78)
        }
        if active { return .white.opacity(0.065) }
        return libraryPreview ? .clear : .white.opacity(0.035)
    }

    private var playControl: some View {
            Button {
                if let onPlay { onPlay() }
                else { store.play(track, in: queue) }
            } label: {
                HStack(spacing: 12) {
                    Cover(track: track, origin: store.origin, pixelWidth: libraryPreview ? 224 : 160,
                          cornerRadius: coverRadius)
                        .frame(width: coverSize, height: coverSize)
                        .clipShape(RoundedRectangle(cornerRadius: coverRadius, style: .continuous))
                    VStack(alignment: .leading, spacing: quiet ? 3 : 5) {
                        NightwellMarquee(track.displayTitle).font(titleFont)
                        NightwellMarquee(track.artist).font(libraryPreview ? .subheadline : .caption).foregroundStyle(.secondary)
                        if let detail {
                            Text(detail).font(.caption2).foregroundStyle(.secondary).lineLimit(1)
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    if store.isDownloaded(track) {
                        Image(systemName: "arrow.down.circle.fill")
                            .font(.system(size: quiet ? 14 : 18, weight: .medium))
                            .foregroundStyle(.white.opacity(0.72))
                            .frame(width: 20, height: 20)
                            .accessibilityLabel("Скачан, доступен офлайн")
                    }
                }
                .frame(maxWidth: .infinity, minHeight: rowMinimumHeight, alignment: .leading)
                .padding(.leading, leadingInset)
                .padding(.vertical, verticalInset)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Воспроизвести " + track.title)
            .contextMenu {
                trackMenuContent
            }
    }

    private var actionControl: some View {
            Group {
                if playlist != nil {
                    Button { showPlaylistTrackActions = true } label: {
                        Image(systemName: "ellipsis")
                            .frame(width: 44, height: menuHeight)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                } else {
            Menu {
                trackMenuContent
            } label: {
                Image(systemName: "ellipsis")
                    .frame(width: 44, height: menuHeight)
                    .contentShape(Rectangle())
            }

                }
            }
            .padding(.trailing, queueControlSlot ? 0 : 5)
            .accessibilityLabel("Действия с треком " + track.title)
    }

    @ViewBuilder private var trackMenuContent: some View {
                QueueTrackActions(track: track)
                Menu("Этот трек", systemImage: "music.note") {
                    Button(TrackTool.sound.title, systemImage: TrackTool.sound.symbol) { trackTool = .sound }
                    Button(TrackTool.moments.title, systemImage: TrackTool.moments.symbol) { trackTool = .moments }
                    Button(TrackTool.replacement.title, systemImage: TrackTool.replacement.symbol) { trackTool = .replacement }
                }
                if togetherSession.joined {
                    Button("Добавить в совместное прослушивание", systemImage: "person.2.wave.2") {
                        Task { await togetherSession.add(trackID: track.id, store: store) }
                    }
                }
                if ArtistAttribution.isKnown(track.artist) {
                    let names = ArtistNames.split(track.artist)
                    if names.count == 1, let name = names.first {
                        Button("Открыть исполнителя", systemImage: "person.crop.circle") {
                            selectedArtist = ArtistSelection(name: name)
                        }
                    } else if names.count > 1 {
                        Menu("Исполнители") {
                            ForEach(names, id: \.self) { name in
                                Button(name) { selectedArtist = ArtistSelection(name: name) }
                            }
                        }
                    }
                }
                Button(store.likes.contains(track.id) ? "Убрать из избранного" : "В избранное", systemImage: store.likes.contains(track.id) ? "heart.fill" : "heart") { Task { await store.like(track) } }
                if store.isDownloaded(track) {
                    Button("Удалить загрузку", systemImage: "trash", role: .destructive) { Task { await store.removeDownload(track) } }
                } else if store.downloadProgress(track.id) != nil {
                    TrackDownloadMenuProgress(progress: store.downloadProgressPresentation, trackID: track.id)
                } else {
                    Button("Скачать", systemImage: "arrow.down.to.line") { Task { await store.download([track]) } }
                }
                ShareLink(item: store.origin.appendingPathComponent("track/" + track.id)) { Label("Поделиться", systemImage: "square.and.arrow.up") }
                Button(store.isRecommendationHidden(track) ? "Вернуть в рекомендации" : "Не рекомендовать", systemImage: "hand.thumbsdown") {
                    store.toggleRecommendationHidden(track)
                }
                if !track.artist.isEmpty {
                    Button(store.isArtistHidden(track) ? "Вернуть исполнителя" : "Не рекомендовать исполнителя", systemImage: "person.crop.circle.badge.xmark") {
                        store.toggleArtistHidden(track)
                    }
                }
                Menu("Добавить в плейлист") { ForEach(store.playlists) { p in Button(p.name) { Task { await store.add(track, playlist: p) } } } }
                if let playlist { Button("Убрать из плейлиста", role: .destructive) { Task { await store.add(track, playlist: playlist, remove: true) } } }
    }

    private var cardArtwork: some View {
        Color.clear
            .aspectRatio(1, contentMode: .fit)
            .overlay {
                Cover(track: track, origin: store.origin, pixelWidth: 480,
                      cornerRadius: 18)
            }
            .clipShape(RoundedRectangle(cornerRadius: 18, style: .continuous))
            .overlay {
                if status.id == track.id {
                    PlayingTrackOutline(playing: status.playing,
                                        tint: appearance.progressTint,
                                        secondaryTint: appearance == .vice ? appearance.accent : appearance.progressTint)
                        .allowsHitTesting(false)
                        .accessibilityHidden(true)
                }
            }
    }

    private var cardTitle: some View {
        VStack(alignment: .leading, spacing: 4) {
            NightwellMarquee(track.displayTitle)
                .font(.subheadline.weight(.semibold))
            HStack(spacing: 5) {
                NightwellMarquee(track.artist)
                    .font(.caption)
                    .foregroundStyle(.secondary)
                if store.isDownloaded(track) {
                    Image(systemName: "arrow.down.circle.fill")
                        .font(.system(size: 12, weight: .medium))
                        .foregroundStyle(.secondary)
                        .accessibilityLabel("Скачан, доступен офлайн")
                }
            }
            if let detail {
                Text(detail).font(.caption2).foregroundStyle(.secondary).lineLimit(1)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func startTrack() {
        if let onPlay { onPlay() }
        else { store.play(track, in: queue) }
    }

    private var cardActionControl: some View {
        Group {
            if playlist != nil {
                Button { showPlaylistTrackActions = true } label: { cardActionLabel }
                    .buttonStyle(.plain)
            } else {
                Menu { trackMenuContent } label: { cardActionLabel }
            }
        }
        .accessibilityLabel("Действия с треком " + track.title)
    }

    private var cardActionLabel: some View {
        Image(systemName: "ellipsis")
            .font(.system(size: 15, weight: .medium))
            .foregroundStyle(.secondary)
            .frame(width: 44, height: 44)
            .contentShape(Rectangle())
    }

    private var cardContent: some View {
        VStack(alignment: .leading, spacing: 4) {
            Button(action: startTrack) {
                cardArtwork
                    .contentShape(RoundedRectangle(cornerRadius: 18))
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Воспроизвести " + track.title)
            .contextMenu { trackMenuContent }

            HStack(spacing: 0) {
                Button(action: startTrack) { cardTitle }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Воспроизвести " + track.title)
                    .contextMenu { trackMenuContent }
                cardActionControl
            }
        }
        .frame(maxWidth: .infinity, alignment: .topLeading)
        .accessibilityValue(status.id == track.id ? (status.playing ? "Сейчас играет" : "На паузе") : "")
    }

    @ViewBuilder private var presentedContent: some View {
        if card { cardContent } else { rowContent }
    }

    private var rowContent: some View {
        HStack(spacing: 0) {
            playControl
            actionControl
            if queueControlSlot {
                if let symbol = queueControlSymbol, let action = queueControlAction {
                    Button(action: action) {
                        Image(systemName: symbol)
                            .font(.system(size: 17, weight: .medium))
                            .foregroundStyle(symbol == "minus.circle.fill" ? Color.red : Color.white.opacity(0.65))
                            .frame(width: 44, height: menuHeight)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(queueControlLabel)
                } else {
                    Color.clear.frame(width: 44, height: menuHeight)
                        .allowsHitTesting(false)
                        .accessibilityHidden(true)
                }
            }
        }
        .padding(.horizontal, libraryPreview ? 8 : 0)
        .background {
            if appearance == .terminal { TerminalSurface(selected:status.id == track.id) }
            else { RoundedRectangle(cornerRadius:18).fill(rowFill) }
        }
        .background { if !quiet && appearance != .terminal { Color.clear.nightwellThemeChrome(18) } }
        .clipShape(RoundedRectangle(cornerRadius: appearance == .terminal ? 3 : 18, style: .continuous))
        .overlay {
            if status.id == track.id {
                PlayingTrackOutline(playing: status.playing, tint: appearance.progressTint,
                                    secondaryTint: appearance == .vice ? appearance.accent : appearance.progressTint)
                    .allowsHitTesting(false)
                    .accessibilityHidden(true)
            }
        }
        .accessibilityValue(status.id == track.id ? (status.playing ? "Сейчас играет" : "На паузе") : "")
    }

    var body: some View {
        presentedContent
        .confirmationDialog("Выбери исполнителя", isPresented: $showArtistChoices, titleVisibility: .visible) {
            ForEach(ArtistNames.split(track.artist), id: \.self) { name in
                Button(name) { selectedArtist = ArtistSelection(name: name) }
            }
        }
        .sheet(item: $trackTool) { tool in
            TrackPersonalizationView(track: track, playlist: playlist, tool: tool).environmentObject(store).nightwellFeatureSheet()
        }
        .fullScreenCover(item: $selectedArtist) { artist in
            ArtistProfileView(name: artist.name, togetherSession: togetherSession)
                .environmentObject(store)
                .nightwellEdgeBack { selectedArtist = nil }
        }
        .sheet(isPresented: $showPlaylistTrackActions) {
            if let playlist {
                NightwellPlaylistTrackSheet(track: track, playlist: playlist) { artist in
                    selectedArtist = ArtistSelection(name: artist)
                }
                .environmentObject(store)
                .environmentObject(togetherSession)
            }
        }
    }
}

struct ArtistSelection: Identifiable {
    let name: String
    var id: String { ArtistNames.normalized(name) }
}

enum ArtistNames {
    static func normalized(_ value: String) -> String {
        value.trimmingCharacters(in: .whitespacesAndNewlines)
            .folding(options: [.caseInsensitive, .diacriticInsensitive], locale: .current)
    }

    static func split(_ raw: String) -> [String] {
        guard ArtistAttribution.isKnown(raw) else { return [] }
        var prepared = raw.replacingOccurrences(
            of: #"(?i)\s*[\(\[]\s*(?:feat\.?|ft\.?|featuring)\s+"#,
            with: ", ", options: .regularExpression)
        prepared = prepared.replacingOccurrences(
            of: #"(?i)\s+(?:feat\.?|ft\.?|featuring|&|×|x)\s+"#,
            with: ", ", options: .regularExpression)
        prepared = prepared.replacingOccurrences(of: #"[)\]]"#, with: "", options: .regularExpression)
        var seen = Set<String>()
        return Array(prepared.split(separator: ",")
            .map { String($0).trimmingCharacters(in: .whitespacesAndNewlines) }
            .filter { !$0.isEmpty && seen.insert(normalized($0)).inserted }
            .prefix(8))
    }

    static func matches(query: String, tracks: [Track]) -> [String] {
        let needle = normalized(query)
        guard needle.count >= 2 else { return [] }
        var seen = Set<String>()
        var matches: [String] = []
        for track in tracks {
            for artist in split(track.artist) where normalized(artist).contains(needle) {
                if seen.insert(normalized(artist)).inserted { matches.append(artist) }
            }
        }
        return Array(matches.sorted { $0.localizedStandardCompare($1) == .orderedAscending }.prefix(8))
    }

    static func track(_ track: Track, includes name: String) -> Bool {
        let key = normalized(name)
        return split(track.artist).contains { normalized($0) == key }
    }
}

enum ArtistImageURL {
    static func resolve(_ raw: String?, origin: URL) -> URL? {
        guard let raw = raw?.trimmingCharacters(in: .whitespacesAndNewlines), !raw.isEmpty,
              let url = URL(string: raw, relativeTo: origin)?.absoluteURL,
              url.scheme?.lowercased() == "https", url.host != nil,
              url.user == nil, url.password == nil else { return nil }
        return url
    }
}

/// Independent, on-device artist lookup. No Nightwell API or credentials are required.
actor DeviceArtistPhotoDirectory {
    static let shared = DeviceArtistPhotoDirectory()
    private let session: URLSession
    private let storageKey = "nw-device-artist-photos-v2"
    private var pending: [String: Task<URL?, Never>] = [:]
    private var retryAfter: [String: Date] = [:]

    private init() {
        let config = URLSessionConfiguration.ephemeral
        config.timeoutIntervalForRequest = 6
        config.timeoutIntervalForResource = 10
        config.httpMaximumConnectionsPerHost = 3
        config.httpShouldSetCookies = false
        config.httpCookieStorage = nil
        session = URLSession(configuration: config)
    }

    private struct ResultPage: Decodable {
        let data: [Artist]
    }

    private struct Artist: Decodable {
        let id: Int?
        let name: String
        let picture_big: String?
        let picture_xl: String?
        let picture_medium: String?
        let nb_fan: Int?
    }

    private struct TrackPage: Decodable {
        struct Item: Decodable {
            let artist: Artist?
        }
        let data: [Item]
    }

    private nonisolated static func selectArtist(_ artists: [Artist], name: String) -> Artist? {
        let matches = artists.filter { ArtistNames.normalized($0.name) == ArtistNames.normalized(name) }
        var unique: [Artist] = []
        var ids = Set<Int>()
        for candidate in matches {
            if let id = candidate.id, !ids.insert(id).inserted { continue }
            unique.append(candidate)
        }
        if unique.count == 1 { return unique.first }
        let ranked = unique.sorted { ($0.nb_fan ?? 0) > ($1.nb_fan ?? 0) }
        guard let best = ranked.first, ranked.count > 1, let fans = best.nb_fan,
              fans >= 1000, Double(fans) >= 5 * Double(max(1, ranked[1].nb_fan ?? 0)),
              ranked[1].nb_fan != nil else { return nil }
        return best
    }

    private nonisolated static func photo(_ artist: Artist) -> URL? {
        for raw in [artist.picture_xl, artist.picture_big, artist.picture_medium].compactMap({ $0 }) {
            guard let url = URL(string: raw), url.scheme == "https",
                  let host = url.host?.lowercased(),
                  (host == "dzcdn.net" || host.hasSuffix(".dzcdn.net")),
                  url.user == nil, url.password == nil else { continue }
            let parts = url.path.split(separator: "/", omittingEmptySubsequences: false)
            guard let index = parts.firstIndex(of: "artist"), parts.count > index + 1,
                  parts[index + 1].count == 32, parts[index + 1].allSatisfy({ $0.isHexDigit }),
                  parts[index + 1].contains(where: { $0 != "0" }) else { continue }
            return url
        }
        return nil
    }

    nonisolated static func matchingPhoto(in data: Data, name: String) -> URL? {
        guard let page = try? JSONDecoder().decode(ResultPage.self, from: data),
              let artist = selectArtist(page.data, name: name) else { return nil }
        return photo(artist)
    }

    private func request(_ path: String, query: [URLQueryItem] = []) async -> Data? {
        guard !Task.isCancelled,
              var components = URLComponents(string: "https://api.deezer.com" + path) else { return nil }
        if !query.isEmpty { components.queryItems = query }
        guard let url = components.url else { return nil }
        do {
            let (data, response) = try await session.data(from: url)
            guard let http = response as? HTTPURLResponse, http.statusCode == 200 else { return nil }
            return data
        } catch { return nil }
    }

    private func lookup(_ name: String) async -> URL? {
        let query = [URLQueryItem(name: "q", value: name), URLQueryItem(name: "limit", value: "40")]
        if let data = await request("/search/artist", query: query),
           let page = try? JSONDecoder().decode(ResultPage.self, from: data),
           let artist = Self.selectArtist(page.data, name: name) {
            if let picture = Self.photo(artist) { return picture }
            if let id = artist.id, let detail = await request("/artist/" + String(id)),
               let full = try? JSONDecoder().decode(Artist.self, from: detail),
               ArtistNames.normalized(full.name) == ArtistNames.normalized(name),
               let picture = Self.photo(full) { return picture }
        }
        // Some artist searches omit a performer that is present in track results.
        // Match artist metadata only; never use the track's album artwork.
        if let data = await request("/search", query: query),
           let page = try? JSONDecoder().decode(TrackPage.self, from: data) {
            let matching = page.data.compactMap(\.artist).filter {
                ArtistNames.normalized($0.name) == ArtistNames.normalized(name)
            }
            let ids = Set(matching.compactMap(\.id))
            if ids.count == 1, let id = ids.first,
               let detail = await request("/artist/" + String(id)),
               let artist = try? JSONDecoder().decode(Artist.self, from: detail),
               ArtistNames.normalized(artist.name) == ArtistNames.normalized(name) {
                return Self.photo(artist)
            }
        }
        return nil
    }

    func photoURL(for name: String) async -> URL? {
        let key = ArtistNames.normalized(name)
        guard !key.isEmpty, !Task.isCancelled else { return nil }
        let saved = UserDefaults.standard.dictionary(forKey: storageKey) as? [String: String] ?? [:]
        if let raw = saved[key], let url = URL(string: raw) { return url }
        if let deadline = retryAfter[key], deadline > Date() { return nil }
        if let task = pending[key] { return await task.value }
        let task = Task<URL?, Never> {
            await self.lookup(name)
        }
        pending[key] = task
        let result = await task.value
        pending[key] = nil
        if let result {
            var cache = UserDefaults.standard.dictionary(forKey: storageKey) as? [String: String] ?? [:]
            if cache.count >= 512, let first = cache.keys.first { cache.removeValue(forKey: first) }
            cache[key] = result.absoluteString
            UserDefaults.standard.set(cache, forKey: storageKey)
        } else {
            if retryAfter.count >= 512 { retryAfter.removeAll() }
            retryAfter[key] = Date().addingTimeInterval(25)
        }
        return result
    }

    func forgetPhoto(for name: String, url: URL) {
        let key = ArtistNames.normalized(name)
        var cache = UserDefaults.standard.dictionary(forKey: storageKey) as? [String: String] ?? [:]
        if cache[key] == url.absoluteString {
            cache.removeValue(forKey: key)
            UserDefaults.standard.set(cache, forKey: storageKey)
            retryAfter[key] = Date().addingTimeInterval(15)
        }
    }
}

enum ArtistPhotoLoader {
    static func image(name: String, raw: String?, origin: URL, api: MusicAPI, maxPixel: Int) async -> UIImage? {
        var candidate = raw
        // Query the artist-level override even for locally generated artist cards.
        // On an old or unreachable server the existing metadata remains usable.
        if let reply = try? await api.artistAvatar(name) {
            candidate = reply.image_url
        }
        guard !Task.isCancelled else { return nil }
        if let known = ArtistImageURL.resolve(candidate, origin: origin) {
            if known.host?.lowercased() == origin.host?.lowercased(), known.port == origin.port {
                // Use the active authenticated API session, not a separate cover
                // downloader with possibly stale device credentials.
                if let data = try? await api.artistPortraitData(known) {
                    let image = await Task.detached(priority: .utility) { () -> UIImage? in
                        guard let source = CGImageSourceCreateWithData(data as CFData, nil),
                              let thumbnail = CGImageSourceCreateThumbnailAtIndex(source, 0, [
                                kCGImageSourceCreateThumbnailFromImageAlways: true,
                                kCGImageSourceCreateThumbnailWithTransform: true,
                                kCGImageSourceThumbnailMaxPixelSize: min(1200,max(96,maxPixel)),
                                kCGImageSourceShouldCacheImmediately: true
                              ] as CFDictionary) else { return nil }
                        return UIImage(cgImage: thumbnail)
                    }.value
                    if let image, !Task.isCancelled { return image }
                }
            } else if let image = await CoverImagePipeline.shared.image(for: known, maxPixel: maxPixel) {
                return image
            }
        }
        guard !Task.isCancelled else { return nil }
        if let direct = await DeviceArtistPhotoDirectory.shared.photoURL(for: name) {
            if let image = await CoverImagePipeline.shared.image(for: direct, maxPixel: maxPixel) { return image }
            if !Task.isCancelled { await DeviceArtistPhotoDirectory.shared.forgetPhoto(for: name, url: direct) }
        }
        return nil
    }
}

struct ArtistPortrait: View {
    @EnvironmentObject private var store: MusicStore
    let name: String
    let imageURL: String?
    var size: CGFloat = 94
    var square: Bool = false
    @State private var portrait: UIImage?

    var body: some View {
        ZStack {
            Color.white.opacity(0.08)
            if let portrait {
                Image(uiImage: portrait).resizable().scaledToFill()
                    .frame(width: size, height: size)
            } else {
                Text(String(name.prefix(1)).uppercased())
                    .font(.system(size: size * 0.38, weight: .semibold))
                    .foregroundStyle(.white.opacity(0.65))
            }
        }
        .frame(width: size, height: size)
        .clipShape(RoundedRectangle(cornerRadius: square ? 18 : size / 2))
        .task(id: name + "|" + (imageURL ?? "") + "|" + String(Int(size))) {
            portrait = nil
            let picture = await ArtistPhotoLoader.image(name: name, raw: imageURL,
                                                        origin: store.origin, api: store.api, maxPixel: Int(size * 3))
            if !Task.isCancelled { portrait = picture }
        }
    }
}

struct ArtistProfileView: View {
    @Environment(\.nightwellAppearance) private var appearance
    @EnvironmentObject private var store: MusicStore
    @Environment(\.dismiss) private var dismiss
    @Environment(\.dynamicTypeSize) private var dynamicTypeSize
    let name: String
    private let togetherSession: NightwellTogetherSession
    @State private var tracks: [Track] = []
    @State private var loading = true
    @State private var message = ""
    @State private var profileImageURL: String?
    @State private var bannerURL: String?
    @State private var portrait: UIImage?
    @State private var banner: UIImage?
    @State private var totalTracks: Int?
    @State private var followers: Int?
    @State private var menuPresented = false
    @State private var playerPresented = false
    @State private var reportPresented = false
    @State private var reportReason = ""
    @StateObject private var artworkPalette = NightwellArtworkPalette()
    @State private var reloadRevision = 0

    init(name: String, togetherSession: NightwellTogetherSession) {
        self.name = name
        self.togetherSession = togetherSession
    }

    #if DEBUG
    private var usesPreviewTracks = false

    init(name: String, togetherSession: NightwellTogetherSession, previewTracks: [Track]) {
        self.name = name
        self.togetherSession = togetherSession
        self.usesPreviewTracks = true
        _tracks = State(initialValue: previewTracks)
        _loading = State(initialValue: false)
    }
    #endif

    var body: some View {
        NavigationStack {
            GeometryReader { geometry in
                let topExtent = geometry.safeAreaInsets.top + 44
                ScrollView {
                LazyVStack(alignment: .leading, spacing: 16) {
                    hero(topExtent: topExtent)
                    VStack(alignment: .leading, spacing: 12) {
                        if loading {
                            HStack(spacing: 10) {
                                ProgressView().tint(.white)
                                Text(tracks.isEmpty ? "Ищем треки…" : "Обновляем каталог…")
                                    .font(.footnote).foregroundStyle(.secondary)
                            }
                        }
                        if !message.isEmpty {
                            Text(message).font(.footnote).foregroundStyle(.secondary)
                            Button("Повторить загрузку") { reloadRevision += 1 }
                                .disabled(loading).font(.subheadline.weight(.semibold))
                        }
                        if !tracks.isEmpty {
                            CollectionTrackSearch(tracks: tracks, quiet: true, heading: "Все треки")
                        } else if !loading && message.isEmpty {
                            ContentUnavailableView("Треки не найдены", systemImage: "music.note",
                                description: Text("Попробуй открыть исполнителя позже."))
                                .padding(.vertical, 24)
                        }
                    }
                    .padding(.horizontal, 20)
                    .padding(.bottom, 20)
                }
            }
            .scrollDismissesKeyboard(.interactively)
            .safeAreaInset(edge: .bottom, spacing: 0) {
                MiniPlayer(clock: store.clock, open: { playerPresented = true })
                    .frame(height: 64)
                    .padding(.horizontal, 16)
                    .padding(.vertical, 4)
                    .background(.black.opacity(0.65))
            }
            .background {
                NightwellThemedBackground {
                    LinearGradient(colors: [Color(white: 0.045), .black],
                                   startPoint: .top, endPoint: .bottom)
                }.ignoresSafeArea()
            }
                .ignoresSafeArea(edges: .top)
            }
            .toolbar(.hidden, for: .navigationBar)
            // The navigation controls float over one continuous sharp photograph.
            .overlay(alignment: .top) {
                HStack {
                    Button { dismiss() } label: {
                        Image(systemName: "chevron.left").font(.system(size: 19, weight: .semibold))
                            .frame(width: 44, height: 44).contentShape(Rectangle())
                    }.accessibilityLabel("Назад")
                    Spacer()
                    Button { menuPresented = true } label: {
                        Image(systemName: "ellipsis").font(.system(size: 22, weight: .semibold))
                            .frame(width: 44, height: 44).contentShape(Rectangle())
                    }.accessibilityLabel("Действия с исполнителем")
                }
                .buttonStyle(.plain)
                .foregroundStyle(.white)
                .shadow(color: .black.opacity(0.55), radius: 3, x: 0, y: 1)
                .padding(.horizontal, 12)
                .background {
                    LinearGradient(stops: [
                        .init(color: .black.opacity(0.42), location: 0),
                        .init(color: .black.opacity(0.22), location: 0.40),
                        .init(color: .clear, location: 1)
                    ], startPoint: .top, endPoint: .bottom)
                    .ignoresSafeArea(edges: .top)
                    .allowsHitTesting(false)
                }
            }
        }
        .environmentObject(togetherSession)
        .environment(\.nightwellBottomContentInset, 0)
        .preferredColorScheme(.dark)
        .tint(appearance.accent)
        .sheet(isPresented: $menuPresented) {
            artistMenu
                .presentationDetents([.medium, .large])
                .presentationDragIndicator(.visible)
                .nightwellFeatureSheet()
        }
        .sheet(isPresented: $reportPresented) {
            VStack(alignment: .leading, spacing: 16) {
                Text("Пожаловаться").font(.title2.bold())
                Text("Исполнитель: " + name).font(.subheadline).foregroundStyle(.secondary)
                TextField("Что нужно исправить?", text: $reportReason, axis: .vertical)
                    .lineLimit(3...6).padding(12).nightwellFeatureCard(18)
                Text("Подготовь сообщение и отправь его в поддержку через доступный канал.")
                    .font(.footnote).foregroundStyle(.secondary)
                ShareLink(item: "Nightwell Music\nИсполнитель: " + name + "\n" + reportReason) {
                    Label("Поделиться сообщением", systemImage: "square.and.arrow.up")
                        .frame(maxWidth: .infinity, minHeight: 44)
                }.disabled(reportReason.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                Button("Закрыть") { reportPresented = false }.frame(minHeight: 44)
                Spacer(minLength: 0)
            }.padding(20).nightwellFeatureSheet()
        }
        .fullScreenCover(isPresented: $playerPresented) {
            FullPlayer(clock: store.clock)
                .environmentObject(store)
                .environmentObject(togetherSession)
                .environmentObject(artworkPalette)
        }
        .task(id: "\(name)|\(reloadRevision)") {
            #if DEBUG
            if usesPreviewTracks { return }
            #endif
            await load()
        }
        .task(id: name + "|" + (profileImageURL ?? "") + "|" + String(reloadRevision)) {
            #if DEBUG
            if usesPreviewTracks { return }
            #endif
            let image = await ArtistPhotoLoader.image(name: name, raw: profileImageURL,
                                                      origin: store.origin, api: store.api, maxPixel: 1200)
            if !Task.isCancelled { portrait = image }
        }
        .task(id: bannerURL ?? "") {
            banner = nil
            guard let url = ArtistImageURL.resolve(bannerURL, origin: store.origin) else { return }
            let image = await CoverImagePipeline.shared.image(for: url, maxPixel: 1400, retryFailure: true)
            if !Task.isCancelled { banner = image }
        }
    }

    private var artistPhotoHeight: CGFloat { dynamicTypeSize.isAccessibilitySize ? 440 : 365 }

    @ViewBuilder private func hero(topExtent: CGFloat) -> some View {
        if let image = banner ?? portrait {
            ZStack(alignment: .bottomLeading) {
                GeometryReader { proxy in
                    Image(uiImage: image).resizable().scaledToFill()
                        .frame(width: proxy.size.width, height: proxy.size.height).clipped()
                        .overlay {
                            LinearGradient(stops: [.init(color: .black.opacity(0.03), location: 0),
                                                   .init(color: .black.opacity(0.12), location: 0.32),
                                                   .init(color: .black.opacity(0.80), location: 0.76),
                                                   .init(color: .black, location: 1)],
                                           startPoint: .top, endPoint: .bottom)
                        }
                }
                artistHeaderContent
            }
            .frame(minHeight: artistPhotoHeight + topExtent)
            .clipped()
        } else {
            // Missing or failed artwork is not a portrait. Use the existing
            // screen background and reserve no space for an unloaded image.
            artistHeaderContent
                .padding(.top, topExtent + 16)
        }
    }

    private var artistHeaderContent: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text(name).font(.system(.largeTitle, design: .default).weight(.bold))
                .fixedSize(horizontal: false, vertical: true)
                .accessibilityAddTraits(.isHeader)
                .accessibilityLabel("Исполнитель " + name)
            if let followers {
                Text(followers.formatted() + " подписчиков")
                    .font(.subheadline).foregroundStyle(.white.opacity(0.7))
            } else if totalTracks != nil || !tracks.isEmpty {
                Text(trackCountText)
                    .font(.subheadline).foregroundStyle(.white.opacity(0.7))
            }
            playbackActions
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, 20)
        .padding(.bottom, 16)
    }

    private var isSaved: Bool { store.savedArtistNames.contains { ArtistNames.normalized($0) == ArtistNames.normalized(name) } }
    private var playbackActions: some View {
        HStack(spacing: 12) {
            Button { store.toggleSavedArtist(name) } label: {
                CollectionActionIcon(symbol: isSaved ? "heart.fill" : "heart")
            }.accessibilityLabel(isSaved ? "Убрать из коллекции" : "Добавить в коллекцию")
            Button { playAll(shuffled: true) } label: {
                CollectionActionIcon(symbol: "shuffle")
            }.disabled(tracks.isEmpty).accessibilityLabel("Перемешать")
            Spacer(minLength: 0)
            Button { playAll(shuffled: false) } label: {
                CollectionPlayIcon(fill: appearance.primaryFill)
            }.disabled(tracks.isEmpty).accessibilityLabel("Слушать всё")
        }.buttonStyle(.plain)
    }

    private var artistMenu: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 12) {
                HStack(spacing: 12) {
                    ArtistPortrait(name: name, imageURL: profileImageURL, size: 60)
                    Text(name).font(.title3.bold()).fixedSize(horizontal: false, vertical: true)
                    Spacer()
                }.padding(.bottom, 4)
                Button {
                    menuPresented = false
                    Task { await store.rhythm(around: tracks) }
                } label: {
                    VStack(spacing: 5) {
                        Text("Подборка по исполнителю").font(.caption).foregroundStyle(.secondary)
                        Label(name, systemImage: "waveform").font(.headline)
                    }.frame(maxWidth: .infinity, minHeight: 62)
                        .nightwellFeatureCard(20, selected: true)
                }.disabled(tracks.isEmpty)
                VStack(spacing: 0) {
                    Button { store.toggleSavedArtist(name); menuPresented = false } label: {
                        actionRow(isSaved ? "Убрать из коллекции" : "Добавить в коллекцию",
                                  isSaved ? "heart.fill" : "heart")
                    }
                    ShareLink(item: name + " · Nightwell Music\n" + store.origin.absoluteString) {
                        actionRow("Поделиться", "square.and.arrow.up")
                    }
                    Button { store.toggleArtistHidden(name: name); menuPresented = false } label: {
                        actionRow(store.isArtistHidden(name: name) ? "Вернуть в рекомендации" : "Не нравится",
                                  "hand.thumbsdown")
                    }
                    Button {
                        menuPresented = false
                        Task { @MainActor in
                            try? await Task.sleep(nanoseconds: 350_000_000)
                            reportReason = ""; reportPresented = true
                        }
                    } label: {
                        actionRow("Пожаловаться", "flag")
                    }
                }.nightwellFeatureCard(20)
            }.buttonStyle(.plain).padding(20)
        }
    }

    private func actionRow(_ title: String, _ symbol: String) -> some View {
        HStack(spacing: 14) {
            Image(systemName: symbol).font(.system(size: 22)).frame(width: 30)
            Text(title).font(.body)
            Spacer()
        }.padding(.horizontal, 16).frame(minHeight: 54).contentShape(Rectangle())
    }

    private var trackCountText: String {
        let count = max(tracks.count, totalTracks ?? 0)
        let ending = count % 100
        let word = (11...14).contains(ending) ? "треков"
            : count % 10 == 1 ? "трек" : (2...4).contains(count % 10) ? "трека" : "треков"
        return "\(count) \(word)"
    }

    private func playAll(shuffled: Bool) {
        let queue = shuffled ? tracks.shuffled() : tracks
        guard let first = queue.first else { return }
        store.play(first, in: queue, wave: false)
    }

    @MainActor private func load() async {
        loading = true
        message = ""
        let known = (store.artistResults + store.searchArtistSuggestions).first {
            ArtistNames.normalized($0.name) == ArtistNames.normalized(name) && $0.image_url != nil
        }
        profileImageURL = known?.image_url ?? profileImageURL
        bannerURL = known?.banner_url ?? bannerURL
        followers = known?.followers_count ?? followers
        var combined = (tracks + store.catalog + store.results + store.favoriteTrackDetails + store.offline).filter { ArtistNames.track($0, includes: name) }
        tracks = unique(combined)
        let encoded = name.addingPercentEncoding(
            withAllowedCharacters: .urlQueryAllowed.subtracting(CharacterSet(charactersIn: "&+=?#"))) ?? ""

        if store.account != nil {
            do {
                let profile: ArtistDirectoryProfile = try await store.api.request(
                    "/api/artists/profile?name=" + encoded, timeout: 12)
                guard !Task.isCancelled else { return }
                let confirmed = profile.tracks.filter { ArtistNames.track($0, includes: name) }
                if ArtistNames.normalized(profile.artist.name) == ArtistNames.normalized(name) {
                    profileImageURL = profile.artist.image_url
                    bannerURL = profile.artist.banner_url ?? bannerURL
                    followers = profile.artist.followers_count ?? followers
                    totalTracks = profile.total
                }
                if !confirmed.isEmpty {
                    combined += confirmed
                    tracks = unique(combined)
                    loading = false
                    return
                }
                // An older server may have indexed the uploader instead of performer.
                // Do not trust its avatar/artist count; continue with title-aware search.
            } catch {
                // Older servers keep the legacy search working.
            }
        }

        for _ in 0..<4 {
            if Task.isCancelled { return }
            do {
                let response: TrackResult = try await store.api.request("/api/tracks?q=" + encoded, timeout: 12)
                guard !Task.isCancelled else { return }
                combined += response.tracks.filter { ArtistNames.track($0, includes: name) }
                tracks = unique(combined)
                if response.search_pending != true { break }
                let delay = max(1.0, min(3.0, response.search_retry_after ?? 1.5))
                try await Task.sleep(nanoseconds: UInt64(delay * 1_000_000_000))
            } catch is CancellationError { return }
              catch {
                message = tracks.isEmpty ? "Не удалось загрузить каталог: " + error.localizedDescription
                    : "Не удалось обновить каталог. Загруженные треки доступны."
                break
            }
        }
        loading = false
    }

    private func unique(_ items: [Track]) -> [Track] {
        var seen = Set<String>()
        return items.filter { seen.insert($0.id).inserted }
    }
}

/// A single, unmodified artwork layer with one rounded mask.
/// The former blurred second layer was visible outside the radius and
/// produced coloured triangular corner wedges on top of the player backdrop.
struct CoverArtworkSurface: View {
    let image: UIImage
    let cornerRadius: CGFloat

    var body: some View {
        GeometryReader { geometry in
            Image(uiImage: image)
                .resizable()
                .interpolation(.high)
                .scaledToFill()
                .frame(width: geometry.size.width, height: geometry.size.height)
                .clipped()
                .clipShape(RoundedRectangle(cornerRadius: max(0, cornerRadius),
                                            style: .continuous))
        }
    }
}

struct Cover: View {
    let track: Track?
    let origin: URL
    var pixelWidth = 160
    var cornerRadius: CGFloat = 0
    @State private var artwork: UIImage?
    @State private var loadedArtworkKey = ""

    private var coverURL: URL? {
        track.flatMap { CoverImagePipeline.coverURL(for: $0, origin: origin) }
    }
    private var artworkKey: String {
        [track?.id ?? "", track?._offline_account ?? "",
         track?._offline == true ? "offline" : "online",
         coverURL?.absoluteString ?? String(track?.cover_url?.hashValue ?? 0), String(pixelWidth)].joined(separator: "|")
    }

    var body: some View {
        GeometryReader { box in
            ZStack {
                if let artwork, loadedArtworkKey == artworkKey {
                    CoverArtworkSurface(image: artwork, cornerRadius: cornerRadius)
                        .frame(width: box.size.width, height: box.size.height)
                } else {
                    ZStack {
                        Color.white.opacity(0.08)
                        Image(systemName: "music.note")
                            .font(.title)
                            .foregroundStyle(.white.opacity(0.7))
                    }
                    .clipShape(RoundedRectangle(cornerRadius: cornerRadius,
                                                style: .continuous))
                }
            }
            .frame(width: box.size.width, height: box.size.height)
            .clipped()
        }
        .task(id: artworkKey) {
            let requested = artworkKey
            if loadedArtworkKey != requested { artwork = nil; loadedArtworkKey = "" }
            var image: UIImage?
            if let track, track._offline == true {
                let owner = track._offline_account ?? "device"
                image = await Task.detached(priority: .utility) {
                    OfflineStore.cover(origin: origin, account: owner, id: track.id)
                }.value
            }
            if image == nil, let coverURL {
                image = await CoverImagePipeline.shared.image(for: coverURL,
                                                              maxPixel: pixelWidth)
            }
            if image == nil, let track, let raw = track.cover_url,
               raw.hasPrefix("data:image/"), let comma = raw.firstIndex(of: ","),
               raw.utf8.count <= 3 * 1024 * 1024 {
                image = await Task.detached(priority: .utility) {
                    Data(base64Encoded: String(raw[raw.index(after: comma)...])).flatMap { UIImage(data: $0) }
                }.value
            }
            if image == nil, let track, !track.id.hasPrefix("local_"),
               let fallback = URL(string: "/api/covers/" + track.id, relativeTo: origin)?.absoluteURL,
               fallback != coverURL {
                image = await CoverImagePipeline.shared.image(for: fallback, maxPixel: pixelWidth)
            }
            // A transient failure must not leave a visible row permanently blank.
            if image == nil, let track, !Task.isCancelled {
                try? await Task.sleep(nanoseconds: 2_000_000_000)
                guard !Task.isCancelled else { return }
                if let coverURL {
                    image = await CoverImagePipeline.shared.image(for: coverURL, maxPixel: pixelWidth, retryFailure: true)
                }
                if image == nil, !track.id.hasPrefix("local_"),
                   let fallback = URL(string: "/api/covers/" + track.id, relativeTo: origin)?.absoluteURL,
                   fallback != coverURL {
                    image = await CoverImagePipeline.shared.image(for: fallback, maxPixel: pixelWidth, retryFailure: true)
                }
            }
            guard !Task.isCancelled else { return }
            // Display the original decoded artwork. The previous corner-repair
            // algorithm modified faces and other deliberately dark regions.
            // Rounded geometry is handled only by CoverArtworkSurface.
            artwork = image
            loadedArtworkKey = image == nil ? "" : requested
            if let image, let track {
                NativePlayer.shared.acceptDisplayedArtwork(image, trackID: track.id, origin: origin,
                                                          cover: track.cover_url)
            }
        }
    }
}
// Animate on Core Animation's render server, not on the SwiftUI row.
// The light moves a fixed distance along the perimeter (including corners).
private struct PlayingTrackOutline: UIViewRepresentable {
    let playing: Bool
    let tint: Color
    let secondaryTint: Color
    @Environment(\.scenePhase) private var scene
    @Environment(\.accessibilityReduceMotion) private var reduced

    func makeUIView(context: Context) -> TrackLightView {
        let view = TrackLightView()
        view.configure(playing: playing, animate: playing && !reduced && scene == .active,
                       primary: UIColor(tint), secondary: UIColor(secondaryTint))
        return view
    }

    func updateUIView(_ view: TrackLightView, context: Context) {
        view.configure(playing: playing, animate: playing && !reduced && scene == .active,
                       primary: UIColor(tint), secondary: UIColor(secondaryTint))
    }

    static func dismantleUIView(_ view: TrackLightView, coordinator: ()) {
        view.stopMotion()
    }

    final class TrackLightView: UIView {
        private let base = CAShapeLayer()
        private let lightSurface = CALayer()
        private let outlineMask = CALayer()
        private let maskStrokes = (0..<3).map { _ in CAShapeLayer() }
        private let lights = (0..<2).map { _ in CALayer() }
        private let motionKey = "nightwell.track.perimeter"
        private var playing = false
        private var animate = false
        private var primary = UIColor.white
        private var secondary = UIColor.white
        private var laidOutSize = CGSize.zero
        private var dirty = true
        private var textureColors: [UIColor] = []

        override init(frame: CGRect) {
            super.init(frame: frame)
            backgroundColor = .clear
            isOpaque = false
            isUserInteractionEnabled = false
            isAccessibilityElement = false
            base.fillColor = nil
            layer.addSublayer(base)
            // The moving lights have continuous alpha. A fixed rounded
            // outline mask clips them to the row, including its corners.
            layer.addSublayer(lightSurface)
            lightSurface.mask = outlineMask
            for stroke in maskStrokes {
                stroke.fillColor = nil
                outlineMask.addSublayer(stroke)
            }
            for light in lights {
                light.contentsGravity = .resize
                light.contentsScale = 2
                lightSurface.addSublayer(light)
            }
        }
        required init?(coder: NSCoder) { nil }

        func configure(playing: Bool, animate: Bool, primary: UIColor, secondary: UIColor) {
            guard self.playing != playing || self.animate != animate ||
                    !self.primary.isEqual(primary) || !self.secondary.isEqual(secondary) else { return }
            self.playing = playing
            self.animate = animate
            self.primary = primary
            self.secondary = secondary
            dirty = true
            setNeedsLayout()
        }

        override func didMoveToWindow() {
            super.didMoveToWindow()
            if window == nil { stopMotion() }
            else { dirty = true; setNeedsLayout() }
        }

        override func layoutSubviews() {
            super.layoutSubviews()
            guard dirty || laidOutSize != bounds.size else { return }
            dirty = false
            laidOutSize = bounds.size
            rebuild()
        }

        func stopMotion() {
            for light in lights { light.removeAnimation(forKey: motionKey) }
            dirty = true
        }

        // Render a smoothly fading elliptical texture only when the theme
        // changes. No stack of abruptly ending colored dash segments and
        // no per-frame bitmap generation, blur or SwiftUI state updates.
        private func texture(_ tint: UIColor) -> CGImage? {
            let size = CGSize(width: 160, height: 80)
            let format = UIGraphicsImageRendererFormat()
            format.scale = 2
            format.opaque = false
            return UIGraphicsImageRenderer(size: size, format: format).image { renderer in
                let context = renderer.cgContext
                let color = tint.resolvedColor(with: traitCollection)
                let stops: [CGFloat] = [0, 0.14, 0.28, 0.43, 0.58, 0.73, 0.88, 1]
                let alpha: [CGFloat] = [1, 0.97, 0.87, 0.65, 0.39, 0.16, 0.035, 0]
                let colors = alpha.map { color.withAlphaComponent($0).cgColor } as CFArray
                guard let gradient = CGGradient(colorsSpace: CGColorSpaceCreateDeviceRGB(),
                                                colors: colors, locations: stops) else { return }
                context.translateBy(x: size.width / 2, y: size.height / 2)
                context.scaleBy(x: size.width / 2, y: size.height / 2)
                context.drawRadialGradient(gradient, startCenter: .zero, startRadius: 0,
                                           endCenter: .zero, endRadius: 1, options: [])
            }.cgImage
        }

        private func rebuild() {
            stopMotion()
            dirty = false
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            defer { CATransaction.commit() }

            let frame = CGRect(origin: .zero, size: bounds.size)
            let rect = frame.insetBy(dx: 3, dy: 3)
            guard rect.width > 2, rect.height > 2 else {
                base.path = nil
                lightSurface.isHidden = true
                return
            }
            let radius = min(15, min(rect.width, rect.height) / 2)
            let path = UIBezierPath(roundedRect: rect, cornerRadius: radius).cgPath
            let perimeter = 2 * (rect.width + rect.height - 4 * radius) + 2 * CGFloat.pi * radius
            base.frame = frame
            base.path = path
            base.strokeColor = primary.withAlphaComponent(playing ? 0.07 : 0.19).cgColor
            base.lineWidth = 0.75
            lightSurface.frame = frame
            outlineMask.frame = frame
            lightSurface.isHidden = !playing

            // Soft transverse halo, with a constant fine outline. Longitudinal
            // color/brightness is entirely the continuous moving texture.
            let widths: [CGFloat] = [5, 3, 1.45]
            let alpha: [CGFloat] = [0.10, 0.24, 1]
            for (index, stroke) in maskStrokes.enumerated() {
                stroke.frame = frame
                stroke.path = path
                stroke.strokeColor = UIColor.white.withAlphaComponent(alpha[index]).cgColor
                stroke.lineWidth = widths[index]
            }

            let colors = [primary, secondary]
            if textureColors != colors {
                for (index, light) in lights.enumerated() {
                    light.contents = texture(colors[index])
                }
                textureColors = colors
            }
            guard playing else { return }
            let length = min(220, max(90, perimeter * 0.26))
            let duration: CFTimeInterval = 4.2
            let now = CACurrentMediaTime()
            for (index, light) in lights.enumerated() {
                light.bounds = CGRect(x: 0, y: 0, width: length, height: 72)
                light.position = CGPoint(x: rect.midX, y: index == 0 ? rect.minY : rect.maxY)
                guard animate, window != nil else { continue }
                // Follow the exact rounded perimeter at constant speed,
                // with two lights half a revolution apart. Core Animation
                // interpolates motion without visible steps or hard cuts.
                let motion = CAKeyframeAnimation(keyPath: "position")
                motion.path = path
                motion.calculationMode = .paced
                motion.rotationMode = .rotateAuto
                motion.duration = duration
                motion.repeatCount = .infinity
                motion.beginTime = light.convertTime(now, from: nil) - Double(index) * duration / 2
                light.add(motion, forKey: motionKey)
            }
        }
    }
}

private struct TrackDownloadMenuProgress: View {
    @EnvironmentObject private var store: MusicStore
    @ObservedObject var progress: DownloadProgressPresentation
    let trackID: String
    var body: some View {
        let raw = store.downloadProgress(trackID) ?? 0
        let safe = raw.isFinite ? min(1,max(0,raw)) : 0
        Text("Скачивание \(Int(safe * 100))%")
    }
}

// A thin, determinate download ring around the playlist artwork. Keep
// the symbol visible and avoid decoding cached playlists on each byte update.
private struct PlaylistDownloadRing: View {
    @EnvironmentObject private var store: MusicStore
    let playlistID: String
    @State private var trackIDs: [String] = []

    var body: some View {
        PlaylistDownloadRingContent(progress: store.downloadProgressPresentation, trackIDs: trackIDs)
        .allowsHitTesting(false)
        // Refresh cache only when jobs start or finish, not on every progress tick.
        .task(id: store.pendingDownloadKeys) {
            guard !store.pendingDownloadKeys.isEmpty else { trackIDs = []; return }
            let cached = await store.loadCachedPlaylistTracks(playlistID)
            guard !Task.isCancelled else { return }
            trackIDs = (cached ?? []).map(\.id)
        }
    }
}

private struct PlaylistDownloadRingContent: View {
    @EnvironmentObject private var store: MusicStore
    @ObservedObject var progress: DownloadProgressPresentation
    let trackIDs: [String]
    var body: some View {
        if let fraction = store.playlistDownloadProgress(trackIDs: trackIDs) {
            ZStack {
                Circle().stroke(.white.opacity(0.20), lineWidth: 2)
                Circle().trim(from: 0, to: fraction)
                    .stroke(.white, style: StrokeStyle(lineWidth: 2.5, lineCap: .round))
                    .rotationEffect(.degrees(-90))
            }
            .padding(3)
            .animation(.easeOut(duration: 0.2), value: fraction)
        }
    }
}

private struct PlaylistDownloadProgressView: View {
    @Environment(\.nightwellAppearance) private var appearance
    @EnvironmentObject private var store: MusicStore
    @ObservedObject var progress: DownloadProgressPresentation
    let tracks: [Track]
    var body: some View {
        if let progress = store.playlistDownloadProgress(tracks), progress.isFinite {
            let fraction = min(1.0, max(0.0, progress))
            VStack(alignment: .leading, spacing: 7) {
                HStack {
                    Text("Скачивание плейлиста").font(.system(size: 12, weight: .medium))
                    Spacer()
                    Text("\(Int(fraction * 100))%").monospacedDigit()
                }.foregroundStyle(.white.opacity(0.65))
                ProgressView(value: fraction).tint(appearance.progressTint)
            }.padding(.horizontal, 4)
        }
    }
}

struct PlaylistScreen: View {
    @Environment(\.nightwellAppearance) private var appearance
    @EnvironmentObject private var store: MusicStore
    let close: () -> Void
    let playlist: Playlist
    // Daily collections already contain their tracks in the daily feed.
    // Opening them should use that snapshot instead of requesting a regular
    // playlist URL, which does not exist until the collection is saved.
    let previewTracks: [Track]?
    let embedded: Bool
    let bottomInset: CGFloat
    @Binding var collapsed: Bool
    @State private var shareURL: String?
    @State private var sharing = false
    @State private var tracks: [Track] = []
    @State private var isLoading = true
    @State private var loadFailed = false
    @State private var renamePresented = false
    @State private var deletePresented = false
    @State private var newName = ""
    private var ownsPlaylist: Bool {
        previewTracks == nil && store.playlists.contains(where: { $0.id == playlist.id })
    }

    init(close: @escaping () -> Void, playlist: Playlist, previewTracks: [Track]? = nil,
         embedded: Bool = false, bottomInset: CGFloat = 0, collapsed: Binding<Bool> = .constant(false)) {
        self.close = close
        self.playlist = playlist
        self.previewTracks = previewTracks
        self.embedded = embedded
        self.bottomInset = bottomInset
        self._collapsed = collapsed
        self._tracks = State(initialValue: previewTracks ?? [])
    }

    private var allDownloaded: Bool {
        !tracks.isEmpty && tracks.allSatisfy { store.isDownloaded($0) }
    }

    private var trackCountLabel: String {
        let count = tracks.count
        let word: String
        if (11...14).contains(count % 100) { word = "треков" }
        else if count % 10 == 1 { word = "трек" }
        else if (2...4).contains(count % 10) { word = "трека" }
        else { word = "треков" }
        return "\(count) \(word)"
    }

    var body: some View {
        VStack(spacing: 0) {
            if !embedded {
            HStack(spacing: 10) {
                Text("ПЛЕЙЛИСТ")
                    .font(.system(size: 11, weight: .bold, design: .rounded))
                    .tracking(2)
                    .foregroundStyle(appearance == .vice
                                     ? NightwellAppearance.cyan.opacity(0.88)
                                     : .white.opacity(0.55))
                Spacer()
                Button { Task { await toggleDownloads() } } label: {
                    Image(systemName: allDownloaded ? "checkmark.circle.fill" : "arrow.down.to.line")
                        .font(.system(size: 17, weight: .medium))
                        .frame(width: 42, height: 42)
                        .background(appearance == .vice
                                    ? NightwellAppearance.pink.opacity(0.24)
                                    : Color.white.opacity(0.10), in: Circle())
                }
                .buttonStyle(.plain)
                .disabled(tracks.isEmpty)
                .accessibilityLabel(allDownloaded ? "Удалить загрузки плейлиста" : "Скачать плейлист")
                Button(action: close) {
                    Image(systemName: "xmark")
                        .font(.system(size: 15, weight: .semibold))
                        .frame(width: 42, height: 42)
                        .background(appearance == .vice
                                    ? NightwellAppearance.pink.opacity(0.24)
                                    : Color.white.opacity(0.10), in: Circle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Закрыть плейлист")
            }
            .padding(.horizontal, 21)
            .padding(.top, 14)
            .padding(.bottom, 13)

            Rectangle()
                .fill(.white.opacity(0.08))
                .frame(height: 1)
            }

            ScrollView(showsIndicators: false) {
                VStack(alignment: .leading, spacing: 12) {
                    if embedded {
                        GeometryReader { geometry in
                            Color.clear.preference(key: CollectionScrollOffsetKey.self,
                                value: geometry.frame(in: .named("nightwell-library-scroll")).minY)
                        }.frame(height: 0).accessibilityHidden(true)
                    }
                    HStack(alignment: .center, spacing: 16) {
                        playlistArtwork
                            .scaleEffect(96.0 / 116.0)
                            .frame(width: 96, height: 96)
                        VStack(alignment: .leading, spacing: 5) {
                            Text(playlist.name)
                                .font(.system(size: 25, weight: .bold))
                                .accessibilityAddTraits(.isHeader)
                                .lineLimit(3)
                                .fixedSize(horizontal: false, vertical: true)
                            Text(trackCountLabel)
                                .font(.system(size: 14, weight: .regular))
                                .foregroundStyle(.white.opacity(0.60))
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                    }
                    .padding(.top, embedded ? 14 : 8)

                    HStack(spacing: 10) {
                        Button {
                            if let first = tracks.first { store.play(first, in: tracks) }
                        } label: { CollectionPlayIcon(fill: appearance.primaryFill) }
                            .disabled(tracks.isEmpty).accessibilityLabel("Слушать")
                        Button {
                            let queue = tracks.shuffled()
                            if let first = queue.first { store.play(first, in: queue) }
                        } label: { CollectionActionIcon(symbol: "shuffle") }
                            .disabled(tracks.isEmpty).accessibilityLabel("Перемешать")
                        Button {
                            let selected = playlist
                            let dailyTracks = previewTracks
                            if !embedded { close() }
                            if let dailyTracks { Task { await store.rhythm(around: dailyTracks) } }
                            else { Task { await store.rhythm(around: selected) } }
                        } label: { CollectionActionIcon(symbol: "waveform.path") }
                            .disabled(tracks.isEmpty || store.loading).accessibilityLabel("Твой ритм")
                        Spacer(minLength: 0)
                            Menu {
                                if ownsPlaylist {
                                    Button("Переименовать", systemImage: "pencil") {
                                        newName = playlist.name
                                        renamePresented = true
                                    }
                                    Button("Удалить плейлист", systemImage: "trash", role: .destructive) {
                                        deletePresented = true
                                    }
                                }
                                Button(allDownloaded ? "Удалить загрузки" : "Скачать всё",
                                       systemImage: allDownloaded ? "trash" : "arrow.down.to.line") {
                                    Task { await toggleDownloads() }
                                }.disabled(tracks.isEmpty)
                                Button("Поделиться", systemImage: "square.and.arrow.up") {
                                    Task {
                                        shareURL = await store.share(kind: "playlist", playlist: playlist.id, title: playlist.name)
                                        sharing = shareURL != nil
                                    }
                                }
                            } label: {
                                Image(systemName: "ellipsis")
                                    .font(.system(size: 18))
                                    .frame(width: 42, height: 42)
                                    .contentShape(Rectangle())
                            }.accessibilityLabel("Действия с плейлистом")
                    }
                    .buttonStyle(.plain)
                    .foregroundStyle(.white.opacity(0.9))
                    PlaylistDownloadProgressView(progress: store.downloadProgressPresentation, tracks: tracks)

                    if tracks.isEmpty {
                        VStack(spacing: 12) {
                            if isLoading {
                                ProgressView()
                                    .tint(.white)
                                Text("Загружаем треки")
                            } else {
                                Image(systemName: loadFailed ? "wifi.exclamationmark" : "music.note.list")
                                    .font(.system(size: 26))
                                Text(loadFailed ? "Не удалось загрузить треки" : "В плейлисте пока нет треков")
                                if loadFailed {
                                    Button("Попробовать ещё") {
                                        Task { await refreshPlaylist(force: true) }
                                    }
                                    .font(.system(size: 13, weight: .semibold))
                                    .foregroundStyle(.white)
                                }
                            }
                        }
                        .font(.system(size: 13))
                        .foregroundStyle(.white.opacity(0.60))
                        .frame(maxWidth: .infinity, minHeight: 130)
                    } else {
                        CollectionTrackSearch(tracks: tracks, playlist: previewTracks == nil ? playlist : nil, quiet: true, heading: "Треки")
                            .frame(maxWidth: .infinity)
                    }
                }
                .padding(.horizontal, embedded ? 20 : 18)
                .padding(.bottom, embedded ? 12 : 30)
            }
            .coordinateSpace(name: "nightwell-library-scroll")
            .modifier(NightwellLibraryScrollTracker(collapsed: $collapsed))
            .contentMargins(.bottom, embedded ? bottomInset : 0, for: .scrollContent)
            .contentMargins(.bottom, embedded ? bottomInset : 0, for: .scrollIndicators)
            .scrollDismissesKeyboard(.interactively)
        }
        .foregroundStyle(.white)
        .tint(appearance.progressTint)
        .background {
            if !embedded {
                NightwellThemedBackground { Color(white: 0.065) }
                    .ignoresSafeArea()
            }
        }
        .sheet(isPresented: $sharing) {
            if let shareURL { ShareSheet(items: [shareURL]) }
        }
        .alert("Переименовать плейлист", isPresented: $renamePresented) {
            TextField("Название", text: $newName)
            Button("Сохранить") {
                let name = newName
                Task { await store.renamePlaylist(playlist.id, name: name) }
            }
            Button("Отмена", role: .cancel) {}
        }
        .alert("Удалить плейлист?", isPresented: $deletePresented) {
            Button("Удалить", role: .destructive) {
                Task { if await store.deletePlaylist(playlist.id) { close() } }
            }
            Button("Отмена", role: .cancel) {}
        } message: { Text("Плейлист «\(playlist.name)» будет удалён из аккаунта.") }
        .task(id: playlist.id + "|" + String(store.playlistReplacementRevision)) { await refreshPlaylist() }
    }

    private var playlistArtwork: some View {
        Group {
            if tracks.count >= 2 {
                LazyVGrid(
                    columns: [GridItem(.flexible(), spacing: 2), GridItem(.flexible(), spacing: 2)],
                    spacing: 2
                ) {
                    ForEach(0..<4, id: \.self) { index in
                        Group {
                            if tracks.indices.contains(index) {
                                Cover(track: tracks[index], origin: store.origin, pixelWidth: 224)
                            } else {
                                Rectangle().fill(.white.opacity(0.08))
                            }
                        }
                        .frame(width: 57, height: 57)
                        .clipped()
                    }
                }
            } else if let first = tracks.first {
                Cover(track: first, origin: store.origin, pixelWidth: 300)
            } else {
                ZStack {
                    LinearGradient(
                        colors: [Color(white: 0.24), Color(white: 0.08)],
                        startPoint: .topLeading, endPoint: .bottomTrailing
                    )
                    Image(systemName: "music.note.list")
                        .font(.system(size: 38, weight: .light))
                        .foregroundStyle(.white.opacity(0.8))
                }
            }
        }
        .frame(width: 116, height: 116)
        .compositingGroup()
        .clipShape(RoundedRectangle(cornerRadius: 23, style: .continuous),
                   style: FillStyle(antialiased: true))
        .overlay {
            RoundedRectangle(cornerRadius: 23, style: .continuous)
                .strokeBorder(.white.opacity(0.18), lineWidth: 0.7)
        }
        .shadow(color: .black.opacity(0.28), radius: 16, y: 8)
        .accessibilityHidden(true)
    }

    private func toggleDownloads() async {
        guard !tracks.isEmpty else { return }
        if allDownloaded {
            for track in tracks { await store.removeDownload(track) }
        } else {
            await store.download(tracks.filter { !store.isDownloaded($0) })
        }
    }

    private func refreshPlaylist(force: Bool = false) async {
        if let previewTracks {
            // The daily playlist is a read-only snapshot, not a stored user
            // playlist. Never try /api/playlists/<daily-id>/tracks here.
            tracks = previewTracks
            isLoading = false
            loadFailed = false
            return
        }
        #if DEBUG
        if ProcessInfo.processInfo.arguments.contains("--native-smoke-playlist") {
            tracks = [
                Track(id: "preview-one", title: "Музыка этой ночи", artist: "Nightwell Music"),
                Track(id: "preview-two", title: "Твой тёмный ритм", artist: "Nightwell Music")
            ]
            return
        }
        #endif
        // Show the device snapshot immediately; networking must not blank it.
        isLoading = tracks.isEmpty
        loadFailed = false
        let cached = await store.loadCachedPlaylistTracks(playlist.id)
        guard !Task.isCancelled else { return }
        if let cached, tracks != cached { tracks = cached }
        isLoading = tracks.isEmpty
        do {
            let fresh = try await store.playlistTracks(playlist.id, allowFreshCache: !force)
            guard !Task.isCancelled else { return }
            if tracks != fresh { tracks = fresh }
        } catch {
            guard !Task.isCancelled else { return }
            loadFailed = cached == nil
            if cached == nil { store.error = error.localizedDescription }
        }
        isLoading = false
    }
}
struct ShareSheet: UIViewControllerRepresentable {
    let items: [Any]
    func makeUIViewController(context: Context) -> UIActivityViewController { UIActivityViewController(activityItems: items, applicationActivities: nil) }
    func updateUIViewController(_ controller: UIActivityViewController, context: Context) {}
}



struct NightwellNativeTransfer: View {
    @Environment(\.nightwellAppearance) private var appearance
    @EnvironmentObject private var store: MusicStore
    @Environment(\.dismiss) private var dismiss
    @State private var showingFile = false
    @State private var name = "Перенос музыки"
    @FocusState private var nameFieldFocused: Bool
    @State private var contents = ""
    @State private var selectedFilename = ""
    @State private var mode = "balanced"
    @State private var transferMethod = "fast"
    @State private var etaStage = ""
    @State private var etaStart = Date()
    @State private var etaProgress = 0
    @State private var etaText = ""
    @State private var saving = false
    @State private var job: ImportJob?
    @State private var errorText = ""
    @State private var busy = false
    @State private var history: [ImportJob] = []
    @State private var historyExpanded = false
    @State private var historyError = ""
    @State private var transferTask: Task<Void, Never>?
    @State private var matchedItems: [[String: Any]] = []
    @State private var matchingJobID: String?
    @State private var draftPlaylistID: String?
    @State private var transferCommitName: String?
    @State private var transferCommitIDs: [String]?
    @State private var alreadySavedIDs: Set<String> = []
    @State private var manualSelection: TransferMissingSelection?
    @State private var transferCatalogData: Data?
    @State private var remoteAttempted: Set<Int> = []
    @State private var transferScope: String?
    @State private var manualApplying = false
    private struct Draft: Codable {
        let job: ImportJob
        let rows: Data
        let playlistID: String?
        let commitName: String?
        let commitIDs: [String]?
        let savedIDs: [String]
        let attempted: [Int]
    }
    private let activeStates: Set<String> = ["reading", "matching", "saving"]
    struct ImportJob: Codable {
        struct MatchedItem: Codable {
            let title: String
            let artist: String
            let track_id: String?
            let reason: String?
        }
        let id: String
        let state: String
        let total: Int
        let progress: Int
        let matched: Int
        let saved: Int
        let message: String?
        let name: String?
        let items: [MatchedItem]?
    }
    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 18) {
                    Text("Перенести музыку").font(.largeTitle.bold())
                    Text("Каталог и сопоставление работают на iPhone. Сервер получает только готовый плейлист. Дополнительный поиск в источниках запускается отдельно для ненайденных.")
                        .foregroundStyle(.secondary)
                    TextField("Название плейлиста", text: $name).focused($nameFieldFocused).submitLabel(.done).onSubmit { nameFieldFocused = false }.padding(14).nightwellLiquidGlass(18)
                    VStack(alignment: .leading, spacing: 9) {
                        Text("Способ переноса").font(.subheadline.weight(.semibold))
                        Picker("Способ переноса", selection: $transferMethod) {
                            Text("Обычный").tag("fast")
                            Text("С нейросетью").tag("neural")
                        }
                        .pickerStyle(.segmented)
                        .disabled(busy || saving)
                        if transferMethod == "neural" {
                            Label("Находит записи с опечатками, разным написанием имён и лишними приписками. Проверяет исполнителя, версию и длительность трека.", systemImage: "sparkles")
                                .font(.footnote)
                                .foregroundStyle(.secondary)
                                .fixedSize(horizontal: false, vertical: true)
                        } else {
                            Text("Быстрый локальный поиск совпадений. Меньше расходует заряд.")
                                .font(.footnote).foregroundStyle(.secondary)
                        }
                    }
                    Picker("Точность совпадения", selection: $mode) {
                        Text("Точный").tag("safe")
                        Text("Умный").tag("balanced")
                        Text("Максимальный").tag("wide")
                    }.pickerStyle(.segmented).disabled(busy || saving)
                    Text(mode == "safe" ? "Точный: оригинальная запись, строгое совпадение названия, исполнителя и длительности." : mode == "balanced" ? "Умный: разные варианты написания и поиск исполнителя в названии или поле артиста. Сомнительные записи отсекаются." : "Максимальный: больше поисковых запросов и вариантов названий. Неподтверждённые совпадения требуют проверки.")
                        .font(.footnote).foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                    Button { showingFile = true } label: { Label(selectedFilename.isEmpty ? "Выбрать JSON, CSV или TXT" : selectedFilename, systemImage: "doc.badge.plus").frame(maxWidth: .infinity).padding(16) }
                        .nightwellLiquidGlass(20)
                        .disabled(busy || saving)
                    Button(busy ? "Обрабатываем…" : "Найти треки") {
                        transferTask?.cancel()
                        transferTask = Task { await start() }
                    }
                        .buttonStyle(.borderedProminent).tint(Color(white: 0.24)).foregroundStyle(.white).disabled(contents.isEmpty || busy || saving)
                    if let job {
                        VStack(alignment: .leading, spacing: 12) {
                            Text(job.message ?? "Поиск").font(.headline)
                            ProgressView(value: Double(job.progress), total: Double(max(1, job.total)))
                            HStack(spacing: 12) {
                                VStack(alignment: .leading, spacing: 3) {
                                    Text("\(job.progress) / \(job.total)").font(.title3.bold()).monospacedDigit()
                                    Text("Проверено").font(.caption).foregroundStyle(.secondary)
                                }
                                Spacer()
                                VStack(alignment: .trailing, spacing: 3) {
                                    Text("\(job.matched)").font(.title3.bold()).foregroundStyle(pumpkin).monospacedDigit()
                                    Text("Найдено").font(.caption).foregroundStyle(.secondary)
                                }
                            }
                            Text(job.total > 0 ? "Обработано \(Int(min(100,max(0,Double(job.progress) / Double(job.total) * 100))))% списка" : "Подготовка поиска")
                                .font(.caption).foregroundStyle(.secondary)
                            if !etaText.isEmpty { Text(etaText).font(.caption).foregroundStyle(.secondary) }
                            let missing = (job.items ?? []).filter { $0.track_id == nil }
                            if !missing.isEmpty {
                                DisclosureGroup("Не найдено: \(missing.count)") {
                                    VStack(alignment: .leading, spacing: 8) {
                                        missingRows(job)
                                        if !activeStates.contains(job.state), job.id == matchingJobID, transferCommitIDs == nil {
                                            Button {
                                                transferTask?.cancel()
                                                transferTask = Task { await start(retryMissing:true) }
                                            } label: {
                                                Label("Поиск в источниках (до 10 треков)", systemImage:"arrow.clockwise")
                                            }.disabled(busy || saving || manualApplying)
                                        }
                                        ShareLink(item: missing.map { $0.artist + " — " + $0.title }.joined(separator: "\n")) {
                                            Label("Поделиться списком ненайденных", systemImage: "square.and.arrow.up")
                                        }
                                        .font(.subheadline.weight(.medium))
                                    }.padding(.top, 8)
                                }.tint(.white)
                            }
                            if (job.state == "ready" || job.state == "error" || job.state == "cancelled") && job.matched > 0 && job.id == matchingJobID {
                                Button(saving ? "Добавляем…" : "Добавить") {
                                    transferTask = Task { await commit() }
                                }.buttonStyle(.borderedProminent).tint(Color(white: 0.24)).foregroundStyle(.white).disabled(busy || saving)
                            }
                            if activeStates.contains(job.state) {
                                Button("Остановить") { cancel() }.tint(.white)
                            }
                        }.padding(18).nightwellLiquidGlass(24)
                    }
                    VStack(alignment: .leading, spacing: 10) {
                        HStack(spacing: 12) {
                            Button {
                                withAnimation(.easeInOut(duration: 0.22)) { historyExpanded.toggle() }
                            } label: {
                                HStack {
                                    Text("История переносов").font(.headline)
                                    Spacer()
                                    Text("\(history.filter { !activeStates.contains($0.state) }.count)")
                                        .font(.caption).foregroundStyle(.secondary)
                                    Image(systemName: historyExpanded ? "chevron.up" : "chevron.down")
                                        .foregroundStyle(.secondary)
                                }
                                .contentShape(Rectangle())
                            }.buttonStyle(.plain)
                            Button { Task { await refreshHistory() } } label: {
                                Image(systemName: "arrow.clockwise")
                            }.accessibilityLabel("Обновить переносы")
                        }
                        if historyExpanded {
                            if !historyError.isEmpty {
                                Text(historyError).font(.caption).foregroundStyle(.white)
                            }
                            let previous = history.filter { !activeStates.contains($0.state) && $0.id != job?.id }
                            if previous.isEmpty { Text("История пуста").font(.caption).foregroundStyle(.secondary) }
                            ForEach(previous, id: \.id) { entry in
                                Button { job = entry; etaText = ""; etaStage = "" } label: {
                                    VStack(alignment: .leading, spacing: 6) {
                                        HStack {
                                            Text(entry.name ?? "Перенос музыки").font(.subheadline.weight(.semibold))
                                            Spacer()
                                            Text(statusName(entry.state)).font(.caption).foregroundStyle(.secondary)
                                        }
                                        ProgressView(value: Double(entry.progress), total: Double(max(1, entry.total)))
                                        Text("Проверено \(entry.progress)/\(entry.total) · Найдено \(entry.matched)")
                                            .font(.caption).foregroundStyle(.secondary)
                                    }.padding(12).nightwellLiquidGlass(18)
                                }.buttonStyle(.plain).disabled(busy || saving)
                            }
                        }
                    }
                    if !errorText.isEmpty { Text(errorText).foregroundStyle(.white).font(.caption) }

                }.padding(20)
            }
            .background {
                NightwellThemedBackground { Color(red: 0.045, green: 0.045, blue: 0.052) }
                    .ignoresSafeArea()
            }
            .tint(appearance.accent)
             .task { await refreshHistory() }
             .onDisappear { transferTask?.cancel() }
            .navigationTitle("Перенос")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .topBarTrailing) { Button("Закрыть") { dismiss() } }; ToolbarItemGroup(placement: .keyboard) { Spacer(); Button("Скрыть клавиатуру") { nameFieldFocused = false } } }
            .sheet(item: $manualSelection) { item in
                TransferManualSearchSheet(selection: item, cachedCatalog: transferCatalogData,
                    choose: { track in try await chooseMissing(item, track: track) },
                    skip: { skipMissing(item) })
                    .environmentObject(store)
            }
            .sheet(isPresented: $showingFile) {
                NightwellImportFilePicker { result in
                    switch result {
                    case .success(let url):
                        do {
                            let data = try Data(contentsOf: url)
                            guard data.count <= 1024 * 1024 else { errorText = "Размер файла больше 1 МБ"; return }
                            guard let text = String(data: data, encoding: .utf8) ?? String(data: data, encoding: .utf16),
                                  !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
                                errorText = "Файл пустой или имеет неподдерживаемую кодировку"; return
                            }
                            contents = text
                            selectedFilename = url.lastPathComponent
                            errorText = ""
                        } catch { errorText = "Ошибка чтения файла: " + error.localizedDescription }
                    case .failure(let error):
                        errorText = error.localizedDescription
                    }
                }
                .ignoresSafeArea()
            }
        }.preferredColorScheme(.dark)
    }
    private var draftKey: String { historyKey + "|draft" }
    private func canEdit(_ entry: ImportJob) -> Bool {
        entry.id == matchingJobID && transferScope == historyKey && !busy && !saving && !manualApplying &&
            !activeStates.contains(entry.state) && (transferCommitIDs == nil || draftPlaylistID != nil)
    }
    @ViewBuilder private func missingRows(_ entry: ImportJob) -> some View {
        ForEach(Array((entry.items ?? []).enumerated()), id: \.offset) { index, item in
            if item.track_id == nil {
                if canEdit(entry) && matchedItems.indices.contains(index) {
                    Button {
                        manualSelection = TransferMissingSelection(index: index, jobID: entry.id,
                            title: item.title, artist: item.artist,
                            duration: (matchedItems[index]["duration"] as? NSNumber)?.doubleValue)
                    } label: {
                        HStack(spacing: 12) {
                            missingLabel(item)
                            Spacer()
                            Image(systemName: "magnifyingglass").font(.subheadline.weight(.semibold))
                        }.padding(10).nightwellLiquidGlass(14)
                    }.buttonStyle(.plain)
                } else { missingLabel(item) }
            }
        }
    }
    private func missingLabel(_ item: ImportJob.MatchedItem) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(item.title).font(.subheadline.weight(.semibold))
            Text(item.artist).font(.caption).foregroundStyle(.secondary)
            if let reason = item.reason, !reason.isEmpty { Text(reason).font(.caption2).foregroundStyle(.secondary) }
        }.frame(maxWidth: .infinity, alignment: .leading)
    }
    private func persistDraft(_ entry: ImportJob) {
        guard entry.id == matchingJobID, transferScope == historyKey, !matchedItems.isEmpty,
              let rows = try? JSONSerialization.data(withJSONObject: matchedItems) else { return }
        let snapshot = Draft(job: entry, rows: rows, playlistID: draftPlaylistID,
            commitName: transferCommitName, commitIDs: transferCommitIDs,
            savedIDs: Array(alreadySavedIDs), attempted: Array(remoteAttempted))
        if let data = try? JSONEncoder().encode(snapshot) { UserDefaults.standard.set(data, forKey: draftKey) }
    }
    private func restoreDraft() {
        guard job == nil, let data = UserDefaults.standard.data(forKey: draftKey),
              let snapshot = try? JSONDecoder().decode(Draft.self, from: data),
              let rows = try? JSONSerialization.jsonObject(with: snapshot.rows) as? [[String: Any]],
              !rows.isEmpty else { return }
        transferScope = historyKey
        matchingJobID = snapshot.job.id; job = snapshot.job; matchedItems = rows
        draftPlaylistID = snapshot.playlistID; transferCommitName = snapshot.commitName
        transferCommitIDs = snapshot.commitIDs; alreadySavedIDs = Set(snapshot.savedIDs)
        remoteAttempted = Set(snapshot.attempted); name = snapshot.job.name ?? name
        if activeStates.contains(snapshot.job.state) {
            refreshManualSummary(message: "Перенос восстановлен. Можно продолжить.")
        }
    }
    private func refreshManualSummary(message: String? = nil) {
        let items = matchedItems.map { row in ImportJob.MatchedItem(title: row["title"] as? String ?? "",
            artist: row["artist"] as? String ?? "", track_id: row["track_id"] as? String, reason: row["reason"] as? String) }
        let count = items.filter { $0.track_id != nil }.count
        let state = draftPlaylistID != nil ? "done" : transferCommitIDs != nil ? "error" : "ready"
        job = currentJob(state: state, progress: items.count, total: items.count, matched: count,
            saved: alreadySavedIDs.count, message: message ?? "Найдено \(count) из \(items.count)", items: items)
        if let job { remember(job) }
    }
    private func chooseMissing(_ selection: TransferMissingSelection, track: Track) async throws {
        guard let job, job.id == selection.jobID, canEdit(job),
              matchedItems.indices.contains(selection.index),
              matchedItems[selection.index]["track_id"] as? String == nil else {
            throw APIError(message: "Этот перенос уже изменился.")
        }
        manualApplying = true
        defer { manualApplying = false }
        let scope = historyKey
        if let playlistID = draftPlaylistID {
            let target = Playlist(id: playlistID, name: transferCommitName ?? name)
            guard await store.addCollectionTracks([track], to: target) == 1 else {
                throw APIError(message: "Не удалось добавить трек. Проверь подключение и повтори.")
            }
            guard scope == historyKey, matchingJobID == selection.jobID else { throw CancellationError() }
            alreadySavedIDs.insert(track.id)
        }
        matchedItems[selection.index]["track_id"] = track.id
        matchedItems[selection.index]["found_title"] = track.title
        matchedItems[selection.index]["found_artist"] = track.artist
        matchedItems[selection.index]["match_method"] = "manual"
        matchedItems[selection.index].removeValue(forKey: "match_ambiguous")
        matchedItems[selection.index].removeValue(forKey: "manual_skipped")
        matchedItems[selection.index].removeValue(forKey: "reason")
        refreshManualSummary(message: draftPlaylistID == nil ? "Трек выбран. Нажми «Добавить», чтобы сохранить плейлист." : "Трек добавлен в сохранённый плейлист.")
    }
    private func skipMissing(_ selection: TransferMissingSelection) {
        guard let job, job.id == selection.jobID, canEdit(job), matchedItems.indices.contains(selection.index) else { return }
        matchedItems[selection.index]["manual_skipped"] = true
        matchedItems[selection.index]["reason"] = "Пропущено вручную. Можно выбрать трек позже."
        refreshManualSummary()
    }
    private func updateETA(_ job: ImportJob) {
        let progress = job.state == "saving" ? job.saved : job.progress
        let total = job.state == "saving" ? job.matched : job.total
        if etaStage != job.state || progress < etaProgress { etaStage = job.state; etaStart = Date(); etaProgress = progress }
        guard job.state == "matching" || job.state == "saving" else { etaText = ""; return }
        let elapsed = Date().timeIntervalSince(etaStart), delta = progress - etaProgress
        guard delta >= 2, elapsed >= 3 else { etaText = "Оцениваем оставшееся время…"; return }
        let seconds = max(1, elapsed / Double(delta) * Double(max(0, total - progress)))
        etaText = seconds < 60 ? "Осталось примерно меньше минуты" : "Осталось примерно \(Int(ceil(seconds / 60))) мин"
    }
    private func statusName(_ status: String) -> String {
        switch status {
        case "reading": return "Чтение"
        case "matching": return "Поиск"
        case "saving": return "Сохранение"
        case "ready": return "Найдено"
        case "done": return "Готово"
        case "cancelled": return "Отменено"
        case "error": return "Ошибка"
        default: return status
        }
    }
    private var historyKey: String {
        "nw-transfer-local-history-v2|" + store.origin.absoluteString + "|" + (store.account?.id ?? "")
    }
    private func refreshHistory() async {
        guard let data = UserDefaults.standard.data(forKey: historyKey),
              let saved = try? JSONDecoder().decode([ImportJob].self, from: data) else {
            history = []; historyError = ""; restoreDraft(); return
        }
        history = saved
        historyError = ""
        restoreDraft()
    }
    private func remember(_ entry: ImportJob) {
        persistDraft(entry)
        let summary = ImportJob(id: entry.id, state: entry.state, total: entry.total,
                                progress: entry.progress, matched: entry.matched, saved: entry.saved,
                                message: entry.message, name: entry.name, items: nil)
        history.removeAll { $0.id == entry.id }
        history.insert(summary, at: 0)
        history = Array(history.prefix(10))
        if let data = try? JSONEncoder().encode(history) {
            UserDefaults.standard.set(data, forKey: historyKey)
        }
    }
    private func currentJob(state: String, progress: Int, total: Int, matched: Int,
                            saved: Int = 0, message: String, items: [ImportJob.MatchedItem]? = nil) -> ImportJob {
        ImportJob(id: job?.id ?? UUID().uuidString, state: state, total: total, progress: progress,
                  matched: matched, saved: saved, message: message, name: name, items: items ?? job?.items)
    }
    private func start(retryMissing: Bool = false) async {
        guard !busy, !saving, !manualApplying else { return }
        if retryMissing {
            guard job?.id == matchingJobID, !matchedItems.isEmpty, transferCommitIDs == nil, transferScope == historyKey else { return }
        }
        busy = true
        defer { busy = false }
        errorText = ""
        if !retryMissing {
            UserDefaults.standard.removeObject(forKey: draftKey)
            transferScope = historyKey; remoteAttempted = []; transferCatalogData = nil
            job = nil; matchingJobID = nil; matchedItems = []; draftPlaylistID = nil; alreadySavedIDs = []; transferCommitName = nil; transferCommitIDs = nil
        }
        do {
            let selectedMode = mode
            let useNeuralMatching = transferMethod == "neural"
            var matching: [[String: Any]]
            if retryMissing {
                matching = matchedItems
            } else {
                let raw = contents
                job = currentJob(state:"reading",progress:0,total:0,matched:0,message:"Читаем список треков")
                matchingJobID = job?.id
                let prepared = try await Task.detached(priority:.userInitiated) {
                    try TransferPreparation.prepare(raw)
                }.value
                try Task.checkCancellation()
                let originals = try JSONSerialization.jsonObject(with:Data(prepared.utf8)) as? [[String:Any]] ?? []
                guard let owner = store.account?.id else { throw APIError(message: "Войди в аккаунт.") }
                let client = store.api
                let origin = store.origin
                let localCatalog = try await client.transferCatalogV2(owner: owner)
                transferCatalogData = localCatalog
                guard store.account?.id == owner, store.origin == origin else { throw CancellationError() }
                try Task.checkCancellation()
                job = currentJob(state:"matching",progress:0,total:originals.count,matched:0,
                                 message:useNeuralMatching ? "Сопоставляем треки нейросетью" : "Ищем треки в медиатеке")
                let matchingTask = Task.detached(priority:.userInitiated) {
                    let rows = try useNeuralMatching
                        ? DeviceNeuralTransferMatcher.match(prepared:prepared,catalogJSON:localCatalog,mode:selectedMode)
                        : DeviceTransferMatcher.match(prepared:prepared,catalogJSON:localCatalog,mode:selectedMode)
                    return try JSONSerialization.data(withJSONObject:rows)
                }
                let data = try await withTaskCancellationHandler {
                    try await matchingTask.value
                } onCancel: { matchingTask.cancel() }
                matching = try JSONSerialization.jsonObject(with:data) as? [[String:Any]] ?? []
            }
            try Task.checkCancellation()
            matchedItems = matching
            let numberFound = matching.filter { $0["track_id"] as? String != nil }.count
            let unresolvedAll: [(Int,String)] = try matching.enumerated().compactMap { index,row in
                guard row["track_id"] as? String == nil, row["match_ambiguous"] as? Bool != true, row["manual_skipped"] as? Bool != true else { return nil }
                let data = try JSONSerialization.data(withJSONObject:[row])
                return (index,String(decoding:data,as:UTF8.self))
            }
            var remaining = unresolvedAll.filter { !remoteAttempted.contains($0.0) }
            if remaining.isEmpty && !unresolvedAll.isEmpty { remoteAttempted.removeAll(); remaining = unresolvedAll }
            let unresolved = retryMissing ? Array(remaining.prefix(10)) : []
            job = currentJob(state:"matching",progress:numberFound,total:matching.count,matched:numberFound,
                             message:"Ищем недостающие треки в источниках")
            let client = store.api
            let providers = TransferRemoteSearch.providers { provider, query in
                let allowed = CharacterSet.urlQueryAllowed.subtracting(CharacterSet(charactersIn:"&+=?#"))
                let encoded = query.addingPercentEncoding(withAllowedCharacters:allowed) ?? ""
                let result: TrackResult = try await client.request("/api/tracks?q=" + encoded + "&provider=" + provider,timeout:10)
                return TransferSearchSession.Page(catalogJSON:try JSONEncoder().encode(result.tracks),
                                                  pending:result.search_pending == true,retryAfter:result.search_retry_after)
            }
            for offset in stride(from:0,to:unresolved.count,by:1) {
                try Task.checkCancellation()
                let batch = Array(unresolved[offset..<min(offset+1,unresolved.count)])
                try await withThrowingTaskGroup(of:(Int,Data).self) { group in
                    for (index,original) in batch {
                        group.addTask {
                            let session = TransferRemoteSearch.providerSession(prepared:original,mode:selectedMode,
                                neural:useNeuralMatching,providers:providers)
                            let result = try await TransferRemoteSearch.match(prepared:original,mode:selectedMode,
                                neural:useNeuralMatching,session:session)
                            return (index,result)
                        }
                    }
                    for try await (index,data) in group {
                        if let result = try JSONSerialization.jsonObject(with:data) as? [String:Any] { matching[index] = result }
                        matchedItems = matching
                        remoteAttempted.insert(index)
                    }
                }
                let count = matching.filter { $0["track_id"] as? String != nil }.count
                let checked = numberFound + min(offset+1,unresolved.count)
                let items = matching.map { row in ImportJob.MatchedItem(title:row["title"] as? String ?? "",
                    artist:row["artist"] as? String ?? "",track_id:row["track_id"] as? String,reason:row["reason"] as? String) }
                job = currentJob(state:"matching",progress:checked,total:matching.count,matched:count,
                                 message:"Дополнительный поиск: \(min(offset+1,unresolved.count))/\(unresolved.count)",items:items)
                if let job { updateETA(job) }
            }
            try Task.checkCancellation()
            matchedItems = matching
            let summary = matching.map { row in ImportJob.MatchedItem(title:row["title"] as? String ?? "",
                artist:row["artist"] as? String ?? "",track_id:row["track_id"] as? String,reason:row["reason"] as? String) }
            let count = summary.filter { $0.track_id != nil }.count
            job = currentJob(state:"ready",progress:summary.count,total:summary.count,matched:count,
                             message:"Найдено \(count) из \(summary.count)",items:summary)
            etaText = ""
            if let job { remember(job) }
        } catch is CancellationError {
            errorText = "Поиск остановлен"
            let summary = matchedItems.map { row in ImportJob.MatchedItem(title:row["title"] as? String ?? "",
                artist:row["artist"] as? String ?? "",track_id:row["track_id"] as? String,reason:row["reason"] as? String) }
            let count = summary.filter { $0.track_id != nil }.count
            job = currentJob(state:"cancelled",progress:job?.progress ?? 0,total:summary.count,matched:count,
                             message:"Остановлено на устройстве",items:summary)
            if let job { remember(job) }
        } catch {
            errorText = error.localizedDescription
            if let current = job {
                job = currentJob(state:"error",progress:current.progress,total:current.total,
                                 matched:current.matched,message:error.localizedDescription)
            }
        }
    }
    private func commit() async {
        guard let current = job, current.id == matchingJobID, transferScope == historyKey, !busy, !saving, !manualApplying, draftPlaylistID == nil,
              current.matched > 0, !matchedItems.isEmpty else { return }
        saving = true
        defer { saving = false }
        job = currentJob(state: "saving", progress: 0, total: current.total,
                         matched: current.matched, saved: alreadySavedIDs.count,
                         message: "Сохраняем плейлист…")
        do {
            let client = store.api
            let owner = store.account?.id
            let origin = store.origin
            let available = matchedItems.compactMap { $0["track_id"] as? String }
            var seenIDs = Set<String>()
            let ids = transferCommitIDs ?? available.filter { seenIDs.insert($0).inserted }
            let title = transferCommitName ?? name.trimmingCharacters(in: .whitespacesAndNewlines)
            guard !ids.isEmpty, !title.isEmpty, title.count <= 80 else {
                throw APIError(message: "Укажи название плейлиста до 80 символов.")
            }
            transferCommitIDs = ids
            transferCommitName = title
            if let job { persistDraft(job) }
            let result: TransferCommitV2 = try await client.request("/api/v2/transfer/commit", method: "POST",
                body: ["name": title, "request_id": current.id, "track_ids": ids], timeout: 45, retry: false)
            guard store.account?.id == owner, store.origin == origin else { throw CancellationError() }
            draftPlaylistID = result.id
            alreadySavedIDs = Set(result.track_ids)
            let rejected = Set(result.rejected)
            for i in matchedItems.indices {
                if let id = matchedItems[i]["track_id"] as? String, rejected.contains(id) {
                    matchedItems[i]["track_id"] = NSNull()
                    matchedItems[i]["reason"] = "Запись больше недоступна. Выбери замену."
                }
            }
            refreshManualSummary(message: "Плейлист готов. Добавлено \(result.saved). Недоступно: \(result.rejected.count).")
            await store.refresh(forceCatalog: false)
        } catch {
            errorText = error.localizedDescription
            job = currentJob(state: "error", progress: current.total, total: current.total,
                             matched: current.matched, saved: alreadySavedIDs.count,
                             message: "Сохранение прервано. Можно повторить.")
            if let job { remember(job) }
        }
    }
    private func cancel() {
        transferTask?.cancel()
        errorText = "Перенос остановлен"
    }
}


private struct TransferMissingSelection: Identifiable {
    let index: Int
    let jobID: String
    let title: String
    let artist: String
    let duration: Double?
    var id: String { jobID + "|" + String(index) }
}

private struct TransferManualSearchSheet: View {
    @Environment(\.dismiss) private var dismiss
    @EnvironmentObject private var store: MusicStore
    @Environment(\.nightwellAppearance) private var appearance
    let selection: TransferMissingSelection
    let cachedCatalog: Data?
    let choose: (Track) async throws -> Void
    let skip: () -> Void
    @State private var query: String
    @State private var catalogData: Data?
    @State private var tracks: [Track] = []
    @State private var working = false
    @State private var saving = false
    @State private var note = ""
    @State private var searchTask: Task<Void, Never>?
    init(selection: TransferMissingSelection, cachedCatalog: Data?,
         choose: @escaping (Track) async throws -> Void, skip: @escaping () -> Void) {
        self.selection = selection; self.cachedCatalog = cachedCatalog
        self.choose = choose; self.skip = skip
        _query = State(initialValue: selection.artist + " " + selection.title)
        _catalogData = State(initialValue: cachedCatalog)
    }
    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 15) {
                    Text("Исходный трек").font(.caption.weight(.semibold)).foregroundStyle(.secondary)
                    VStack(alignment: .leading, spacing: 4) {
                        Text(selection.title).font(.title2.bold())
                        Text(selection.artist).foregroundStyle(.secondary)
                        if let duration = selection.duration, duration > 0 {
                            Text(Self.durationText(duration)).font(.caption.monospacedDigit()).foregroundStyle(.secondary)
                        }
                    }.frame(maxWidth: .infinity, alignment: .leading)
                    TextField("Название или исполнитель", text: $query)
                        .padding(13).nightwellLiquidGlass(16)
                        .submitLabel(.search).onSubmit { launch(remote: false) }
                        .disabled(saving)
                    HStack(spacing: 8) {
                        Button { launch(remote: false) } label: {
                            Label("В каталоге", systemImage: "magnifyingglass").frame(maxWidth: .infinity).padding(10)
                        }.nightwellLiquidGlass(16)
                        Button { launch(remote: true) } label: {
                            Label("В источниках", systemImage: "globe").frame(maxWidth: .infinity).padding(10)
                        }.nightwellLiquidGlass(16)
                    }.buttonStyle(.plain).disabled(saving || query.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                    if working || saving { ProgressView(saving ? "Добавляем трек…" : "Ищем…").tint(.white) }
                    if !note.isEmpty { Text(note).font(.caption).foregroundStyle(.secondary) }
                    ForEach(tracks) { track in
                        Button {
                            guard !saving else { return }
                            searchTask?.cancel()
                            working = false
                            saving = true
                            Task {
                                defer { saving = false }
                                do { try await choose(track); dismiss() }
                                catch { note = error.localizedDescription }
                            }
                        } label: {
                            HStack(spacing: 10) {
                                VStack(alignment: .leading, spacing: 4) {
                                    Text(track.title).font(.subheadline.weight(.semibold)).lineLimit(2)
                                    Text(track.artist).font(.caption).foregroundStyle(.secondary).lineLimit(2)
                                    if let duration = track.duration, duration > 0 {
                                        Text(Self.durationText(duration)).font(.caption2.monospacedDigit()).foregroundStyle(.secondary)
                                    }
                                }
                                Spacer()
                                Image(systemName: "plus.circle").font(.title3)
                            }.frame(maxWidth: .infinity, alignment: .leading).padding(12)
                             .nightwellLiquidGlass(16)
                        }.buttonStyle(.plain).disabled(saving || working)
                    }
                    Button("Пропустить этот трек") { skip(); dismiss() }
                        .font(.subheadline).foregroundStyle(.secondary).disabled(saving)
                }.padding(20)
            }
            .background { NightwellThemedBackground { Color(red: 0.045, green: 0.045, blue: 0.052) }.ignoresSafeArea() }
            .navigationTitle("Найти вручную").navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .topBarTrailing) { Button("Закрыть") { dismiss() }.disabled(saving) } }
            .task { launch(remote: false) }
            .onDisappear { searchTask?.cancel() }
        }.preferredColorScheme(.dark).tint(appearance.accent)
    }
    private static func durationText(_ seconds: Double) -> String {
        guard seconds.isFinite, seconds > 0, seconds < 86400 else { return "" }
        let value = Int(seconds)
        return String(format: "%d:%02d", value / 60, value % 60)
    }
    private func launch(remote: Bool) {
        let q = query.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !q.isEmpty, q.count <= 600, !saving else { return }
        searchTask?.cancel()
        let owner = store.account?.id, origin = store.origin, client = store.api
        let ticket = UUID()
        searchID = ticket
        working = true; note = ""; tracks = []
        searchTask = Task {
            defer { if searchID == ticket { working = false } }
            do {
                guard let owner else { throw APIError(message: "Войди в аккаунт.") }
                if remote {
                    let allowed = CharacterSet.urlQueryAllowed.subtracting(CharacterSet(charactersIn: "&+=?#"))
                    let encoded = q.addingPercentEncoding(withAllowedCharacters: allowed) ?? ""
                    var found: [Track] = []
                    var seen = Set<String>()
                    var pending = false
                    for attempt in 0..<3 {
                        try Task.checkCancellation()
                        let response: TrackResult = try await client.request("/api/tracks?q=" + encoded, timeout: 12, retry: false)
                        for track in response.tracks where seen.insert(track.id).inserted { found.append(track) }
                        pending = response.search_pending == true
                        if !pending { break }
                        if attempt < 2 { try await Task.sleep(nanoseconds: 2_000_000_000) }
                    }
                    try Task.checkCancellation()
                    guard searchID == ticket, store.account?.id == owner, store.origin == origin else { return }
                    tracks = Array(found.prefix(60))
                    note = pending ? "Источники ещё ищут. Можно повторить запрос." : (tracks.isEmpty ? "Не найдено. Измени запрос." : "Выбери нужную запись.")
                } else {
                    let data: Data
                    if let catalogData { data = catalogData }
                    else { data = try await client.transferCatalogV2(owner: owner) }
                    try Task.checkCancellation()
                    guard searchID == ticket, store.account?.id == owner, store.origin == origin else { return }
                    catalogData = data
                    let worker = Task.detached(priority: .userInitiated) { try Self.localResults(data, query: q) }
                    let found = try await withTaskCancellationHandler { try await worker.value } onCancel: { worker.cancel() }
                    try Task.checkCancellation()
                    guard searchID == ticket, store.account?.id == owner, store.origin == origin else { return }
                    tracks = found
                    note = tracks.isEmpty ? "В локальном каталоге нет совпадений. Попробуй изменить запрос или поискать в источниках." : "Выбери нужную запись."
                }
            } catch is CancellationError {} catch {
                if searchID == ticket { note = error.localizedDescription }
            }
        }
    }
    @State private var searchID = UUID()
    private nonisolated static func localResults(_ data: Data, query: String) throws -> [Track] {
        let q = TransferText.key(query)
        let words = q.split(separator: " ").map(String.init)
        guard !words.isEmpty else { return [] }
        let rows = try JSONSerialization.jsonObject(with: data) as? [[String: Any]] ?? []
        var ranked: [(Int, Int)] = []
        for (i, row) in rows.enumerated() {
            if i.isMultiple(of: 128) { try Task.checkCancellation() }
            let title = TransferText.key(row["title"] as? String ?? "")
            let artist = TransferText.key(row["artist"] as? String ?? "")
            let other = TransferText.key(row["metadata_artist"] as? String ?? "")
            let text = artist + " " + title + " " + other
            let hit = words.filter { text.contains($0) }.count
            guard hit == words.count else { continue }
            let score = title == q ? 120 : artist + " " + title == q || title + " " + artist == q ? 140 : text.contains(q) ? 100 : 70
            ranked.append((score, i))
        }
        ranked.sort { $0.0 == $1.0 ? $0.1 < $1.1 : $0.0 > $1.0 }
        let result = ranked.prefix(60).map { rows[$0.1] }
        return try JSONDecoder().decode([Track].self, from: JSONSerialization.data(withJSONObject: result))
    }
}

private struct NightwellImportFilePicker: UIViewControllerRepresentable {
    let completion: (Result<URL, Error>) -> Void

    func makeCoordinator() -> Coordinator { Coordinator(completion: completion) }

    func makeUIViewController(context: Context) -> UIDocumentPickerViewController {
        let picker = UIDocumentPickerViewController(forOpeningContentTypes: [.item], asCopy: true)
        picker.allowsMultipleSelection = false
        picker.delegate = context.coordinator
        return picker
    }

    func updateUIViewController(_ controller: UIDocumentPickerViewController, context: Context) {}

    final class Coordinator: NSObject, UIDocumentPickerDelegate {
        let completion: (Result<URL, Error>) -> Void
        init(completion: @escaping (Result<URL, Error>) -> Void) { self.completion = completion }

        func documentPicker(_ controller: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]) {
            guard let url = urls.first else { return }
            guard ["json", "csv", "txt"].contains(url.pathExtension.lowercased()) else {
                completion(.failure(NSError(domain: "NightwellImport", code: 1, userInfo: [NSLocalizedDescriptionKey: "Поддерживаются JSON, CSV и TXT"])))
                return
            }
            completion(.success(url))
        }
    }
}
