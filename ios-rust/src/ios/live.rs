//! Dedicated data task with an incremental SSE delegate. All callbacks for
//! this session run on the main queue. Download tasks keep their own session.
use super::*;
use crate::live::{Events, Replica, Snapshot};

#[derive(Default)]
pub(super) struct Connection {
    session: Option<Owned>,
    task: Option<Owned>,
    parser: Events,
    replica: Replica,
    registry: Option<crate::access::Registry>,
    registry_after: Option<Instant>,
    generation: u64,
    reading: bool,
    metadata: bool,
    fetching_after: Option<Instant>,
    pending: Option<Snapshot>,
    last_data: Option<Instant>,
    streaming: bool,
    reconnect: Option<Instant>,
    failures: u8,
    poll: Option<Instant>,
    last_write: Option<Instant>,
    write_after: Option<Instant>,
    remote_clock: Option<(Instant, f64)>,
    pub(super) background: bool,
    pub(super) disabled: bool,
}
impl Connection {
    pub(super) fn remote_label(&self) -> Option<String> {
        self.replica
            .remote()
            .map(|r| r.label(self.registry.as_ref()))
    }
    pub(super) fn changed(&mut self) {
        self.replica.changed()
    }
    pub(super) fn play(&mut self) {
        self.remote_clock = None;
        self.replica.play();
    }
    unsafe fn cancel(&mut self) {
        if let Some(task) = self.task.take() {
            let _: () = msg_send![&*task, cancel];
        }
        self.parser = Events::default();
        self.streaming = false;
        self.last_data = None;
    }
    pub(super) unsafe fn reset(&mut self) {
        self.cancel();
        if let Some(session) = self.session.take() {
            let _: () = msg_send![&*session, invalidateAndCancel];
        }
        *self = Self {
            generation: self.generation.wrapping_add(1),
            background: self.background,
            ..Default::default()
        };
    }
    fn matches(&self, task: Obj) -> bool {
        self.task
            .as_ref()
            .is_some_and(|p| std::ptr::eq(Retained::as_ptr(p), task))
    }
    unsafe fn disconnected(&mut self, status: isize) {
        self.cancel();
        self.failures = self.failures.saturating_add(1);
        let delay = match status {
            404 | 405 | 501 => 120,
            429 | 401 | 403 => 60,
            _ => 1u64 << self.failures.min(5),
        };
        self.reconnect = Some(Instant::now() + Duration::from_secs(delay));
        self.poll = None;
    }
    unsafe fn connect(&mut self, delegate: Obj, device: &str, token: &str) {
        let session=self.session.get_or_insert_with(||{
            let config:Obj=msg_send![class!(NSURLSessionConfiguration),defaultSessionConfiguration];
            let queue:Obj=msg_send![class!(NSOperationQueue),mainQueue];
            let _:()=msg_send![config,setTimeoutIntervalForResource:3600f64];
            msg_send![class!(NSURLSession),sessionWithConfiguration:config,delegate:delegate,delegateQueue:queue]
        });
        let url: Obj =
            msg_send![class!(NSURL),URLWithString:&*ns(&format!("{ORIGIN}/api/playback/events"))];
        let r: Obj = msg_send![class!(NSMutableURLRequest),requestWithURL:url];
        let _: () = msg_send![r,setCachePolicy:1usize];
        let _: () = msg_send![r,setTimeoutInterval:26f64];
        for (key, value) in [
            ("Accept", "text/event-stream"),
            ("Cache-Control", "no-cache"),
            ("X-NW-Device-ID", device),
            ("X-NW-Device-Platform", "ios"),
            ("X-NW-Device-Token", token),
        ] {
            if !value.is_empty() {
                let _: () = msg_send![r,setValue:&*ns(value),forHTTPHeaderField:&*ns(key)];
            }
        }
        let task: Owned = msg_send![&**session,dataTaskWithRequest:r];
        self.last_data = Some(Instant::now());
        let _: () = msg_send![&*task, resume];
        self.task = Some(task);
    }
    fn offer(&mut self, s: Snapshot) {
        if self.pending.as_ref().is_none_or(|old| {
            s.revision > old.revision
                || (s.revision == old.revision
                    && (old.device_name.is_none() || s.device_name.is_some()))
        }) {
            self.pending = Some(s)
        }
    }
}

unsafe fn response(task: Obj) -> (isize, Obj) {
    let r: Obj = msg_send![task, response];
    if r.is_null() {
        return (0, r);
    }
    (msg_send![r, statusCode], r)
}
pub(super) extern "C" fn chunk(_: &AnyObject, _: Sel, _: Obj, task: Obj, data: Obj) {
    with_app(|a| unsafe {
        let live = &mut a.live;
        if !live.matches(task) {
            return;
        }
        let (status, r) = response(task);
        if status != 200
            || !string(msg_send![r, MIMEType]).eq_ignore_ascii_case("text/event-stream")
        {
            live.disconnected(status);
            return;
        }
        let n: usize = msg_send![data, length];
        let bytes: *const u8 = msg_send![data, bytes];
        if n == 0 || bytes.is_null() {
            return;
        }
        live.last_data = Some(Instant::now());
        match live.parser.push(std::slice::from_raw_parts(bytes, n)) {
            Ok(Some(s)) => {
                live.streaming = true;
                live.failures = 0;
                live.offer(s)
            }
            Ok(None) => {}
            Err(_) => live.disconnected(0),
        }
    })
}
pub(super) extern "C" fn finished(_: &AnyObject, _: Sel, _: Obj, task: Obj, _: Obj) {
    with_app(|a| unsafe {
        if a.live.matches(task) {
            a.live.disconnected(response(task).0)
        }
    })
}

impl App {
    fn live_allowed(&self) -> bool {
        self.connected
            && !self.account.is_empty()
            && !self.live.disabled
            && self.db.session.services.room.is_empty()
            && !self.db.queue.current().is_some_and(crate::offline::local)
    }
    pub(super) unsafe fn sync_playback(&mut self) -> bool {
        if !self.live_allowed() {
            if self.live.session.is_some() || self.live.replica.publishing() {
                let disabled = self.live.disabled;
                self.live.reset();
                self.live.disabled = disabled;
                return self.page.is_player();
            }
            return false;
        }
        let time = Instant::now();
        let mut redraw = false;
        if let Some(s) = self.live.pending.take() {
            let previous = self.live.replica.remote().cloned();
            if self.live.replica.observe(&s, &self.device) {
                self.refill = Default::default();
                if self.player.playing || !self.player.session.is_empty() {
                    self.report(false);
                    self.stop_audio();
                    self.refill.waiting = false;
                    self.now_playing();
                    redraw = true
                }
                self.live.remote_clock = None;
                if !s.track_id.is_empty() {
                    let new_id = self.db.queue.current() != Some(&s.track_id);
                    redraw |= s.mirror(&mut self.db.queue);
                    self.dirty |= redraw;
                    if new_id && !self.db.lyrics.contains_key(&s.track_id) {
                        self.get(Job::Lyrics(s.track_id.clone()))
                    }
                    if s.playing {
                        self.live.remote_clock = Some((time, s.position))
                    }
                    if !self.live.metadata
                        && self.live.fetching_after.is_none_or(|t| t <= time)
                        && s.queue.iter().any(|id| !self.db.tracks.contains_key(id))
                    {
                        self.live.metadata = true;
                        self.get(Job::ReadQueue(self.live.generation));
                    }
                    if !redraw {
                        self.progress()
                    }
                }
            }
            redraw |= self.page.is_player() && previous.as_ref() != self.live.replica.remote();
            // Older servers only send device_id. Resolve it once per minute
            // without opening or mutating the account management screen.
            if self
                .live
                .replica
                .remote()
                .is_some_and(|d| d.device.name.is_empty())
                && self.live.registry_after.is_none_or(|t| t <= time)
            {
                self.live.registry_after = Some(time + Duration::from_secs(60));
                self.get(Job::PlaybackDevices(self.live.generation));
            }
        }
        if let Some((at, pos)) = self.live.remote_clock {
            let duration = self.duration();
            let elapsed = at.elapsed().as_secs_f64().min(7.);
            self.db.queue.position =
                (pos + elapsed).min(if duration > 0. { duration } else { 86400. });
            if !redraw {
                self.progress()
            }
        }
        let live = &mut self.live;
        if live
            .last_data
            .is_some_and(|last| last.elapsed() > Duration::from_secs(25))
        {
            live.disconnected(0)
        }
        let idle = live.background && !self.player.playing;
        if idle {
            live.cancel()
        } else if live.task.is_none() && live.reconnect.is_none_or(|due| due <= time) {
            live.connect(self.delegate, &self.device, &self.token)
        }
        let generation = self.live.generation;
        if !idle
            && !self.live.reading
            && (!self.live.streaming || self.live.replica.needs_read())
            && self.live.poll.is_none_or(|t| t <= time)
            && (self.live.replica.needs_read()
                || self.live.task.is_none()
                || self
                    .live
                    .last_data
                    .is_some_and(|t| t.elapsed() >= Duration::from_secs(3))
                || self.live.replica.publishing())
        {
            self.live.reading = true;
            self.live.poll = Some(time + Duration::from_secs(5));
            self.get(Job::ReadPlayback(generation))
        }
        let periodic = self
            .live
            .last_write
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(5));
        if !self.refill.waiting && self.live.write_after.is_none_or(|t| t <= time) {
            if let Some(body) =
                self.live
                    .replica
                    .write(&self.db.queue, &self.device, self.player.playing, periodic)
            {
                self.live.last_write = Some(time);
                self.send(Job::PublishPlayback(generation), body)
            }
        }
        redraw
    }
    pub(super) unsafe fn live_reply(&mut self, job: Job, status: isize, v: Value) -> bool {
        let (Job::ReadPlayback(g)
        | Job::PlaybackDevices(g)
        | Job::ReadQueue(g)
        | Job::PublishPlayback(g)) = job
        else {
            return false;
        };
        if g != self.live.generation || !self.live_allowed() {
            return false;
        }
        if matches!(job, Job::PlaybackDevices(_)) {
            let previous = self.live.remote_label();
            self.live.registry = if status == 200 && v["ok"] != false {
                serde_json::from_value(v).ok()
            } else {
                None
            };
            return self.page.is_player() && previous != self.live.remote_label();
        }
        if matches!(status, 401 | 403) {
            self.live.reset();
            self.live.disabled = true;
            return self.page.is_player();
        }
        match job {
            Job::ReadPlayback(_) => {
                self.live.reading = false;
                if status == 200 {
                    if let Some(s) = Snapshot::parse(v) {
                        self.live.offer(s)
                    }
                }
            }
            Job::ReadQueue(_) => {
                self.live.metadata = false;
                self.live.fetching_after = Some(Instant::now() + Duration::from_secs(8));
                if status == 200 && !self.live.replica.publishing() {
                    if let Ok(mut rows) = serde_json::from_value::<Vec<Track>>(v["tracks"].clone())
                    {
                        let wanted: HashSet<_> = self.db.queue.ids.iter().collect();
                        rows.retain(|t| wanted.contains(&t.id));
                        if !rows.is_empty() {
                            self.db.merge(rows);
                            self.dirty = true;
                            return true;
                        }
                    }
                }
            }
            Job::PublishPlayback(_) => {
                let revision = v["revision"].as_u64().filter(|_| v["ok"] != false);
                self.live.replica.complete(status, revision);
                if !(200..300).contains(&status) || revision.is_none() {
                    self.live.write_after = Some(Instant::now() + Duration::from_secs(3));
                    self.live.poll = None;
                    if !self.live.reading {
                        self.live.reading = true;
                        self.get(Job::ReadPlayback(g));
                    }
                }
            }
            _ => {}
        }
        false
    }
}
