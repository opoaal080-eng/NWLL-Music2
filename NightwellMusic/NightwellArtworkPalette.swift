import Foundation
import SwiftUI
import UIKit
import CoreGraphics
#if NW_RUST_CORE
import NightwellCore
#endif

// A small color model avoids publishing full cover images on every player tick.
struct NightwellRGB: Codable, Equatable {
    var r: Double
    var g: Double
    var b: Double

    var color: Color {
        Color(red: max(0, min(1, r)), green: max(0, min(1, g)), blue: max(0, min(1, b)))
    }
    func mixed(with other: NightwellRGB, fraction t: Double) -> NightwellRGB {
        let a = max(0, min(1, t))
        return NightwellRGB(r: r + (other.r - r) * a,
                            g: g + (other.g - g) * a,
                            b: b + (other.b - b) * a)
    }
}
struct NightwellArtworkColors: Codable, Equatable {
    var primary: NightwellRGB
    var secondary: NightwellRGB
    static let fallback = NightwellArtworkColors(
        primary: .init(r: 0.48, g: 0.24, b: 0.53),
        secondary: .init(r: 0.19, g: 0.38, b: 0.54)
    )
    func mixed(with other: NightwellArtworkColors, fraction: Double) -> NightwellArtworkColors {
        .init(primary: primary.mixed(with: other.primary, fraction: fraction),
              secondary: secondary.mixed(with: other.secondary, fraction: fraction))
    }
}

enum NightwellGlowPlacement: Equatable {
    case perimeter, top, bottom
}

struct NightwellGlowWeights: Equatable {
    var perimeter: Double
    var top: Double
    var bottom: Double

    init(_ placement: NightwellGlowPlacement) {
        perimeter = placement == .perimeter ? 1 : 0
        top = placement == .top ? 1 : 0
        bottom = placement == .bottom ? 1 : 0
    }

    private init(perimeter: Double, top: Double, bottom: Double) {
        self.perimeter = perimeter
        self.top = top
        self.bottom = bottom
    }

    func mixed(with next: Self, fraction: Double) -> Self {
        let t = min(1, max(0, fraction))
        return .init(perimeter: perimeter + (next.perimeter - perimeter) * t,
                     top: top + (next.top - top) * t,
                     bottom: bottom + (next.bottom - bottom) * t)
    }
}

@MainActor
final class NightwellArtworkPalette: ObservableObject {
    @Published private(set) var colors: NightwellArtworkColors
    @Published private(set) var glowTarget: NightwellGlowPlacement = .perimeter
    private var glowPrevious = NightwellGlowWeights(.perimeter)
    private var glowBegan: TimeInterval = 0
    private var previous: NightwellArtworkColors
    private var transitionBegan: TimeInterval = 0
    private var requestedTrackKey = ""
    private var requestTicket = UUID()
    private static let cacheKey = "nw-last-artwork-palette-v1"

    init() {
        let stored = UserDefaults.standard.data(forKey: Self.cacheKey)
            .flatMap { try? JSONDecoder().decode(NightwellArtworkColors.self, from: $0) }
        let initial = stored ?? .fallback
        colors = initial
        previous = initial
    }

    func at(_ time: TimeInterval) -> NightwellArtworkColors {
        guard transitionBegan > 0 else { return colors }
        let progress = max(0, min(1, (time - transitionBegan) / 1.25))
        let eased = progress * progress * (3 - 2 * progress)
        return previous.mixed(with: colors, fraction: eased)
    }

    // Both the root tabs and the presented player sample the same transition.
    // Reversing navigation mid-animation starts from the actual current mix.
    func setGlowPlacement(_ placement: NightwellGlowPlacement, animated: Bool) {
        guard glowTarget != placement else { return }
        let now = ProcessInfo.processInfo.systemUptime
        glowPrevious = animated ? glowWeights(at: now) : NightwellGlowWeights(placement)
        glowBegan = animated ? now : 0
        glowTarget = placement
    }

    func glowWeights(at time: TimeInterval) -> NightwellGlowWeights {
        let target = NightwellGlowWeights(glowTarget)
        guard glowBegan > 0 else { return target }
        let t = max(0, min(1, (time - glowBegan) / 0.65))
        return glowPrevious.mixed(with: target, fraction: t * t * (3 - 2 * t))
    }

    func refresh(track: Track?, origin: URL) async {
        guard let track else { return } // Keep last palette with no active track.
        let key = origin.absoluteString + "|" + track.id
        guard key != requestedTrackKey else { return }
        requestedTrackKey = key
        let ticket = UUID()
        requestTicket = ticket
        var completed = false
        defer {
            if requestTicket == ticket && !completed { requestedTrackKey = "" }
        }
        guard let url = CoverImagePipeline.coverURL(for: track, origin: origin) else {
            requestedTrackKey = ""
            return
        }
        // A transient CDN failure must not permanently lock this track to
        // the previous palette. Retry only the currently selected artwork.
        for attempt in 0..<3 {
            let artwork = await CoverImagePipeline.shared.image(
                for: url, maxPixel: 192, retryFailure: attempt > 0)
            guard !Task.isCancelled, requestTicket == ticket else { return }
            if let artwork {
                // Decode and sample cover pixels off the main actor.
                // Track changes must not block gestures or the player controls.
                let palette: NightwellArtworkColors
                if let cgImage = artwork.cgImage {
                    palette = await Task.detached(priority: .utility) {
                        Self.extract(from: cgImage) ?? .fallback
                    }.value
                } else {
                    palette = .fallback
                }
                guard !Task.isCancelled, requestTicket == ticket else { return }
                let now = ProcessInfo.processInfo.systemUptime
                previous = at(now)
                transitionBegan = now
                colors = palette
                completed = true
                if let data = try? JSONEncoder().encode(palette) {
                    UserDefaults.standard.set(data, forKey: Self.cacheKey)
                }
                return
            }
            if attempt < 2 {
                do { try await Task.sleep(nanoseconds: attempt == 0 ? 1_750_000_000 : 3_500_000_000) }
                catch { return }
            }
        }
        if requestedTrackKey == key { requestedTrackKey = "" }
    }

    // A 72x72 thumbnail keeps subtle cover hues without decoding full-size art.
    // Group similar hues instead of choosing the single brightest pixel or logo.
    nonisolated private static func extract(from cgImage: CGImage) -> NightwellArtworkColors? {
        let side = 72
        var pixels = [UInt8](repeating: 0, count: side * side * 4)
        let valid = pixels.withUnsafeMutableBytes { bytes -> Bool in
            guard let context = CGContext(
                data: bytes.baseAddress, width: side, height: side,
                bitsPerComponent: 8, bytesPerRow: side * 4,
                space: CGColorSpaceCreateDeviceRGB(),
                bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue |
                            CGBitmapInfo.byteOrder32Big.rawValue
            ) else { return false }
            context.interpolationQuality = .high
            context.draw(cgImage, in: CGRect(x: 0, y: 0, width: side, height: side))
            return true
        }
        guard valid else { return nil }

        #if NW_RUST_CORE
        var rgb = [Double](repeating: 0, count: 6)
        let success = pixels.withUnsafeBufferPointer { input in
            rgb.withUnsafeMutableBufferPointer { output in
                nw_artwork_palette(input.baseAddress, input.count, side, side, output.baseAddress, output.count)
            }
        }
        guard success else { return nil }
        return .init(primary: .init(r: rgb[0], g: rgb[1], b: rgb[2]),
                     secondary: .init(r: rgb[3], g: rgb[4], b: rgb[5]))
        #else
        struct Bucket {
            var weight = 0.0
            var r = 0.0
            var g = 0.0
            var b = 0.0

            mutating func add(r: Double, g: Double, b: Double, weight: Double) {
                self.weight += weight
                self.r += r * weight
                self.g += g * weight
                self.b += b * weight
            }
            mutating func merge(_ other: Bucket, multiplier: Double) {
                weight += other.weight * multiplier
                r += other.r * multiplier
                g += other.g * multiplier
                b += other.b * multiplier
            }
            var average: NightwellRGB {
                let total = max(weight, 0.00001)
                return .init(r: r / total, g: g / total, b: b / total)
            }
        }

        let bucketCount = 48
        var bins = [Bucket](repeating: Bucket(), count: bucketCount)
        var neutral = Bucket()

        for pixel in 0..<(side * side) {
            let k = pixel * 4
            let alpha = Double(pixels[k + 3]) / 255
            guard alpha > 0.70 else { continue }
            let r = Double(pixels[k]) / 255
            let g = Double(pixels[k + 1]) / 255
            let b = Double(pixels[k + 2]) / 255
            let high = max(r, max(g, b))
            let low = min(r, min(g, b))
            let chroma = high - low
            let saturation = high > 0 ? chroma / high : 0

            let dx = (Double(pixel % side) + 0.5) / Double(side) - 0.5
            let dy = (Double(pixel / side) + 0.5) / Double(side) - 0.5
            let centrality = 1.12 - 0.16 * min(1, hypot(dx, dy) / 0.7072)
            // Fallback for monochrome, dark and pastel covers must use their
            // actual RGB values, not an unrelated default purple palette.
            neutral.add(r: r, g: g, b: b, weight: centrality * (high > 0.06 && high < 0.96 ? 1 : 0.3))

            // Exclude logos, white type and black borders from colourful clusters.
            guard saturation > 0.13, high > 0.11, high < 0.96, chroma > 0.045 else { continue }
            var hue: Double
            if high == r { hue = (g - b) / chroma }
            else if high == g { hue = (b - r) / chroma + 2 }
            else { hue = (r - g) / chroma + 4 }
            hue = (hue / 6).truncatingRemainder(dividingBy: 1)
            if hue < 0 { hue += 1 }
            let index = min(bucketCount - 1, Int(hue * Double(bucketCount)))

            // Favour large coherent colour regions over tiny saturated highlights.
            // The original hue and RGB proportions are preserved.
            let brightnessBalance = 0.68 + 0.32 * (1 - abs(high - 0.58))
            let weight = centrality * (0.72 + 0.55 * saturation) * brightnessBalance
            bins[index].add(r: r, g: g, b: b, weight: weight)
        }
        guard neutral.weight > 0 else { return nil }

        func usableColor(_ value: NightwellRGB) -> NightwellRGB {
            let peak = max(value.r, max(value.g, value.b))
            if peak < 0.0001 { return .init(r: 0.16, g: 0.16, b: 0.16) }
            // Adjust only brightness uniformly. No fabricated shift in hue.
            let target = min(0.86, max(0.25, peak))
            let factor = target / peak
            return .init(r: min(1, value.r * factor),
                         g: min(1, value.g * factor),
                         b: min(1, value.b * factor))
        }

        func combined(_ index: Int) -> Bucket {
            var result = Bucket()
            for shift in -1...1 {
                let neighbor = (index + shift + bucketCount) % bucketCount
                result.merge(bins[neighbor], multiplier: shift == 0 ? 1 : 0.82)
            }
            return result
        }
        let clusters = (0..<bucketCount)
            .map { (index: $0, value: combined($0)) }
            .sorted { $0.value.weight > $1.value.weight }

        guard let best = clusters.first, best.value.weight > 0 else {
            let primary = usableColor(neutral.average)
            return .init(primary: primary,
                         secondary: .init(r: primary.r * 0.68,
                                          g: primary.g * 0.68,
                                          b: primary.b * 0.68))
        }

        let primary = usableColor(best.value.average)
        let alternate = clusters.first { candidate in
            let distance = min(abs(candidate.index - best.index),
                               bucketCount - abs(candidate.index - best.index))
            return distance >= 5 && candidate.value.weight >= best.value.weight * 0.16
        }
        let secondary: NightwellRGB
        if let alternate {
            secondary = usableColor(alternate.value.average)
        } else {
            // Single-colour artwork should remain single-hue rather than
            // generating an unrelated blue or purple second colour.
            secondary = .init(r: primary.r * 0.66,
                              g: primary.g * 0.66,
                              b: primary.b * 0.66)
        }
        return .init(primary: primary, secondary: secondary)
        #endif
    }
}


// A shared, noninteractive edge light. Existing cover sampling is reused across
// tabs and the player; no artwork decoding occurs in the render loop.
struct NightwellArtworkEdgeGlow: View {
    @Environment(\.nightwellAppearance) private var appearance
    @EnvironmentObject private var palette: NightwellArtworkPalette
    @Environment(\.scenePhase) private var scene
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @ObservedObject private var premium = PremiumFeatureState.shared
    @AppStorage("nw-ambient-animate-when-paused") private var animatePaused = true
    @AppStorage("nw-ambient-audio-sensitivity") private var sensitivity = 4.0
    @ObservedObject private var status: TrackStatus
    var active = true
    @State private var frameTime = ProcessInfo.processInfo.systemUptime
    @State private var phaseOffset = 0.0
    @State private var phaseAnchor: TimeInterval?
    @State private var phaseSpeed = 1.0
    @State private var phaseInitialized = false

    init(clock: PlaybackClock, active: Bool = true) {
        _status = ObservedObject(wrappedValue: clock.status)
        self.active = active
    }

    private var playing: Bool { status.playing }

    // All placements move, not only the Home perimeter. The paused-animation
    // preference and Reduce Motion still apply to the entire shared renderer.
    private var flows: Bool {
        active && scene == .active && !reduceMotion && (playing || animatePaused)
    }

    private var speed: Double {
        let value = premium.allowed ? premium.preferences.ribbon_speed : 1.0
        return value.isFinite ? min(1.5, max(0.5, value)) : 1.0
    }

    private struct FrameRequest: Equatable {
        let foreground: Bool
        let active: Bool
        let playing: Bool
        let reduced: Bool
        let flows: Bool
        let speed: Double
        let colors: NightwellArtworkColors
        let placement: NightwellGlowPlacement
    }

    private var frameRequest: FrameRequest {
        FrameRequest(foreground: scene == .active, active: active, playing: playing,
                     reduced: reduceMotion, flows: flows, speed: speed,
                     colors: palette.colors, placement: palette.glowTarget)
    }

    var body: some View {
        let request = frameRequest
        let now = frameTime
        let colors = reduceMotion ? palette.colors : palette.at(now)
        let weights = reduceMotion ? NightwellGlowWeights(palette.glowTarget) : palette.glowWeights(at: now)
        let phase = phase(at: now)
        let energy = weights.perimeter > 0.01 && active && playing && !reduceMotion ? audioEnergy() : 0
        let strength = intensity * (appearance == .winter ? 0.67 : 1.0)
        let reduced = reduceMotion
        Canvas(opaque: false, rendersAsynchronously: true) { context, size in
            draw(context: context, size: size, colors: colors,
                 weights: weights, phase: phase, strength: strength, energy: energy, reduced: reduced)
        }
        // A view-owned cancellable task is recreated whenever foreground,
        // placement or playback changes. It never relies on a paused
        // TimelineView schedule being re-armed by SwiftUI.
        .task(id: request) { await renderFrames(request) }
        .onDisappear {
            updateMotion(running: false, speed: speed, now: ProcessInfo.processInfo.systemUptime)
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }

    @MainActor
    private func renderFrames(_ request: FrameRequest) async {
        guard !Task.isCancelled else { return }
        let now = ProcessInfo.processInfo.systemUptime
        updateMotion(running: request.flows, speed: request.speed, now: now)
        frameTime = now
        guard request.foreground && !request.reduced else { return }

        // Even when motion is disabled, finish palette/placement crossfades.
        // On static screens the loop exits, and backgrounding cancels it.
        let transitionDeadline = now + 1.35
        while !Task.isCancelled {
            let lowPower = ProcessInfo.processInfo.isLowPowerModeEnabled
            let interval: UInt64 = (!request.active || lowPower) ? 100_000_000 : (request.playing ? 33_333_333 : 66_666_667)
            do { try await Task.sleep(nanoseconds: interval) }
            catch { return }
            guard !Task.isCancelled else { return }
            let tick = ProcessInfo.processInfo.systemUptime
            frameTime = tick
            if !request.flows && tick >= transitionDeadline { return }
        }
    }

    private func phase(at time: TimeInterval) -> Double {
        guard let anchor = phaseAnchor else { return phaseOffset }
        return phaseOffset + max(0, time - anchor) * 0.085 * phaseSpeed
    }

    private func updateMotion(running: Bool, speed: Double, now: TimeInterval) {
        // Use the same monotonic time source for the anchor and every frame.
        // Retain the phase on suspension and navigation instead of resetting it.
        if !phaseInitialized {
            phaseOffset = (now * 0.085 * speed).truncatingRemainder(dividingBy: 1)
            phaseInitialized = true
        } else {
            phaseOffset = phase(at: now).truncatingRemainder(dividingBy: 1)
        }
        phaseSpeed = speed
        phaseAnchor = running ? now : nil
    }

    private var intensity: Double {
        let value = premium.allowed ? premium.preferences.ribbon_intensity : 1.0
        return value.isFinite ? min(1.5, max(0.5, value)) : 1.0
    }

    private func draw(context: GraphicsContext, size: CGSize, colors: NightwellArtworkColors,
                      weights: NightwellGlowWeights, phase: Double, strength: Double, energy: Double, reduced: Bool) {
        let w = Double(size.width), h = Double(size.height)
        guard w > 1, h > 1 else { return }
        let short = min(w, h)
        let bounds = Path(CGRect(origin: .zero, size: size))
        let main = colors.primary.color
        let alternate = colors.secondary.color

        // Wide radial falloffs are evaluated over the same screen-sized path.
        // Unlike a blurred border, they do not have a safe-area edge to reveal.
        if weights.perimeter > 0.001 {
            let alpha = weights.perimeter * strength
            let radius = short * 0.96
            let peak = min(0.72, (0.46 + energy * 0.12) * alpha)
            let primaryGradient = glowGradient(main, opacity: peak)
            let secondaryGradient = glowGradient(alternate, opacity: peak)
            for index in 0..<6 {
                let position = perimeterPoint(phase + Double(index) / 6, width: w, height: h)
                light(context, bounds: bounds, gradient: index.isMultiple(of: 2) ? primaryGradient : secondaryGradient,
                      center: position, radius: radius)
            }
            // A restrained base wash fills the gaps between moving edge lights.
            let wash = glowGradient(main, opacity: min(0.32, 0.19 * alpha))
            for x in [0.0, w] {
                light(context, bounds: bounds, gradient: wash, center: CGPoint(x: x, y: h * 0.5),
                      radius: short * 0.78)
            }
        }

        if weights.top > 0.001 {
            endGlow(context, bounds: bounds, main: main, alternate: alternate,
                    width: w, height: h, upper: true, phase: phase, strength: weights.top * strength, reduced: reduced)
        }
        if weights.bottom > 0.001 {
            endGlow(context, bounds: bounds, main: main, alternate: alternate,
                    width: w, height: h, upper: false, phase: phase, strength: weights.bottom * strength, reduced: reduced)
        }
    }

    private func endGlow(_ context: GraphicsContext, bounds: Path, main: Color, alternate: Color,
                         width w: Double, height h: Double, upper: Bool, phase: Double, strength: Double, reduced: Bool) {
        let y = upper ? 0.0 : h
        let innerY = upper ? h * 0.12 : h * 0.88
        let short = min(w, h)
        let angle = phase * 2 * Double.pi
        let wave = reduced ? 0.0 : sin(angle)
        let drift = reduced ? 0.0 : cos(angle)
        let secondaryWave = reduced ? 0.0 : sin(angle + .pi * 0.67)
        let direction = upper ? 1.0 : -1.0
        // Keep the original top/bottom falloff and brightness, moving the
        // light centers gently within their existing edge region.
        light(context, bounds: bounds, tint: main,
              center: CGPoint(x: w * (0.5 + 0.25 * wave), y: y),
              radius: max(w, h) * 0.55, opacity: min(0.5, 0.30 * strength))
        light(context, bounds: bounds, tint: main,
              center: CGPoint(x: short * 0.12 * (1 + drift), y: innerY + direction * short * 0.055 * wave),
              radius: short * 0.72, opacity: min(0.75, 0.57 * strength))
        light(context, bounds: bounds, tint: alternate,
              center: CGPoint(x: w - short * 0.12 * (1 - drift), y: innerY - direction * short * 0.055 * wave),
              radius: short * 0.72, opacity: min(0.65, 0.48 * strength))
        light(context, bounds: bounds, tint: main,
              center: CGPoint(x: w * (0.5 - 0.25 * secondaryWave), y: y + direction * short * 0.04 * drift),
              radius: short * 0.64, opacity: min(0.65, 0.42 * strength))
    }

    private func glowGradient(_ tint: Color, opacity: Double) -> Gradient {
        let stops: [Gradient.Stop] = [
            .init(color: tint.opacity(opacity), location: 0),
            .init(color: tint.opacity(opacity * 0.62), location: 0.24),
            .init(color: tint.opacity(opacity * 0.19), location: 0.60),
            .init(color: tint.opacity(opacity * 0.025), location: 0.86),
            .init(color: tint.opacity(0), location: 1)
        ]
        return Gradient(stops: stops)
    }

    private func light(_ context: GraphicsContext, bounds: Path, tint: Color,
                       center: CGPoint, radius: Double, opacity: Double) {
        light(context, bounds: bounds, gradient: glowGradient(tint, opacity: opacity), center: center, radius: radius)
    }

    private func light(_ context: GraphicsContext, bounds: Path, gradient: Gradient,
                       center: CGPoint, radius: Double) {
        context.fill(bounds, with: .radialGradient(gradient, center: center, startRadius: 0, endRadius: radius))
    }

    private func perimeterPoint(_ phase: Double, width w: Double, height h: Double) -> CGPoint {
        let length = 2 * (w + h)
        var distance = (phase - floor(phase)) * length
        if distance < w { return CGPoint(x: distance, y: 0) }
        distance -= w
        if distance < h { return CGPoint(x: w, y: distance) }
        distance -= h
        if distance < w { return CGPoint(x: w - distance, y: h) }
        return CGPoint(x: 0, y: h - (distance - w))
    }

    private func audioEnergy() -> Double {
        let levels = NativePlayer.shared.auraLevels()
        let enabled = premium.allowed
            ? [premium.preferences.aura_voice, premium.preferences.aura_low,
               premium.preferences.aura_mid, premium.preferences.aura_high]
            : [true, true, true, true]
        var sum = 0.0
        for (index, value) in levels.enumerated() {
            if index < enabled.count && enabled[index] && value.isFinite {
                sum += min(1, max(0, value))
            }
        }
        let mean = sum / Double(max(1, levels.count))
        let gain = sensitivity.isFinite ? min(4, max(0.5, sensitivity)) : 4
        return min(1, pow(mean, 0.56) * gain * 0.50)
    }
}
