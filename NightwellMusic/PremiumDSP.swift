import Foundation
#if NW_RUST_CORE
import NightwellCore

// Native tap callbacks own the filter history; UI only publishes settings.
final class PremiumDSP {
    private let core = nw_eq_new()
    private let lock = NSLock()
    private var requested = [Double](repeating: 0, count: 5)
    private var deadline = 0.0
    deinit { nw_eq_free(core) }
    func set(_ values: [Double], until: Double) {
        lock.lock(); requested = values.count == 5 ? values : [0,0,0,0,0]; deadline = until; lock.unlock()
    }
    var processing: Bool { nw_eq_active(core) }
    func prepare(rate: Double, channels: Int) {
        guard channels > 0, lock.try() else { return }
        let values = Date().timeIntervalSince1970 < deadline ? requested : [0,0,0,0,0]
        lock.unlock()
        values.withUnsafeBufferPointer { nw_eq_prepare(core, $0.baseAddress, $0.count, rate, channels) }
    }
    func sample(_ input: Double, channel: Int) -> Double {
        guard channel >= 0 else { return input }
        return nw_eq_sample(core, input, channel)
    }
}

final class StreamRoomDSP {
    private let core = nw_room_new()
    private let lock = NSLock()
    private var requested: Float = 0
    deinit { nw_room_free(core) }
    func set(_ amount: Double) {
        lock.lock(); requested = Float(amount.isFinite ? min(70, max(0, amount)) / 100 : 0); lock.unlock()
    }
    func configure(rate: Double, channels: Int) {
        nw_room_configure(core, rate, max(0, channels))
    }
    func prepare() {
        guard lock.try() else { return }
        let amount = requested
        lock.unlock()
        nw_room_wet(core, amount)
    }
    var processing: Bool { nw_room_active(core) }
    func sample(_ input: Double, channel: Int) -> Double {
        guard channel >= 0 else { return input }
        return nw_room_sample(core, input, channel)
    }
}
#else

// Peaking biquads, independent state per channel. Uses only the existing player's PCM tap.
final class PremiumDSP {
    private let lock = NSLock()
    private var requested = [Double](repeating: 0, count: 5)
    private var deadline = 0.0
    private var applied = [Double]()
    private var rate = 0.0
    private var coefficients = Array(repeating: [Double](repeating: 0, count: 5), count: 5)
    private var z1 = [[Double]](), z2 = [[Double]]()
    private var gain = 1.0
    func set(_ values: [Double], until: Double) {
        lock.lock(); requested = values.count == 5 ? values.map { $0.isFinite ? min(6, max(-6, $0)) : 0 } : [0,0,0,0,0]; deadline = until; lock.unlock()
    }
    private var active = false
    var processing: Bool { active }
    func prepare(rate: Double, channels: Int) {
        guard lock.try() else { return }
        let values = Date().timeIntervalSince1970 < deadline ? requested : [0,0,0,0,0]
        lock.unlock()
        guard rate > 0, channels > 0 else { return }
        guard values != applied || self.rate != rate || z1.count != channels else { return }
        applied = values; self.rate = rate
        active = values.contains { $0 != 0 }
        gain = 1
        for (i, frequency) in [60.0,250,1000,4000,12000].enumerated() {
            let a = pow(10, values[i] / 40), w = 2 * Double.pi * min(frequency, rate * 0.45) / rate
            let alpha = sin(w) / 2, c = cos(w), d = 1 + alpha / a
            coefficients[i] = [(1 + alpha*a)/d, -2*c/d, (1-alpha*a)/d, -2*c/d, (1-alpha/a)/d]
        }
        z1 = Array(repeating: [Double](repeating: 0, count: 5), count: channels); z2 = z1
    }
    func sample(_ input: Double, channel: Int) -> Double {
        guard active, channel >= 0, channel < z1.count else { return input }
        var x = input * gain
        for i in 0..<5 { let c = coefficients[i]; let y = c[0]*x + z1[channel][i]; z1[channel][i] = c[1]*x - c[3]*y + z2[channel][i]; z2[channel][i] = c[2]*x - c[4]*y; x = y }
        return x.isFinite ? min(1, max(-1, x)) : 0
    }
}

// Bounded stereo/multichannel feedback-delay network for live PCM.
// Storage is allocated during format preparation, not per audio sample.
final class StreamRoomDSP {
    private var delays: [[Float]] = []
    private var starts: [Int] = []
    private var lengths: [Int] = []
    private var cursor: [Int] = []
    private var damp: [Float] = []
    private var channels = 0
    private var wet: Float = 0
    private let lock = NSLock()
    private var requested: Float = 0
    func set(_ amount: Double) {
        lock.lock(); requested = Float(amount.isFinite ? min(70, max(0, amount)) / 100 : 0); lock.unlock()
    }
    func configure(rate: Double, channels: Int) {
        guard rate.isFinite, rate >= 8000, rate <= 192000, channels > 0, channels <= 8 else {
            self.channels = 0; delays = []; return
        }
        self.channels = channels
        let times = [0.071, 0.089, 0.113, 0.139]
        lengths = (0..<channels).flatMap { ch in times.map { max(1, Int(($0 + Double(ch % 2) * 0.009) * rate)) } }
        starts = []; var offset = 0
        for length in lengths { starts.append(offset); offset += length }
        // One contiguous delay bank, avoiding nested copy-on-write in sample().
        delays = [[Float](repeating: 0, count: offset)]
        cursor = [Int](repeating: 0, count: lengths.count)
        damp = [Float](repeating: 0, count: lengths.count)
        wet = 0
    }
    func prepare() {
        guard lock.try() else { return }
        wet = requested; lock.unlock()
    }
    var processing: Bool { wet > 0 && channels > 0 }
    func sample(_ input: Double, channel: Int) -> Double {
        guard processing, channel >= 0, channel < channels else { return input }
        let dry = Float(input.isFinite ? input : 0)
        let base = channel * 4
        var reflected: Float = 0
        for line in base..<(base + 4) {
            let at = starts[line] + cursor[line]
            let previous = delays[0][at]
            damp[line] += 0.35 * (previous - damp[line])
            delays[0][at] = dry * 0.25 + damp[line] * 0.78
            cursor[line] += 1
            if cursor[line] == lengths[line] { cursor[line] = 0 }
            reflected += previous
        }
        let value = dry * (1 - wet * 0.45) + reflected * wet
        return Double(min(1, max(-1, value)))
    }
}

#endif
