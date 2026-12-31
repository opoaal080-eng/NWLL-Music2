import AVFoundation
import AudioToolbox
import MediaToolbox
import ObjectiveC

// One context per item. The render callback never waits on the control thread.
// Only the two stereo layouts accepted by the Rust renderer. Native
// multichannel signals remain under the control of the system renderer.
private func spatialRender(_ stage: UnsafeMutableRawPointer, _ list: UnsafeMutablePointer<AudioBufferList>, _ count: Int, _ bits: UInt32) {
    guard (1...65536).contains(count) else { return }
    let buffers = UnsafeMutableAudioBufferListPointer(list)
    let bytes = UInt32(count) * (bits / 8)
    if buffers.count == 1, buffers[0].mNumberChannels == 2, buffers[0].mDataByteSize >= 2 * bytes {
        nw_stage_render(stage, buffers[0].mData, nil, UInt32(count), bits)
    } else if buffers.count == 2, buffers[0].mNumberChannels == 1, buffers[1].mNumberChannels == 1,
              buffers[0].mDataByteSize >= bytes, buffers[1].mDataByteSize >= bytes, let right = buffers[1].mData {
        nw_stage_render(stage, buffers[0].mData, right, UInt32(count), bits)
    }
}

// The file graph (EQ/pitch) bypasses AVPlayer. Render after its EQ and
// before the limiter. Stop the graph before disposing the callback.
private let renderStage: AURenderCallback = { stage, flags, _, _, frames, list in
    if flags.pointee.contains(.unitRenderAction_PostRender),
       !flags.pointee.contains(.unitRenderAction_PostRenderError),
       !flags.pointee.contains(.unitRenderAction_OutputIsSilence), let list {
        spatialRender(stage, list, Int(frames), 32)
    }
    return noErr
}
@_cdecl("nw_stage_attach")
public func stageAttach(_ raw: UnsafeRawPointer, _ rate: Double) -> UnsafeMutableRawPointer? {
    let eq = Unmanaged<AVAudioUnitEQ>.fromOpaque(raw).takeUnretainedValue()
    guard let stage = nw_stage_create(rate) else { return nil }
    guard AudioUnitAddRenderNotify(eq.audioUnit, renderStage, stage) == noErr else {
        nw_stage_drop(stage)
        return nil
    }
    return stage
}
@_cdecl("nw_stage_detach")
public func stageDetach(_ raw: UnsafeRawPointer, _ stage: UnsafeMutableRawPointer) {
    let eq = Unmanaged<AVAudioUnitEQ>.fromOpaque(raw).takeUnretainedValue()
    AudioUnitRemoveRenderNotify(eq.audioUnit, renderStage, stage)
    nw_stage_drop(stage)
}

@_cdecl("nw_native_spatial")
public func nativeSpatial() -> Int32 {
    AVAudioSession.sharedInstance().currentRoute.outputs.contains { $0.isSpatialAudioEnabled } ? 1 : 0
}

private var roomKey: UInt8 = 0
private final class StreamRoom {
    let concert: Bool
    let spatial: Bool
    private var stage: UnsafeMutableRawPointer?
    private let lock = NSLock()
    private var rendered = false
    private var amount: Float
    private var depth: Float
    private var handle: UnsafeMutableRawPointer?
    private var bits: UInt32 = 0
    private var channels: UInt32 = 0
    init(_ mix: Float, concert: Bool, spatial: Bool) {
        self.spatial = spatial
        self.concert = concert
        amount = mix
        depth = mix
    }
    func update(_ mix: Float) {
        lock.lock(); amount = mix; lock.unlock()
    }
    func active() -> Bool {
        lock.lock(); defer { lock.unlock() }
        return rendered
    }
    func reset() {
        nw_room_drop(handle); handle = nil
        nw_stage_drop(stage); stage = nil
    }
    deinit { reset() }
    func prepare(_ format: AudioStreamBasicDescription) {
        reset()
        guard format.mFormatID == kAudioFormatLinearPCM,
              format.mFormatFlags & kAudioFormatFlagIsBigEndian == 0 else { return }
        let float = format.mFormatFlags & kAudioFormatFlagIsFloat != 0
        let signed = format.mFormatFlags & kAudioFormatFlagIsSignedInteger != 0
        bits = format.mBitsPerChannel
        channels = format.mChannelsPerFrame
        guard (float && bits == 32) || (signed && bits == 16), channels > 0, channels <= 8 else { return }
        let planar = format.mFormatFlags & kAudioFormatFlagIsNonInterleaved != 0
        guard format.mBytesPerFrame == (planar ? 1 : channels) * (bits / 8) else { return }
        if spatial && channels == 2 { stage = nw_stage_create(format.mSampleRate) }
        handle = nw_room_create(format.mSampleRate, channels, concert)
    }
    func process(_ list: UnsafeMutablePointer<AudioBufferList>, _ count: Int) {
        guard let handle, (1...65536).contains(count) else { return }
        if lock.try() { depth = amount; lock.unlock() }
        var first: UInt32 = 0
        for b in UnsafeMutableAudioBufferListPointer(list) {
            guard b.mNumberChannels > 0, b.mNumberChannels <= channels - first,
                  let data = b.mData, b.mDataByteSize >= UInt32(count) * b.mNumberChannels * (bits / 8),
                  nw_room_render(handle, data, UInt32(count), first, b.mNumberChannels, bits, depth) else { return }
            first += b.mNumberChannels
        }
        if first == channels, let stage { spatialRender(stage, list, count, bits) }
        if first == channels, lock.try() { rendered = true; lock.unlock() }
    }
    func install(_ item: AVPlayerItem, _ track: AVAssetTrack?) {
        let client = Unmanaged.passRetained(self).toOpaque()
        var callbacks = MTAudioProcessingTapCallbacks(version: kMTAudioProcessingTapCallbacksVersion_0,
            clientInfo: client, init: { _, client, storage in storage.pointee = client },
            finalize: { tap in Unmanaged<StreamRoom>.fromOpaque(MTAudioProcessingTapGetStorage(tap)).release() },
            prepare: { tap, _, format in
                Unmanaged<StreamRoom>.fromOpaque(MTAudioProcessingTapGetStorage(tap)).takeUnretainedValue().prepare(format.pointee)
            }, unprepare: { tap in
                Unmanaged<StreamRoom>.fromOpaque(MTAudioProcessingTapGetStorage(tap)).takeUnretainedValue().reset()
            }, process: { tap, frames, _, buffers, produced, flags in
                guard MTAudioProcessingTapGetSourceAudio(tap, frames, buffers, flags, nil, produced) == noErr else { return }
                Unmanaged<StreamRoom>.fromOpaque(MTAudioProcessingTapGetStorage(tap)).takeUnretainedValue().process(buffers, Int(produced.pointee))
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
        guard status == noErr, let tap else { Unmanaged<StreamRoom>.fromOpaque(client).release(); return }
        let input = AVMutableAudioMixInputParameters(track: track)
        #if canImport(NowPlaying)
        if #available(iOS 27.0, *), track == nil {
            input.trackID = AVAudioMixInputParametersTrackID.mixID.rawValue
        }
        #endif
        input.audioTapProcessor = tap
        let mix = AVMutableAudioMix()
        mix.inputParameters = [input]
        item.audioMix = mix
    }
}

@_cdecl("nw_acoustic")
public func acoustic(_ raw: UnsafeRawPointer, _ mix: Float, _ mode: Int32, _ wide: Int32) -> Int32 {
    let spatial = wide != 0
    let concert = mode != 0
    let item = Unmanaged<AVPlayerItem>.fromOpaque(raw).takeUnretainedValue()
    let current = objc_getAssociatedObject(item, &roomKey) as? StreamRoom
    if mix <= 0 && !spatial {
        if let current {
            current.update(0)
            item.audioMix = nil
            objc_setAssociatedObject(item, &roomKey, nil, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
        }
        return 0
    }
    if let current, current.concert == concert, current.spatial == spatial {
        current.update(mix)
        return current.active() ? 1 : 0
    }
    // A different space needs its own delay history. Depth changes reuse the tap.
    if current != nil { item.audioMix = nil }
    let room = StreamRoom(mix, concert: concert, spatial: spatial)
    objc_setAssociatedObject(item, &roomKey, room, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    #if canImport(NowPlaying)
    if #available(iOS 27.0, *) {
        room.install(item, nil)
        return 0
    }
    #endif
    Task { @MainActor [weak item] in
        guard let asset = item?.asset,
              let track = try? await asset.loadTracks(withMediaType: .audio).first,
              let item, (objc_getAssociatedObject(item, &roomKey) as? StreamRoom) === room else { return }
        room.install(item, track)
    }
    return 0
}
