use super::*;
use crate::stream::{self, Monitor, Preparation, Route, State};
use objc2_av_foundation::NSValueAVFoundationExtensions;
use objc2_foundation::NSValue;

#[derive(Default)]
pub(super) struct Transport {
    pub(super) route: Option<Route>,
    watch: Monitor,
    loading: bool,
    pub(super) buffered_until: f64,
    diagnostics: stream::Diagnostics,
    pub(super) next: Option<Prepared>,
    last_sample: Option<Instant>,
    pub(super) retrying: bool,
    pub(super) note: &'static str,
    pub(super) resume_at: Option<f64>,
    buffer: u8,
}

pub(super) struct Prepared {
    key: Preparation,
    began: Instant,
    av: Owned,
    requested: bool,
}

impl Drop for Prepared {
    fn drop(&mut self) {
        unsafe {
            if self.requested {
                let _: () = msg_send![&*self.av, cancelPendingPrerolls];
            }
        }
    }
}

unsafe fn make_player(key: &Preparation, spatial: bool) -> Owned {
    if let Some(path) = key.url.strip_prefix("file:") {
        let url: Obj = msg_send![class!(NSURL),fileURLWithPath:&*ns(path)];
        let item: Obj = msg_send![class!(AVPlayerItem),playerItemWithURL:url];
        personal::spatial_formats(item, spatial);
        return msg_send![class!(AVPlayer),playerWithPlayerItem:item];
    }
    let url: Obj = msg_send![class!(NSURL),URLWithString:&*ns(&key.url)];
    let jar: Obj = msg_send![class!(NSHTTPCookieStorage), sharedHTTPCookieStorage];
    let cookies: Obj = msg_send![jar,cookiesForURL:url];
    let options: Obj = msg_send![class!(NSMutableDictionary), dictionary];
    if !cookies.is_null() {
        let _: () = msg_send![options,setObject:cookies,forKey:AVURLAssetHTTPCookiesKey];
    }
    let asset: Obj = msg_send![class!(AVURLAsset),URLAssetWithURL:url,options:options];
    let item: Obj = msg_send![class!(AVPlayerItem),playerItemWithAsset:asset];
    personal::spatial_formats(item, spatial);
    let _: () = msg_send![item,setPreferredForwardBufferDuration:key.buffer as f64];
    msg_send![class!(AVPlayer),playerWithPlayerItem:item]
}
unsafe fn buffered(item: Obj, position: f64) -> f64 {
    let ranges: Obj = msg_send![item, loadedTimeRanges];
    let count: usize = msg_send![ranges, count];
    let mut best = 0f64;
    for i in 0..count {
        let value: Obj = msg_send![ranges,objectAtIndex:i];
        best = best.max(buffered_range(value, position));
    }
    best
}
unsafe fn network_error(mut error: Obj) -> bool {
    for _ in 0..8 {
        if error.is_null() {
            break;
        }
        let is_error: bool = msg_send![error,isKindOfClass:class!(NSError)];
        if !is_error {
            break;
        }
        let domain = string(msg_send![error, domain]);
        if stream::transient(&domain, msg_send![error, code]) {
            return true;
        }
        let info: Obj = msg_send![error, userInfo];
        error = msg_send![info, objectForKey:&*ns("NSUnderlyingError")];
    }
    false
}
impl Player {
    pub(crate) fn loading_buffer(&self) -> Option<f64> {
        if !self.playing || self.engine.is_some() {
            None
        } else if self.stream.retrying {
            Some(0.)
        } else {
            self.stream.loading.then_some(self.stream.buffered_until)
        }
    }
    pub(crate) fn buffer_display(&self, pos: f64, duration: f64) -> stream::BufferDisplay {
        if self.engine.is_some() || self.stream.route.is_none() {
            return Default::default();
        }
        let until = if self.stream.retrying {
            0.
        } else {
            self.stream.buffered_until
        };
        stream::BufferDisplay::new(pos, duration, until, self.loading_buffer().is_some())
    }
    pub(crate) fn playback_note(&self) -> &'static str {
        self.stream.note
    }
    pub(super) fn reset_wait(&mut self) {
        self.stream.watch.reset_wait();
        self.stream.note = "";
    }
}
impl App {
    fn primary_route(&self, id: &str) -> Route {
        Route::first(
            self.db.tracks.get(id),
            self.db.settings.quality,
            self.db.session.quality_available,
        )
    }
    fn key_for(&self, route: Route, id: &str) -> Option<Preparation> {
        Some(Preparation {
            epoch: self.epoch,
            url: route.url(id)?,
            buffer: self.db.settings.buffer,
        })
    }
    fn file_key(&self, path: &std::path::Path) -> Preparation {
        Preparation {
            epoch: self.epoch,
            url: format!("file:{}", path.to_string_lossy()),
            buffer: 0,
        }
    }
    pub(super) unsafe fn open_local(&mut self, path: &std::path::Path) -> Owned {
        let key = self.file_key(path);
        let av = self.take_prepared(&key);
        self.player.stream = Transport::default();
        av.unwrap_or_else(|| make_player(&key, false))
    }
    // A skip may race preroll. Adopt the opening player instead of sending
    // a duplicate GET. Only bypass AVFoundation's startup wait for warm audio.
    unsafe fn take_prepared(&mut self, key: &Preparation) -> Option<Owned> {
        let p = self.player.stream.next.take().filter(|n| n.key == *key)?;
        let av = p.av.clone();
        let item: Obj = msg_send![&*av, currentItem];
        if item.is_null() {
            return None;
        }
        let status: isize = msg_send![&*av, status];
        let item_status: isize = msg_send![item, status];
        if status == 2 || item_status == 2 {
            return None;
        }
        let warm = status == 1
            && item_status == 1
            && (key.url.starts_with("file:") || buffered(item, 0.) > 0.1);
        if !warm && !p.key.reusable(key, p.began.elapsed()) {
            return None;
        }
        drop(p);
        let _: () = msg_send![&*av,setMuted:false];
        let _: () = msg_send![item,setPreferredForwardBufferDuration:key.buffer as f64];
        self.player.warm_start =
            warm && self.db.queue.position == 0. && self.player.active.is_none();
        Some(av)
    }

    pub(super) unsafe fn open_stream(&mut self, id: &str) -> Option<Owned> {
        let route = self
            .player
            .stream
            .route
            .unwrap_or_else(|| self.primary_route(id));
        let key = self.key_for(route, id)?;
        let s = &mut self.player.stream;
        s.route = Some(route);
        s.buffer = key.buffer;
        s.last_sample = None;
        s.watch = Monitor::default();
        s.loading = true;
        s.buffered_until = 0.;
        Some(
            self.take_prepared(&key)
                .unwrap_or_else(|| make_player(&key, false)),
        )
    }

    // One muted, paused player for the exact swipe destination. Preroll is
    // AVFoundation's native asynchronous warm-up. It must run at rate zero.
    pub(super) unsafe fn prepare_next(&mut self, ahead: f64) {
        let wanted = stream::upcoming(&self.db.queue, self.player.seed, self.duration())
            .filter(|_| {
                self.player.playing && self.player.active.is_none() && self.player.pending.is_none()
            })
            .and_then(|id| {
                if (local(id) || self.db.downloads.iter().any(|d| d == id))
                    && !self.db.damaged.iter().any(|d| d == id)
                {
                    Some(self.file_key(&audio(&self.dir, id)))
                } else if self.connected {
                    self.key_for(self.primary_route(id), id)
                } else {
                    None
                }
            });
        let ready_to_prepare = stream::can_prepare(
            ahead,
            self.duration() - self.db.queue.position,
            self.player.stream.buffer,
        );
        let near_end = self.duration() - self.db.queue.position <= 30.;
        let stage = self.db.settings.spatial_audio && self.player.bluetooth.is_none();
        let next = &mut self.player.stream.next;
        let Some(key) = wanted else {
            *next = None;
            return;
        };
        if next
            .as_ref()
            // Don't re-download the same item every 45s during a long song.
            // A stalled opening may be refreshed once near the boundary.
            .is_some_and(|p| {
                p.key != key
                    || (!p.requested && p.began.elapsed() >= Duration::from_secs(45) && near_end)
            })
        {
            *next = None;
        }
        if next.is_none() && ready_to_prepare {
            let av = make_player(&key, stage);
            let _: () = msg_send![&*av,setMuted:true];
            let item: Obj = msg_send![&*av, currentItem];
            let _: () = msg_send![item,setPreferredForwardBufferDuration:4f64];
            *next = Some(Prepared {
                key,
                av,
                began: Instant::now(),
                requested: false,
            });
        }
        if let Some(p) = next.as_mut().filter(|p| !p.requested) {
            let status: isize = msg_send![&*p.av, status];
            let item: Obj = msg_send![&*p.av, currentItem];
            let ready: isize = msg_send![item, status];
            if status == 1 && ready == 1 {
                let done = block2::RcBlock::new(|_: Bool| {});
                let _: () = msg_send![&*p.av,prerollAtRate:1f32,completionHandler:&*done];
                p.requested = true;
            }
        }
    }
    unsafe fn adapt(&mut self, item: Obj, now: Instant) {
        let s = &mut self.player.stream;
        let Some(route) = s.route else { return };
        let manual = self.db.settings.buffer;
        if s.last_sample
            .is_some_and(|last| now.duration_since(last) < Duration::from_secs(4))
            && (manual == 0 || manual == s.buffer)
            && !(manual == 0 && s.watch.stalled && s.buffer != 8)
        {
            return;
        }
        s.last_sample = Some(now);
        let mut rates = (0., 0.);
        if manual == 0 && !s.watch.stalled {
            let log: Obj = msg_send![item, accessLog];
            if !log.is_null() {
                let events: Obj = msg_send![log, events];
                let event: Obj = msg_send![events, lastObject];
                if !event.is_null() {
                    rates = (
                        msg_send![event, observedBitrate],
                        msg_send![event, indicatedBitrate],
                    );
                }
            }
        }
        let target = stream::target_buffer(manual, s.watch.stalled, rates.0, rates.1);
        if s.buffer != target {
            let _: () = msg_send![item,setPreferredForwardBufferDuration:target as f64];
            s.buffer = target;
        }
        let label = if target == 0 {
            format!("{} · Авто", route.name())
        } else {
            format!("{} · Буфер {target} с", route.name())
        };
        if self.db.session.transport.as_deref() != Some(label.as_str()) {
            self.db.session.transport = Some(label);
            self.pending_draw |= self.page == Page::Playback;
        }
    }
    pub(super) unsafe fn sample_buffer(&mut self, item: Obj) -> f64 {
        let pos = self.db.queue.position;
        let ahead = buffered(item, pos);
        self.player.stream.buffered_until = if ahead > 0. { pos + ahead } else { 0. };
        ahead
    }
    pub(super) unsafe fn poll_stream(&mut self, item: Obj, advancing: bool) -> bool {
        let now = Instant::now();
        let ahead = self.sample_buffer(item);
        let state = self.player.stream.watch.poll(now, advancing, ahead);
        if state == State::Timeout {
            if let Some(route) = self.player.stream.route {
                self.player
                    .stream
                    .diagnostics
                    .record(route, 0, "timeout", 0);
            }
            self.stream_failed(true);
            return true;
        }
        // Reuse the transport sample. Ignore brief gaps between ticks once
        // playback starts, unless the monitor confirms an actual stall.
        let stream = &mut self.player.stream;
        stream.loading = match state {
            State::Playing => false,
            State::Loading => stream.loading,
            _ => true,
        };
        if !advancing {
            self.update_mini_progress(self.db.queue.position, self.duration());
        }
        self.adapt(item, now);
        let note = match state {
            State::Playing => {
                self.prepare_next(ahead);
                ""
            }
            State::Buffering => {
                self.player.stream.next = None;
                "Буферизация…"
            }
            _ => self.player.stream.note,
        };
        if self.player.stream.note != note {
            self.player.stream.note = note;
            self.pending_draw |= self.page.is_player();
        }
        false
    }
    pub(super) unsafe fn failed_item(&mut self, item: Obj, av: Obj) {
        let error: Obj = msg_send![item, error];
        let player_error: Obj = msg_send![av, error];
        let retry = network_error(error) || network_error(player_error);
        if let Some(route) = self.player.stream.route {
            let error = if error.is_null() { player_error } else { error };
            let (mut domain, mut code) = if error.is_null() {
                (String::new(), 0)
            } else {
                (string(msg_send![error, domain]), msg_send![error, code])
            };
            let log: Obj = msg_send![item, errorLog];
            let mut http = 0;
            if !log.is_null() {
                let events: Obj = msg_send![log, events];
                let last: Obj = msg_send![events, lastObject];
                if !last.is_null() {
                    let event_domain = string(msg_send![last, errorDomain]);
                    let status: isize = msg_send![last, errorStatusCode];
                    if event_domain.eq_ignore_ascii_case("HTTP")
                        || event_domain.eq_ignore_ascii_case("HTTPErrorDomain")
                    {
                        http = status;
                    } else if status != 0
                        && (code == 0
                            || matches!(
                                event_domain.as_str(),
                                "CoreMediaErrorDomain" | "NSURLErrorDomain"
                            ))
                    {
                        domain = event_domain;
                        code = status;
                    }
                }
            }
            self.player
                .stream
                .diagnostics
                .record(route, http, &domain, code)
        }
        self.stream_failed(retry)
    }
    unsafe fn stream_failed(&mut self, retry: bool) {
        if let Some(av) = self.player.av.as_deref() {
            let _: () = msg_send![av, pause];
        }
        self.player.stream.next = None;
        if self.connected {
            if let Some(route) = self.player.stream.route.and_then(Route::fallback) {
                self.player.stream.route = Some(route);
                self.load_audio(true);
                if self.player.stream.route.is_some() {
                    self.player.stream.note = "Меняем поток…";
                }
                return;
            }
            if retry && self.player.recovery.schedule(now()) {
                self.player.stream.retrying = true;
                self.player.stream.note = "Восстанавливаем связь…";
                return;
            }
        }
        self.db.session.last_stream_failure = self.player.stream.diagnostics.summary();
        self.report(false);
        self.stop_audio();
        self.notice = "Нет аудио. Нажми ▶ для повтора".into();
    }
}

unsafe fn buffered_range(value: Obj, position: f64) -> f64 {
    // AVFoundation exposes a different Objective-C getter than Swift.
    if value.is_null() {
        return 0.;
    }
    let supported: bool = msg_send![value,respondsToSelector:sel!(CMTimeRangeValue)];
    if !supported {
        return 0.;
    }
    let range = (&*value.cast::<NSValue>()).CMTimeRangeValue();
    stream::ahead(position, range.start.seconds(), range.duration.seconds())
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2_core_media::CMTimeRange;

    #[test]
    fn native_loaded_range_reads_the_objc_value() {
        unsafe {
            let value = NSValue::valueWithCMTimeRange(CMTimeRange {
                start: CMTime::with_seconds(5., 600),
                duration: CMTime::with_seconds(12., 600),
            });
            assert_eq!(buffered_range(Retained::as_ptr(&value) as Obj, 9.), 8.);
            assert_eq!(buffered_range(Retained::as_ptr(&value) as Obj, 1.), 0.);
            assert_eq!(buffered_range(null_mut(), 0.), 0.);
            let other: Obj = msg_send![class!(NSNull), null];
            assert_eq!(buffered_range(other, 0.), 0.);
        }
    }
}
