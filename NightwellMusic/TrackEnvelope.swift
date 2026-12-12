import AVFoundation
#if NW_RUST_CORE
import NightwellCore
#endif

// Decodes a file as data. It never creates a player, engine, audio session or tap.
struct TrackEnvelope: Codable {
    let framesPerSecond: Double
    let duration: Double
    let levels: [Float]
    // Independent whole-file PCM RMS for sound leveling, optional for old caches.
    let averageRMS: Float?

    var valid: Bool {
        framesPerSecond.isFinite && framesPerSecond > 0 && framesPerSecond <= 30 &&
        duration.isFinite && duration > 0 && duration <= 1800 && !levels.isEmpty &&
        levels.count <= 54001 && levels.allSatisfy { $0.isFinite && $0 >= 0 && $0 <= 1 } &&
        (averageRMS == nil || (averageRMS!.isFinite && averageRMS! >= 0 && averageRMS! <= 1))
    }
    func level(at seconds: Double, playing: Bool) -> Double {
        #if NW_RUST_CORE
        return levels.withUnsafeBufferPointer {
            nw_envelope_level($0.baseAddress, $0.count, framesPerSecond, duration, seconds, playing)
        }
        #else
        guard playing, duration.isFinite, seconds.isFinite, seconds >= 0,
              seconds < duration, framesPerSecond.isFinite, framesPerSecond > 0,
              framesPerSecond <= 30, !levels.isEmpty else { return 0 }
        let position = min(Double(levels.count - 1), seconds * framesPerSecond)
        guard position.isFinite, position >= 0 else { return 0 }
        let index = Int(position)
        let next = min(levels.count - 1, index + 1)
        let fraction = position - floor(position)
        let value = Double(levels[index]) * (1 - fraction) + Double(levels[next]) * fraction
        return value.isFinite ? min(1, max(0, value)) : 0
        #endif
    }
    static func analyse(_ url: URL, cancelled: () -> Bool = { false }) throws -> TrackEnvelope {
        if cancelled() { throw CancellationError() }
        let file = try AVAudioFile(forReading: url, commonFormat: .pcmFormatFloat32, interleaved: false)
        let format = file.processingFormat, rate = file.processingFormat.sampleRate
        let duration = Double(file.length) / rate
        guard rate.isFinite, rate >= 8000, rate <= 192000,
              duration.isFinite, duration > 0, duration <= 1800,
              format.channelCount > 0, format.channelCount <= 8,
              let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: 4096) else { throw URLError(.cannotDecodeContentData) }
        #if NW_RUST_CORE
        guard let core = nw_envelope_create(rate) else { throw URLError(.cannotDecodeContentData) }
        defer { nw_envelope_destroy(core) }
        while file.framePosition < file.length {
            if cancelled() { throw CancellationError() }
            try file.read(into: buffer)
            guard buffer.frameLength > 0, let channels = buffer.floatChannelData else { break }
            let planes: [UnsafePointer<Float>?] = (0..<Int(format.channelCount)).map { UnsafePointer(channels[$0]) }
            let success = planes.withUnsafeBufferPointer {
                nw_envelope_feed(core, $0.baseAddress, $0.count, Int(buffer.frameLength))
            }
            guard success else { throw URLError(.cannotDecodeContentData) }
        }
        if cancelled() { throw CancellationError() }
        var levels = [Float](repeating: 0, count: 54001)
        var fps = 0.0, rms: Float = -1
        let count = levels.withUnsafeMutableBufferPointer {
            nw_envelope_finish(core, $0.baseAddress, $0.count, &fps, &rms)
        }
        guard count > 0, count <= levels.count else { throw URLError(.cannotDecodeContentData) }
        let result = TrackEnvelope(framesPerSecond: fps, duration: duration,
            levels: Array(levels.prefix(count)), averageRMS: rms >= 0 ? rms : nil)
        #else
        let window = max(1, Int((rate / 20).rounded()))
        let lowAlpha = 1 - exp(-2 * .pi * 220 / rate), dcAlpha = 1 - exp(-2 * .pi * 30 / rate)
        var low = 0.0, dc = 0.0, sum = 0.0, bassSum = 0.0, frames = 0
        var totalPower = 0.0, totalFrames = 0
        var levels: [Float] = []
        levels.reserveCapacity(Int(duration * 21) + 1)
        func appendWindow() {
            guard frames > 0 else { return }
            levels.append(Float(min(1, sqrt(sum / Double(frames)) * 0.7 + sqrt(bassSum / Double(frames)) * 3.8)))
            sum = 0; bassSum = 0; frames = 0
        }
        while file.framePosition < file.length {
            if cancelled() { throw CancellationError() }
            try file.read(into: buffer)
            guard buffer.frameLength > 0, let channels = buffer.floatChannelData else { break }
            for frame in 0..<Int(buffer.frameLength) {
                var mono = 0.0, power = 0.0
                for channel in 0..<Int(format.channelCount) {
                    let raw = Double(channels[channel][frame]), sample = raw.isFinite ? raw : 0
                    mono += sample; power += sample * sample
                }
                mono /= Double(format.channelCount); power /= Double(format.channelCount)
                dc += dcAlpha * (mono - dc); low += lowAlpha * (mono - dc - low)
                sum += power; bassSum += low * low; frames += 1
                totalPower += power; totalFrames += 1
                if frames == window { appendWindow() }
            }
        }
        appendWindow()
        if cancelled() { throw CancellationError() }
        let trackRMS = totalFrames > 0 ? Float(sqrt(totalPower / Double(totalFrames))) : nil
        let result = TrackEnvelope(framesPerSecond: rate / Double(window), duration: duration,
                                   levels: levels, averageRMS: trackRMS)
        #endif
        guard result.valid else { throw URLError(.cannotDecodeContentData) }
        return result
    }
}
