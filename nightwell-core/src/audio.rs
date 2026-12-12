//! Route and native asset construction shared with the Rust iOS playback policy.
//! Network requests, buffering and decoding belong to Apple's AVFoundation.
use std::fmt::Write;

fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

fn stream_path(id: &str, source: &str, quality: u32, available: bool, quality_requested: bool) -> String {
    let id = encode(id);
    if available && !quality_requested && quality > 0 && source.to_lowercase().contains("soundcloud") {
        let q = if quality == 1 { "economy" } else { "high" };
        format!("api/audio-quality/stream/{id}?quality={q}&format=hls")
    } else {
        format!("api/stream/{id}?cache=1&format=file")
    }
}

// Buffers are borrowed only during this call; output is UTF-8, not NUL terminated.
// Return zero for invalid input or insufficient output capacity.
#[no_mangle]
pub unsafe extern "C" fn nw_audio_stream_path(
    id: *const u8, id_len: usize, source: *const u8, source_len: usize,
    quality: u32, available: bool, quality_requested: bool, output: *mut u8, capacity: usize,
) -> usize {
    if id.is_null() || id_len == 0 || output.is_null() || id_len > 16384 || source_len > 16384 {
        return 0;
    }
    let Ok(id) = std::str::from_utf8(std::slice::from_raw_parts(id, id_len)) else { return 0; };
    let source = if source_len == 0 { "" } else {
        if source.is_null() { return 0; }
        let Ok(value) = std::str::from_utf8(std::slice::from_raw_parts(source, source_len)) else { return 0; };
        value
    };
    let path = stream_path(id, source, quality, available, quality_requested);
    if path.len() > capacity { return 0; }
    std::ptr::copy_nonoverlapping(path.as_ptr(), output, path.len());
    path.len()
}

#[no_mangle]
pub extern "C" fn nw_audio_buffer_seconds(seconds: f64) -> f64 {
    if seconds.is_finite() { seconds.max(0.0) } else { 0.0 }
}

// Native transport policy; no dependency on UI, network or audio objects.
#[no_mangle]pub extern "C" fn nw_audio_startup_extend(elapsed:f64,buffered:f64,previous:f64)->bool{
    elapsed<60.0 && buffered>previous+0.20
}
#[no_mangle]pub extern "C" fn nw_audio_startup_delay(first:bool,elapsed:f64)->f64{
    if first{30.0}else{(60.0-elapsed).clamp(0.5,10.0)}
}
#[no_mangle]pub extern "C" fn nw_audio_should_retry(playing:bool,offline:bool,transient:bool,startup:bool,attempts:i64)->bool{
    playing&&!offline&&transient&&(!startup||attempts<2)
}
#[no_mangle]pub extern "C" fn nw_audio_should_rebuild(paused_file:bool,has_item:bool,failed:bool,recovery:bool,error:bool)->bool{
    paused_file||!has_item||failed||recovery||error
}
#[no_mangle]pub extern "C" fn nw_audio_should_fade_pause(smooth:bool,playing:bool,audible:bool,gain:f32)->bool{
    smooth&&playing&&audible&&gain>0.001
}
#[no_mangle]pub extern "C" fn nw_audio_seek_tolerance(offline:bool)->f64{if offline{0.0}else{0.15}}
#[repr(C)]pub struct NWLoudnessState{pub average:f64,pub gain:f64}
#[no_mangle]pub extern "C" fn nw_audio_loudness(average:f64,gain:f64,rms:f64,strength:f64)->NWLoudnessState{
    let average=if average==0.0{rms}else{average*0.91+rms*0.09};
    let attenuation=(0.105/average.max(0.025)).clamp(0.48,1.0);
    let target=1.0-(1.0-attenuation)*strength;
    NWLoudnessState{average,gain:gain+(target-gain)*0.16}
}
#[no_mangle]pub extern "C" fn nw_audio_transport_ramp(initial:f32,target:f32,elapsed:f64,span:f64)->f32{
    let t=(elapsed/span.max(0.04)).clamp(0.0,1.0);
    initial+(target-initial)*(t*t*(3.0-2.0*t)) as f32
}

/// Keep the selected track inside the bounded presentation queue.
#[no_mangle]
pub extern "C" fn nw_audio_queue_start(count: usize, selected: usize, limit: usize) -> usize {
    if count == 0 || limit == 0 || selected >= count { return 0; }
    if selected < limit { 0 } else { selected.min(count.saturating_sub(limit)) }
}

#[no_mangle]pub extern "C" fn nw_audio_fast_start(playing:bool,local:bool,recovering:bool,position:f64,online:bool)->bool{
    playing && !local && !recovering && position.is_finite() && position<=0.0 && online
}

/// Zero is the AVFoundation automatic setting, not a zero-second target.
#[no_mangle]pub extern "C" fn nw_audio_initial_buffer(fast:bool,normal:f64)->f64{
    if fast{0.5}else{nw_audio_buffer_seconds(normal)}
}
#[no_mangle]pub extern "C" fn nw_audio_clock_started(progress:f64)->bool{
    progress.is_finite()&&progress>=0.05
}
#[no_mangle]pub extern "C" fn nw_audio_restore_buffer(progress:f64)->bool{
    progress.is_finite()&&progress>=1.0
}
#[cfg(target_os = "ios")]
mod apple {
    use std::ffi::{c_char, c_void};
    type Obj = *mut c_void;
    type Sel = *mut c_void;
    #[link(name = "objc")]
    extern "C" {
        fn objc_getClass(name: *const c_char) -> Obj;
        fn sel_registerName(name: *const c_char) -> Sel;
        fn objc_msgSend();
    }
    #[link(name = "AVFoundation", kind = "framework")]
    extern "C" {
        static AVURLAssetHTTPCookiesKey: Obj;
    }
    unsafe fn class(name: &std::ffi::CStr) -> Obj { objc_getClass(name.as_ptr()) }
    unsafe fn sel(name: &std::ffi::CStr) -> Sel { sel_registerName(name.as_ptr()) }

    /// Create a fresh native AVPlayer. Caller owns the returned +1 reference.
    #[no_mangle]
    pub unsafe extern "C" fn nw_audio_create_player(item:Obj)->Obj {
        if item.is_null(){return std::ptr::null_mut();}
        let send0:unsafe extern "C" fn(Obj,Sel)->Obj=std::mem::transmute(objc_msgSend as *const ());
        let send1:unsafe extern "C" fn(Obj,Sel,Obj)->Obj=std::mem::transmute(objc_msgSend as *const ());
        let c=class(c"AVPlayer");
        if c.is_null(){return std::ptr::null_mut();}
        let p=send0(c,sel(c"alloc"));
        if p.is_null(){return p;}
        send1(p,sel(c"initWithPlayerItem:"),item)
    }
    #[no_mangle]
    pub unsafe extern "C" fn nw_audio_begin_play(player:Obj,rate:f32,immediate:bool){
        if player.is_null(){return;}
        let rate=if rate.is_finite(){rate.clamp(0.5,2.0)}else{1.0};
        let send:unsafe extern "C" fn(Obj,Sel,f32)=std::mem::transmute(objc_msgSend as *const ());
        if immediate{send(player,sel(c"playImmediatelyAtRate:"),rate);}
        else{send(player,sel(c"setRate:"),rate);}
    }

    /// Called on the main thread with live AVPlayer and AVPlayerItem objects.
    /// No synchronous probing or seek is performed for a new zero-position item.
    #[no_mangle]
    pub unsafe extern "C" fn nw_audio_install_item(player: Obj, item: Obj, start: bool) {
        if player.is_null() || item.is_null() { return; }
        let set: unsafe extern "C" fn(Obj, Sel, Obj) =
            std::mem::transmute(objc_msgSend as *const ());
        let call: unsafe extern "C" fn(Obj, Sel) =
            std::mem::transmute(objc_msgSend as *const ());
        set(player, sel(c"replaceCurrentItemWithPlayerItem:"), item);
        if start { call(player, sel(c"play")); }
    }

    /// The caller holds strong references to NSURL and NSArray<NSHTTPCookie>.
    /// Returns an owned (+1) AVURLAsset, transferred to Swift.
    #[no_mangle]
    pub unsafe extern "C" fn nw_audio_create_asset(url: Obj, cookies: Obj) -> Obj {
        if url.is_null() { return std::ptr::null_mut(); }
        let send0: unsafe extern "C" fn(Obj, Sel) -> Obj =
            std::mem::transmute(objc_msgSend as *const ());
        let send2: unsafe extern "C" fn(Obj, Sel, Obj, Obj) -> Obj =
            std::mem::transmute(objc_msgSend as *const ());
        let options = if cookies.is_null() { std::ptr::null_mut() } else {
            send2(class(c"NSDictionary"), sel(c"dictionaryWithObject:forKey:"), cookies, AVURLAssetHTTPCookiesKey)
        };
        let asset_class = class(c"AVURLAsset");
        if asset_class.is_null() { return std::ptr::null_mut(); }
        let allocated = send0(asset_class, sel(c"alloc"));
        if allocated.is_null() { return allocated; }
        send2(allocated, sel(c"initWithURL:options:"), url, options)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matches_rust_client_routes() {
        assert_eq!(stream_path("abc", "soundcloud", 0, true, false), "api/stream/abc?cache=1&format=file");
        assert_eq!(stream_path("a/b ?#", "SoundCloud", 1, true, false), "api/audio-quality/stream/a%2Fb%20%3F%23?quality=economy&format=hls");
        assert_eq!(stream_path("abc", "soundcloud", 2, true, false), "api/audio-quality/stream/abc?quality=high&format=hls");
        for (source, ready, attempted) in [("audius", true, false), ("soundcloud", false, false), ("soundcloud", true, true)] {
            assert_eq!(stream_path("abc", source, 2, ready, attempted), "api/stream/abc?cache=1&format=file");
        }
    }
    #[test]
    fn small_buffer_survives_until_media_progress(){
        assert_eq!(nw_audio_initial_buffer(true,8.0),0.5);
        assert_eq!(nw_audio_initial_buffer(false,8.0),8.0);
        assert!(!nw_audio_clock_started(0.0));
        assert!(nw_audio_clock_started(0.05));
        assert!(!nw_audio_restore_buffer(0.99));
        assert!(nw_audio_restore_buffer(1.0));
        assert!(!nw_audio_restore_buffer(f64::NAN));
    }
    #[test]
    fn fast_start_only_for_new_online_streams(){
        assert!(nw_audio_fast_start(true,false,false,0.0,true));
        assert!(!nw_audio_fast_start(true,true,false,0.0,true));
        assert!(!nw_audio_fast_start(true,false,true,0.0,true));
        assert!(!nw_audio_fast_start(true,false,false,15.0,true));
        assert!(!nw_audio_fast_start(false,false,false,0.0,true));
    }
    #[test]
    fn startup_recovery_and_transport_policies(){
        assert_eq!(nw_audio_startup_delay(true,0.0),30.0);
        assert_eq!(nw_audio_startup_delay(false,58.0),2.0);
        assert!(nw_audio_startup_extend(35.0,1.0,0.0));
        assert!(!nw_audio_startup_extend(60.0,5.0,0.0));
        assert!(nw_audio_should_retry(true,false,true,true,1));
        assert!(!nw_audio_should_retry(true,false,true,true,2));
        assert!(!nw_audio_should_retry(true,true,true,false,0));
        assert_eq!(nw_audio_transport_ramp(0.0,1.0,0.15,0.30),0.5);
        assert_eq!(nw_audio_seek_tolerance(true),0.0);
        assert!(!nw_audio_should_rebuild(false,true,false,false,false));
        let s=nw_audio_loudness(0.0,1.0,0.3,1.0);
        assert!((s.gain-0.9168).abs()<1e-8);
    }
    #[test]
    fn selected_track_stays_inside_queue_window() {
        assert_eq!(nw_audio_queue_start(2500, 0, 1000), 0);
        assert_eq!(nw_audio_queue_start(2500, 999, 1000), 0);
        assert_eq!(nw_audio_queue_start(2500, 1000, 1000), 1000);
        assert_eq!(nw_audio_queue_start(2500, 2499, 1000), 1500);
        assert_eq!(nw_audio_queue_start(1, 0, 0), 0);
    }
    #[test]
    fn buffer_is_native_preference() {
        assert_eq!(nw_audio_buffer_seconds(0.0), 0.0);
        assert_eq!(nw_audio_buffer_seconds(8.0), 8.0);
        assert_eq!(nw_audio_buffer_seconds(f64::NAN), 0.0);
    }
    #[test]
    fn ffi_writes_only_valid_bounded_paths() {
        let id = b"abc";
        let mut out = [0u8; 128];
        let n = unsafe { nw_audio_stream_path(id.as_ptr(), id.len(), std::ptr::null(), 0, 0, false, false, out.as_mut_ptr(), out.len()) };
        assert_eq!(&out[..n], b"api/stream/abc?cache=1&format=file");
        assert_eq!(unsafe { nw_audio_stream_path(id.as_ptr(), id.len(), std::ptr::null(), 0, 0, false, false, out.as_mut_ptr(), 1) }, 0);
    }
}
