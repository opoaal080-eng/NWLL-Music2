import SwiftUI

// An original neon-coast design inspired by the Miami night-life atmosphere.
// It contains no official Rockstar/GTA artwork, logos, or game resources.
enum NightwellAppearance: String, CaseIterable, Identifiable {
    case standard, vice, winter
    static let storageKey = "nw-appearance-theme"
    var id: String { rawValue }
    var title: String {
        switch self {
        case .standard: "Стандартная"
        case .vice: "Vice Nights"
        case .winter: "Winter Edition"
        }
    }
    var subtitle: String {
        switch self {
        case .standard: "Чёрно-белый Nightwell"
        case .vice: "Неон и закат в стиле GTA VI"
        case .winter: "Зимняя ночь и шампанское золото"
        }
    }
    var accent: Color {
        switch self {
        case .standard: return .white
        case .vice: return Self.pink
        case .winter: return Self.champagne
        }
    }
    var progressTint: Color { self == .vice ? Self.cyan : accent }
    var primaryFill: Color { self == .vice ? Self.gold : accent }
    static let champagne = Color(red: 0.90, green: 0.79, blue: 0.59)
    static let pink = Color(red: 1.0, green: 0.19, blue: 0.66)
    static let cyan = Color(red: 0.14, green: 0.95, blue: 1.0)
    static let gold = Color(red: 1.0, green: 0.77, blue: 0.34)
}

private struct NightwellAppearanceKey: EnvironmentKey {
    static let defaultValue: NightwellAppearance = .standard
}
extension EnvironmentValues {
    var nightwellAppearance: NightwellAppearance {
        get { self[NightwellAppearanceKey.self] }
        set { self[NightwellAppearanceKey.self] = newValue }
    }
}

/// A color-only Vice Nights background. No silhouettes, illustration, horizon
/// or visible geometric shapes. The palette follows the official GTA VI
/// sunset artwork (Rockstar Games /VI/media), without embedding their assets.
struct NightwellViceBackdrop: View {
    var body: some View {
        GeometryReader { geometry in
            let extent = max(geometry.size.width, geometry.size.height)
            ZStack {
                LinearGradient(
                    stops: [
                        .init(color: Color(red: 0.085, green: 0.025, blue: 0.205), location: 0),
                        .init(color: Color(red: 0.225, green: 0.045, blue: 0.375), location: 0.30),
                        .init(color: Color(red: 0.345, green: 0.065, blue: 0.405), location: 0.54),
                        .init(color: Color(red: 0.145, green: 0.045, blue: 0.275), location: 0.80),
                        .init(color: Color(red: 0.035, green: 0.030, blue: 0.115), location: 1)
                    ],
                    startPoint: .topLeading, endPoint: .bottomTrailing
                )
                RadialGradient(
                    colors: [
                        Color(red: 1.0, green: 0.22, blue: 0.55).opacity(0.52),
                        Color(red: 0.81, green: 0.15, blue: 0.54).opacity(0.27),
                        .clear
                    ],
                    center: UnitPoint(x: 0.93, y: 0.36),
                    startRadius: 0, endRadius: extent * 0.76
                )
                RadialGradient(
                    colors: [
                        Color(red: 1.0, green: 0.63, blue: 0.29).opacity(0.32),
                        Color(red: 1.0, green: 0.28, blue: 0.43).opacity(0.15),
                        .clear
                    ],
                    center: UnitPoint(x: 0.08, y: 0.43),
                    startRadius: 0, endRadius: extent * 0.52
                )
                RadialGradient(
                    colors: [
                        Color(red: 0.08, green: 0.62, blue: 0.98).opacity(0.42),
                        Color(red: 0.14, green: 0.30, blue: 0.84).opacity(0.23),
                        .clear
                    ],
                    center: UnitPoint(x: 0.12, y: 0.86),
                    startRadius: 0, endRadius: extent * 0.61
                )
                RadialGradient(
                    colors: [
                        Color(red: 0.18, green: 0.94, blue: 1.0).opacity(0.18),
                        .clear
                    ],
                    center: UnitPoint(x: 0.92, y: 0.95),
                    startRadius: 0, endRadius: extent * 0.38
                )
                LinearGradient(
                    colors: [.black.opacity(0.035), .clear,
                             .black.opacity(0.035), .black.opacity(0.19)],
                    startPoint: .top, endPoint: .bottom
                )
            }
            .frame(width: geometry.size.width, height: geometry.size.height)
            .clipped()
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}

/// Fixed sunset image for ordinary Vice Nights screens. The full player
/// keeps the existing color-only reactive artwork background.
struct NightwellViceScenicBackdrop: View {
    var body: some View {
        GeometryReader { geometry in
            ZStack {
                Image("ViceSky")
                    .resizable()
                    .scaledToFill()
                    .frame(width: geometry.size.width, height: geometry.size.height)
                NightwellPalmSwayBackdrop()
                    .frame(width: geometry.size.width, height: geometry.size.height)
            }
            .frame(width: geometry.size.width, height: geometry.size.height)
            .clipped()
            .overlay {
                LinearGradient(colors: [.black.opacity(0.05), .clear, .black.opacity(0.12)],
                               startPoint: .top, endPoint: .bottom)
            }
        }
        .ignoresSafeArea()
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}

/// Preserve each screen's original standard background, share Vice Nights.
struct NightwellThemedBackground<Standard: View>: View {
    @Environment(\.nightwellAppearance) private var appearance
    @ViewBuilder let standard: () -> Standard
    var body: some View {
        Group {
            if appearance == .vice { NightwellViceBackdrop() }
            else if appearance == .winter { NightwellWinterBackdrop() }
            else { standard() }
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}
private struct NightwellThemeChrome: ViewModifier {
    @Environment(\.nightwellAppearance) private var appearance
    let radius: CGFloat
    func body(content: Content) -> some View {
        content.overlay {
            if appearance == .vice {
                RoundedRectangle(cornerRadius: radius, style: .continuous)
                    .strokeBorder(LinearGradient(
                        colors: [NightwellAppearance.pink.opacity(0.65), .clear,
                                 NightwellAppearance.cyan.opacity(0.55)],
                        startPoint: .topLeading, endPoint: .bottomTrailing),
                        lineWidth: 0.8)
                    .allowsHitTesting(false)
                    .accessibilityHidden(true)
            } else if appearance == .winter {
                RoundedRectangle(cornerRadius: radius, style: .continuous)
                    .strokeBorder(LinearGradient(colors: [
                        NightwellAppearance.champagne.opacity(0.35), .white.opacity(0.05),
                        NightwellAppearance.champagne.opacity(0.13)
                    ], startPoint: .topLeading, endPoint: .bottomTrailing), lineWidth: 0.7)
                    .allowsHitTesting(false)
                    .accessibilityHidden(true)
            }
        }
    }
}
extension View {
    func nightwellThemeChrome(_ radius: CGFloat) -> some View {
        modifier(NightwellThemeChrome(radius: radius))
    }
}

struct NightwellThemePreview: View {
    let appearance: NightwellAppearance
    var body: some View {
        ZStack {
            if appearance == .vice {
                NightwellViceBackdrop()
            } else if appearance == .winter {
                NightwellWinterBackdrop()
                NightwellWinterSnow(animated: false)
            } else {
                LinearGradient(colors: [Color(white: 0.18), Color(white: 0.04), .black],
                               startPoint: .topLeading, endPoint: .bottomTrailing)
            }
            VStack(alignment: .leading, spacing: 8) {
                HStack {
                    Text("N").font(.system(size: 28, weight: .black, design: .rounded))
                    Spacer()
                    Image(systemName: "waveform").foregroundStyle(
                        appearance == .vice ? NightwellAppearance.cyan : .white)
                }
                Spacer()
                Text(appearance == .winter ? "WINTER EDITION" : appearance == .vice ? "VICE NIGHTS" : "NIGHTWELL")
                    .font(.system(size: 11, weight: .black, design: .rounded))
                    .tracking(1.5)
                Capsule().fill(appearance.accent).frame(width: 44, height: 3)
            }
            .foregroundStyle(.white)
            .padding(13)
        }
        .frame(height: 130)
        .clipShape(RoundedRectangle(cornerRadius: 16, style: .continuous))
    }
}


// Read the persisted appearance at presentation boundaries. Changes propagate
// to an already open window without replacing its identity or local state.
private struct NightwellLiveFeatureTheme: ViewModifier {
    @AppStorage(NightwellAppearance.storageKey) private var themeID = NightwellAppearance.standard.rawValue
    func body(content: Content) -> some View {
        let appearance = NightwellAppearance(rawValue: themeID) ?? .standard
        content.environment(\.nightwellAppearance, appearance)
            .tint(appearance.accent).preferredColorScheme(.dark)
    }
}
private struct NightwellFeatureBackdrop: ViewModifier {
    func body(content: Content) -> some View {
        content.foregroundStyle(Color.white)
            .background {
                NightwellThemedBackground {
                    LinearGradient(colors: [Color(white: 0.13), Color(white: 0.045), .black],
                                   startPoint: .topLeading, endPoint: .bottomTrailing)
                }.ignoresSafeArea()
            }
    }
}
private struct NightwellFeatureCard: ViewModifier {
    @Environment(\.nightwellAppearance) private var appearance
    let radius: CGFloat
    let selected: Bool
    func body(content: Content) -> some View {
        content.background {
            RoundedRectangle(cornerRadius: radius, style: .continuous)
                .fill(selected ? appearance.accent.opacity(0.13) : Color.white.opacity(0.055))
        }.overlay {
            if selected {
                RoundedRectangle(cornerRadius: radius, style: .continuous)
                    .strokeBorder(appearance.accent.opacity(0.58), lineWidth: 0.8)
                    .allowsHitTesting(false)
            }
        }
    }
}
struct NightwellFeatureButtonStyle: ButtonStyle {
    @Environment(\.nightwellAppearance) private var appearance
    @Environment(\.isEnabled) private var enabled
    var primary = false
    func makeBody(configuration: Configuration) -> some View {
        configuration.label.font(.subheadline.weight(.semibold))
            .frame(maxWidth: .infinity, minHeight: 44)
            .padding(.horizontal, 12)
            .foregroundStyle(primary ? Color.black : Color.white)
            .background { Capsule().fill(primary ? appearance.accent : Color.white.opacity(0.08)) }
            .opacity(enabled ? (configuration.isPressed ? 0.72 : 1) : 0.40)
    }
}
struct NightwellFeatureSection<Content: View>: View {
    private let title: String?
    private let content: Content
    init(_ title: String? = nil, @ViewBuilder content: () -> Content) {
        self.title = title
        self.content = content()
    }
    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            if let title { Text(title).font(.headline).frame(maxWidth: .infinity, alignment: .leading) }
            VStack(alignment: .leading, spacing: 12) { content }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(14).nightwellFeatureCard(18)
        }
    }
}
struct NightwellFeatureSearchField: View {
    @Environment(\.nightwellAppearance) private var appearance
    @Binding var text: String
    let placeholder: String
    var body: some View {
        HStack(spacing: 10) {
            Image(systemName: "magnifyingglass").foregroundStyle(appearance.accent)
            TextField(placeholder, text: $text).font(.subheadline)
                .autocorrectionDisabled().submitLabel(.search).accessibilityLabel(placeholder)
            if !text.isEmpty {
                Button { text = "" } label: {
                    Image(systemName: "xmark.circle.fill").foregroundStyle(.secondary)
                        .frame(width: 32, height: 36)
                }.buttonStyle(.plain).accessibilityLabel("Очистить поиск")
            }
        }.padding(.horizontal, 14).frame(minHeight: 46).nightwellFeatureCard(23)
    }
}
struct NightwellFeatureSegments<Value: Hashable>: View {
    @Environment(\.nightwellAppearance) private var appearance
    @Binding var selection: Value
    let options: [(String, Value)]
    var body: some View {
        HStack(spacing: 5) {
            ForEach(options.indices, id: \.self) { i in
                let option = options[i]
                let selected = selection == option.1
                Button { selection = option.1 } label: {
                    Text(option.0).font(.subheadline.weight(selected ? .semibold : .medium))
                        .lineLimit(1).minimumScaleFactor(0.7)
                        .frame(maxWidth: .infinity, minHeight: 40)
                        .foregroundStyle(selected ? appearance.accent : Color.white.opacity(0.75))
                        .nightwellFeatureCard(18, selected: selected)
                }.buttonStyle(.plain).accessibilityAddTraits(selected ? .isSelected : [])
            }
        }.padding(4).nightwellFeatureCard(22)
    }
}
extension View {
    func nightwellLiveFeatureTheme() -> some View { modifier(NightwellLiveFeatureTheme()) }
    func nightwellFeatureBackdrop() -> some View { modifier(NightwellFeatureBackdrop()) }
    func nightwellFeatureCard(_ radius: CGFloat = 18, selected: Bool = false) -> some View {
        modifier(NightwellFeatureCard(radius: radius, selected: selected))
    }
    func nightwellFeatureSheet() -> some View {
        nightwellLiveFeatureTheme().presentationBackground(.clear)
            .presentationCornerRadius(30).presentationDragIndicator(.visible)
    }
}


// Seasonal art direction: midnight evergreen, soft gold and fine snowfall.
// Snow is drawn on one lightweight canvas, never on a control or text layer.
struct NightwellWinterBackdrop: View {
    var body: some View {
        GeometryReader { geometry in
            let extent = max(geometry.size.width, geometry.size.height)
            ZStack {
                LinearGradient(colors: [
                    Color(red: 0.045, green: 0.105, blue: 0.095),
                    Color(red: 0.018, green: 0.046, blue: 0.043),
                    Color(red: 0.008, green: 0.015, blue: 0.017)
                ], startPoint: .topLeading, endPoint: .bottomTrailing)
                RadialGradient(colors: [Color(red: 0.20, green: 0.38, blue: 0.30).opacity(0.34), .clear],
                               center: .topLeading, startRadius: 0, endRadius: extent * 0.68)
                RadialGradient(colors: [NightwellAppearance.champagne.opacity(0.16), .clear],
                               center: .bottomTrailing, startRadius: 0, endRadius: extent * 0.48)
            }
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}

struct NightwellWinterSnow: View {
    @Environment(\.scenePhase) private var scene
    @Environment(\.accessibilityReduceMotion) private var reducedMotion
    var animated = true
    var body: some View {
        TimelineView(.animation(minimumInterval: 1.0 / 24.0,
                                paused: !animated || reducedMotion || scene != .active)) { timeline in
            let time = animated && !reducedMotion ? timeline.date.timeIntervalSinceReferenceDate : 0
            Canvas { context, size in
                guard size.width > 0, size.height > 0 else { return }
                let count = size.height > 350 ? 52 : 18
                for index in 0..<count {
                    let seed = Double(index + 1)
                    let x0 = fraction(seed * 0.61803398875)
                    let y0 = fraction(seed * 0.41421356237)
                    let speed = 9 + Double(index % 7) * 2.6
                    let y = fraction(y0 + time * speed / Double(size.height))
                    let drift = sin(time * 0.28 + seed * 1.7) * 9
                    let x = fraction(x0 + drift / Double(size.width))
                    let radius = 0.48 + Double(index % 5) * 0.24
                    let opacity = 0.12 + Double(index % 6) * 0.045
                    let rect = CGRect(x: x * Double(size.width), y: y * Double(size.height),
                                      width: radius * 2, height: radius * 2)
                    context.fill(Path(ellipseIn: rect), with: .color(Color.white.opacity(opacity)))
                }
            }
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }

    private func fraction(_ value: Double) -> Double { value - floor(value) }
}
