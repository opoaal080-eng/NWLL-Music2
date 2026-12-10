import SwiftUI
import UIKit

// An original neon-coast design inspired by the Miami night-life atmosphere.
// It contains no official Rockstar/GTA artwork, logos, or game resources.
enum NightwellAppearance: String, CaseIterable, Identifiable {
    case standard, vice, winter, terminal
    static let storageKey = "nw-appearance-theme"
    var id: String { rawValue }
    var title: String {
        switch self {
        case .standard: "Стандартная"
        case .vice: "Vice Nights"
        case .winter: "Winter Edition"
        case .terminal: "Terminal"
        }
    }
    var subtitle: String {
        switch self {
        case .standard: "Чёрно-белый Nightwell"
        case .vice: "Неон и закат в стиле GTA VI"
        case .winter: "Зимняя ночь и шампанское золото"
        case .terminal: "Код, двоичные потоки и настраиваемый неон"
        }
    }
    var accent: Color {
        switch self {
        case .standard: return .white
        case .vice: return Self.pink
        case .winter: return Self.champagne
        case .terminal: return TerminalPalette.persisted.accent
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
            else if appearance == .terminal { TerminalBackdrop(animated:false) }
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
            } else if appearance == .terminal {
                TerminalOutline().allowsHitTesting(false)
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
            } else if appearance == .terminal {
                TerminalBackdrop(animated:false)
            } else {
                LinearGradient(colors: [Color(white: 0.18), Color(white: 0.04), .black],
                               startPoint: .topLeading, endPoint: .bottomTrailing)
            }
            VStack(alignment: .leading, spacing: 8) {
                HStack {
                    Text(appearance == .terminal ? ">_" : "N").font(.system(size: 28, weight: .black, design: appearance == .terminal ? .monospaced : .rounded))
                    Spacer()
                    Image(systemName: "waveform").foregroundStyle(
                        appearance == .vice ? NightwellAppearance.cyan : .white)
                }
                Spacer()
                Text(appearance == .terminal ? "SYS // ONLINE" : appearance == .winter ? "WINTER EDITION" : appearance == .vice ? "VICE NIGHTS" : "NIGHTWELL")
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
    @AppStorage(TerminalPalette.accentKey) private var accent = TerminalPalette.defaultAccent
    @AppStorage(TerminalPalette.codeKey) private var code = TerminalPalette.defaultCode
    @AppStorage(TerminalPalette.binaryKey) private var binary = TerminalPalette.defaultBinary
    func body(content: Content) -> some View {
        let appearance = NightwellAppearance(rawValue: themeID) ?? .standard
        let palette=TerminalPalette(accentHex:accent,codeHex:code,binaryHex:binary)
        content.environment(\.nightwellAppearance, appearance)
            .environment(\.terminalPalette,palette)
            .tint(appearance == .terminal ? palette.accent : appearance.accent)
            .modifier(TerminalTypography(enabled:appearance == .terminal))
            .preferredColorScheme(.dark)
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
            if appearance == .terminal { TerminalSurface(selected:selected) }
            else { RoundedRectangle(cornerRadius:radius,style:.continuous).fill(selected ? appearance.accent.opacity(0.13) : Color.white.opacity(0.055)) }
        }.overlay {
            if selected && appearance != .terminal {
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
        configuration.label.font(appearance == .terminal ? .system(.subheadline,design:.monospaced).weight(.semibold) : .subheadline.weight(.semibold))
            .frame(maxWidth: .infinity, minHeight: 44)
            .padding(.horizontal, 12)
            .foregroundStyle(primary ? Color.black : (appearance == .terminal ? appearance.accent : Color.white))
            .background {
                if appearance == .terminal {
                    if primary { TerminalShape().fill(appearance.accent) } else { TerminalSurface() }
                } else { Capsule().fill(primary ? appearance.accent : Color.white.opacity(0.08)) }
            }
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


// MARK: Terminal
struct TerminalPalette: Equatable {
    static let accentKey="nw-terminal-accent",codeKey="nw-terminal-code",binaryKey="nw-terminal-binary"
    static let defaultAccent="65FFB1",defaultCode="42D99A",defaultBinary="35CBFF"
    var accentHex=TerminalPalette.defaultAccent,codeHex=TerminalPalette.defaultCode,binaryHex=TerminalPalette.defaultBinary
    static var persisted:Self {
        Self(accentHex:UserDefaults.standard.string(forKey:accentKey) ?? defaultAccent,
             codeHex:UserDefaults.standard.string(forKey:codeKey) ?? defaultCode,
             binaryHex:UserDefaults.standard.string(forKey:binaryKey) ?? defaultBinary)
    }
    static func color(_ hex:String,readable:Bool=false)->Color {
        let v=UInt32(hex,radix:16) ?? 0x65FFB1
        var r=Double((v>>16)&255)/255,g=Double((v>>8)&255)/255,b=Double(v&255)/255
        if readable {
            let l=r*0.2126+g*0.7152+b*0.0722
            let a=max(0,(0.53-l)/max(0.001,1-l))
            r+=(1-r)*a;g+=(1-g)*a;b+=(1-b)*a
        }
        return Color(red:r,green:g,blue:b)
    }
    static func hex(_ color:Color)->String {
        var r:CGFloat=0,g:CGFloat=0,b:CGFloat=0,a:CGFloat=0
        guard UIColor(color).getRed(&r,green:&g,blue:&b,alpha:&a) else { return defaultAccent }
        func byte(_ v:CGFloat)->Int { Int((min(1,max(0,v))*255).rounded()) }
        return String(format:"%02X%02X%02X",byte(r),byte(g),byte(b))
    }
    var accent:Color { Self.color(accentHex,readable:true) }
    var code:Color { Self.color(codeHex) }
    var binary:Color { Self.color(binaryHex) }
    var panel:Color { Color(red:0.018,green:0.033,blue:0.040) }
}
private struct TerminalPaletteKey:EnvironmentKey { static let defaultValue=TerminalPalette() }
extension EnvironmentValues {
    var terminalPalette:TerminalPalette {
        get { self[TerminalPaletteKey.self] }
        set { self[TerminalPaletteKey.self]=newValue }
    }
}
private struct TerminalTypography:ViewModifier {
    let enabled:Bool
    func body(content:Content)->some View {
        content.fontDesign(enabled ? .monospaced : nil)
    }
}
struct TerminalShape:Shape {
    func path(in r:CGRect)->Path {
        let d=max(0,min(9,min(r.width,r.height)*0.25))
        var p=Path()
        p.move(to:CGPoint(x:r.minX+d,y:r.minY))
        p.addLine(to:CGPoint(x:r.maxX-d,y:r.minY))
        p.addLine(to:CGPoint(x:r.maxX,y:r.minY+d))
        p.addLine(to:CGPoint(x:r.maxX,y:r.maxY-d))
        p.addLine(to:CGPoint(x:r.maxX-d,y:r.maxY))
        p.addLine(to:CGPoint(x:r.minX+d,y:r.maxY))
        p.addLine(to:CGPoint(x:r.minX,y:r.maxY-d))
        p.addLine(to:CGPoint(x:r.minX,y:r.minY+d))
        p.closeSubpath();return p
    }
}
struct TerminalOutline:View {
    @Environment(\.terminalPalette) private var palette
    var strength=0.65
    var body:some View {
        GeometryReader { g in
            let w=g.size.width,h=g.size.height,d=min(9,max(0,min(w,h)*0.25))
            ZStack {
                TerminalShape().stroke(palette.accent.opacity(strength*0.55),lineWidth:1)
                Path { p in
                    let l=min(20,max(0,w*0.25))
                    p.move(to:CGPoint(x:d,y:1));p.addLine(to:CGPoint(x:d+l,y:1))
                    p.move(to:CGPoint(x:w-d-l,y:h-1));p.addLine(to:CGPoint(x:w-d,y:h-1))
                }.stroke(palette.accent.opacity(strength),lineWidth:1.6)
            }
        }.allowsHitTesting(false).accessibilityHidden(true)
    }
}
struct TerminalSurface:View {
    @Environment(\.terminalPalette) private var palette
    var selected=false
    var body:some View {
        TerminalShape().fill(palette.panel.opacity(0.94))
            .overlay { TerminalShape().fill(palette.accent.opacity(selected ? 0.13 : 0.025)) }
            .overlay { TerminalOutline(strength:selected ? 1 : 0.6) }
            .allowsHitTesting(false).accessibilityHidden(true)
    }
}
struct TerminalBackdrop:View {
    @Environment(\.terminalPalette) private var palette
    @Environment(\.scenePhase) private var scene
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @AppStorage("nw-terminal-motion") private var motion=true
    @AppStorage("nw-terminal-speed") private var speed=0.8
    @AppStorage("nw-terminal-density") private var density=0.7
    var animated=true
    private var running:Bool { animated && motion && !reduceMotion && scene == .active && !ProcessInfo.processInfo.isLowPowerModeEnabled }
    private static let code=["import Nightwell.Audio","let stream = audio.buffer()","await catalog.sync()","if signal.ready { play() }","func decode(frame: PCM) {","  output.enqueue(frame)","  guard clock.isValid else { return }","  return spectrum.map(normalize)","}","struct Track { let id: UUID }","let rate = 48000","queue.next()?.prepare()","cache[track.id] = metadata","while connected { await receive() }","render.pipeline.commit()","let phase = clock.position","signal.filter(.adaptive)","session.state = .active","0x4E 0x57 0x4C 0x4C"]
    private func wrap(_ n:Double,_ m:Double)->Double { m>0 ? n-floor(n/m)*m : 0 }
    var body:some View {
        ZStack {
            LinearGradient(colors:[Color(red:0.014,green:0.024,blue:0.030),.black,palette.panel],startPoint:.topLeading,endPoint:.bottomTrailing)
            TimelineView(.animation(minimumInterval:1.0/20.0,paused:!running)) { tick in
                let t=running ? tick.date.timeIntervalSinceReferenceDate : 0
                Canvas { ctx,size in
                    guard size.width.isFinite,size.height.isFinite,size.width>0,size.height>0,t.isFinite else { return }
                    let w=Double(size.width),h=Double(size.height)
                    let v=min(2,max(0.15,speed.isFinite ? speed : 0.8))
                    let d=min(1,max(0.2,density.isFinite ? density : 0.7))
                    var grid=Path()
                    for x in stride(from:0.0,through:w,by:34) { grid.move(to:CGPoint(x:x,y:0));grid.addLine(to:CGPoint(x:x,y:h)) }
                    for y in stride(from:0.0,through:h,by:34) { grid.move(to:CGPoint(x:0,y:y));grid.addLine(to:CGPoint(x:w,y:y)) }
                    ctx.stroke(grid,with:.color(palette.accent.opacity(0.055)),lineWidth:0.5)
                    let rowHeight=19.0
                    let rows=min(50,Int(h/rowHeight)+3)
                    let offset=wrap(t*12*v,rowHeight)
                    let start=Int(wrap(floor(t*12*v/rowHeight),Double(Self.code.count)))
                    for i in 0..<rows {
                        let j=(start+i)%Self.code.count
                        let line=Text(String(format:"%03d",j+1)+"  "+Self.code[j])
                            .font(.system(size:10,weight:.medium,design:.monospaced))
                            .foregroundStyle(palette.code.opacity((i%5==0 ? 0.28 : 0.14)*d))
                        ctx.draw(line,at:CGPoint(x:12,y:Double(i)*rowHeight-offset),anchor:.topLeading)
                    }
                    let columns=min(18,max(3,Int(w/23*d)))
                    for c in 0..<columns {
                        let seed=Double(c+1),x=(seed-0.5)*w/Double(columns)
                        let head=wrap(seed*117+t*(22+Double(c%5)*7)*v,h+135)-40
                        for j in 0..<8 {
                            let y=head-Double(j)*15
                            if y<0 || y>h { continue }
                            let bit=Int(wrap(floor(t*2*v)+seed*13+Double(j*7),2))==0 ? "0":"1"
                            let a=(j==0 ? 0.48 : 0.2*(1-Double(j)/8))*d
                            ctx.draw(Text(bit).font(.system(size:11,weight:.medium,design:.monospaced)).foregroundStyle(palette.binary.opacity(a)),at:CGPoint(x:x,y:y))
                        }
                    }
                    ctx.fill(Path(CGRect(x:0,y:wrap(t*28*v,h+60)-30,width:w,height:1)),with:.color(palette.accent.opacity(0.09)))
                }
            }
            RadialGradient(colors:[.black.opacity(0.28),.clear],center:.center,startRadius:20,endRadius:310)
        }.clipped().allowsHitTesting(false).accessibilityHidden(true)
    }
}
struct TerminalSettings:View {
    @AppStorage(TerminalPalette.accentKey) private var accent=TerminalPalette.defaultAccent
    @AppStorage(TerminalPalette.codeKey) private var code=TerminalPalette.defaultCode
    @AppStorage(TerminalPalette.binaryKey) private var binary=TerminalPalette.defaultBinary
    @AppStorage("nw-terminal-motion") private var motion=true
    @AppStorage("nw-terminal-speed") private var speed=0.8
    @AppStorage("nw-terminal-density") private var density=0.7
    private var palette:TerminalPalette { .init(accentHex:accent,codeHex:code,binaryHex:binary) }
    private func color(_ hex:Binding<String>)->Binding<Color> {
        Binding(get:{TerminalPalette.color(hex.wrappedValue)},set:{hex.wrappedValue=TerminalPalette.hex($0)})
    }
    var body:some View {
        VStack(alignment:.leading,spacing:14) {
            Text("> CONFIG / TERMINAL").font(.system(.caption,design:.monospaced).weight(.bold)).foregroundStyle(palette.accent)
            TerminalBackdrop().environment(\.terminalPalette,palette).frame(height:105).clipShape(TerminalShape())
                .overlay { TerminalOutline().environment(\.terminalPalette,palette) }
            HStack(spacing:4) {
                ForEach(["65FFB1","35CBFF","B586FF","FFB74D","FF527E","E4E9EF"],id:\.self) { value in
                    Button { accent=value;code=value;binary=value } label:{
                        Circle().fill(TerminalPalette.color(value)).frame(width:26,height:26)
                            .overlay { if value==accent { Circle().strokeBorder(.white,lineWidth:2).padding(-3) } }
                            .frame(minWidth:36,minHeight:44)
                    }.buttonStyle(.plain).accessibilityLabel("Цвет #"+value)
                }
            }.frame(maxWidth:.infinity)
            ColorPicker("Интерфейс",selection:color($accent),supportsOpacity:false)
            ColorPicker("Строки кода",selection:color($code),supportsOpacity:false)
            ColorPicker("Единицы и нули",selection:color($binary),supportsOpacity:false)
            Toggle("Анимация",isOn:$motion).tint(palette.accent)
            VStack(alignment:.leading,spacing:5) {
                HStack { Text("Скорость"); Spacer(); Text(String(format:"%.1f×",speed)).monospacedDigit() }
                Slider(value:$speed,in:0.25...2,step:0.05).tint(palette.accent)
                HStack { Text("Плотность"); Spacer(); Text("\(Int(min(1,max(0.2,density.isFinite ? density : 0.7))*100))%").monospacedDigit() }
                Slider(value:$density,in:0.2...1,step:0.05).tint(palette.accent)
            }.font(.subheadline)
            Button("Сбросить цвета и эффекты") {
                accent=TerminalPalette.defaultAccent;code=TerminalPalette.defaultCode;binary=TerminalPalette.defaultBinary
                motion=true;speed=0.8;density=0.7
            }.buttonStyle(NightwellFeatureButtonStyle())
        }.padding(14).background { TerminalSurface().environment(\.terminalPalette,palette) }
    }
}


// Shared adaptive fills for older profile, settings, and feature panels.
// The default path preserves their original color and corner radius.
private struct TerminalPanelFill<Fill: ShapeStyle>: ViewModifier {
    @Environment(\.nightwellAppearance) private var appearance
    let fill: Fill
    let radius: CGFloat
    var selected: Bool = false
    func body(content: Content) -> some View {
        content.background {
            if appearance == .terminal { TerminalSurface(selected:selected) }
            else { RoundedRectangle(cornerRadius:radius,style:.continuous).fill(fill) }
        }
    }
}
private struct TerminalPanelHeaderStyle: ViewModifier {
    @Environment(\.nightwellAppearance) private var appearance
    @Environment(\.terminalPalette) private var palette
    func body(content:Content)->some View {
        content.background {
            if appearance == .terminal {
                palette.panel.opacity(0.94)
                    .overlay(alignment:.bottom) {
                        Rectangle().fill(palette.accent.opacity(0.45)).frame(height:1)
                    }
            } else { Color.black.opacity(0.16) }
        }
    }
}
extension View {
    func terminalPanel(_ fill:Color = .white.opacity(0.045),radius:CGFloat = 18,selected:Bool = false)->some View {
        modifier(TerminalPanelFill(fill:fill,radius:radius,selected:selected))
    }
    // Preserve gradient backgrounds outside Terminal mode.
    func terminalPanel(_ fill: LinearGradient, radius: CGFloat = 18, selected: Bool = false) -> some View {
        modifier(TerminalPanelFill(fill: fill, radius: radius, selected: selected))
    }
    func terminalPanelHeader()->some View { modifier(TerminalPanelHeaderStyle()) }
}
