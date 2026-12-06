import AVFoundation
import AudioToolbox

// Main-thread owner. The audible file is rendered through EQ on every route.
// AVPlayer remains the streaming fallback while the bounded export is prepared.
final class NativeEQPlayback {
    let engine = AVAudioEngine()
    let node = AVAudioPlayerNode()
    let equalizer = AVAudioUnitEQ(numberOfBands: 5)
    // A bypassed time-pitch unit can still introduce latency and retain
    // audio across seeks. Keep the original EQ graph when no effect is used.
    private lazy var timePitch = AVAudioUnitTimePitch()
    private var pitchAttached = false
    private var pitchConnected = false
    private lazy var roomReverb: AVAudioUnitReverb = {
        let unit = AVAudioUnitReverb()
        unit.loadFactoryPreset(.cathedral)
        unit.wetDryMix = 0
        return unit
    }()
    private var roomAttached = false
    private var acousticMix: Float = 0
    var acousticActive: Bool { acousticMix > 0 }
    var acousticWetDryMix: Float { acousticMix }
    private var speed: Float = 1
    private var pitch: Float = 0
    let limiter = AVAudioUnitEffect(audioComponentDescription: AudioComponentDescription(
        componentType: kAudioUnitType_Effect,
        componentSubType: kAudioUnitSubType_PeakLimiter,
        componentManufacturer: kAudioUnitManufacturer_Apple,
        componentFlags: 0, componentFlagsMask: 0))
    private var file: AVAudioFile?
    private var temporary: URL?
    private var offset = 0.0
    private var pausedPosition: Double?
    private var scheduled = UUID()
    private var expiry = 0.0
    private var values = [Double](repeating: 0, count: 5)
    private var appliedBands: [Double] = []
    private var appliedRate = 0.0
    var onEnd: (() -> Void)?
    var ready: Bool { file != nil }
    var playing: Bool { node.isPlaying && engine.isRunning }
    var volume: Float {
        get { engine.mainMixerNode.outputVolume }
        set { engine.mainMixerNode.outputVolume = newValue }
    }
    var position: Double {
        if let pausedPosition { return pausedPosition }
        guard let file else { return offset }
        guard let time = node.lastRenderTime, let playerTime = node.playerTime(forNodeTime: time) else { return offset }
        return min(Double(file.length) / file.processingFormat.sampleRate,
                   offset + Double(playerTime.sampleTime) / playerTime.sampleRate)
    }
    init() {
        engine.attach(node)
        engine.attach(equalizer)
        engine.attach(limiter)
        AudioUnitSetParameter(limiter.audioUnit, kLimiterParam_PreGain, kAudioUnitScope_Global, 0, 0, 0)
        // Use the unit's normal look-ahead window. A 1 ms attack overreacts
        // to a sustained, heavily boosted signal and audibly pumps its level.
        AudioUnitSetParameter(limiter.audioUnit, kLimiterParam_AttackTime, kAudioUnitScope_Global, 0, 0.012, 0)
        AudioUnitSetParameter(limiter.audioUnit, kLimiterParam_DecayTime, kAudioUnitScope_Global, 0, 0.024, 0)
    }
    func set(_ values: [Double], until: Double) {
        self.values = values.count == 5 ? values.map { $0.isFinite ? min(6, max(-6, $0)) : 0 } : [0,0,0,0,0]
        expiry = until
        apply()
    }
    private var needsTimePitch: Bool { abs(speed - 1) >= 0.001 || abs(pitch) >= 0.001 }
    func setSpeed(_ speed: Double, pitch: Double, acoustic: Double? = nil) throws {
        let nextSpeed = Float(speed.isFinite ? min(2, max(0.5, speed)) : 1)
        let nextPitch = Float(pitch.isFinite ? min(1200, max(-1200, pitch * 100)) : 0)
        let nextRoom = acoustic.map { Float($0.isFinite ? min(70, max(0, $0)) : 0) } ?? acousticMix
        guard nextSpeed != self.speed || nextPitch != self.pitch || nextRoom != acousticMix else { return }
        let wasPlaying = playing
        let savedPosition = position
        self.speed = nextSpeed; self.pitch = nextPitch; acousticMix = nextRoom
        if roomAttached { roomReverb.wetDryMix = nextRoom }
        guard let file else { return }
        if needsTimePitch != pitchConnected || acousticActive != roomAttached {
            engine.stop()
            node.stop()
            connect(format: file.processingFormat)
            try seek(savedPosition, playing: wasPlaying)
        } else if pitchConnected {
            timePitch.rate = nextSpeed
            timePitch.pitch = nextPitch
        }
    }
    func apply() {
        let bands = Date().timeIntervalSince1970 < expiry ? values : [0,0,0,0,0]
        let rate = file?.processingFormat.sampleRate ?? 44100
        guard bands != appliedBands || rate != appliedRate else { return }
        appliedBands = bands; appliedRate = rate
        for (index, frequency) in [60.0,250,1000,4000,12000].enumerated() {
            let band = equalizer.bands[index]
            band.filterType = .parametric
            band.frequency = Float(min(frequency, rate * 0.45))
            band.bandwidth = 2
            band.gain = Float(bands[index])
            band.bypass = false
        }
        // Frequency controls must not also turn down the whole track. Peaks
        // above full scale are handled after EQ by the limiter, only as needed.
        equalizer.globalGain = 0
    }
    func load(_ url: URL, temporary: Bool, position: Double, playing: Bool) throws {
        stop()
        let input = try AVAudioFile(forReading: url)
        guard input.length > 0, input.processingFormat.sampleRate > 0 else { throw URLError(.cannotDecodeContentData) }
        file = input
        self.temporary = temporary ? url : nil
        connect(format: input.processingFormat)
        appliedBands = []
        apply()
        do { try seek(position, playing: playing) } catch { stop(); throw error }
    }
    func connect(format: AVAudioFormat) {
        engine.connect(node, to: equalizer, format: format)
        engine.disconnectNodeOutput(equalizer)
        if pitchConnected { engine.disconnectNodeOutput(timePitch) }
        if roomAttached { engine.disconnectNodeOutput(roomReverb) }
        let finalSource: AVAudioNode
        if needsTimePitch {
            if !pitchAttached { engine.attach(timePitch); pitchAttached = true }
            timePitch.rate = speed
            timePitch.pitch = pitch
            timePitch.bypass = false
            engine.connect(equalizer, to: timePitch, format: format)
            finalSource = timePitch
        } else {
            if pitchAttached { engine.detach(timePitch); pitchAttached = false }
            finalSource = equalizer
        }
        pitchConnected = needsTimePitch
        if acousticActive {
            if !roomAttached { engine.attach(roomReverb); roomAttached = true }
            roomReverb.wetDryMix = acousticMix
            engine.connect(finalSource, to: roomReverb, format: format)
            engine.connect(roomReverb, to: limiter, format: format)
        } else {
            if roomAttached { engine.detach(roomReverb); roomAttached = false }
            engine.connect(finalSource, to: limiter, format: format)
        }
        engine.connect(limiter, to: engine.mainMixerNode, format: format)
    }
    func seek(_ seconds: Double, playing: Bool) throws {
        guard let file, file.length > 0 else { return }
        let rate = file.processingFormat.sampleRate
        guard rate.isFinite, rate > 0 else { throw URLError(.cannotDecodeContentData) }
        // Clamp before converting Double to AVAudioFramePosition. At the very
        // end of playback, an invalid/infinite duration can otherwise trigger
        // a Swift integer-conversion trap and terminate the entire process.
        let requested = seconds.isFinite ? max(0, seconds) : 0
        let rawFrame = min(Double(file.length - 1), min(Double(Int64.max / 2), requested * rate))
        guard rawFrame.isFinite && rawFrame >= 0 else {
            throw URLError(.cannotDecodeContentData)
        }
        let frame = AVAudioFramePosition(rawFrame)
        // AVAudioPlayerNode.scheduleSegment accepts a UInt32 frame count.
        // A malformed or exceptionally long file must fall back to AVPlayer
        // instead of trapping on the narrowing integer conversion.
        let remainingFrames = file.length - frame
        guard remainingFrames > 0,
              remainingFrames <= AVAudioFramePosition(UInt32.max) else {
            throw URLError(.cannotDecodeContentData)
        }
        scheduled = UUID()
        let expected = scheduled
        node.stop()
        if pitchConnected { timePitch.reset() }
        if roomAttached { roomReverb.reset() }
        offset = Double(frame) / rate
        pausedPosition = playing ? nil : offset
        node.scheduleSegment(file, startingFrame: frame, frameCount: AVAudioFrameCount(remainingFrames), at: nil,
                             completionCallbackType: .dataPlayedBack) { [weak self] _ in
            DispatchQueue.main.async {
                guard let self, self.scheduled == expected else { return }
                self.onEnd?()
            }
        }
        if playing { try play() }
    }
    func play() throws {
        guard ready else { return }
        if !engine.isRunning { engine.prepare(); try engine.start() }
        node.play()
        pausedPosition = nil
    }
    func pause() {
        let current = position
        node.pause()
        // Stop rendering silence so the system observes paused audio playback.
        // Pausing retains the graph and scheduled file for the next play().
        engine.pause()
        // Pausing invalidates the render timestamp. Keep the clock separately
        // from offset, which remains the origin of the scheduled file segment.
        pausedPosition = current
    }
    func rebuild(playing: Bool) throws {
        let current = position
        engine.stop()
        try seek(current, playing: playing)
    }
    func stop() {
        scheduled = UUID()
        node.stop(); engine.stop(); file = nil; offset = 0; pausedPosition = nil
        if roomAttached { roomReverb.reset() }
        if let temporary { try? FileManager.default.removeItem(at: temporary) }
        temporary = nil
    }
}
