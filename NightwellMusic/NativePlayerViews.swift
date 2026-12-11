import SwiftUI
import UIKit
import Combine
import AVKit
import AVFoundation
import UniformTypeIdentifiers

struct SeasonBackground: View {
    var body: some View {
        NightwellThemedBackground {
            LinearGradient(colors: [Color(white: 0.065), Color(white: 0.015), .black],
                           startPoint: .topLeading, endPoint: .bottomTrailing)
        }.ignoresSafeArea().allowsHitTesting(false)
    }
}
// Keep the gradient mounted throughout startup, buffering, pause and resume.
// Never multiply absolute time by audio energy or the play state: that causes
// huge phase jumps whenever the audio meter or the transport state changes.
struct RibbonScene: View {
    @ObservedObject private var premium = PremiumFeatureState.shared
    @EnvironmentObject private var palette: NightwellArtworkPalette
    let playing: Bool
    let flash: Int
    var active = true
    @Environment(\.scenePhase) private var scene
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @AppStorage("nw-ambient-animate-when-paused") private var animatePaused = true
    @AppStorage("nw-ambient-audio-sensitivity") private var sensitivity = 4.0
    @State private var frozenTime = Date().timeIntervalSinceReferenceDate
    @State private var phaseReference = Date().timeIntervalSinceReferenceDate
    @State private var phaseBase = 0.0
    @State private var phaseSpeed = 1.0

    var body: some View {
        TimelineView(.animation(minimumInterval: playing ? 1.0 / 20.0 : 1.0 / 12.0,
                                paused: scene != .active || reduceMotion || !active || (!playing && !animatePaused))) { tick in
            Canvas(opaque: false, rendersAsynchronously: true) { context, size in
                guard size.width > 1, size.height > 1 else { return }
                let t = reduceMotion || !active || (!playing && !animatePaused)
                    ? frozenTime : tick.date.timeIntervalSinceReferenceDate
                let colors = palette.at(ProcessInfo.processInfo.systemUptime)
                let values = playing ? NativePlayer.shared.auraLevels() : []
                let enabled = premium.allowed
                    ? [premium.preferences.aura_voice, premium.preferences.aura_low,
                       premium.preferences.aura_mid, premium.preferences.aura_high]
                    : [true, true, true, true]
                let valid = values.enumerated().map { index, value -> Double in
                    guard index < enabled.count, enabled[index], value.isFinite else { return 0 }
                    return min(1, max(0, value))
                }
                let level = valid.reduce(0, +) / Double(max(1, valid.count))
                let gain = sensitivity.isFinite ? min(4, max(0.5, sensitivity)) : 4.0
                let intensity = premium.allowed ? premium.preferences.ribbon_intensity : 1.0
                let safeIntensity = intensity.isFinite ? min(1.5, max(0.5, intensity)) : 1.0
                // Preserve the cover-based palette; legacy frequency controls now
                // affect only the energy of the current ambient gradient.
                let energy = playing ? min(1, pow(level, 0.56) * gain * 0.50 * safeIntensity) : 0.0
                let smoothTime = phaseBase + (t - phaseReference) * phaseSpeed
                draw(context: context, size: size, colors: colors, time: smoothTime, energy: energy)
            }
        }
        .onChange(of: playing) { _, value in
            if !value { frozenTime = Date().timeIntervalSinceReferenceDate }
        }
        .onChange(of: animatePaused) { _, value in
            if !value { frozenTime = Date().timeIntervalSinceReferenceDate }
        }
        .onChange(of: active) { _, value in
            if !value { frozenTime = Date().timeIntervalSinceReferenceDate }
        }
        .onAppear { updatePhaseSpeed() }
        .onChange(of: premium.allowed) { _, _ in updatePhaseSpeed() }
        .onChange(of: premium.preferences.ribbon_speed) { _, _ in updatePhaseSpeed() }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }

    private func updatePhaseSpeed() {
        let now = Date().timeIntervalSinceReferenceDate
        phaseBase += max(0, now - phaseReference) * phaseSpeed
        phaseReference = now
        let selected = premium.allowed ? premium.preferences.ribbon_speed : 1.0
        phaseSpeed = selected.isFinite ? min(1.5, max(0.5, selected)) : 1.0
    }

    private func draw(context: GraphicsContext, size: CGSize,
                      colors: NightwellArtworkColors, time: Double, energy: Double) {
        let w = Double(size.width), h = Double(size.height), scale = max(w, h)
        let primary = colors.primary.color, secondary = colors.secondary.color

        // The dark base is always painted, including the first frame and silence.
        context.fill(Path(CGRect(origin: .zero, size: size)), with: .linearGradient(
            Gradient(colors: [.init(red: 0.047, green: 0.037, blue: 0.055),
                              .init(red: 0.018, green: 0.020, blue: 0.030)]),
            startPoint: .zero, endPoint: CGPoint(x: w, y: h)))

        // Fixed angular velocity prevents audio spikes from teleporting the blobs.
        // Energy only influences their opacity a little, never their time/position.
        let phase = time.truncatingRemainder(dividingBy: 100_000) * 0.085
        for index in 0..<4 {
            let k = Double(index)
            let x = w * (0.23 + 0.17 * k + 0.115 * sin(phase + k * 1.8))
            let y = h * (0.22 + 0.17 * k + 0.115 * cos(phase * 0.76 + k))
            let center = CGPoint(x: x, y: y)
            let radius = scale * (index == 0 ? 0.72 : 0.61)
            let tint = index.isMultiple(of: 2) ? primary : secondary
            // More pronounced audio response; movement remains time-based
            // so individual audio peaks cannot teleport the gradient.
            let opacity = 0.29 + energy * 0.105
            context.fill(Path(ellipseIn: CGRect(x: x - radius, y: y - radius,
                                                 width: radius * 2, height: radius * 2)),
                         with: .radialGradient(
                            Gradient(colors: [tint.opacity(opacity),
                                              tint.opacity(opacity * 0.42),
                                              tint.opacity(opacity * 0.11), .clear]),
                            center: center, startRadius: 0, endRadius: radius))
        }
    }
}

// Quiet decorative stars are independent of the audio engine and playback state.
private struct HomeSparkles: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.scenePhase) private var scene

    var body: some View {
        TimelineView(.animation(minimumInterval: 1.0 / 15.0, paused: reduceMotion || scene != .active)) { timeline in
            Canvas(opaque: false, rendersAsynchronously: true) { context, size in
                guard size.width > 1, size.height > 1 else { return }
                let time = reduceMotion ? 0 : timeline.date.timeIntervalSinceReferenceDate
                for index in 0..<28 {
                    let seed = Double(index)
                    let x = (sin(seed * 91.71 + 1.9) * 43758.5453).truncatingRemainder(dividingBy: 1)
                    let y = (sin(seed * 37.43 + 7.1) * 12573.1341).truncatingRemainder(dividingBy: 1)
                    let px = CGFloat(x < 0 ? x + 1 : x) * size.width
                    let py = CGFloat(y < 0 ? y + 1 : y) * size.height
                    let phase = seed * 1.618
                    let shimmer = reduceMotion ? 0.55 : 0.5 + 0.5 * sin(time * (0.7 + seed.truncatingRemainder(dividingBy: 5) * 0.14) + phase)
                    let alpha = 0.09 + shimmer * 0.37
                    let radius = CGFloat(0.55 + shimmer * 0.65)
                    let point = CGPoint(x: px, y: py)
                    let bounds = CGRect(x: px - radius, y: py - radius, width: radius * 2, height: radius * 2)
                    context.fill(Path(ellipseIn: bounds), with: .color(.white.opacity(alpha)))
                    if index % 7 == 0 {
                        let glow = CGRect(x: px - 4, y: py - 4, width: 8, height: 8)
                        context.fill(Path(ellipseIn: glow), with: .radialGradient(
                            Gradient(colors: [.white.opacity(alpha * 0.25), .clear]),
                            center: point, startRadius: 0, endRadius: 4
                        ))
                    }
                }
            }
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}

// Native recognizers make a short tap independent of the hold action.
private struct HomePlaybackTouch: UIViewRepresentable {
    let tap: () -> Void
    let hold: () -> Void
    let pressed: (Bool) -> Void

    final class Coordinator: NSObject {
        var parent: HomePlaybackTouch
        private var held = false
        init(_ parent: HomePlaybackTouch) { self.parent = parent }
        @objc func down(_ sender: UIButton) { held = false; parent.pressed(true) }
        @objc func up(_ sender: UIButton) {
            parent.pressed(false)
            if !held { parent.tap() }
            held = false
        }
        @objc func cancel(_ sender: UIButton) { parent.pressed(false) }
        @objc func didHold(_ recognizer: UILongPressGestureRecognizer) {
            switch recognizer.state {
            case .began:
                held = true
                parent.pressed(true)
                parent.hold()
            case .ended, .cancelled, .failed:
                parent.pressed(false)
            default: break
            }
        }
    }
    func makeCoordinator() -> Coordinator { Coordinator(self) }
    func makeUIView(context: Context) -> UIButton {
        // UIButton delivers the normal tap directly. The hold recognizer only
        // cancels that touch after it has actually recognized a long press.
        let view = UIButton(type: .custom)
        view.backgroundColor = .clear
        view.isAccessibilityElement = false
        view.addTarget(context.coordinator, action: #selector(Coordinator.down(_:)), for: .touchDown)
        view.addTarget(context.coordinator, action: #selector(Coordinator.up(_:)), for: .touchUpInside)
        view.addTarget(context.coordinator, action: #selector(Coordinator.cancel(_:)), for: [.touchCancel, .touchUpOutside, .touchDragExit])
        let hold = UILongPressGestureRecognizer(target: context.coordinator, action: #selector(Coordinator.didHold(_:)))
        hold.minimumPressDuration = 0.55
        hold.allowableMovement = 14
        hold.cancelsTouchesInView = true
        view.addGestureRecognizer(hold)
        return view
    }
    func updateUIView(_ uiView: UIButton, context: Context) { context.coordinator.parent = self }
}

struct NativeHome: View {
    @Environment(\.nightwellAppearance) private var appearance
    let configureWave: () -> Void
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var holdingPlay = false
    @EnvironmentObject var store: MusicStore
    @Environment(\.nightwellBottomContentInset) private var bottomContentInset
    @AppStorage("nw-ambient-lyrics") private var showHomeLyrics = true
    private let clock: PlaybackClock
    @ObservedObject private var status: TrackStatus

    init(configureWave: @escaping () -> Void, clock: PlaybackClock) {
        self.configureWave = configureWave
        self.clock = clock
        _status = ObservedObject(wrappedValue: clock.status)
    }

    private func homeTitle(_ compact: Bool) -> some View {
        Text(appearance == .terminal ? "> Твой ритм" : "Твой ритм")
            .font(.system(size: compact ? 29 : 44, weight: .bold, design: appearance == .terminal ? .monospaced : .default))
            .tracking(-1.2)
            .lineLimit(1)
            .minimumScaleFactor(0.75)
            .foregroundStyle(appearance.primaryFill)
            .shadow(color: appearance == .vice ? NightwellAppearance.pink.opacity(0.35) : .clear,
                    radius: appearance == .vice ? 17 : 0)
            .multilineTextAlignment(.center)
            .frame(maxWidth: .infinity)
            .accessibilityAddTraits(.isHeader)
    }

    private func togglePlayback() {
        if clock.current == nil {
            if !store.loading { Task { await store.wave() } }
        } else {
            clock.toggle()
        }
    }

    private func requestNewWave() {
        guard !store.loading else { return }
        UIImpactFeedbackGenerator(style: .soft).impactOccurred()
        Task { await store.wave() }
    }

    private func playButton(_ compact: Bool) -> some View {
        ZStack {
            if store.loading {
                ProgressView().tint(.white).controlSize(.regular)
            } else {
                Image(systemName: status.playing ? "pause.fill" : "play.fill")
                    .font(.system(size: compact ? 25 : 31, weight: .light))
                    .foregroundStyle(.white)
            }
        }
        .frame(width: compact ? 68 : 88, height: compact ? 68 : 88)
        .frostedGlass(compact ? 34 : 44, bordered: false, intensity: 0.20)
        .overlay {
            if appearance == .vice {
                Circle().strokeBorder(
                    LinearGradient(colors: [NightwellAppearance.pink, NightwellAppearance.cyan],
                                   startPoint: .topLeading, endPoint: .bottomTrailing),
                    lineWidth: 1.6)
                    .allowsHitTesting(false)
            }
        }
        .scaleEffect(holdingPlay && !reduceMotion ? 0.94 : 1)
        .animation(reduceMotion ? nil : .easeInOut(duration: 0.16), value: holdingPlay)
        .contentShape(Circle())
        .overlay {
            HomePlaybackTouch(tap: togglePlayback, hold: requestNewWave,
                              pressed: { holdingPlay = $0 })
        }
        .onDisappear { holdingPlay = false }
        .accessibilityElement(children: .ignore)
        .accessibilityAddTraits(.isButton)
        .accessibilityLabel(store.loading ? "Подбираем" : status.playing ? "Пауза" : "Воспроизвести")
        .accessibilityHint("Удерживай для новой подборки")
        .accessibilityAction { togglePlayback() }
        .accessibilityAction(named: "Новая подборка") { requestNewWave() }
        .accessibilityAction(named: "Настроить подборку") { configureWave() }
        .anchorPreference(key: HomeCoachAnchors.self, value: .bounds) {
            HomeCoachAnchors.Value(play: $0)
        }
    }

    private var loadingCaption: some View {
        Text(store.loading ? "Подбираем…" : " ")
            .font(.caption.weight(.medium))
            .foregroundStyle(.white.opacity(0.65))
            .opacity(store.loading ? 1 : 0)
            .accessibilityHidden(!store.loading)
    }

    var body: some View {
        GeometryReader { box in
            let controlsHeight = max(0, box.size.height - bottomContentInset)
            let landscape = box.size.width > controlsHeight * 1.12 &&
                controlsHeight < 450
            Group {
                if landscape {
                    // iPhone landscape: controls on the left, karaoke on the
                    // right. Nothing is layered over the playback button.
                    HStack(alignment: .center, spacing: 18) {
                        homeTitle(true)
                            .frame(maxWidth: .infinity)
                        VStack(spacing: 8) {
                            playButton(true)
                            loadingCaption
                        }
                        if showHomeLyrics {
                            HomeLyricLine(model: store.lyrics, clock: clock, fontSize: 20)
                                .frame(maxWidth: .infinity, minHeight: 70)
                        }
                    }
                    .padding(.horizontal, 18)
                } else {
                    VStack(spacing: 22) {
                        homeTitle(false)
                        playButton(false)
                            .overlay(alignment: .bottom) {
                                loadingCaption
                                    .fixedSize()
                                    .offset(y: 27)
                                    .allowsHitTesting(false)
                            }
                    }
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .center)
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .transformAnchorPreference(key: HomeCoachAnchors.self, value: .bounds) {
                $0.home = $1
            }
            .padding(.bottom, bottomContentInset)
            .background { if appearance == .standard { HomeSparkles().allowsHitTesting(false) } }
            .contentShape(Rectangle())
            .simultaneousGesture(
                DragGesture(minimumDistance: 24, coordinateSpace: .local)
                    .onEnded { value in
                        // Only the home content receives this swipe; the
                        // dock, horizontal track gestures and tabs are untouched.
                        guard value.startLocation.y < controlsHeight else { return }
                        let dx = value.translation.width
                        let dy = value.translation.height
                        guard dy < -65, -dy > abs(dx) * 1.5 else { return }
                        UIImpactFeedbackGenerator(style: .soft).impactOccurred()
                        configureWave()
                    }
            )
        }
    }
}

struct MiniPlayer: View {
    @Environment(\.nightwellAppearance) private var appearance
    @Environment(\.terminalPalette) private var terminalPalette
    @EnvironmentObject var store: MusicStore
    let clock: PlaybackClock
    @ObservedObject private var presentation: PlaybackPresentation
    let open: () -> Void
    var compactHeight = false
    @State private var glow = false
    @Environment(\.accessibilityReduceMotion) private var reduced

    var active = true

    init(clock: PlaybackClock, open: @escaping () -> Void, compactHeight: Bool = false, active: Bool = true) {
        self.clock = clock
        self.open = open
        self.compactHeight = compactHeight
        self.active = active
        _presentation = ObservedObject(wrappedValue: clock.presentation)
    }

    var body: some View {
        GeometryReader { box in
            let compact = box.size.width < 350 || compactHeight
            HStack(spacing: compact ? 8 : 12) {
                Button(action: open) {
                    NightwellTrackSwipeCarousel(clock: clock, gap: 8, onStep: { step in
                        NightwellSwipePlayback.playAdjacent(step, clock: clock)
                    }) { candidate in
                        HStack(spacing: 7) {
                            Cover(track: candidate, origin: store.origin, cornerRadius: appearance == .terminal ? 3 : 14)
                                .frame(width: compactHeight ? 34 : 42,
                                       height: compactHeight ? 34 : 42)
                            VStack(alignment: .leading, spacing: 4) {
                                NightwellPlayerTitle(track: candidate, fallback: "Выбери трек", active: active && candidate?.id == clock.displayID)
                                    .font(.system(size: compact ? 12 : 14, weight: .semibold, design: appearance == .terminal ? .monospaced : .default))
                                    .foregroundStyle(appearance == .terminal ? terminalPalette.accent : Color.white)
                                    .lineLimit(1)
                                NightwellMarquee(candidate?.artist ?? "Nightwell Music", active: active && candidate?.id == clock.displayID)
                                    .font(.system(size: compact ? 10 : 12))
                                    .foregroundStyle(.white.opacity(0.65))
                                    .lineLimit(1)
                            }
                            .frame(maxWidth: .infinity, alignment: .leading)
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .contentShape(Rectangle())
                    }
                    .frame(height: compactHeight ? 50 : 60)
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Миниплеер, открыть или пролистать треки")
                HStack(spacing: compact ? 2 : 5) {
                    if let track = clock.displayCurrent {
                        Button { Task { await store.like(track) } } label: {
                            Image(systemName: store.likes.contains(track.id) ? "heart.fill" : "heart")
                                .font(.system(size: 19))
                                .foregroundStyle(Color.white)
                                .frame(width: 44, height: 44)
                                .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel(store.likes.contains(track.id) ? "Убрать из избранного" : "В избранное")
                    }
                    MiniPlayerProgressButton(clock: clock, compactHeight: compactHeight, active: active)
                }.buttonStyle(.plain)
            }.foregroundStyle(.white) .padding(.horizontal, 14).frame(maxWidth: .infinity, maxHeight: .infinity)
            .contentShape(Rectangle())
            .background {
                Color.clear.contentShape(Rectangle()).onTapGesture {}.accessibilityHidden(true)
            }
            .background {
                if appearance == .terminal { TerminalSurface() }
                else { RoundedRectangle(cornerRadius:32,style:.continuous).fill(.ultraThinMaterial).opacity(0.23) }
            }
            .overlay(RoundedRectangle(cornerRadius: appearance == .terminal ? 3 : 34, style: .continuous).stroke(
                LinearGradient(colors: appearance == .terminal ? [terminalPalette.accent.opacity(0.2), .clear] : appearance == .vice
                    ? [NightwellAppearance.pink.opacity(0.75), NightwellAppearance.cyan.opacity(0.42),
                       NightwellAppearance.pink.opacity(0.16)]
                    : [.white.opacity(0.34), Color.white.opacity(0.34), .white.opacity(0.14)],
                    startPoint: .topLeading, endPoint: .bottomTrailing), lineWidth: 1.1).allowsHitTesting(false))
            .clipShape(RoundedRectangle(cornerRadius: appearance == .terminal ? 3 : 34, style: .continuous))
            .shadow(color: Color.white.opacity(glow ? 0.4 : 0), radius: 18)
        }.frame(height: compactHeight ? 54 : 68)
        .animation(reduced ? nil : .spring(response: 0.32, dampingFraction: 0.82), value: clock.id)
        .task(id: clock.id) { guard !reduced, active else { return }; glow = true; try? await Task.sleep(nanoseconds: 80_000_000); guard !Task.isCancelled else { return }; withAnimation(.easeOut(duration: 0.9)) { glow = false } }
        // Swipe wins over the artwork/title tap, so it never opens the full player.
    }
}

private struct MiniPlayerProgressButton: View {
    @ObservedObject var clock: PlaybackClock
    let compactHeight: Bool
    var active = true
    @Environment(\.nightwellAppearance) private var appearance
    @Environment(\.scenePhase) private var scene
    @Environment(\.accessibilityReduceMotion) private var reduced

    var body: some View {
        TimelineView(.animation(minimumInterval: 1.0 / 15.0,
                                paused: !active || scene != .active || reduced || (!clock.playing && !clock.preparing))) { time in
            let position = PlaybackProgressPresentation.position(
                displayPosition: clock.displayPosition, duration: clock.displayDuration,
                playing: clock.playing && scene == .active,
                displayMatchesPlayback: clock.displayID == clock.id,
                livePosition: { NativePlayer.shared.lyricPlaybackPosition() })
            let fraction = PlaybackProgressPresentation.fraction(position: position, duration: clock.displayDuration)
            let buffered = clock.bufferFraction.isFinite ? min(1, max(0, clock.bufferFraction)) : 0
            Button { clock.toggle() } label: {
                ZStack {
                    Circle().fill(Color.black.opacity(0.16)).frame(width: 40, height: 40)
                    Circle().stroke(Color.white.opacity(0.22), lineWidth: 2.2)
                        .frame(width: 44, height: 44)
                    Circle()
                        .trim(from: 0, to: CGFloat(clock.preparing ? buffered : fraction))
                        .stroke(appearance == .vice || appearance == .terminal ? appearance.progressTint : Color.white.opacity(0.96),
                                style: StrokeStyle(lineWidth: 2.7, lineCap: .round))
                        .rotationEffect(.degrees(-90))
                        .frame(width: 44, height: 44)
                    if clock.preparing && buffered < 0.01 {
                        let phase = time.date.timeIntervalSinceReferenceDate
                            .truncatingRemainder(dividingBy: 1.4) / 1.4
                        Circle().trim(from: 0, to: 0.22)
                            .stroke(appearance == .vice
                                    ? appearance.progressTint.opacity(0.92) : appearance == .terminal ? appearance.progressTint : Color.white.opacity(0.92),
                                    style: StrokeStyle(lineWidth: 2.7, lineCap: .round))
                            .rotationEffect(.degrees(phase * 360 - 90))
                            .frame(width: 44, height: 44)
                            .allowsHitTesting(false)
                    }
                    Image(systemName: clock.playing ? "pause" : "play.fill")
                        .font(.system(size: 17, weight: .light))
                }
                .frame(width: compactHeight ? 42 : 48, height: compactHeight ? 42 : 48)
            }
            .accessibilityLabel(clock.playing ? "Пауза" : "Воспроизвести")
            .accessibilityValue(clock.preparing
                ? (buffered > 0 ? "Загружено \(Int((buffered * 100).rounded()))%" : "Подготовка аудио")
                : (clock.displayDuration > 0
                   ? "\(Int((fraction * 100).rounded()))% трека" : "Прогресс неизвестен"))
        }
    }
}


struct GlassSlider: View {
    @Binding var value: Double
    let range: ClosedRange<Double>
    var step: Double = 0
    var accessibilityStep: Double = 1
    let label: String
    let valueText: String
    // Optional backing layer on the same track as the playhead. Other sliders
    // keep their existing appearance with the default 0 fraction.
    var bufferedFraction: CGFloat = 0
    var preparing: Bool = false
    // Keep settings sliders unchanged, but use an unobtrusive handle on the player.
    var knobDiameter: CGFloat = 18
    var onEditingChanged: (Bool) -> Void = { _ in }
    @State private var dragging = false
    @Environment(\.scenePhase) private var scene
    @Environment(\.accessibilityReduceMotion) private var reducedMotion
    @Environment(\.nightwellAppearance) private var appearance

    private var fraction: CGFloat {
        guard range.upperBound > range.lowerBound, value.isFinite else { return 0 }
        return CGFloat(min(1, max(0, (value - range.lowerBound) / (range.upperBound - range.lowerBound))))
    }
    private func update(_ x: CGFloat, width: CGFloat) {
        let unit = Double(min(1, max(0, (x - 11) / max(1, width - 22))))
        let raw = range.lowerBound + unit * (range.upperBound - range.lowerBound)
        let rounded = step > 0 ? range.lowerBound + ((raw - range.lowerBound) / step).rounded() * step : raw
        value = min(range.upperBound, max(range.lowerBound, rounded))
    }
    var body: some View {
        GeometryReader { proxy in
            let width = max(0, proxy.size.width - 22)
            ZStack(alignment: .leading) {
                Capsule()
                    .fill(appearance == .vice
                          ? NightwellAppearance.pink.opacity(0.17) : Color.white.opacity(0.13))
                    .frame(height: dragging ? 6 : 4)
                // Actual AVPlayer cached audio, drawn BEHIND the white
                // playback progress on exactly the same horizontal track.
                if bufferedFraction > 0 {
                    Capsule()
                        .fill(appearance == .vice
                              ? NightwellAppearance.cyan.opacity(0.20) : Color.white.opacity(0.36))
                        .frame(width: width * min(1, max(0, bufferedFraction)),
                               height: dragging ? 6 : 4)
                } else if preparing {
                    // The server cannot always report how much of the first
                    // audio is ready. Show movement rather than a fake percent.
                    TimelineView(.animation(minimumInterval: 1.0 / 15.0,
                                            paused: reducedMotion || scene != .active)) { time in
                        let phase = time.date.timeIntervalSinceReferenceDate
                            .truncatingRemainder(dividingBy: 1.45) / 1.45
                        Capsule()
                            .fill(LinearGradient(
                                colors: appearance == .vice
                                    ? [.clear, NightwellAppearance.cyan.opacity(0.55), .clear]
                                    : [.clear, .white.opacity(0.48), .clear],
                                startPoint: .leading, endPoint: .trailing
                            ))
                            .frame(width: min(94, width * 0.38), height: 4)
                            .offset(x: -94 + (width + 188) * CGFloat(phase))
                            .frame(width: width, height: 4, alignment: .leading)
                            .clipped()
                    }
                    .allowsHitTesting(false)
                }
                Capsule()
                    .fill(LinearGradient(
                        colors: appearance != .standard
                            ? [appearance.progressTint.opacity(0.83), appearance.progressTint]
                            : [Color.white.opacity(0.65), Color.white],
                        startPoint: .leading, endPoint: .trailing))
                    .frame(width: width * fraction, height: dragging ? 6 : 4)
                    .shadow(color: appearance == .vice
                            ? appearance.progressTint.opacity(0.40) : .clear,
                            radius: appearance == .vice ? 4 : 0)
                Circle()
                    .fill(LinearGradient(
                        colors: appearance != .standard
                            ? [appearance.progressTint.opacity(0.84), appearance.progressTint]
                            : [.white.opacity(0.95), Color.white],
                        startPoint: .topLeading, endPoint: .bottomTrailing))
                    .frame(width: knobDiameter, height: knobDiameter)
                    .overlay(Circle().stroke(
                        appearance == .vice
                            ? NightwellAppearance.pink.opacity(0.65) : Color.white.opacity(0.45),
                        lineWidth: 0.5))
                    .shadow(color: appearance == .vice
                            ? appearance.progressTint.opacity(dragging ? 0.48 : 0.28)
                            : Color.white.opacity(dragging ? 0.35 : 0.12),
                            radius: dragging ? 5 : 2)
                    .scaleEffect(dragging ? 1.15 : 1)
                    .offset(x: width * fraction - knobDiameter / 2)
            }
            .padding(.horizontal, 11)
            .frame(height: 40)
            .contentShape(Rectangle())
            .gesture(DragGesture(minimumDistance: 0)
                .onChanged { gesture in
                    if !dragging { dragging = true; onEditingChanged(true) }
                    update(gesture.location.x, width: proxy.size.width)
                }
                .onEnded { gesture in
                    update(gesture.location.x, width: proxy.size.width)
                    dragging = false
                    onEditingChanged(false)
                })
        }
        .frame(height: 40)
        .animation(reducedMotion ? nil : .easeOut(duration: 0.16), value: dragging)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(label)
        .accessibilityValue(valueText)
        .accessibilityAdjustableAction { direction in
            onEditingChanged(true)
            switch direction {
            case .increment: value = min(range.upperBound, value + accessibilityStep)
            case .decrement: value = max(range.lowerBound, value - accessibilityStep)
            @unknown default: break
            }
            onEditingChanged(false)
        }
        .onDisappear { if dragging { dragging = false; onEditingChanged(false) } }
    }
}

// System-managed AirPlay and Bluetooth output selector.
// AVRoutePickerView owns the system route selection UI. Expand its native button
// to cover the complete capsule so tapping the device name works too.
private final class ExpandedAudioRoutePicker: AVRoutePickerView {
    override func layoutSubviews() {
        super.layoutSubviews()
        for case let button as UIButton in subviews {
            button.frame = bounds
        }
    }
}

private struct NightwellAudioRoutePicker: UIViewRepresentable {
    func makeUIView(context: Context) -> AVRoutePickerView {
        let picker = ExpandedAudioRoutePicker(frame: .zero)
        picker.prioritizesVideoDevices = false
        // Keep the real UIKit picker fully interactive; only its icon is hidden.
        picker.tintColor = .clear
        picker.activeTintColor = .clear
        picker.backgroundColor = .clear
        picker.isUserInteractionEnabled = true
        return picker
    }
    func updateUIView(_ view: AVRoutePickerView, context: Context) {}
}

private struct NightwellAudioOutputControl: View {
    @State private var output = Self.currentOutput()
    private static func currentOutput() -> String {
        let names = AVAudioSession.sharedInstance().currentRoute.outputs.map(\.portName)
        return names.isEmpty ? "iPhone" : names.joined(separator: " + ")
    }
    var body: some View {
        HStack(spacing: 5) {
            Image(systemName: "airplayaudio").font(.caption2)
            Text(output)
                .font(.system(size: 13, weight: .medium))
                .lineLimit(1)
                .minimumScaleFactor(0.75)
            Image(systemName: "chevron.down").font(.system(size: 9))
        }
        .foregroundStyle(.primary)
        .padding(.horizontal, 10)
        .frame(height: 38)
        .nightwellLiquidGlass(19)
        .frame(minHeight: 44)
        .overlay {
            NightwellAudioRoutePicker()
                .contentShape(Capsule())
                .accessibilityLabel("Устройство вывода: \(output). Изменить")
        }
        .onReceive(NotificationCenter.default.publisher(for: AVAudioSession.routeChangeNotification)) { _ in
            output = Self.currentOutput()
        }
        .onAppear { output = Self.currentOutput() }
    }
}

// Reduce the artwork to a small colour grid before enlarging it, so details
// disappear while colours keep their positions from the original image.
private struct ArtworkPaletteKey: PreferenceKey {
    static var defaultValue: [Color] = []
    static func reduce(value: inout [Color], nextValue: () -> [Color]) { value = nextValue() }
}
private struct LyricsPaletteKey: EnvironmentKey {
    static let defaultValue: [Color] = [.white, .white]
}
private extension EnvironmentValues {
    var lyricsPalette: [Color] {
        get { self[LyricsPaletteKey.self] }
        set { self[LyricsPaletteKey.self] = newValue }
    }
}

private struct ArtworkColorBackground: View {
    @Environment(\.nightwellAppearance) private var appearance
    let url: URL?
    var showsArtwork = true
    @State private var palette: UIImage?
    @State private var textColors: [Color] = []

    var body: some View {
        GeometryReader { geometry in
            if showsArtwork, let palette {
                Image(uiImage: palette)
                    .resizable()
                    .interpolation(.high)
                    .scaledToFill()
                    .frame(width: geometry.size.width, height: geometry.size.height)
                    .clipped()
                    .blur(radius: 30, opaque: true)
                    .saturation(appearance == .vice ? 1.5 : 1.0)
                    .brightness(appearance == .vice ? 0.04 : 0)
                    .overlay(Color.black.opacity(appearance == .vice ? 0.10 : 0.35))
                    .clipped()
            } else {
                Color.clear
            }
        }
        .preference(key: ArtworkPaletteKey.self, value: textColors)
        .task(id: url) {
            textColors = []
            palette = nil
            guard let url else { return }
            do {
                guard let original = await CoverImagePipeline.shared.image(for: url, maxPixel: 128),
                      !Task.isCancelled else { return }
                let format = UIGraphicsImageRendererFormat()
                format.scale = 1
                format.opaque = true
                let renderer = UIGraphicsImageRenderer(size: CGSize(width: 6, height: 6), format: format)
                let colors = renderer.image { _ in
                    original.draw(in: CGRect(x: 0, y: 0, width: 6, height: 6))
                }
                guard !Task.isCancelled else { return }
                palette = colors
                if let cgImage = original.cgImage {
                    var pixels = [UInt8](repeating: 0, count: 12)
                    pixels.withUnsafeMutableBytes { buffer in
                        if let context = CGContext(data: buffer.baseAddress, width: 3, height: 1, bitsPerComponent: 8, bytesPerRow: 12, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) {
                            context.interpolationQuality = .high
                            context.draw(cgImage, in: CGRect(x: 0, y: 0, width: 3, height: 1))
                        }
                    }
                    textColors = (0..<3).map { index in
                        let offset = index * 4
                        return Color(red: 0.55 + Double(pixels[offset]) / 255 * 0.45,
                                     green: 0.55 + Double(pixels[offset + 1]) / 255 * 0.45,
                                     blue: 0.55 + Double(pixels[offset + 2]) / 255 * 0.45)
                    }
                }
            }
        }
    }
}

private struct NightwellPresentedClip: Identifiable {
    let id = UUID()
    let url: URL
    let trackTitle: String
}

private struct FullPlayerProgress: View {
    @ObservedObject var clock: PlaybackClock
    @Binding var seeking: Bool
    let compact: Bool
    var active = true
    @State private var scrub = 0.0
    @Environment(\.scenePhase) private var scene
    @Environment(\.accessibilityReduceMotion) private var reduced

    var body: some View {
        TimelineView(.animation(minimumInterval: 1.0 / 15.0,
                                paused: !active || scene != .active || reduced || !clock.playing || seeking)) { _ in
            let duration = clock.displayDuration.isFinite && clock.displayDuration > 0 ? clock.displayDuration : 1
            let position = PlaybackProgressPresentation.position(
                displayPosition: clock.displayPosition, duration: duration,
                playing: clock.playing && scene == .active && !seeking,
                displayMatchesPlayback: clock.displayID == clock.id,
                livePosition: { NativePlayer.shared.lyricPlaybackPosition() })
            let shownPosition = seeking ? scrub : position
            let buffered = clock.bufferFraction.isFinite ? min(1, max(0, clock.bufferFraction)) : 0
            VStack(spacing: compact ? 5 : 8) {
                GlassSlider(value: Binding(get: { shownPosition }, set: { scrub = $0 }),
                            range: 0...duration, accessibilityStep: 5,
                            label: "Позиция трека", valueText: formatTime(shownPosition),
                            bufferedFraction: CGFloat(buffered), preparing: clock.preparing,
                            knobDiameter: 8) { editing in
                    if editing {
                        scrub = position
                        seeking = true
                    } else {
                        NativePlayer.shared.seek(scrub)
                        seeking = false
                    }
                }
                // During a handoff the visible metadata belongs to the next
                // item while the former stream still owns the actual playhead.
                .allowsHitTesting(clock.displayID == clock.id)
                timeLabels(position: shownPosition, duration: duration)
                    // Reset the digit transition on track changes instead of
                    // rolling the previous track's time into the new one.
                    .id(clock.displayID)
            }
        }
    }

    private func timeLabels(position: Double, duration: Double) -> some View {
        let elapsed = PlaybackProgressPresentation.displaySeconds(position)
        let remaining = duration.isFinite && position.isFinite
            ? PlaybackProgressPresentation.displaySeconds(duration - position) : 0
        let animate = active && scene == .active && !reduced && !seeking &&
            clock.displayID == clock.id
        return HStack {
            rollingTime(seconds: elapsed, remaining: false, animated: animate)
            Spacer()
            rollingTime(seconds: remaining, remaining: true, animated: animate)
        }
        .font(compact ? .caption2 : .caption)
        .foregroundStyle(.secondary)
        .monospacedDigit()
    }

    private func rollingTime(seconds: Int, remaining: Bool, animated: Bool) -> some View {
        // numericText preserves unchanged digits and automatically reverses
        // the rolling direction when the countdown decreases.
        Text((remaining ? "−" : "") + formatTime(Double(seconds)))
            .contentTransition(animated ? .numericText(value: Double(seconds)) : .identity)
            .animation(animated ? .easeInOut(duration: 0.24) : nil, value: seconds)
            .lineLimit(1)
    }
}

private struct PlayerShareSelection: Identifiable {
    let id = UUID()
    let url: URL
}

struct FullPlayer: View {
    @Environment(\.nightwellAppearance) private var appearance
    @Environment(\.terminalPalette) private var terminalPalette
    @EnvironmentObject private var togetherSession: NightwellTogetherSession
    @State private var artworkTextColors: [Color] = [.white, .white]
    @EnvironmentObject var store: MusicStore
    let clock: PlaybackClock
    @ObservedObject private var presentation: PlaybackPresentation
    @Environment(\.dismiss) private var dismiss
    @State private var lyricsFrame = CGRect.zero
    @State private var progressFrame = CGRect.zero
    @State private var swipeShare: PlayerShareSelection?
    @AppStorage(PlayerSwipeUpAction.storageKey) private var swipeUpAction = PlayerSwipeUpAction.defaultAction.rawValue
    @State private var showLyrics = false
    @State private var nativeMenuSnapshot: NightwellPlayerActionSnapshot?
    @State private var availableClipURL: URL?
    @State private var availableClipTrackID = ""
    @State private var presentedClip: NightwellPresentedClip?
    @State private var clipSearchNotice = false
    @State private var showQueue = false
    @State private var personalTool: TrackToolSelection?
    @State private var smartRepeatTrack: String?
    @State private var showSmartRepeat = false
    @State private var showSleepTimer = false
    @State private var showLyricSearch = false
    @State private var selectedArtist: ArtistSelection?
    @State private var showArtistChoices = false
    @State private var seeking = false
    @State private var hasInlineLyric = false
    @State private var repeatMode = 0
    @State private var shuffleMode = 0
    @AppStorage("nw-cover-style") private var coverStyle = "classic"
    @AppStorage("nw-player-inline-lyrics") private var playerInlineLyrics = true

    init(clock: PlaybackClock) {
        self.clock = clock
        _presentation = ObservedObject(wrappedValue: clock.presentation)
    }

    private var inlineLyricVisible: Bool {
        playerInlineLyrics && !showLyrics && clock.playing && hasInlineLyric
    }

    private func updateInlineLyricVisibility(lyrics: Lyrics?, position: Double) {
        var visible = false
        if lyrics?.synced == true, let lines = lyrics?.lines, position.isFinite {
            // Imported/cached lyrics are not required to be timestamp-sorted.
            if let current = lines.last(where: { $0.time <= position }) {
                visible = !current.text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
            }
        }
        // Word/position updates stay inside HomeLyricLine. Only appearance or
        // disappearance of the inline slot can invalidate the player layout.
        if hasInlineLyric != visible { hasInlineLyric = visible }
    }

    var body: some View {
        playerFinal
    }

    private var playerFinal: some View {
        playerSearchAndUpdates
        .confirmationDialog("Выбери исполнителя", isPresented: $showArtistChoices, titleVisibility: .visible) {
            ForEach(ArtistNames.split(clock.displayCurrent?.artist ?? ""), id: \.self) { name in
                Button(name) { selectedArtist = ArtistSelection(name: name) }
            }
        }
        .fullScreenCover(item: $selectedArtist) { artist in
            ArtistProfileView(name: artist.name, togetherSession: togetherSession).environmentObject(store)
        }
        .sheet(isPresented: $showQueue) {
            PlaybackQueue(clock: clock)
                .nightwellFeatureSheet()
                .presentationDetents([.medium, .large])
                .presentationDragIndicator(.visible)
                .presentationBackground(.clear)
        }
    }

    // Keep unrelated observer chains in short subtrees for the Swift solver.
    private var clipLookupKey: String {
        let selected = clock.displayCurrent
        return store.origin.absoluteString + "|" + (selected?.id ?? "") + "|"
            + (selected?.title ?? "") + "|" + (selected?.artist ?? "")
            + "|" + (store.account?.id ?? "")
    }

    private var playerSearchAndUpdates: some View {
        playerClipUpdates
            .onChange(of: coverStyle) { _, _ in refreshNativeMenu() }
            .onChange(of: togetherSession.joined) { _, _ in refreshNativeMenu() }
    }

    private var playerClipUpdates: some View {
        playerClipAlerts
            .task(id: clipLookupKey) {
                availableClipURL = nil
                availableClipTrackID = ""
                guard let selected = clock.displayCurrent else { return }
                let result = NightwellClipAvailabilityCache.shared.cachedClip(
                    track: selected, origin: store.origin)
                guard !Task.isCancelled, clock.displayCurrent?.id == selected.id else { return }
                availableClipTrackID = selected.id
                availableClipURL = result
                refreshNativeMenu()
            }
            .onChange(of: availableClipURL) { _, _ in refreshNativeMenu() }
    }

    private var playerClipAlerts: some View {
        playerLibraryUpdates
            .alert("Клип", isPresented: $clipSearchNotice) {
                Button("ОК", role: .cancel) { }
            } message: {
                Text("Подходящий клип пока не найден или поиск временно недоступен. Попробуй позже.")
            }
    }

    private var playerLibraryUpdates: some View {
        playerPlaybackUpdates
            .onReceive(store.$playlists.removeDuplicates(by: { previous, next in
                previous.count == next.count && zip(previous, next).allSatisfy { pair in
                    pair.0.id == pair.1.id && pair.0.name == pair.1.name
                }
            }).dropFirst().receive(on: RunLoop.main)) { _ in refreshNativeMenu() }
            .onReceive(store.$offline.removeDuplicates().dropFirst().receive(on: RunLoop.main)) { _ in
                refreshNativeMenu()
            }
    }

    private var playerPlaybackUpdates: some View {
        playerWithSheets
            .onChange(of: clock.displayCurrent?.id) { _, _ in refreshNativeMenu() }
            .onChange(of: clock.id) { _, _ in
                showSmartRepeat = false; smartRepeatTrack = nil; showLyricSearch = false
            }
            .onChange(of: store.likes) { _, _ in refreshNativeMenu() }
    }

    private var playerWithSheets: some View {
        playerLifecycle
        .sheet(item: $swipeShare) { selection in
            ShareSheet(items: [selection.url])
        }
        .sheet(isPresented: $showLyricSearch) {
            LyricSearchSheet(track: clock.current, lyrics: store.lyrics.value) { trackID, position in
                guard clock.id == trackID else { return }
                NativePlayer.shared.seek(position)
            }
            .nightwellFeatureSheet()
            .presentationDetents([.medium, .large])
        }
        .sheet(isPresented: $showSleepTimer) {
            PlaybackSleepTimerView()
                .nightwellFeatureSheet()
                .presentationDetents([.medium, .large])
                .presentationDragIndicator(.visible)
        }
        .sheet(item: $personalTool) { selection in
            TrackPersonalizationView(track: selection.track, tool: selection.tool).environmentObject(store).nightwellFeatureSheet()
        }
        .sheet(item: $presentedClip) { clip in
            NightwellClipScreen(clipURL: clip.url, title: clip.trackTitle, origin: store.origin)
        }
    }

    private var playerLifecycle: some View {
        playerGesture
        .onReceive(clock.$displayPosition) { position in
            if !showQueue { updateInlineLyricVisibility(lyrics: store.lyrics.value, position: position) }
        }
        .onReceive(store.lyrics.$value) { lyrics in
            if !showQueue { updateInlineLyricVisibility(lyrics: lyrics, position: clock.displayPosition) }
        }
        .onChange(of: showQueue) { _, open in
            if !open { updateInlineLyricVisibility(lyrics: store.lyrics.value, position: clock.displayPosition) }
        }
        .onAppear {
            refreshNativeMenu()
            let modes = NativePlayer.shared.snapshot(includeQueue: false)
            repeatMode = modes["repeat"] as? Int ?? 0
            shuffleMode = modes["shuffleMode"] as? Int ?? ((modes["shuffle"] as? Bool ?? false) ? 1 : 0)
            if store.lyrics.value == nil || store.lyrics.value?.status == "error" || store.lyrics.value?.status == "unavailable" {
                store.lyrics.select(clock.displayCurrent, api: store.api, origin: store.origin, online: store.account != nil)
            }
        }
    }

    private var playerGesture: some View {
        playerBase
        .simultaneousGesture(DragGesture(minimumDistance: 24, coordinateSpace: .global).onEnded { value in
            // Protect lyric scrolling, horizontal track changes, and scrubbing.
            // The start frame still excludes a slider drag after seeking resets.
            let blocked = showLyrics || seeking || showQueue || showSmartRepeat
                || showSleepTimer || showLyricSearch || personalTool != nil
                || presentedClip != nil || selectedArtist != nil || swipeShare != nil
                || progressFrame.contains(value.startLocation)
            guard let direction = PlayerVerticalSwipe.resolve(
                x: Double(value.translation.width), y: Double(value.translation.height),
                blocked: blocked) else { return }
            switch direction {
            case .down:
                withAnimation(.easeOut(duration: 0.24)) { dismiss() }
            case .up:
                performSwipeUp()
            }
        })
    }

    private func performSwipeUp() {
        let action = PlayerSwipeUpAction.resolve(swipeUpAction)
        switch action {
        case .share:
            guard let track = clock.displayCurrent ?? clock.current else { return }
            swipeShare = PlayerShareSelection(url: store.origin.appendingPathComponent("track/" + track.id))
        case .queue:
            showQueue = true
        case .lyrics:
            withAnimation(.easeInOut(duration: 0.24)) { showLyrics = true }
            refreshNativeMenu()
        case .favorite:
            guard let track = clock.displayCurrent ?? clock.current else { return }
            Task { await store.like(track) }
        case .sound:
            guard let track = clock.displayCurrent ?? clock.current else { return }
            personalTool = TrackToolSelection(track: track, tool: .sound)
        case .sleepTimer:
            showSleepTimer = true
        case .disabled:
            return
        }
        UIImpactFeedbackGenerator(style: .light).impactOccurred()
    }

    private var playerBase: some View {
        ZStack {
            playerBackdrop
            playerControls
        }.tint(appearance.accent)
        .environment(\.lyricsPalette, artworkTextColors)
        .onPreferenceChange(ArtworkPaletteKey.self) { colors in
            artworkTextColors = colors.isEmpty ? [.white, .white] : colors
        }
        .onPreferenceChange(PlayerLyricsFramePreference.self) { lyricsFrame = $0 }
        .onPreferenceChange(PlayerProgressFramePreference.self) { progressFrame = $0 }
    }

    @ViewBuilder private var playerBackdrop: some View {
            // Keep cover-based ambience, with a dusk layer in Vice Nights.
            if appearance == .vice {
                NightwellViceBackdrop().ignoresSafeArea()
            } else if appearance == .winter {
                NightwellWinterBackdrop().ignoresSafeArea()
            } else if appearance == .terminal {
                TerminalBackdrop(animated:!showQueue).ignoresSafeArea()
            } else {
                Color.black.ignoresSafeArea()
            }
            if !showLyrics && appearance != .terminal {
                ArtworkColorBackground(
                    url: clock.displayCurrent?.cover_url.flatMap {
                        URL(string: $0, relativeTo: store.origin)
                    },
                    showsArtwork: coverStyle != "classic"
                )
                .opacity(appearance == .vice ? 0.91 : 1)
                .ignoresSafeArea()
                .allowsHitTesting(false)

                // Immersive style keeps the full-height artwork behind the
                // controls. Classic style draws a rounded square in its slot.
                if coverStyle != "classic" {
                GeometryReader { screen in
                    let coverSide = max(screen.size.width, screen.size.height + 76)
                        * (inlineLyricVisible ? 0.96 : 1.0)
                    NightwellAnimatedCover(
                        track: clock.displayCurrent,
                        origin: store.origin,
                        side: coverSide
                    )
                    .position(x: screen.size.width / 2, y: screen.size.height / 2)
                    .frame(width: screen.size.width, height: screen.size.height)
                    .clipped()
                    .overlay {
                        LinearGradient(stops: [
                            .init(color: .black.opacity(0.16), location: 0),
                            .init(color: .clear, location: 0.27),
                            .init(color: .clear, location: 0.53),
                            .init(color: .black.opacity(0.20), location: 0.72),
                            .init(color: .black.opacity(0.77), location: 1)
                        ], startPoint: .top, endPoint: .bottom)
                    }
                }
                .ignoresSafeArea()
                .allowsHitTesting(false)
                }
            } else {
                if appearance == .standard {
                    LinearGradient(colors: [Color(white: 0.085), Color(white: 0.025), .black],
                                   startPoint: .topLeading, endPoint: .bottomTrailing)
                        .ignoresSafeArea()
                        .allowsHitTesting(false)
                }
            }
            if appearance != .terminal && (clock.displayCurrent != nil || clock.current != nil) {
                NightwellArtworkEdgeGlow(clock: clock)
                    .ignoresSafeArea()
                    .allowsHitTesting(false)
            }
            if appearance == .winter && !showQueue {
                NightwellWinterSnow().ignoresSafeArea()
            }
            if showLyrics && appearance == .standard && !showQueue { HomeSparkles().ignoresSafeArea() }
    }

    private var playerControls: some View {
        GeometryReader { viewport in
            let landscape = viewport.size.width > viewport.size.height * 1.12 &&
                viewport.size.height < 650
            if landscape {
                VStack(spacing: 6) {
                    playerHeader(compact: true)
                    HStack(alignment: .center, spacing: 12) {
                        artworkInteraction
                            .frame(width: min(viewport.size.width * 0.34, 220))
                        // Avoid stacking a full-height cover over transport
                        // controls on iPhones with short landscape viewports.
                        ScrollView(.vertical, showsIndicators: false) {
                            VStack(spacing: 8) {
                                playerTrackDetails(compact: true)
                                playerTransport(compact: true)
                                playerQuickActions(compact: true)
                                playerError
                            }
                            .frame(maxWidth: .infinity)
                            .padding(.vertical, 6)
                        }
                    }
                    .frame(maxHeight: .infinity)
                }
                .padding(.leading, max(18, viewport.safeAreaInsets.leading + 10))
                .padding(.trailing, max(18, viewport.safeAreaInsets.trailing + 10))
                .padding(.top, 14)
                .padding(.bottom, 8)
            } else {
                VStack(spacing: 14) {
                    playerHeader(compact: false)
                    artworkInteraction
                    playerTrackDetails(compact: false)
                    playerTransport(compact: false)
                    playerQuickActions(compact: false)
                    playerError
                }
                .padding(.horizontal, 26)
                .padding(.top, 12)
                .padding(.bottom, 4)
            }
        }
    }

    @ViewBuilder private func playerHeader(compact: Bool) -> some View {
                HStack {
                    Button { dismiss() } label: {
                        Image(systemName: "chevron.down")
                            .frame(width: compact ? 38 : 44, height: compact ? 38 : 44)
                            .nightwellLiquidGlass(compact ? 20 : 24)
                    }
                    Spacer()
                    NightwellAudioOutputControl()
                        .scaleEffect(compact ? 0.86 : 1)
                    Spacer()
                    tools.scaleEffect(compact ? 0.86 : 1)
                }
    }

    @ViewBuilder private var artworkInteraction: some View {
                GeometryReader { box in
                    if showLyrics {
                        SharedLyricsPanel(model: store.lyrics, clock: clock)
                            .id(clock.id)
                        .background { GeometryReader { proxy in Color.clear.preference(key: PlayerLyricsFramePreference.self, value: proxy.frame(in: .global)) } }

                    } else {
                        let inlineVisible = inlineLyricVisible
                        VStack(spacing: inlineVisible ? 6 : 0) {
                            Group {
                                if appearance == .terminal || coverStyle == "classic" ||
                                    (box.size.width > box.size.height && box.size.height < 500) {
                                    let availableHeight = max(0, box.size.height - (inlineVisible ? 62 : 0))
                                    let side = min(box.size.width, availableHeight)
                                        * (inlineVisible ? 0.90 : 0.96)
                                    NightwellTrackSwipeCarousel(clock: clock, gap: 16, onStep: { step in
                                        NightwellSwipePlayback.playAdjacent(step, clock: clock)
                                    }) { candidate in
                                        Cover(track: candidate, origin: store.origin, pixelWidth: 1024,
                                              cornerRadius: appearance == .terminal ? 4 : 24)
                                            .frame(width: side, height: side)
                                            // The GeometryReader is rectangular. Applying a
                                            // shadow to it produced dark square corner patches
                                            // outside the already rounded artwork on iPhone.
                                            // Clip the complete card instead of shadowing its
                                            // container. The ambient player backdrop supplies
                                            // depth without extra opaque corner pixels.
                                            .clipShape(RoundedRectangle(
                                                cornerRadius: appearance == .terminal ? 4 : 24, style: .continuous))
                                    }
                                    .frame(width: side, height: side)
                                } else {
                                    // Even in immersive mode, preview the adjacent
                                    // artwork while moving the finger. The cover's
                                    // ambient colors remain behind the controls.
                                    let side = min(box.size.width, box.size.height) * 0.96
                                    NightwellTrackSwipeCarousel(clock: clock, gap: 16, onStep: { step in
                                        NightwellSwipePlayback.playAdjacent(step, clock: clock)
                                    }) { candidate in
                                        Cover(track: candidate, origin: store.origin, pixelWidth: 1024,
                                              cornerRadius: appearance == .terminal ? 4 : 24)
                                            .frame(width: side, height: side)
                                            .clipShape(RoundedRectangle(
                                                cornerRadius: appearance == .terminal ? 4 : 24, style: .continuous))
                                    }
                                    .frame(width: side, height: side)
                                }
                            }
                            if inlineVisible {
                                HomeLyricLine(model: store.lyrics, clock: clock,
                                              fontSize: 19, respectsAmbientSetting: false, active: !showQueue)
                                    .frame(height: 54)
                                    .padding(.horizontal, 8)
                                    .transition(.opacity.combined(with: .offset(y: 6)))
                            }
                        }
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                        .animation(.easeInOut(duration: 0.28), value: inlineVisible)
                    }
                }
    }

    @ViewBuilder private func playerTrackDetails(compact: Bool) -> some View {
                HStack(spacing: 10) {
                    VStack(alignment: .leading, spacing: compact ? 5 : 8) {
                        if clock.offlineQueueActive {
                            Label("Оффлайн подборка", systemImage: "arrow.down.circle.fill")
                                .font(.system(size: compact ? 10 : 12, weight: .semibold))
                                .foregroundStyle(Color.white.opacity(0.83))
                                .transition(.opacity)
                                .accessibilityLabel("Оффлайн подборка")
                        }
                        NightwellPlayerTitle(track: clock.displayCurrent, fallback: "Выбери трек", active: !showQueue)
                            .font(.system(size: compact ? 17 : 20, weight: .bold, design: appearance == .terminal ? .monospaced : .default))
                            .foregroundStyle(appearance == .terminal ? terminalPalette.accent : appearance == .vice ? NightwellAppearance.gold : .white)
                            .lineLimit(1)
                        Button {
                            let artists = ArtistNames.split(clock.displayCurrent?.artist ?? "")
                            if artists.count > 1 { showArtistChoices = true }
                            else if let name = artists.first { selectedArtist = ArtistSelection(name: name) }
                        } label: {
                            HStack(spacing: 5) {
                                NightwellMarquee(clock.displayCurrent?.artist ?? "", active: !showQueue)
                                Image(systemName: "chevron.right").font(.system(size: 9, weight: .semibold))
                            }
                            .font(.system(size: 12, weight: .medium))
                            .foregroundStyle(appearance == .terminal ? terminalPalette.accent.opacity(0.76) : appearance == .vice ? NightwellAppearance.cyan.opacity(0.88) : Color.white.opacity(0.76))
                            .padding(.horizontal, 10).padding(.vertical, 5)
                            .background { if appearance == .terminal { TerminalSurface() } else { Capsule().fill(appearance == .vice ? NightwellAppearance.pink.opacity(0.09) : Color.white.opacity(0.08)) } }
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel("Открыть исполнителя")
                        .disabled(!ArtistAttribution.isKnown(clock.displayCurrent?.artist ?? ""))
                        if !store.audioQualityNotice.isEmpty {
                            Text(store.audioQualityNotice)
                                .font(.system(size: 10))
                                .foregroundStyle(.yellow.opacity(0.85))
                                .lineLimit(2)
                        }
                    }
                    Spacer(minLength: 4)
                    if let track = clock.displayCurrent {
                        Button { store.toggleRecommendationHidden(track) } label: {
                            Image(systemName: store.isRecommendationHidden(track) ? "hand.thumbsdown.fill" : "hand.thumbsdown")
                                .font(.system(size: compact ? 16 : 19))
                                .foregroundStyle(store.isRecommendationHidden(track) ? Color.white : Color.white.opacity(0.65))
                                .frame(width: compact ? 38 : 44, height: compact ? 38 : 44).nightwellLiquidGlass(compact ? 19 : 22)
                        }
                        .accessibilityLabel(store.isRecommendationHidden(track) ? "Вернуть в рекомендации" : "Не рекомендовать")
                        Button { Task { await store.like(track) } } label: {
                            Image(systemName: store.likes.contains(track.id) ? "heart.fill" : "heart")
                                .font(.system(size: compact ? 17 : 20))
                                .foregroundStyle(appearance == .vice
                                    ? NightwellAppearance.pink : .white)
                                .frame(width: compact ? 38 : 44, height: compact ? 38 : 44)
                                .nightwellLiquidGlass(compact ? 19 : 22)
                        }
                        .accessibilityLabel(store.likes.contains(track.id) ? "Убрать из избранного" : "В избранное")
                    }
                }
    }

    @ViewBuilder private func playerTransport(compact: Bool) -> some View {
        VStack(spacing: compact ? 10 : 16) {
            FullPlayerProgress(clock: clock, seeking: $seeking, compact: compact, active: !showQueue)
                .background {
                    GeometryReader { proxy in
                        Color.clear.preference(key: PlayerProgressFramePreference.self, value: proxy.frame(in: .global))
                    }
                }
            HStack(spacing: 0) {
                // Both side groups receive exactly the same flexible width.
                // The center button never shifts when the repeat badge or
                // shuffle symbol changes size.
                HStack(spacing: 0) {
                    shuffleTransportButton
                        .frame(maxWidth: .infinity)
                    stepTransportButton(-1)
                        .frame(maxWidth: .infinity)
                }
                .frame(maxWidth: .infinity)

                centralTransportButton(compact: compact)

                HStack(spacing: 0) {
                    stepTransportButton(1)
                        .frame(maxWidth: .infinity)
                    repeatControl
                        .frame(maxWidth: .infinity)
                }
                .frame(maxWidth: .infinity)
            }
            .font(.system(size: compact ? 17 : 20))
            .frame(maxWidth: .infinity, alignment: .center)
        }
    }

    private var shuffleTransportButton: some View {
        Button {
            shuffleMode = (shuffleMode + 1) % 3
            NativePlayer.shared.setShuffleMode(shuffleMode)
        } label: {
            ZStack(alignment: .topTrailing) {
                Image(systemName: "shuffle")
                if shuffleMode == 2 {
                    Image(systemName: "sparkle")
                        .font(.system(size: 9, weight: .semibold))
                        .offset(x: 4, y: -4)
                }
            }
                .foregroundStyle(shuffleMode == 0 ? Color.secondary : appearance.progressTint)
                .frame(width: 44, height: 44)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(["Перемешивание выключено", "Обычное перемешивание", "Умное перемешивание"][shuffleMode])
    }

    private func stepTransportButton(_ direction: Int) -> some View {
        Button { NativePlayer.shared.step(direction) } label: {
            Image(systemName: direction < 0 ? "backward.end" : "forward.end")
                .foregroundStyle(appearance.progressTint.opacity(appearance == .vice ? 0.92 : 1))
                .frame(width: 44, height: 44)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(direction < 0 ? "Предыдущий трек" : "Следующий трек")
    }

    private func centralTransportButton(compact: Bool) -> some View {
        Button { clock.toggle() } label: {
            Image(systemName: clock.playing ? "pause" : "play.fill")
                .font(.system(size: compact ? 21 : 25))
                .foregroundStyle(appearance == .terminal ? terminalPalette.accent : appearance.progressTint)
                .frame(width: compact ? 54 : 68, height: compact ? 54 : 68)
                .frostedGlass(compact ? 27 : 34, bordered: false, intensity: 0.20)
                .overlay {
                    if appearance == .vice {
                        Circle().strokeBorder(
                            LinearGradient(colors: [NightwellAppearance.pink.opacity(0.85),
                                                    NightwellAppearance.cyan.opacity(0.60)],
                                           startPoint: .topLeading, endPoint: .bottomTrailing),
                            lineWidth: 1.2)
                            .allowsHitTesting(false)
                    }
                }
                .contentShape(Circle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(clock.playing ? "Пауза" : "Воспроизвести")
    }

    private func cycleRepeat() {
        let next = clock.smartRepeatCount > 0 ? 0 : (clock.repeatMode + 1) % 3
        repeatMode = next
        NativePlayer.shared.modes(repeatMode: next, shuffle: shuffleMode != 0)
    }
    private func openSmartRepeat() {
        guard !clock.id.isEmpty else { return }
        smartRepeatTrack = clock.id
        UIImpactFeedbackGenerator(style: .light).impactOccurred()
        showSmartRepeat = true
    }
    private var repeatControl: some View {
        ZStack(alignment: .topTrailing) {
            Image(systemName: clock.repeatMode == 2 ? "repeat.1" : "repeat")
                .foregroundStyle(clock.repeatMode > 0 || clock.smartRepeatCount > 0
                    ? (appearance == .vice ? NightwellAppearance.cyan : .white) : .secondary)
                .frame(width: 44, height: 44)
            if clock.smartRepeatCount > 0 {
                Text(String(clock.smartRepeatCount)).font(.system(size: 9, weight: .bold, design: .rounded))
                    .padding(.horizontal, 3).padding(.vertical, 1)
                    .background(appearance.progressTint, in: Capsule()).foregroundStyle(.black)
                    .offset(x: -1, y: 1)
                    .allowsHitTesting(false)
            }
        }
        .contentShape(Rectangle())
        .gesture(LongPressGesture(minimumDuration: 0.38, maximumDistance: 12)
            .exclusively(before: TapGesture()).onEnded { value in
                switch value {
                case .first(true): openSmartRepeat()
                case .second: cycleRepeat()
                default: break
                }
            })
        .accessibilityAddTraits(.isButton)
        .accessibilityLabel("Повтор")
        .accessibilityValue(clock.smartRepeatCount > 0 ? "Осталось " + String(clock.smartRepeatCount) : (clock.repeatMode == 0 ? "Выключен" : clock.repeatMode == 2 ? "Один трек" : "Очередь"))
        .accessibilityHint("Удерживайте для умного повтора")
        .accessibilityAction { cycleRepeat() }
        .accessibilityAction(named: Text("Умный повтор")) { openSmartRepeat() }
        .popover(isPresented: $showSmartRepeat, attachmentAnchor: .rect(.bounds), arrowEdge: .bottom) {
            SmartRepeatPopover(initial: clock.smartRepeatCount > 0 ? clock.smartRepeatCount : 3) { count in
                if let id = smartRepeatTrack, id == clock.id {
                    NativePlayer.shared.setSmartRepeat(trackID: id, total: count)
                    repeatMode = 0
                }
                showSmartRepeat = false
            } cancel: { showSmartRepeat = false }
            .nightwellLiveFeatureTheme()
        }
    }

    @ViewBuilder private func playerQuickActions(compact: Bool) -> some View {
                HStack(spacing: 0) {
                    Button { withAnimation { showLyrics.toggle() } } label: { Image(systemName: "text.bubble").frame(maxWidth: .infinity, minHeight: compact ? 38 : 50) }.accessibilityLabel("Текст песни")
                    if showLyrics {
                        Button { showLyricSearch = true } label: {
                            Image(systemName: "magnifyingglass")
                                .frame(maxWidth: .infinity, minHeight: compact ? 38 : 50)
                        }
                        .accessibilityLabel("Найти строку")
                        .disabled(LyricSearch.entries(store.lyrics.value).isEmpty)
                    }
                    Button { showQueue = true } label: { Image(systemName: "list.bullet").frame(maxWidth: .infinity, minHeight: compact ? 38 : 50) }.accessibilityLabel("Очередь")
                    Button {
                        guard let track = clock.displayCurrent ?? clock.current else { return }
                        personalTool = TrackToolSelection(track: track, tool: .sound)
                    } label: {
                        Image(systemName: "slider.vertical.3")
                            .frame(maxWidth: .infinity, minHeight: compact ? 38 : 50)
                            .contentShape(Rectangle())
                    }
                    .accessibilityLabel("Звук трека")
                    .disabled(clock.displayCurrent == nil && clock.current == nil)
                }
                .font(.system(size: compact ? 17 : 20))
                .foregroundStyle(appearance == .vice
                                 ? NightwellAppearance.pink.opacity(0.96) : .white)
                .nightwellLiquidGlass(compact ? 25 : 32)
    }

    @ViewBuilder private var playerError: some View {
                if !clock.failure.isEmpty { Text(clock.failure).font(.caption).foregroundStyle(Color.white) }
    }
    private func refreshNativeMenu() {
        let selected = clock.displayCurrent
        nativeMenuSnapshot = NightwellPlayerActionSnapshot(
            track: selected,
            clipURL: availableClipTrackID == selected?.id ? availableClipURL : nil,
            playlists: store.playlists,
            recommendationHidden: selected.map { store.isRecommendationHidden($0) } ?? false,
            shareBaseURL: store.origin,
            lyricsVisible: showLyrics,
            coverStyle: coverStyle,
            downloaded: selected.map { store.isDownloaded($0) } ?? false,
            togetherJoined: togetherSession.joined
        )
    }

    private var tools: some View {
        NightwellPlayerNativeMenu(
            snapshot: nativeMenuSnapshot,
            onSleepTimer: { showSleepTimer = true },
            onTrackTools: { track, tool in personalTool = TrackToolSelection(track: track, tool: tool) },
            onSeededRhythm: { track in
                Task { await store.rhythm(around: track) }
            },
            onLyrics: {
                withAnimation { showLyrics.toggle() }
                refreshNativeMenu()
            },
            onClip: { url, track in
                if let url {
                    NativePlayer.shared.pause()
                    presentedClip = NightwellPresentedClip(url: url, trackTitle: track.title)
                } else {
                    Task {
                        let found = await NightwellClipAvailabilityCache.shared.lookup(
                            track: track, api: store.api, origin: store.origin,
                            accountID: store.account?.id, forceRefresh: true)
                        guard clock.displayCurrent?.id == track.id else { return }
                        guard let found else {
                            clipSearchNotice = true
                            return
                        }
                        availableClipTrackID = track.id
                        availableClipURL = found
                        refreshNativeMenu()
                        NativePlayer.shared.pause()
                        presentedClip = NightwellPresentedClip(url: found, trackTitle: track.title)
                    }
                }
            },
            onHide: { track in
                store.toggleRecommendationHidden(track)
                refreshNativeMenu()
            },
            onDownload: { track in
                Task {
                    if store.isDownloaded(track) {
                        await store.removeDownload(track)
                    } else {
                        await store.download([track])
                    }
                    refreshNativeMenu()
                }
            },
            onEnqueue: { track, next in
                if store.enqueue(track, next: next) {
                    UINotificationFeedbackGenerator().notificationOccurred(.success)
                }
            },
            onAddTogether: { track in
                guard togetherSession.joined else { return }
                Task { await togetherSession.add(trackID: track.id, store: store) }
            },
            onAddPlaylist: { track, list in
                Task { await store.add(track, playlist: list) }
            },
            onQuality: { _ in
                store.audioQualityNotice = "Качество изменится со следующего трека"
                Task { await store.checkAudioQualitySupport() }
            },
            onAnimationChanged: {
                refreshNativeMenu()
            }
        )
        .frame(width: 44, height: 44)
        .nightwellLiquidGlass(24)
        .accessibilityLabel("Действия с треком")
    }
}
// Preserve repeated lyric occurrences and their original timestamps.
enum LyricSearch {
    struct Entry: Identifiable, Equatable {
        let id: Int
        let text: String
        let time: Double?
    }
    static func entries(_ lyrics: Lyrics?) -> [Entry] {
        guard let lyrics else { return [] }
        if lyrics.synced == true, let lines = lyrics.lines, !lines.isEmpty {
            return lines.enumerated().compactMap { index, line in
                let text = line.text.trimmingCharacters(in: .whitespacesAndNewlines)
                guard !text.isEmpty else { return nil }
                let time = line.time.isFinite && line.time >= 0 ? line.time : nil
                return Entry(id: index, text: text, time: time)
            }
        }
        return (lyrics.plain ?? "").components(separatedBy: .newlines).enumerated().compactMap { index, value in
            let text = value.trimmingCharacters(in: .whitespacesAndNewlines)
            return text.isEmpty ? nil : Entry(id: index, text: text, time: nil)
        }
    }
    static func matching(_ entries: [Entry], query: String) -> [Entry] {
        let words = query.split(whereSeparator: { $0.isWhitespace })
        return entries.filter { entry in
            words.allSatisfy { word in
                entry.text.range(of: String(word), options: [.caseInsensitive, .diacriticInsensitive]) != nil
            }
        }
    }
}

private struct LyricSearchSheet: View {
    @Environment(\.dismiss) private var dismiss
    @Environment(\.nightwellAppearance) private var appearance
    let track: Track?
    let lyrics: Lyrics?
    let seek: (String, Double) -> Void
    @State private var query = ""
    var body: some View {
        let entries = LyricSearch.entries(lyrics)
        let matches = LyricSearch.matching(entries, query: query)
        NavigationStack {
            ScrollView(showsIndicators: false) {
                LazyVStack(alignment: .leading, spacing: 14) {
                NightwellFeatureSearchField(text: $query, placeholder: "Слово или фраза")
                if let track {
                    NightwellFeatureSection {
                        VStack(alignment: .leading, spacing: 4) {
                            NightwellMarquee(track.displayTitle).font(.headline)
                            NightwellMarquee(track.artist).font(.caption).foregroundStyle(.secondary)
                        }
                    }
                }
                NightwellFeatureSection("Строки: " + String(matches.count)) {
                    if matches.isEmpty {
                        Text("Ничего не найдено").foregroundStyle(.secondary)
                    }
                    ForEach(matches) { line in
                        if let time = line.time, let track {
                            Button {
                                seek(track.id, time)
                                dismiss()
                            } label: {
                                HStack(alignment: .top, spacing: 12) {
                                    Text(line.text).frame(maxWidth: .infinity, alignment: .leading)
                                    Text(formatTime(time)).font(.caption.monospacedDigit()).foregroundStyle(.secondary)
                                    Image(systemName: "play.fill").font(.caption).foregroundStyle(appearance.progressTint)
                                }.contentShape(Rectangle())
                            }.buttonStyle(.plain)
                        } else {
                            Text(line.text).frame(maxWidth: .infinity, alignment: .leading)
                        }
                    }
                }
                Text("Нажми на строку с таймкодом, чтобы перейти к этому моменту. В обычных текстах перемотка недоступна.")
                    .font(.caption).foregroundStyle(.secondary)
                }.padding(.horizontal, 20).padding(.vertical, 16)
            }
            .scrollDismissesKeyboard(.interactively)
            .nightwellFeatureBackdrop()
            .toolbarBackground(.hidden, for: .navigationBar)
            .navigationBarTitleDisplayMode(.inline)
            .navigationTitle("Поиск по тексту")
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button("Готово") { dismiss() } } }
            .preferredColorScheme(.dark)
        }
    }
}

private struct PlaybackSleepTimerView: View {
    @Environment(\.dismiss) private var dismiss
    @Environment(\.nightwellAppearance) private var appearance
    @State private var minutes = 30
    @State private var revision = 0

    var body: some View {
        ScrollView(showsIndicators: false) {
        VStack(spacing: 14) {
            HStack {
                Label("Таймер сна", systemImage: "moon.zzz").font(.title3.weight(.semibold))
                Spacer()
                Button("Готово") { dismiss() }
            }
            TimelineView(.periodic(from: .now, by: 1)) { context in
                let remaining = PlaybackSleepTimer.remaining(NativePlayer.shared.sleepDeadline, now: context.date)
                VStack(spacing: 6) {
                    Text(remaining > 0 ? formatTime(Double(remaining)) : "Выключен")
                        .font(.system(size: 36, weight: .semibold, design: .rounded))
                        .monospacedDigit().foregroundStyle(appearance.progressTint)
                    Text(remaining > 0 ? "До автоматической паузы" : "Музыка остановится через выбранное время")
                        .font(.caption).foregroundStyle(.secondary)
                }
            }.id(revision)
            .frame(maxWidth: .infinity).padding(14).nightwellFeatureCard(20)
            HStack(spacing: 8) {
                ForEach([15, 30, 45, 60], id: \.self) { value in
                    Button { minutes = value } label: {
                        Text(String(value) + " мин")
                            .font(.subheadline.weight(.medium))
                            .frame(maxWidth: .infinity, minHeight: 40)
                            .foregroundStyle(minutes == value ? appearance.accent : Color.white)
                            .nightwellFeatureCard(20, selected: minutes == value)
                    }.buttonStyle(.plain)
                }
            }
            Stepper("Время: " + String(minutes) + " мин", value: $minutes, in: 1...180)
            Button {
                NativePlayer.shared.setSleepTimer(minutes: minutes)
                revision += 1
            } label: {
                Text("Запустить таймер").font(.subheadline.weight(.semibold))
                    .frame(maxWidth: .infinity, minHeight: 44)
            }.buttonStyle(NightwellFeatureButtonStyle(primary: true))
            Button("Выключить таймер", role: .destructive) {
                NativePlayer.shared.cancelSleepTimer()
                revision += 1
            }
        }
        .padding(22)
        }.frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .nightwellFeatureBackdrop()
        .preferredColorScheme(.dark)
    }
}

func formatTime(_ seconds: Double) -> String { let value = PlaybackProgressPresentation.displaySeconds(seconds); return String(format: "%d:%02d", value / 60, value % 60) }

struct PlaybackQueue: View {
    @Environment(\.nightwellAppearance) private var appearance
    @EnvironmentObject var store: MusicStore
    @Environment(\.dismiss) private var dismiss
    let clock: PlaybackClock
    @ObservedObject private var presentation: PlaybackPresentation
    @AppStorage("nw-depth-queue") private var depthQueue = true
    @State private var editingQueue = false
    @State private var saveQueuePrompt = false
    @State private var queuePlaylistName = ""
    @State private var queueSaving = false
    @State private var queueMessage = ""
    @State private var clearQueuePrompt = false
    private var upcoming: [Track] {
        guard currentIndex >= 0 else { return [] }
        return Array(clock.queue.dropFirst(currentIndex + 1))
    }

    init(clock: PlaybackClock) {
        self.clock = clock
        _presentation = ObservedObject(wrappedValue: clock.queuePresentation)
    }

    private var currentIndex: Int { clock.currentIndex ?? -1 }

    var body: some View {
        GeometryReader { viewport in
            let compact = viewport.size.height < 570
            ZStack {
            NightwellThemedBackground {
                LinearGradient(colors: [Color(white: 0.09), Color(white: 0.025), .black],
                               startPoint: .topLeading, endPoint: .bottomTrailing)
            }
            .ignoresSafeArea()

            VStack(spacing: compact ? 8 : 14) {
                HStack(alignment: .center, spacing: 4) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text(clock.offlineQueueActive ? "Офлайн-подборка" : "Очередь")
                            .font(.system(size: compact ? 24 : 28, weight: .bold))
                            .foregroundStyle(.white)
                            .accessibilityAddTraits(.isHeader)
                        Text("Треков: \(clock.queue.count)")
                            .font(.subheadline)
                            .monospacedDigit()
                            .foregroundStyle(.secondary)
                    }
                    Spacer(minLength: 4)
                    Menu {
                        Button(editingQueue ? "Готово" : "Редактировать очередь",
                               systemImage: editingQueue ? "checkmark" : "list.bullet") {
                            editingQueue.toggle()
                        }
                        Button("Сохранить в плейлист", systemImage: "plus.square.on.square") {
                            queuePlaylistName = ""; saveQueuePrompt = true
                        }.disabled(currentIndex < 0 || queueSaving || store.account == nil)
                        Button("Удалить все следующие треки", systemImage: "trash", role: .destructive) {
                            clearQueuePrompt = true
                        }.disabled(upcoming.isEmpty || clock.offlineQueueActive)
                    } label: {
                        Image(systemName: "ellipsis").font(.system(size: 17, weight: .medium))
                            .frame(width: 44, height: 44)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Действия с очередью")
                    Button { dismiss() } label: {
                        Image(systemName: "xmark")
                            .font(.system(size: 17, weight: .medium))
                            .frame(width: 44, height: 44)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Закрыть очередь")
                }

                ScrollViewReader { reader in
                    ScrollView(showsIndicators: false) {
                        VStack(spacing: compact ? 4 : 10) {
                            if depthQueue && !editingQueue {
                                if !clock.queue.isEmpty {
                                    NightwellQueueDeck(
                                        queue: clock.queue,
                                        currentIndex: currentIndex,
                                        origin: store.origin,
                                        compact: compact,
                                        availableHeight: viewport.size.height
                                    )
                                    .padding(.top, compact ? 8 : 20)
                                    .padding(.bottom, compact ? 8 : 24)
                                } else {
                                    Text("Следующих треков пока нет")
                                        .font(.subheadline)
                                        .foregroundStyle(.secondary)
                                        .frame(maxWidth: .infinity)
                                        .padding(.vertical, 42)
                                }
                            } else {
                                LazyVStack(spacing: 2) {
                                    if clock.queue.isEmpty {
                                        Text("Выбери трек, и здесь появится твоя музыка")
                                            .foregroundStyle(.secondary)
                                            .padding(.vertical, 40)
                                    }
                                    ForEach(clock.queue.indices, id: \.self) { index in
                                        let track = clock.queue[index]
                                        VStack(alignment: .leading, spacing: 4) {
                                            if index == currentIndex {
                                                Text("Сейчас играет")
                                                    .font(.subheadline.weight(.semibold))
                                                    .foregroundStyle(.secondary)
                                                    .accessibilityAddTraits(.isHeader)
                                                    .padding(.leading, 8)
                                            } else if index == currentIndex + 1 {
                                                Text("Дальше")
                                                    .font(.subheadline.weight(.semibold))
                                                    .foregroundStyle(.secondary)
                                                    .accessibilityAddTraits(.isHeader)
                                                    .padding(.leading, 8)
                                                    .padding(.top, 8)
                                            }
                                            queueTrackRow(track, index: index)
                                        }
                                        .id(index)
                                    }
                                }
                                .padding(.top, 4)
                            }
                        }
                        .frame(maxWidth: .infinity)
                        .padding(.bottom, 8)
                    }
                    .onAppear {
                        if (!depthQueue || editingQueue) && currentIndex >= 0 {
                            reader.scrollTo(currentIndex, anchor: .top)
                        }
                    }
                }

                // Keep the compact instructions below the scrolling queue,
                // within the sheet's safe area. They must not be clipped
                // by the scroll viewport on the medium detent.
                if !queueMessage.isEmpty {
                    Text(queueMessage).font(.caption).foregroundStyle(.secondary)
                }
                if queueSaving { ProgressView("Сохраняем очередь…").font(.caption) }
                if compact && depthQueue && !editingQueue && !clock.queue.isEmpty {
                    Text("Тап: играть · удержание: следующим\nСвайп: листать очередь")
                        .font(.system(size: 10, weight: .medium))
                        .foregroundStyle(Color.white.opacity(0.62))
                        .multilineTextAlignment(.center)
                        .lineSpacing(2)
                        .fixedSize(horizontal: false, vertical: true)
                        .frame(maxWidth: .infinity)
                        .padding(.horizontal, 10)
                        .padding(.bottom, 2)
                        .accessibilityLabel("Тап: играть сейчас. Удержание: следующим. Свайп: листать очередь.")
                }
            }
            .padding(.horizontal, 20)
            .padding(.top, compact ? 14 : 20)
            .padding(.bottom, compact ? 8 : 12)
        }
        .tint(appearance.accent)
        .foregroundStyle(nightwellText)
        }
        .alert("Сохранить очередь", isPresented: $saveQueuePrompt) {
            TextField("Название плейлиста", text: $queuePlaylistName)
            Button("Отмена", role: .cancel) {}
            Button("Сохранить") {
                let name = queuePlaylistName
                guard !name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
                      currentIndex >= 0 else { return }
                let tracks = Array(clock.queue.dropFirst(currentIndex))
                queueSaving = true; queueMessage = ""
                Task {
                    let success = await store.saveQueueAsPlaylist(tracks, name: name)
                    queueSaving = false
                    queueMessage = success ? "Очередь сохранена" : "Не удалось полностью подтвердить сохранение"
                }
            }
        } message: { Text("Сохраняются текущий и следующие треки. История не включается.") }
        .confirmationDialog("Удалить следующие треки?", isPresented: $clearQueuePrompt, titleVisibility: .visible) {
            Button("Удалить", role: .destructive) {
                if !store.removeUpcomingTracks(Set(upcoming.map(\.id))) { queueMessage = "Дождись переключения трека." }
            }
            Button("Отмена", role: .cancel) {}
        } message: { Text("Текущий трек продолжит играть. В режиме «Твой ритм» рекомендации могут снова пополнить очередь.") }
    }

    private func queueTrackRow(_ track: Track, index: Int) -> some View {
        let canRemove = editingQueue && currentIndex >= 0 && index > currentIndex
        let canMove = !editingQueue && currentIndex >= 0 && index > currentIndex + 1
        let symbol: String? = canRemove ? "minus.circle.fill" :
            (canMove ? "text.line.first.and.arrowtriangle.forward" : nil)
        return NativeTrackRow(
            track: track, queue: clock.queue,
            status: clock.status, playlist: nil,
            onPlay: { NativePlayer.shared.playQueueTrackNow(trackID: track.id) },
            quiet: true, queueControlSlot: true,
            queueControlSymbol: symbol,
            queueControlLabel: canRemove ? "Убрать из очереди " + track.title : "Играть следующим",
            queueControlAction: {
                if canRemove {
                    queueMessage = store.removeUpcomingTracks([track.id]) ? "" : "Дождись переключения трека."
                } else if canMove {
                    NativePlayer.shared.playNextFromQueue(at: index)
                }
            }
        )
    }
}

private struct PlayerProgressFramePreference: PreferenceKey {
    static var defaultValue: CGRect = .zero
    static func reduce(value: inout CGRect, nextValue: () -> CGRect) { value = nextValue() }
}

private struct PlayerLyricsFramePreference: PreferenceKey {
    static var defaultValue: CGRect = .zero
    static func reduce(value: inout CGRect, nextValue: () -> CGRect) { value = nextValue() }
}

private struct NightwellSyncedLyricsRows: View {
    let lines: [Lyrics.Line]
    let position: Double
    let active: Int
    let kinetic: Bool
    let onSeek: (Int, Double) -> Void

    private var repetitionCounts: [String: Int] {
        Dictionary(
            lines.map { ($0.text.trimmingCharacters(in: .whitespacesAndNewlines).lowercased(), 1) },
            uniquingKeysWith: +
        )
    }

    var body: some View {
        let counts = repetitionCounts
        ForEach(Array(lines.enumerated()), id: \.offset) { index, line in
            Button {
                onSeek(index, line.time)
            } label: {
                NightwellKineticLyricLine(
                    text: line.text,
                    start: line.time,
                    end: index + 1 < lines.count ? lines[index + 1].time : line.time + 4,
                    position: position,
                    active: index == active,
                    enabled: kinetic,
                    chorus: (counts[line.text.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()] ?? 0) >= 2,
                    timedWords: line.words
                )
                .equatable()
                .frame(maxWidth: .infinity, minHeight: 44)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Перейти к строке: " + line.text)
            .id(index)
        }
    }
}

struct LyricsView: View {
    @Environment(\.lyricsPalette) private var artworkColors
    private var artworkGradient: LinearGradient { LinearGradient(colors: artworkColors, startPoint: .leading, endPoint: .trailing) }
    let lyrics: Lyrics?
    let position: Double
    @State private var resumeFollowingAt = Date.distantPast
    @State private var followingPlayback = true
    // A lightweight position poll runs only while the lyrics view is mounted.
    // The regular 500ms player refresh remains unchanged for every other screen.
    @State private var lyricPosition: Double?
    @AppStorage("nw-kinetic-lyrics") private var kineticLyrics = true
    private var currentLyricPosition: Double { lyricPosition ?? position }
    var active: Int { (lyrics?.lines ?? []).lastIndex { $0.time <= currentLyricPosition } ?? -1 }
    var body: some View {
        ScrollViewReader { reader in
            ScrollView(showsIndicators: true) {
                LazyVStack(alignment: .center, spacing: 25) {
                    if let lyrics {
                        if lyrics.synced == true, let lines = lyrics.lines {
                            NightwellSyncedLyricsRows(
                                lines: lines,
                                position: currentLyricPosition,
                                active: active,
                                kinetic: kineticLyrics
                            ) { index, time in
                                NativePlayer.shared.seek(max(0, time))
                                followingPlayback = true
                                withAnimation(.easeInOut(duration: 0.2)) {
                                    reader.scrollTo(index, anchor: .center)
                                }
                            }
                        } else {
                            Text(lyrics.plain ?? lyrics.message ?? (lyrics.searching ? "Ищем текст…" : "Текст пока не найден"))
                                .font(.system(size: 21, weight: .semibold))
                                .foregroundStyle(Color.white)
                                .multilineTextAlignment(.center)
                                .lineSpacing(10)
                        }
                        if let source = lyrics.source, !source.isEmpty,
                           !NightwellProviderPresentation.containsMusicProvider(source) {
                            Text(source).font(.caption).foregroundStyle(.secondary)
                        }
                    } else { ProgressView("Ищем текст…") }
                }
                .padding(.horizontal, 24)
                .padding(.vertical, 32)
                .frame(maxWidth: .infinity)
            }
            .simultaneousGesture(DragGesture(minimumDistance: 4)
                .onChanged { _ in
                    if followingPlayback {
                        followingPlayback = false
                        resumeFollowingAt = .distantFuture
                    }
                }
                .onEnded { _ in
                    followingPlayback = false
                    resumeFollowingAt = Date().addingTimeInterval(8)
                })
            .task(id: resumeFollowingAt) {
                guard resumeFollowingAt != .distantFuture, resumeFollowingAt > Date() else { return }
                let delay = max(0, resumeFollowingAt.timeIntervalSinceNow)
                try? await Task.sleep(nanoseconds: UInt64(delay * 1_000_000_000))
                guard !Task.isCancelled else { return }
                followingPlayback = true
            }
            .task {
                // Separate lightweight lyric clock avoids accelerating the
                // whole player UI, artwork, networking and background timers.
                while !Task.isCancelled {
                    let live = NativePlayer.shared.lyricPlaybackPosition()
                    if live.isFinite && live >= 0,
                       lyricPosition == nil || abs(live - (lyricPosition ?? 0)) >= 0.035 {
                        lyricPosition = live
                    }
                    try? await Task.sleep(nanoseconds: 160_000_000)
                }
            }
            .onAppear { if active >= 0 { DispatchQueue.main.async { reader.scrollTo(active, anchor: .center) } } }
            .onChange(of: followingPlayback) { _, following in
                guard following, active >= 0 else { return }
                withAnimation(.easeInOut(duration: 0.4)) { reader.scrollTo(active, anchor: .center) }
            }
            .onChange(of: active) { _, next in
                guard next >= 0, followingPlayback else { return }
                withAnimation(.easeInOut(duration: 0.3)) { reader.scrollTo(next, anchor: .center) }
            }
        }
    }
}

struct AuthSheet: View {
    @Environment(\.nightwellAppearance) private var appearance
    let close: () -> Void
    var required = false
    var onSuccess: ((Bool) -> Void)? = nil
    @State private var revealPassword = false
    @EnvironmentObject var store: MusicStore
    @State private var email = ""
    @State private var password = ""
    @State private var code = ""
    @State private var register = false
    @State private var busy = false
    @State private var failure = ""
    @State private var success: Bool? = nil
    @State private var checkVisible = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private var verifying: Bool { store.emailChallenge != nil }
    private var cannotSubmit: Bool {
        busy || (verifying ? code.count != 6 : email.isEmpty || password.isEmpty)
    }

    private var successScreen: some View {
        VStack(spacing: 22) {
            ZStack {
                Circle().fill(appearance.accent.opacity(0.12)).frame(width: 112, height: 112)
                Circle().strokeBorder(appearance.accent.opacity(0.65), lineWidth: 2).frame(width: 112, height: 112)
                Image(systemName: "checkmark")
                    .font(.system(size: 46, weight: .semibold))
                    .foregroundStyle(appearance.accent)
                    .scaleEffect(checkVisible ? 1 : 0.35)
                    .opacity(checkVisible ? 1 : 0)
            }
            Text(success == true ? "Регистрация прошла успешно" : "Вход выполнен успешно")
                .font(.system(size: 28, weight: .bold))
                .multilineTextAlignment(.center)
            Text(success == true ? "Добро пожаловать в Nightwell Music" : "Приятного прослушивания")
                .font(.subheadline)
                .foregroundStyle(.secondary)
                .multilineTextAlignment(.center)
        }
        .padding(28)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .transition(.opacity)
        .task {
            withAnimation(reduceMotion ? nil : .spring(response: 0.5, dampingFraction: 0.65)) { checkVisible = true }
            do { try await Task.sleep(nanoseconds: 1_800_000_000) } catch { return }
            if let onSuccess { onSuccess(success == true) }
            else { close() }
        }
    }

    var body: some View {
        Group {
        if success != nil { successScreen }
        else {
        GeometryReader { geo in
            ScrollView(showsIndicators: false) {
                VStack(alignment: .leading, spacing: 24) {
                    HStack {
                        Spacer()
                        if !required {
                            Button(action: close) {
                                Image(systemName: "xmark")
                                    .font(.system(size: 15, weight: .semibold))
                                    .frame(width: 44, height: 44)
                                    .nightwellLiquidGlass(22)
                            }
                            .buttonStyle(.plain)
                            .disabled(busy)
                            .accessibilityLabel("Закрыть")
                        }
                    }
                    .frame(minHeight: 44)
                    VStack(spacing: 14) {
                        Image("CurrentMusicLogo").resizable().scaledToFit().frame(width: 144, height: 144)
                        Text("Nightwell Music")
                            .font(.system(size: 15, weight: .semibold))
                            .tracking(2)
                            .foregroundStyle(.secondary)
                        Text(verifying ? "Проверь почту" : register ? "Создать аккаунт" : "С возвращением")
                            .font(.system(size: 32, weight: .bold))
                            .multilineTextAlignment(.center)
                        Text(verifying ? "Введи код из письма Nightwell Music" : register ? "Твоя музыка начинается здесь" : "Войди, чтобы продолжить слушать")
                            .font(.subheadline).foregroundStyle(.secondary)
                            .multilineTextAlignment(.center)
                    }
                    .frame(maxWidth: .infinity)
                    .padding(.bottom, 12)
                VStack(spacing: 14) {
                    if let challenge = store.emailChallenge {
                        Text("Письмо отправлено на " + challenge.email_hint)
                            .font(.subheadline).frame(maxWidth: .infinity, alignment: .leading)
                        TextField("Код из 6 цифр", text: $code)
                            .keyboardType(.numberPad).textContentType(.oneTimeCode)
                            .textInputAutocapitalization(.never).autocorrectionDisabled()
                            .font(.title2.monospacedDigit()).padding(15)
                            .background(.white.opacity(0.07), in: RoundedRectangle(cornerRadius: 16))
                            .accessibilityIdentifier("email-verification-code")
                            .onChange(of: code) { _, value in
                                code = String(value.filter { $0.isASCII && $0.isNumber }.prefix(6))
                            }
                        TimelineView(.periodic(from: .now, by: 1)) { context in
                            let remaining = PlaybackProgressPresentation.displaySeconds(ceil(challenge.resend_at - context.date.timeIntervalSince1970))
                            VStack(alignment: .leading, spacing: 10) {
                                Text(context.date.timeIntervalSince1970 < challenge.expires_at
                                     ? "Код действует 10 минут. Если письма нет, проверь спам."
                                     : "Код истёк. Начни вход заново.")
                                    .font(.footnote).foregroundStyle(.secondary)
                                Button(remaining > 0 ? "Повторить через \(remaining) с" : "Отправить код ещё раз") {
                                    guard !busy else { return }
                                    busy = true
                                    Task {
                                        await store.resendEmailCode()
                                        failure = store.error ?? ""
                                        store.error = nil
                                        code = ""
                                        busy = false
                                    }
                                }.disabled(busy || remaining > 0 || context.date.timeIntervalSince1970 >= challenge.expires_at)
                            }
                        }
                    } else {
                        VStack(alignment: .leading, spacing: 7) {
                            Text("Email").font(.caption.weight(.semibold)).foregroundStyle(.secondary)
                            TextField("name@example.com", text: $email)
                                .keyboardType(.emailAddress).textContentType(.username)
                                .autocorrectionDisabled().textInputAutocapitalization(.never)
                                .padding(15).background(.white.opacity(0.07), in: RoundedRectangle(cornerRadius: 16))
                        }
                        VStack(alignment: .leading, spacing: 7) {
                            Text("Пароль").font(.caption.weight(.semibold)).foregroundStyle(.secondary)
                            HStack(spacing: 10) {
                                Group {
                                    if revealPassword { TextField("Пароль", text: $password) }
                                    else { SecureField("Пароль", text: $password) }
                                }
                                .textContentType(register ? .newPassword : .password)
                                .textInputAutocapitalization(.never)
                                .autocorrectionDisabled()
                                Button { revealPassword.toggle() } label: {
                                    Image(systemName: revealPassword ? "eye.slash" : "eye")
                                        .foregroundStyle(.secondary)
                                        .frame(width: 44, height: 44)
                                }
                                .buttonStyle(.plain)
                                .accessibilityLabel(revealPassword ? "Скрыть пароль" : "Показать пароль")
                            }
                            .padding(.leading, 15).padding(.trailing, 4)
                            .frame(minHeight: 52)
                            .background(.white.opacity(0.07), in: RoundedRectangle(cornerRadius: 16))
                        }
                    }
                }.disabled(busy)
                if !failure.isEmpty {
                    Text(failure).font(.subheadline).foregroundStyle(.white).padding(14)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(Color.white.opacity(0.10), in: RoundedRectangle(cornerRadius: 16))
                }
                Button {
                    guard !cannotSubmit else { return }
                    busy = true
                    failure = ""
                    Task {
                        let wasRegistration = store.emailChallenge?.action == "register" || (store.emailChallenge == nil && register)
                        let ok: Bool
                        if verifying { ok = await store.confirmEmailCode(code) }
                        else { ok = await store.authenticate(email: email, password: password, register: register) }
                        busy = false
                        if verifying { password = "" }
                        if ok {
                            password = ""; code = ""
                            withAnimation(reduceMotion ? nil : .easeInOut(duration: 0.28)) { success = wasRegistration }
                        }
                        else { failure = store.error ?? ""; store.error = nil }
                    }
                } label: {
                    HStack {
                        Spacer()
                        if busy { ProgressView().tint(.black) }
                        Text(verifying ? "Подтвердить код" : register ? "Создать аккаунт" : "Войти").font(.headline)
                        Spacer()
                    }.frame(height: 54).foregroundStyle(Color.black)
                        .background(appearance == .vice ? NightwellAppearance.pink : Color.white,
                                    in: RoundedRectangle(cornerRadius: 18))
                }.disabled(cannotSubmit).opacity(cannotSubmit ? 0.5 : 1)
                Button(verifying ? "Изменить данные" : register ? "Уже есть аккаунт? Войти" : "Нет аккаунта? Создать") {
                    withAnimation(.easeInOut(duration: 0.2)) {
                        if verifying { store.emailChallenge = nil; code = ""; password = "" }
                        else { register.toggle() }
                        failure = ""
                    }
                }.disabled(busy).font(.subheadline.weight(.semibold)).foregroundStyle(Color.white)
                    .frame(maxWidth: .infinity)
                }
                .frame(maxWidth: 440)
                .padding(.horizontal, 28)
                .padding(.bottom, 32)
                .frame(minHeight: geo.size.height, alignment: .center)
                .frame(maxWidth: .infinity)
            }
            .scrollDismissesKeyboard(.interactively)
        }
        }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background {
            ZStack {
                Color.black
                if appearance == .vice { NightwellViceBackdrop() }
                else if appearance == .winter { NightwellWinterBackdrop() }
                else if appearance == .terminal { TerminalBackdrop() }
                else {
                    RadialGradient(colors: [.white.opacity(0.10), .clear],
                                   center: .top, startRadius: 0, endRadius: 380)
                }
            }.ignoresSafeArea()
        }
        .foregroundStyle(.white)
        .tint(appearance.accent)
        .onDisappear { store.emailChallenge = nil; code = ""; password = ""; revealPassword = false }
    }
}

struct NativeSettings: View {
    @Environment(\.nightwellAppearance) private var appearance
    @ObservedObject private var premium = PremiumFeatureState.shared
    let close: () -> Void
    @EnvironmentObject var store: MusicStore
    @Environment(\.dismiss) private var dismiss
    @AppStorage("nw-transition-seconds") private var transition = 0.0
    @AppStorage("nw-stream-buffer-seconds") private var streamBufferSeconds = 0.0
    @AppStorage("nw-equal-volume") private var equalVolume = 100.0
    @AppStorage("nw-keep-current-until-ready") private var keepCurrentUntilNextReady = true
    @AppStorage("nw-ambient-lyrics") private var ambientLyrics = true
    @AppStorage("nw-player-inline-lyrics") private var playerInlineLyrics = true
    @AppStorage("nw-cover-style") private var coverStyle = "classic"
    @AppStorage("nw-depth-queue") private var depthQueue = true
    @AppStorage(PlayerSwipeUpAction.storageKey) private var swipeUpAction = PlayerSwipeUpAction.defaultAction.rawValue
    @AppStorage("nw-kinetic-lyrics") private var kineticLyrics = true
    @AppStorage(NightwellAppearance.storageKey) private var themeID = NightwellAppearance.standard.rawValue
    @AppStorage(NavigationLayout.storageKey) private var navigationLayout = NavigationLayout.belowPlayer
    @AppStorage("nw-collection-track-cards") private var trackCards = false
    @State private var playbackDiagnostics = "Нет данных о запуске"
    @State private var generalEqualizerPresented = false
    @Environment(\.dynamicTypeSize) private var dynamicTypeSize
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private enum SettingsPage: String, CaseIterable {
        case themes = "Темы"
        case customization = "Кастомизация"
        case playback = "Воспроизведение"
        case about = "О приложении"

        var icon: String {
            switch self {
            case .themes: return "paintpalette"
            case .customization: return "slider.horizontal.3"
            case .playback: return "waveform"
            case .about: return "info.circle"
            }
        }
        var subtitle: String {
            switch self {
            case .themes: return "Стандартная, Vice Nights, Winter Edition и Terminal"
            case .customization: return "Вкладки, обложки, жесты, очередь и текст"
            case .playback: return "Звук, буфер, громкость и офлайн"
            case .about: return "Версия и сведения о сборке"
            }
        }
    }
    @State private var activePage: SettingsPage?
    init(close: @escaping () -> Void, startOnThemes: Bool = false) {
        self.close = close
        _activePage = State(initialValue: startOnThemes ? .themes : nil)
    }
    private var buildCaption: String {
        let info = Bundle.main.infoDictionary ?? [:]
        let version = info["CFBundleShortVersionString"] as? String ?? ""
        let number = info["CFBundleVersion"] as? String ?? ""
        let revision = String((info["NWSourceCommit"] as? String ?? "local").prefix(7))
        return "Nightwell Music \(version) (\(number)) · \(revision)"
    }
    @ViewBuilder
    private func pageContents(for page: SettingsPage) -> some View {
        switch page {
        case .themes:
            VStack(alignment: .leading, spacing: 14) {
                Text("Выбери оформление. Тема сохраняется и применяется сразу.")
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
                LazyVGrid(columns: Array(repeating: GridItem(.flexible(minimum: 0), spacing: 14, alignment: .top),
                                         count: dynamicTypeSize.isAccessibilitySize ? 1 : 2),
                          alignment: .leading, spacing: 16) {
                    ForEach(NightwellAppearance.allCases) { option in
                        Button {
                            withAnimation(reduceMotion ? nil : .easeInOut(duration: 0.25)) {
                                themeID = option.rawValue
                            }
                        } label: {
                            VStack(alignment: .leading, spacing: 7) {
                                NightwellThemePreview(appearance: option)
                                    .frame(height: 130)
                                    .clipShape(RoundedRectangle(cornerRadius: 16, style: .continuous))
                                    .overlay {
                                        if themeID == option.rawValue {
                                            RoundedRectangle(cornerRadius: 16, style: .continuous)
                                                .strokeBorder(option.accent, lineWidth: 1.5)
                                                .allowsHitTesting(false)
                                        }
                                    }
                                HStack(spacing: 3) {
                                    Text(option.title)
                                        .font(.subheadline.weight(.semibold))
                                        .lineLimit(2)
                                        .minimumScaleFactor(0.8)
                                    Spacer(minLength: 1)
                                    if themeID == option.rawValue {
                                        Image(systemName: "checkmark.circle.fill")
                                            .foregroundStyle(option.accent)
                                    }
                                }
                                Text(option.subtitle)
                                    .font(.caption)
                                    .foregroundStyle(.secondary)
                                    .multilineTextAlignment(.leading)
                                    .fixedSize(horizontal: false, vertical: true)
                                    .frame(maxWidth: .infinity, alignment: .topLeading)
                            }
                            .frame(maxWidth: .infinity, alignment: .topLeading)
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .frame(maxWidth: .infinity, alignment: .top)
                        .accessibilityLabel("Тема " + option.title)
                        .accessibilityAddTraits(themeID == option.rawValue ? .isSelected : [])
                    }
                }
                if themeID == NightwellAppearance.terminal.rawValue { TerminalSettings() }
                Text("Выбранная тема не влияет на качество звука.")
                    .font(.system(size: 11))
                    .foregroundStyle(.white.opacity(0.55))
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        case .customization:
                VStack(alignment: .leading, spacing: 12) {
                    sectionHeading("Навигация", icon: "rectangle.bottomthird.inset.filled")
                    Menu {
                        ForEach(NavigationLayout.allCases) { layout in
                            Button { navigationLayout = layout } label: {
                                Label(layout.title, systemImage: navigationLayout == layout ? "checkmark" : "rectangle")
                            }
                        }
                    } label: {
                        HStack(spacing: 8) {
                            Text("Вкладки").foregroundStyle(.white)
                            Spacer(minLength: 4)
                            Text(navigationLayout.title).foregroundStyle(.secondary)
                                .multilineTextAlignment(.trailing)
                            Image(systemName: "chevron.down").font(.caption).foregroundStyle(.secondary)
                        }
                        .frame(minHeight: 44)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Расположение вкладок: " + navigationLayout.title)
                    Text(navigationLayout.detail)
                        .font(.caption)
                        .foregroundStyle(.secondary)
                    sectionHeading("Плеер и медиатека", icon: "square.stack")
                    Menu {
                        ForEach(PlayerSwipeUpAction.allCases) { action in
                            Button { swipeUpAction = action.rawValue } label: {
                                Label(action.title, systemImage: PlayerSwipeUpAction.resolve(swipeUpAction) == action ? "checkmark" : action.symbol)
                            }
                        }
                    } label: {
                        HStack(spacing: 8) {
                            Image(systemName: "arrow.up")
                                .foregroundStyle(appearance.accent)
                            Text("Свайп вверх в плеере").foregroundStyle(.white)
                            Spacer(minLength: 4)
                            Text(PlayerSwipeUpAction.resolve(swipeUpAction).title)
                                .foregroundStyle(.secondary)
                                .multilineTextAlignment(.trailing)
                            Image(systemName: "chevron.down").font(.caption).foregroundStyle(.secondary)
                        }
                        .frame(minHeight: 44)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Свайп вверх в плеере: " + PlayerSwipeUpAction.resolve(swipeUpAction).title)
                    Text("Действие при свайпе вверх в полноэкранном плеере. Прокрутка текста песни и перемотка не меняются.")
                        .font(.caption).foregroundStyle(.secondary)
                    Text("Стиль обложки в плеере")
                        .font(.subheadline.weight(.medium))
                    NightwellFeatureSegments(selection: $coverStyle, options: [("Во весь экран", "immersive"), ("Классическая", "classic")])
                        .accessibilityLabel("Стиль обложки")
                    Text(coverStyle == "classic"
                        ? "Большая квадратная обложка с закруглёнными углами, как в классическом музыкальном плеере."
                        : "Обложка занимает всю высоту экрана, верх и низ плавно переходят в фон.")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                    Toggle("Карточки треков", isOn: $trackCards)
                    Text("Квадратные обложки в два столбца в избранном, плейлистах, у исполнителей и в офлайне.")
                        .font(.caption).foregroundStyle(.secondary)
                    Toggle("Объёмная очередь", isOn: $depthQueue)
                    Text("Стопка обложек следующих песен. Свайпом меняй их порядок, удержанием ставь песню следующей.")
                        .font(.caption).foregroundStyle(.secondary)
                    sectionHeading("Тексты песен", icon: "quote.bubble")
                    Toggle("Кинетический текст песен", isOn: $kineticLyrics)
                    Text("Плавная подсветка слов и строк. Если точных таймкодов слов нет, движение рассчитывается по времени строки.")
                        .font(.caption).foregroundStyle(.secondary)
                    Toggle("Текст на главном экране", isOn: $ambientLyrics)
                        .onChange(of: ambientLyrics) { _, enabled in
                            if enabled {
                                store.lyrics.select(store.clock.current, api: store.api,
                                                    origin: store.origin, online: store.account != nil)
                            }
                        }
                    Text("Показывать строки песни на главной. По умолчанию включено.")
                        .font(.caption).foregroundStyle(.secondary)
                    Toggle("Текст под обложкой в плеере", isOn: $playerInlineLyrics)
                        .onChange(of: playerInlineLyrics) { _, enabled in
                            if enabled {
                                store.lyrics.select(store.clock.current, api: store.api,
                                                    origin: store.origin, online: store.account != nil)
                            }
                        }
                    Text("Синхронизированная строка под обложкой с плавным уменьшением обложки. По умолчанию включено.")
                        .font(.caption).foregroundStyle(.secondary)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .toggleStyle(NightwellSettingsToggleStyle(accent: appearance.accent))
        case .playback:
                VStack(alignment: .leading, spacing: 12) {
                    sectionHeading("Звук", icon: "waveform")
                    CatalogExplicitPreference()
                    Button {
                        generalEqualizerPresented = true
                    } label: {
                        HStack(spacing: 12) {
                            Image(systemName: "slider.vertical.3")
                                .font(.system(size: 20, weight: .medium))
                                .foregroundStyle(appearance.accent)
                            VStack(alignment: .leading, spacing: 4) {
                                Text("Общий эквалайзер").font(.subheadline.weight(.semibold))
                                Text("Настройки звука для всех треков")
                                    .font(.caption).foregroundStyle(.secondary)
                            }
                            Spacer(minLength: 4)
                            Image(systemName: "chevron.right").font(.caption.weight(.semibold))
                                .foregroundStyle(.secondary)
                        }
                        .padding(.vertical, 8)
                        .frame(maxWidth: .infinity, minHeight: 52, alignment: .leading)
                        .contentShape(Rectangle())
                    }.buttonStyle(.plain)
                    sectionHeading("Поток и офлайн", icon: "arrow.down.to.line")
                    Toggle("Играть текущий трек до готовности следующего", isOn: $keepCurrentUntilNextReady)
                        .onChange(of: keepCurrentUntilNextReady) { _, enabled in
                            NativePlayer.shared.setKeepCurrentUntilNextReady(enabled)
                        }
                    Text("При переключении название, исполнитель и обложка меняются сразу. Пока новый трек готовится, предыдущий продолжает звучать. Если выключить, переключение прервёт его сразу.")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                    Toggle("Автоматически скачивать избранное", isOn: Binding(
                        get: { store.automaticFavoritesDownload },
                        set: { store.setAutomaticFavoritesDownload($0) }
                    ))
                    .disabled(store.account == nil)
                    Text((premium.allowed || !premium.entitlementVerified)
                        ? "Новые избранные треки сохраняются для офлайна."
                        : "Новые избранные треки сохраняются для офлайна. Требуется активный Premium.")
                        .font(.caption).foregroundStyle(.secondary)
                    sectionHeading("Параметры воспроизведения", icon: "slider.horizontal.3")
                    HStack { Text("Переход между треками"); Spacer(minLength: 4); Text(transition == 0 ? "Выкл." : String(format: "%.1f с", transition)).foregroundStyle(Color.white) }
                    GlassSlider(value: $transition, range: 0...5, step: 0.1, accessibilityStep: 0.1, label: "Переход между треками", valueText: String(format: "%.1f с", transition))
                        .padding(.vertical, 2)
                        .onChange(of: transition) { _, value in NativePlayer.shared.transitionDuration(value) }
                    Text("Плавное затухание и нарастание громкости.").font(.caption).foregroundStyle(.secondary)
                    HStack {
                        Text("Буфер потока")
                        Spacer(minLength: 4)
                        Text(streamBufferSeconds == 0 ? "Авто" : String(format: "%.0f с", streamBufferSeconds))
                            .foregroundStyle(Color.white)
                    }
                    GlassSlider(value: $streamBufferSeconds, range: 0...12, step: 4,
                                accessibilityStep: 4, label: "Буфер потока",
                                valueText: String(format: "%.0f с", streamBufferSeconds))
                        .onChange(of: streamBufferSeconds) { _, value in NativePlayer.shared.setStreamBufferDuration(value) }
                    Text("Меньше буфер: быстрее старт, но выше риск пауз на слабой сети. При обрывах выбери 8 или 12 секунд.")
                        .font(.caption).foregroundStyle(.secondary)
                    HStack {
                        Text("Одинаковая громкость")
                        Spacer()
                        Text(equalVolume == 0 ? "Выкл." : String(format: "%.0f%%", equalVolume))
                            .foregroundStyle(Color.white)
                    }
                    GlassSlider(value: $equalVolume, range: 0...100, step: 10,
                                accessibilityStep: 10, label: "Одинаковая громкость",
                                valueText: String(format: "%.0f%%", equalVolume))
                        .onChange(of: equalVolume) { _, value in NativePlayer.shared.setEqualVolume(value) }
                    Text("Мягко уменьшает громкость более громких треков. На Bluetooth выравнивание становится доступно после анализа записи.")
                        .font(.caption).foregroundStyle(.secondary)
                    Text("Диагностика: " + playbackDiagnostics)
                        .font(.system(size: 12)).monospacedDigit().foregroundStyle(.white.opacity(0.6))
                        .task {
                            while !Task.isCancelled {
                                playbackDiagnostics = NativePlayer.shared.startupDiagnostics
                                do { try await Task.sleep(nanoseconds: 1_000_000_000) }
                                catch { return }
                            }
                        }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .toggleStyle(NightwellSettingsToggleStyle(accent: appearance.accent))
        case .about:
            VStack(alignment: .leading, spacing: 12) {
                Text("Nightwell Music").font(.headline)
                Text(buildCaption)
                    .font(.system(size: 13, weight: .medium))
                    .foregroundStyle(.white.opacity(0.75))
                    .textSelection(.enabled)
            }
            .padding(.vertical, 12)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
    }

    private func sectionHeading(_ title: String, icon: String) -> some View {
        Label(title, systemImage: icon)
            .font(appearance == .terminal ? .system(.headline,design:.monospaced) : .headline)
            .foregroundStyle(appearance == .terminal ? appearance.accent : Color.white)
            .padding(.top, 10)
            .accessibilityAddTraits(.isHeader)
    }

    private func categoryRow(_ page: SettingsPage) -> some View {
        Button {
            withAnimation(reduceMotion ? nil : .easeInOut(duration: 0.22)) { activePage = page }
        } label: {
            NightwellPanelRow(icon: page.icon, title: page.rawValue,
                              subtitle: page.subtitle, tint: appearance.accent)
        }
        .buttonStyle(.plain)
    }

    var body: some View {
        VStack(spacing: 0) {
            NightwellPanelHeader(title: activePage?.rawValue ?? "Настройки",
                                 showsBack: activePage != nil,
                                 backLabel: "Назад к настройкам",
                                 closeLabel: "Закрыть настройки",
                                 onBack: {
                                     withAnimation(reduceMotion ? nil : .easeInOut(duration: 0.22)) { activePage = nil }
                                 }, onClose: close)

            ScrollView {
                LazyVStack(alignment: .leading, spacing: 16) {
                    if let page = activePage {
                        pageContents(for: page)
                    } else {
                        NightwellPanelIntro(icon: "gearshape", title: "Твой Nightwell",
                                           subtitle: "Оформление, звук и воспроизведение",
                                           tint: appearance.accent)
                        Text("Разделы").font(.headline).accessibilityAddTraits(.isHeader)
                        LazyVStack(spacing: 2) {
                            ForEach(SettingsPage.allCases, id: \.self) { page in
                                categoryRow(page)
                            }
                        }
                        Text(buildCaption)
                            .font(.caption2)
                            .foregroundStyle(.secondary)
                            .padding(.top, 12)
                            .frame(maxWidth: .infinity)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, 20)
                .padding(.top, 8)
                .padding(.bottom, 24)
            }
            .id(activePage)
            .scrollDismissesKeyboard(.interactively)
        }
        .foregroundStyle(.white)
        .background(Color.clear)
        .clipShape(RoundedRectangle(cornerRadius:appearance == .terminal ? 4 : 32, style: .continuous))
        .tint(appearance.accent)
        .sheet(isPresented: $generalEqualizerPresented) {
            PremiumFeatureView(kind: .sound)
                .environmentObject(store)
                .nightwellLiveFeatureTheme()
        }
        .nightwellEdgeBack {
            if activePage != nil {
                withAnimation(reduceMotion ? nil : .easeInOut(duration: 0.22)) { activePage = nil }
            } else {
                close()
            }
        }
    }
}








private struct NightwellSettingsToggleStyle: ToggleStyle {
    let accent: Color

    func makeBody(configuration: Configuration) -> some View {
        Button {
            configuration.isOn.toggle()
        } label: {
            HStack(alignment: .center, spacing: 12) {
                configuration.label
                    .font(.subheadline.weight(.medium))
                    .foregroundStyle(.white)
                    .fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 4)
                Capsule()
                    .fill(configuration.isOn ? accent : Color.white.opacity(0.13))
                    .frame(width: 46, height: 27)
                    .overlay(alignment: configuration.isOn ? .trailing : .leading) {
                        Circle()
                            .fill(configuration.isOn ? Color.black.opacity(0.85) : Color.white.opacity(0.8))
                            .frame(width: 21, height: 21)
                            .padding(3)
                    }
                    .accessibilityHidden(true)
            }
            .frame(minHeight: 44)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityRepresentation {
            Toggle(isOn: configuration.$isOn) { configuration.label }
                .toggleStyle(.switch)
        }
    }
}


private struct CatalogExplicitPreference: View {
    @EnvironmentObject private var store: MusicStore
    @State private var value = false
    @State private var ready = false
    @State private var busy = false
    @State private var message = ""
    private struct Result: Decodable { let exclude_explicit: Bool }
    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Toggle("Исключать Explicit из рекомендаций", isOn: Binding(get: { value }, set: { next in
                guard !busy, ready else { return }
                let api = store.api
                let owner = store.account?.id
                busy = true
                Task { @MainActor in
                    defer { busy = false }
                    do {
                        let response: Result = try await api.request("/api/catalog-cms/preferences", method: "PUT", body: ["exclude_explicit": next])
                        guard store.account?.id == owner else { return }
                        value = response.exclude_explicit
                        message = ""
                    } catch { message = "Не удалось сохранить настройку. Повтори попытку." }
                }
            })).disabled(!ready || busy)
            Text("Не влияет на избранное, плейлисты и ручной поиск.").font(.caption).foregroundStyle(.secondary)
            if !message.isEmpty { Text(message).font(.caption).foregroundStyle(.secondary) }
        }
        .task(id: store.account?.id) {
            ready = false; value = false; message = ""
            guard let owner = store.account?.id else { message = "Войди в аккаунт"; return }
            do {
                let response: Result = try await store.api.request("/api/catalog-cms/preferences")
                guard !Task.isCancelled, store.account?.id == owner else { return }
                value = response.exclude_explicit; ready = true
            } catch { if !Task.isCancelled { message = "Настройка недоступна на сервере" } }
        }
    }
}

private struct NightwellPlayerTitle: View {
    let track: Track?
    let fallback: String
    var active = true
    var body: some View {
        HStack(alignment: .center, spacing: 5) {
            NightwellMarquee(track?.title ?? fallback, active: active)
            if track?.explicit == true {
                Text("E")
                    .font(.system(size: 9, weight: .bold, design: .rounded))
                    .padding(.horizontal, 4)
                    .padding(.vertical, 2)
                    .background(.white.opacity(0.15), in: RoundedRectangle(cornerRadius: 3))
                    .fixedSize()
                    .accessibilityLabel("Explicit")
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

// A single-line, intrinsically sized marquee. Only overflowing, visible
// labels animate; the viewport never changes layout or intercepts touches.
struct NightwellMarquee: View {
    private let value: String
    private let rendered: Text?
    var active: Bool
    var speed: Double
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.scenePhase) private var scenePhase
    @State private var naturalWidth: CGFloat = 0
    @State private var started = Date()

    init(_ value: String, active: Bool = true, speed: Double = 32, rendered: Text? = nil) {
        self.value = value.components(separatedBy: .newlines).joined(separator: " ")
        self.active = active
        self.speed = speed
        self.rendered = rendered
    }

    private var label: Text { rendered ?? Text(verbatim: value) }
    private var motionAllowed: Bool { active && !reduceMotion && scenePhase == .active }

    var body: some View {
        label.lineLimit(1)
            .fixedSize(horizontal: false, vertical: true)
            .hidden()
            .overlay {
                GeometryReader { viewport in
                    let width = max(0, viewport.size.width)
                    ZStack(alignment: .leading) {
                        label.lineLimit(1)
                            .fixedSize(horizontal: true, vertical: true)
                            .hidden()
                            .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { measured in
                                guard abs(naturalWidth - measured) > 0.5 else { return }
                                naturalWidth = measured
                                started = Date()
                            }
                        if naturalWidth > width + 1, width > 1, motionAllowed {
                            TimelineView(.animation(minimumInterval: 1.0 / 30.0)) { context in
                                let distance = Double(naturalWidth + 32)
                                let travel = distance / max(1, speed)
                                let elapsed = max(0, context.date.timeIntervalSince(started))
                                let phase = elapsed.truncatingRemainder(dividingBy: 1.1 + travel)
                                let shift = min(distance, max(0, phase - 1.1) * speed)
                                HStack(spacing: 32) {
                                    label.lineLimit(1).fixedSize(horizontal: true, vertical: true)
                                    label.lineLimit(1).fixedSize(horizontal: true, vertical: true)
                                }
                                .fixedSize(horizontal: true, vertical: true)
                                .offset(x: -CGFloat(shift))
                                .transaction { $0.animation = nil }
                            }
                        } else {
                            label.lineLimit(1)
                                .frame(width: width, alignment: .leading)
                        }
                    }
                    .frame(width: width, height: viewport.size.height, alignment: .leading)
                    .clipped()
                }
                .allowsHitTesting(false)
                .accessibilityHidden(true)
            }
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(value)
            .onChange(of: value) { _, _ in started = Date() }
            .onChange(of: motionAllowed) { _, _ in started = Date() }
    }
}

