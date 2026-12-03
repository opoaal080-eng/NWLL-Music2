import SwiftUI
import UIKit

struct HomeCoachAnchors: PreferenceKey {
    struct Value {
        var play: Anchor<CGRect>? = nil
        var home: Anchor<CGRect>? = nil
    }

    static var defaultValue: Value { Value() }

    static func reduce(value: inout Value, nextValue: () -> Value) {
        let next = nextValue()
        if let play = next.play { value.play = play }
        if let home = next.home { value.home = home }
    }
}

struct HomeGestureCoach: View {
    let step: Int
    let play: CGRect
    let home: CGRect
    let next: () -> Void
    let dismiss: () -> Void
    let disable: () -> Void
    @Environment(\.accessibilityReduceMotion) private var reducedMotion
    @Environment(\.nightwellAppearance) private var appearance

    private var tint: Color {
        appearance == .standard ? .white : appearance.progressTint
    }

    var body: some View {
        GeometryReader { proxy in
            let size = proxy.size
            let bounds = CGRect(origin: .zero, size: size)
            let playTarget = play.insetBy(dx: -8, dy: -8).intersection(bounds)
            let sideways = size.width > size.height
            let swipeTarget = swipeRegion(in: home, play: play, bounds: bounds, sideways: sideways)
            let target = step == 1 ? playTarget : swipeTarget
            let radius = step == 1 ? min(target.width, target.height) / 2 : min(27, target.width / 2)
            let cardWidth = min(sideways ? 275 : 316, max(1, size.width - 36))
            let center = cardCenter(size: size, target: target, cardWidth: cardWidth, sideways: sideways)
            ZStack {
                // Capture touches while teaching; the actual playback gestures are unchanged.
                Color.black.opacity(0.001)
                    .contentShape(Rectangle())
                    .onTapGesture {}
                    .accessibilityHidden(true)
                Path { path in
                    path.addRect(bounds.insetBy(dx: -1, dy: -1))
                    if step < 3 && !target.isNull && !target.isEmpty {
                        path.addRoundedRect(in: target, cornerSize: CGSize(width: radius, height: radius))
                    }
                }
                .fill(Color.black.opacity(0.70), style: FillStyle(eoFill: true))
                .allowsHitTesting(false)
                .accessibilityHidden(true)

                if step < 3 && !target.isNull && !target.isEmpty {
                    TimelineView(.animation(minimumInterval: 1.0 / 24.0, paused: reducedMotion)) { time in
                        let pulse = reducedMotion ? CGFloat(0.5) :
                            CGFloat((sin(time.date.timeIntervalSinceReferenceDate * 4.2) + 1) / 2)
                        let outline = Path(roundedRect: target, cornerRadius: radius)
                        ZStack {
                            outline.stroke(tint.opacity(0.12 + 0.15 * Double(pulse)), lineWidth: 6)
                                .blur(radius: 7)
                            outline.stroke(
                                LinearGradient(colors: [tint.opacity(0.95), tint.opacity(0.47), tint.opacity(0.78)],
                                               startPoint: .topLeading, endPoint: .bottomTrailing),
                                style: StrokeStyle(lineWidth: 1.4, lineCap: .round))
                            if step == 1 {
                                holdArrow(target: target, card: center, pulse: pulse)
                                    .stroke(tint.opacity(0.90), style: StrokeStyle(lineWidth: 1.7, lineCap: .round, lineJoin: .round))
                            } else {
                                swipeArrow(target: target, pulse: pulse)
                                    .stroke(tint.opacity(0.90), style: StrokeStyle(lineWidth: 2.0, lineCap: .round, lineJoin: .round))
                            }
                        }
                    }
                    .allowsHitTesting(false)
                    .accessibilityHidden(true)
                }

                if step == 3 {
                    confirmation
                        .frame(width: cardWidth)
                        .position(x: size.width / 2, y: size.height / 2)
                        .transition(.opacity)
                } else {
                    instruction
                        .frame(width: cardWidth)
                        .position(center)
                        .id(step)
                        .transition(.opacity)
                }
            }
            .frame(width: size.width, height: size.height)
        }
    }

    // Stay beside or below the actual play button instead of highlighting
    // the title, lyrics, or the mini-player.
    private func swipeRegion(in home: CGRect, play: CGRect, bounds: CGRect, sideways: Bool) -> CGRect {
        let safeHome = home.intersection(bounds).insetBy(dx: 14, dy: 8)
        let width: CGFloat = sideways ? 48 : 56
        let height: CGFloat = sideways ? 86 : 100
        let right = play.maxX + 18
        let left = play.minX - width - 18
        let x = right + width <= safeHome.maxX ? right :
            (left >= safeHome.minX ? left : safeHome.midX - width / 2)
        let y = min(max(safeHome.minY, play.minY + 8), max(safeHome.minY, safeHome.maxY - height))
        return CGRect(x: x, y: y, width: width, height: height).intersection(safeHome)
    }

    private func cardCenter(size: CGSize, target: CGRect, cardWidth: CGFloat, sideways: Bool) -> CGPoint {
        guard step < 3, !target.isNull, !target.isEmpty else {
            return CGPoint(x: size.width / 2, y: size.height / 2)
        }
        if sideways {
            let leftSpace = target.minX
            let rightSpace = size.width - target.maxX
            let x = leftSpace >= rightSpace ? cardWidth / 2 + 54 : size.width - cardWidth / 2 - 54
            return CGPoint(x: min(size.width - cardWidth / 2 - 12, max(cardWidth / 2 + 12, x)),
                           y: size.height / 2)
        }
        let cardHalfHeight: CGFloat = 76
        let topLimit = max(CGFloat(60), home.minY + 5)
        let bottomLimit = min(size.height - 44, home.maxY - 5)
        let below = target.maxY + 26 + cardHalfHeight * 2 <= bottomLimit
        let minY = min(size.height / 2, topLimit + cardHalfHeight)
        let maxY = max(size.height / 2, bottomLimit - cardHalfHeight)
        let idealY = below ? target.maxY + cardHalfHeight + 26 : target.minY - cardHalfHeight - 36
        return CGPoint(x: size.width / 2, y: min(maxY, max(minY, idealY)))
    }

    private func holdArrow(target: CGRect, card: CGPoint, pulse: CGFloat) -> Path {
        let dx = card.x - target.midX
        let dy = card.y - target.midY
        let length = max(1, sqrt(dx * dx + dy * dy))
        let ux = dx / length
        let uy = dy / length
        let edge = min(target.width, target.height) / 2
        let end = CGPoint(x: target.midX + ux * (edge + 5),
                          y: target.midY + uy * (edge + 5))
        let start = CGPoint(x: end.x + ux * (23 + pulse * 7),
                            y: end.y + uy * (23 + pulse * 7))
        return arrow(from: start, to: end)
    }

    private func swipeArrow(target: CGRect, pulse: CGFloat) -> Path {
        let travel = min(12, target.height * 0.09)
        let end = CGPoint(x: target.midX, y: target.minY + 22 - travel * pulse)
        let start = CGPoint(x: target.midX, y: target.maxY - 18 - travel * pulse)
        return arrow(from: start, to: end)
    }

    private func arrow(from start: CGPoint, to end: CGPoint) -> Path {
        let angle = atan2(end.y - start.y, end.x - start.x)
        let wing: CGFloat = 7
        return Path { path in
            path.move(to: start)
            path.addLine(to: end)
            path.move(to: CGPoint(x: end.x - wing * cos(angle - .pi / 5),
                                  y: end.y - wing * sin(angle - .pi / 5)))
            path.addLine(to: end)
            path.addLine(to: CGPoint(x: end.x - wing * cos(angle + .pi / 5),
                                     y: end.y - wing * sin(angle + .pi / 5)))
        }
    }

    private var instruction: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 10) {
                Image(systemName: step == 1 ? "sparkles" : "slider.horizontal.3")
                    .font(.system(size: 17, weight: .medium))
                    .foregroundStyle(tint)
                    .frame(width: 34, height: 34)
                    .background(tint.opacity(0.09), in: Circle())
                    .accessibilityHidden(true)
                Text(step == 1 ? "Новая подборка" : "Настройки подборки")
                    .font(.system(size: 17, weight: .semibold))
                    .minimumScaleFactor(0.8)
                Spacer(minLength: 0)
                Text("\(step)/2")
                    .font(.system(size: 11, weight: .medium, design: .rounded))
                    .foregroundStyle(.white.opacity(0.52))
            }
            Text(step == 1
                 ? "Зажми кнопку воспроизведения, чтобы найти новую подборку."
                 : "Свайпни вверх по главной, чтобы открыть настройки подборки.")
                .font(.system(size: 14))
                .foregroundStyle(.white.opacity(0.81))
                .fixedSize(horizontal: false, vertical: true)
            HStack(spacing: 6) {
                ForEach(1...2, id: \.self) { index in
                    Capsule()
                        .fill(tint.opacity(index == step ? 0.88 : 0.22))
                        .frame(width: index == step ? 17 : 5, height: 5)
                }
                Spacer()
                Button(action: next) {
                    HStack(spacing: 7) {
                        Text(step == 1 ? "Далее" : "Понятно")
                            .font(.system(size: 14, weight: .semibold))
                        Image(systemName: "arrow.right")
                            .font(.system(size: 13, weight: .semibold))
                    }
                    .padding(.horizontal, 15)
                    .frame(minHeight: 44)
                    .frostedGlass(22, bordered: false, intensity: 0.30)
                    .overlay {
                        Capsule().strokeBorder(.white.opacity(0.12), lineWidth: 0.75)
                    }
                }
                .buttonStyle(.plain)
            }
        }
        .padding(14)
        .foregroundStyle(.white)
        .background { cardBackground }
        .accessibilityElement(children: .contain)
    }

    private var confirmation: some View {
        VStack(spacing: 12) {
            Image(systemName: "eye.slash")
                .font(.system(size: 29, weight: .light))
                .foregroundStyle(tint)
                .accessibilityHidden(true)
            Text("Больше не показывать?")
                .font(.system(size: 20, weight: .semibold))
            Text("Можно отключить подсказки при следующих открытиях приложения.")
                .font(.system(size: 14))
                .foregroundStyle(.white.opacity(0.78))
                .multilineTextAlignment(.center)
                .fixedSize(horizontal: false, vertical: true)
            Button(action: disable) {
                Text("Больше не показывать")
                    .font(.system(size: 14, weight: .semibold))
                    .frame(maxWidth: .infinity, minHeight: 44)
                    .frostedGlass(22, bordered: false, intensity: 0.30)
            }
            .buttonStyle(.plain)
            Button(action: dismiss) {
                Text("Показывать снова")
                    .font(.system(size: 14, weight: .medium))
                    .frame(maxWidth: .infinity, minHeight: 44)
            }
            .buttonStyle(.plain)
        }
        .padding(18)
        .foregroundStyle(.white)
        .background { cardBackground }
    }

    private var cardBackground: some View {
        FrostedSurface(radius: 28, intensity: 1)
            .overlay {
                RoundedRectangle(cornerRadius: 28, style: .continuous)
                    .fill(Color.black.opacity(0.28))
            }
            .overlay {
                RoundedRectangle(cornerRadius: 28, style: .continuous)
                    .strokeBorder(
                        LinearGradient(colors: [tint.opacity(0.25), .white.opacity(0.08), tint.opacity(0.12)],
                                       startPoint: .topLeading, endPoint: .bottomTrailing),
                        lineWidth: 0.8)
            }
            .nightwellThemeChrome(28)
            .shadow(color: .black.opacity(0.28), radius: 15, y: 6)
    }
}

