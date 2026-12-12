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

/// Keep the selected track inside the bounded presentation queue.
#[no_mangle]
pub extern "C" fn nw_audio_queue_start(count: usize, selected: usize, limit: usize) -> usize {
    if count == 0 || limit == 0 || selected >= count { return 0; }
    if selected < limit { 0 } else { selected.min(count.saturating_sub(limit)) }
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
