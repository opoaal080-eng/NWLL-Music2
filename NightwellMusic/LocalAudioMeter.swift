import AVFoundation
import MediaToolbox
#if NW_RUST_CORE
import NightwellCore
#endif

/// One PCM tap for the visualizer and optional Premium sound processing.
final class LocalAudioMeter {
    let equalizer = PremiumDSP()
    private let room = StreamRoomDSP()
    private var attaching = false
    func setSound(_ bands: [Double], until: Double, acoustic: Double) {
        equalizer.set(bands, until: until)
        room.set(acoustic)
    }
    private let lock = NSLock()
    private var value = 0.0
    private var rawRMS = 0.0
    private var updated = 0.0
    private var format = AudioStreamBasicDescription()
    #if NW_RUST_CORE
    private let meterCore = nw_meter_create()
    deinit { nw_meter_destroy(meterCore) }
    private var levels = [Double](repeating: 0, count: 4)
    #else
    private var low = 0.0, dc = 0.0, sum = 0.0, bassSum = 0.0
    private var lowAlpha = 0.0, dcAlpha = 0.0
    private var midAlpha = 0.0, highAlpha = 0.0
    private var levels = [Double](repeating: 0, count: 4)
    private var bandSums = [Double](repeating: 0, count: 4)
    private var midFilter = 0.0, highFilter = 0.0
    private var frames = 0, window = 2205
    #endif
    private(set) var attached = false
    private var attachmentGeneration = UUID()
    // AVFoundation can still call a retired tap while a replacement is
    // prepared. The PCM format and DSP history are not shareable concurrently.
    private final class TapContext {
        let meter: LocalAudioMeter
        let generation: UUID
        init(_ meter: LocalAudioMeter, generation: UUID) {
            self.meter = meter; self.generation = generation
        }
    }
    private let pcmLock = NSLock()
    private var activeTap: UUID?

    func attach(to item: AVPlayerItem) {
        guard !attached, !attaching else { return }
        attaching = true
        attachmentGeneration = UUID(); let generation = attachmentGeneration
        #if canImport(NowPlaying)
        if #available(iOS 27.0, *) {
            install(on: item, track: nil, entireMix: true)
            attaching = false
            return
        }
        #endif
        // A real audio track is required for the mix to target the playing audio.
        // Track ID 0 on iOS 27 does not reliably invoke the audio tap.
        Task {
            let track = try? await item.asset.loadTracks(withMediaType: .audio).first
            await MainActor.run {
                guard self.attachmentGeneration == generation else { return }
                self.attaching = false
                guard let track else { return }
                self.install(on: item, track: track)
            }
        }
    }
    func detach(from item: AVPlayerItem) {
        attachmentGeneration = UUID(); attached = false; attaching = false
        pcmLock.lock(); activeTap = nil; pcmLock.unlock()
        if item.audioMix != nil { item.audioMix = nil }
        lock.lock(); value = 0; rawRMS = 0; updated = 0; lock.unlock()
    }
    private func install(on item: AVPlayerItem, track: AVAssetTrack?, entireMix: Bool = false) {
        let context = TapContext(self, generation: attachmentGeneration)
        var callbacks = MTAudioProcessingTapCallbacks(version: kMTAudioProcessingTapCallbacksVersion_0,
            clientInfo: Unmanaged.passRetained(context).toOpaque(),
            init: { _, client, storage in storage.pointee = client },
            finalize: { tap in Unmanaged<TapContext>.fromOpaque(MTAudioProcessingTapGetStorage(tap)).release() },
            prepare: { tap, _, description in
                let context = Unmanaged<TapContext>.fromOpaque(MTAudioProcessingTapGetStorage(tap)).takeUnretainedValue()
                context.meter.configure(description.pointee, generation: context.generation)
            }, unprepare: { _ in },
            process: { tap, count, _, buffers, produced, flags in
                let status = MTAudioProcessingTapGetSourceAudio(tap, count, buffers, flags, nil, produced)
                guard status == noErr, produced.pointee > 0 else { return }
                let context = Unmanaged<TapContext>.fromOpaque(MTAudioProcessingTapGetStorage(tap)).takeUnretainedValue()
                context.meter.consume(buffers, frames: Int(produced.pointee), generation: context.generation)
            })
        #if compiler(>=6.2)
        var result: MTAudioProcessingTap?
        #else
        var result: Unmanaged<MTAudioProcessingTap>?
        #endif
        let status = MTAudioProcessingTapCreate(kCFAllocatorDefault, &callbacks,
            kMTAudioProcessingTapCreationFlag_PostEffects, &result)
        #if compiler(>=6.2)
        let tap = result
        #else
        let tap = result?.takeRetainedValue()
        #endif
        guard status == noErr, let tap else {
            if let client = callbacks.clientInfo { Unmanaged<TapContext>.fromOpaque(client).release() }
            return
        }
        let parameters = AVMutableAudioMixInputParameters(track: track)
        #if canImport(NowPlaying)
        if #available(iOS 27.0, *), entireMix {
            parameters.trackID = AVAudioMixInputParametersTrackID.mixID.rawValue
        }
        #endif
        parameters.audioTapProcessor = tap
        let mix = AVMutableAudioMix(); mix.inputParameters = [parameters]
        pcmLock.lock()
        activeTap = context.generation
        format = AudioStreamBasicDescription()
        pcmLock.unlock()
        item.audioMix = mix; attached = true
    }

    private func configure(_ description: AudioStreamBasicDescription, generation: UUID) {
        pcmLock.lock(); defer { pcmLock.unlock() }
        guard activeTap == generation else { return }
        format = description
        #if NW_RUST_CORE
        nw_meter_configure(meterCore, description.mSampleRate)
        #else
        bandSums = [0,0,0,0]; midFilter = 0; highFilter = 0
        #endif
        // The audio tap receives a decoder-provided format. Never convert an
        // invalid/huge sample rate to Int on the real-time audio thread.
        guard description.mSampleRate.isFinite,
              description.mSampleRate > 0,
              description.mSampleRate <= 384_000 else {
            #if !NW_RUST_CORE
            window = 2205; frames = 0; low = 0; dc = 0; sum = 0; bassSum = 0
            #endif
            return
        }
        let rate = description.mSampleRate
        room.configure(rate: rate, channels: Int(description.mChannelsPerFrame))
        #if !NW_RUST_CORE
        window = max(1, Int(rate / 20)); frames = 0; low = 0; dc = 0; sum = 0; bassSum = 0
        lowAlpha = 1 - exp(-2 * .pi * 220 / rate); dcAlpha = 1 - exp(-2 * .pi * 30 / rate)
        midAlpha = 1 - exp(-2 * .pi * 1500 / rate)
        highAlpha = 1 - exp(-2 * .pi * 4500 / rate)
        #endif
    }
    private func consume(_ pointer: UnsafeMutablePointer<AudioBufferList>, frames count: Int, generation: UUID) {
        // Leave the original samples untouched if another tap is being
        // configured. Never block the real-time processing callback.
        guard pcmLock.try() else { return }
        defer { pcmLock.unlock() }
        guard activeTap == generation,
              format.mFormatID == kAudioFormatLinearPCM,
              format.mSampleRate.isFinite, format.mSampleRate > 0,
              format.mSampleRate <= 384_000,
              format.mChannelsPerFrame > 0, format.mChannelsPerFrame <= 32,
              count > 0, count <= 65_536 else { return }
        let floating = format.mFormatFlags & kAudioFormatFlagIsFloat != 0
        let bits = Int(format.mBitsPerChannel), bytes = bits / 8
        guard (floating && bits == 32) || (!floating && bits == 16) else { return }
        let buffers = UnsafeMutableAudioBufferListPointer(pointer)
        let channelCount = Int(format.mChannelsPerFrame)
        equalizer.prepare(rate: format.mSampleRate, channels: channelCount)
        room.prepare()
        let effects = equalizer.processing || room.processing
        // One callback owns PCM filter history. No network or disk work here.
        for frame in 0..<count {
            var mono = 0.0, power = 0.0, channels = 0
            var channelBase = 0
            for buffer in buffers {
                let n = Int(buffer.mNumberChannels)
                defer { channelBase += n }
                guard n > 0, n <= channelCount,
                      let data = buffer.mData, Int(bitPattern: data) % bytes == 0 else { continue }
                for channel in 0..<n {
                    let offset = (frame * n + channel) * bytes
                    guard offset + bytes <= Int(buffer.mDataByteSize) else { continue }
                    let raw = floating ? Double(data.load(fromByteOffset: offset, as: Float.self)) : Double(data.load(fromByteOffset: offset, as: Int16.self)) / 32768
                    var sample = raw.isFinite ? raw : 0
                    if effects {
                        let channelIndex = channelBase + channel
                        sample = room.sample(equalizer.sample(sample, channel: channelIndex), channel: channelIndex)
                        sample = sample.isFinite ? min(1, max(-1, sample)) : 0
                        if floating { data.storeBytes(of: Float(sample), toByteOffset: offset, as: Float.self) }
                        else { data.storeBytes(of: Int16(max(-32768, min(32767, sample * 32768))), toByteOffset: offset, as: Int16.self) }
                    }
                    mono += sample; power += sample * sample; channels += 1
                }
            }
            guard channels > 0 else { continue }
            mono /= Double(channels); power /= Double(channels)
            #if NW_RUST_CORE
            var snapshot = NWMeterSnapshot()
            if nw_meter_frame(meterCore, mono, power, &snapshot), lock.try() {
                value = snapshot.level
                rawRMS = snapshot.rms
                levels[0] = snapshot.voice
                levels[1] = snapshot.bass
                levels[2] = snapshot.mid
                levels[3] = snapshot.treble
                updated = ProcessInfo.processInfo.systemUptime
                lock.unlock()
            }
            #else
            dc += dcAlpha * (mono - dc); low += lowAlpha * (mono - dc - low)
            midFilter += midAlpha * (mono - midFilter)
            highFilter += highAlpha * (mono - highFilter)
            let voice = midFilter - low * 0.5
            let mid = midFilter - low
            let treble = mono - highFilter
            bandSums[0] += voice * voice
            bandSums[1] += low * low
            bandSums[2] += mid * mid
            bandSums[3] += treble * treble
            sum += power; bassSum += low * low; frames += 1
            if frames >= window {
                let level = min(1, sqrt(sum / Double(frames)) * 0.7 + sqrt(bassSum / Double(frames)) * 3.8)
                // Never block the audio callback while the UI reads the meter.
                if lock.try() {
                    value = level
                    rawRMS = sqrt(sum / Double(max(1, frames)))
                    levels = bandSums.map { min(1, sqrt($0 / Double(max(1, frames))) * 5) }
                    updated = ProcessInfo.processInfo.systemUptime
                    lock.unlock()
                }
                frames = 0; sum = 0; bassSum = 0; bandSums = [0,0,0,0]
            }
            #endif
        }
    }
    func frequencyLevels(playing: Bool) -> [Double] { lock.lock(); defer { lock.unlock() }; return playing && ProcessInfo.processInfo.systemUptime - updated < 2 ? levels : [0,0,0,0] }
    func loudnessRMS() -> Double? {
        lock.lock(); defer { lock.unlock() }
        let age = ProcessInfo.processInfo.systemUptime - updated
        return updated > 0 && age >= 0 && age < 2 && rawRMS.isFinite ? rawRMS : nil
    }
    var processing: Bool {
        lock.lock(); defer { lock.unlock() }
        return updated > 0 && ProcessInfo.processInfo.systemUptime - updated < 2
    }
    func level(playing: Bool) -> Double {
        lock.lock(); defer { lock.unlock() }
        let age = ProcessInfo.processInfo.systemUptime - updated
        return playing && age < 1 ? value * exp(-max(0, age - 0.15) * 3) : 0
    }
}




