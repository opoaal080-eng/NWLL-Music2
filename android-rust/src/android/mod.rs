// The NativeActivity looper owns all UI and playback state. JNI references crossing
// a callback or a worker boundary are global references, never local handles.
use super::*;
use crate::parameter_drag::{Axis, ParameterDrag};
use jni::objects::JValueGen::{Bool as Z, Float as F, Int as I, Object as O};
use jni::{
    errors::Result,
    objects::{GlobalRef, JObject, JString},
    JNIEnv, JavaVM,
};
use ndk_sys::*;
use std::{
    ffi::{c_void, CStr},
    os::fd::{AsRawFd, FromRawFd, OwnedFd},
    ptr::null_mut,
    sync::{mpsc, Arc},
    time::Instant,
};
mod editor;
mod files;
mod io;
mod media;
mod mix;
mod paint;
mod platform;
mod torch;
use io::{Reply, Task, Work};
fn clear(e: &mut JNIEnv) {
    if e.exception_check().unwrap_or(false) {
        let _ = e.exception_clear();
    }
}
fn text(e: &mut JNIEnv, s: JObject) -> Result<String> {
    let s = JString::from(s);
    let value = e.get_string(&s)?;
    Ok(value.into())
}

#[derive(Clone)]
enum Target {
    Mini,
    Cmd(Action),
    Edit(usize, String, bool),
    Seek,
    Slider(music::preferences::Slider),
    Param(music::personal::Parameter),
    Shelf(ui::HomeSection, f64),
}
struct Native {
    app: App,
    media: media::Media,
    lamp: torch::Lamp,
    frost: paint::Frost,
    layer: Option<paint::Layer>,
    fold: Option<paint::Fold>,
    expand_mini: bool,
    guide: Option<(Frame, Frame)>,
    hold_play: bool,
    panel: Option<paint::Panel>,
    reveal: Option<(paint::Layer, Instant)>,
    cover_motion: performance::CoverMotion,
    pager: Option<pager::Pager>,
    overlay_frame: bool,
    labels: paint::Labels,
    picker: Option<files::Pending>,
    reverb: Option<GlobalRef>,
    room_mix: music::dsp::RoomMix,

    activity: GlobalRef,
    surface: Option<GlobalRef>,
    hardware: bool,
    queue: *mut AInputQueue,
    fd: i32,
    wake: Option<Arc<OwnedFd>>,
    interval: i64,
    activity_at: Instant,
    last_playback_draw: Instant,
    profile_dirty: bool,
    saved_profile_at: Instant,
    lights: paint::Lighting,
    active: bool,
    dirty: bool,
    scale: f64,
    viewport: f64,
    max_scroll: f64,
    queue_index: Option<usize>,
    fling: Option<(Instant, f64)>,
    snap: Option<(Instant, f64, f64)>,
    layout: Option<paint::ScrollLayout>,
    field_index: usize,
    hits: Vec<(Frame, Target)>,
    parameter_drag: Option<ParameterDrag>,
    drag: Option<(f64, f64, f64, Instant, f64)>,
    edit: Option<editor::Editor>,
    menu: Vec<(String, Action)>,
    icons: HashMap<&'static str, GlobalRef>,
    art: performance::Artwork<GlobalRef>,
    orbit: music::palette::OrbitClock,
    artwork: mpsc::Sender<Task>,
    player: Option<GlobalRef>,
    mix: mix::Mixer,
    retired: mpsc::Sender<GlobalRef>,
    animation_start: Instant,
    eq: Option<GlobalRef>,
    virtualizer: Option<GlobalRef>,
    stage: crate::spatial::Stage,
    events: u64,
    rx: mpsc::Receiver<(u64, Reply)>,
    http: mpsc::Sender<Task>,
    transfers: mpsc::Sender<Task>,
    delayed: Vec<(Instant, Request, u8)>,
    auth: mpsc::Sender<Task>,
    audio: mpsc::Sender<Task>,
    stream: mpsc::Sender<Task>,
    output: live::PlaybackDevice,
    next_route: u64,
    updated: Instant,
    save_at: u64,
}
impl Native {
    fn task(&self, w: Work) {
        self.submit(w, 0)
    }
    fn submit(&self, w: Work, attempt: u8) {
        let search = matches!(
            &w,
            Work::Fetch(Request {
                job: Job::Search(_) | Job::Provider { .. },
                ..
            })
        )
        .then(|| Arc::downgrade(&self.app.ranking.token));
        let pool = match w {
            Work::Audio(..) => &self.audio,
            Work::Art(..) => &self.artwork,
            Work::Events => &self.stream,
            // A queue of downloads must never block session validation.
            Work::Fetch(Request {
                job: Job::Me | Job::Auth(_) | Job::Register,
                ..
            }) => &self.auth,
            Work::File(..)
            | Work::Upload(..)
            | Work::Fetch(Request {
                job:
                    Job::Download(_)
                    | Job::Effects(..)
                    | Job::Support(_, music::support::Task::Download(..)),
                ..
            }) => &self.transfers,
            _ => &self.http,
        };
        let mut auth = self.app.session.clone();
        if let Work::Fetch(r) = &w {
            if !music::device::send_token(&r.job) {
                auth.token.clear();
            }
        }
        if matches!(
            &w,
            Work::Fetch(Request {
                job: Job::PublishPlayback(_),
                ..
            })
        ) {
            auth.output = self.output.clone();
            auth.source = live::source_header(&self.app.db.queue);
        }
        let _ = pool.send(Task {
            attempt,
            search,
            auth,
            dir: self.app.dir.clone(),
            epoch: self.app.epoch,
            work: w,
        });
    }
    fn open_mini(&mut self) {
        self.act(Action::Go(Page::Full));
        self.expand_mini = self.app.page == Page::Full;
    }
    fn act(&mut self, a: Action) {
        if matches!(a, Action::Back) && self.start_fold() {
            self.fold.as_mut().unwrap().release(true);
            return;
        }
        self.fling = None;
        self.snap = None;
        self.pager = None;
        self.layout = None;
        self.menu.clear();
        if matches!(a, Action::Go(Page::Likes)) && self.app.page == Page::Library {
            self.reveal = self.layer.take().map(|old| (old, Instant::now()));
        }
        let save_sound = matches!(self.app.page, Page::Sound(_))
            && matches!(a, Action::SaveSound | Action::ResetSound);
        self.app.act(a);
        if save_sound && !self.app.preview && self.app.signed() {
            self.persist();
            let message = if self.app.save {
                "Не удалось записать настройки трека. Повторим автоматически"
            } else {
                "Настройки трека сохранены"
            };
            self.app.pending.push(Effect::Alert(message.into()));
        }
        self.dirty = true;
    }
    fn back(&mut self) -> bool {
        if self.fold.is_some() {
            return true;
        }
        if self.guide.is_some() && self.app.page == Page::Home && self.app.coach < ui::coach::STEPS
        {
            self.act(Action::Coach(true));
            return true;
        }
        if !self.menu.is_empty() {
            self.menu.clear();
            self.dirty = true;
            return true;
        }
        if self.app.services.is_some() {
            self.act(Action::Back);
            return true;
        }
        if self.app.history.is_empty() {
            if !self.app.signed() || self.app.page == Page::Home {
                return false;
            }
            self.act(Action::Go(Page::Home))
        } else {
            self.act(Action::Back)
        }
        true
    }
    fn touch(&mut self, e: &mut JNIEnv, kind: i32, x: f64, y: f64) -> Result<()> {
        if self.fold.is_some() {
            self.pull_player(kind, y);
            return Ok(());
        }
        if self.guide.is_some() && self.app.page == Page::Home && self.app.coach < ui::coach::STEPS
        {
            if kind == 0 {
                self.drag = Some((x, y, 0., Instant::now(), 0.));
            } else if kind == 1 || kind == 3 {
                if let Some((sx, sy, ..)) = self.drag.take() {
                    if kind == 1 && (x - sx).hypot(y - sy) < 12. {
                        if let Some((_, Target::Cmd(Action::Coach(skip)))) =
                            self.hits.iter().find(|(f, _)| inside(*f, x, y))
                        {
                            self.act(Action::Coach(*skip));
                        }
                    }
                }
            }
            return Ok(());
        }
        if let Some(sheet) = self.app.services.as_mut() {
            let action = sheet.input(kind, x, y, Instant::now());
            self.drag = None;
            self.overlay_frame = true;
            if let Some(action) = action {
                self.act(action);
            }
            return Ok(());
        }
        if kind == 0 {
            self.dirty |= self.reveal.take().is_some();
            self.dirty |= self.pager.take().is_some();
            self.fling = None;
            self.snap = None;
            self.layout = None;
            if let Some(editor) = &self.edit {
                if let Some((_, Target::Edit(_, _, secret))) = self.hits.iter().find(|(f, t)| {
                    matches!(t,Target::Edit(i,..) if *i==editor.index) && inside(*f, x, y)
                }) {
                    if let Some(layout) = &editor.layout {
                        let at = layout.offset(e, x, y)?;
                        let value = self.app.input(editor.index);
                        let offset = if *secret {
                            value.chars().take(at).map(char::len_utf16).sum()
                        } else {
                            at.min(value.encode_utf16().count())
                        };
                        e.call_method(&editor.view, "setSelection", "(I)V", &[I(offset as i32)])?;
                    }
                    let kb = self.keyboard(e)?;
                    e.call_method(
                        kb,
                        "showSoftInput",
                        "(Landroid/view/View;I)Z",
                        &[O(&editor.view), I(0)],
                    )?;
                    self.drag = None;
                    return Ok(());
                }
                self.poll_editor(e, true)?;
            }
            let base = self
                .hits
                .iter()
                .find_map(|(f, t)| {
                    if inside(*f, x, y) {
                        if let Target::Shelf(k, _) = t {
                            return self.app.db.session.home_offsets.get(k).copied();
                        }
                        None
                    } else {
                        None
                    }
                })
                .unwrap_or_default();
            self.hold_play = self.app.page == Page::Home
                && self.app.scroll <= 1.
                && self.menu.is_empty()
                && self.hits.iter().any(|(f, t)| {
                    f[2] >= 68.
                        && f[2] == f[3]
                        && inside(*f, x, y)
                        && matches!(t, Target::Cmd(Action::Toggle | Action::StartWave))
                });
            self.parameter_drag = match self.hits.iter().rev()
                .find(|(f, t)| inside(*f, x, y) && !matches!(t, Target::Shelf(..)))
            {
                Some(([left, _, width, _], Target::Param(key))) => {
                    Some(ParameterDrag::new(*key, *left, *width))
                }
                _ => None,
            };
            self.drag = Some((x, y, self.app.scroll, Instant::now(), base));
            return Ok(());
        }
        let Some((sx, sy, offset, start, base)) = self.drag else {
            return Ok(());
        };
        let (dx, dy) = (x - sx, y - sy);
        self.hold_play &= dx.hypot(dy) < 10. && kind != 3;
        if self.hold_play && kind == 1 && start.elapsed().as_millis() >= 380 {
            self.hold_play = false;
            self.drag = None;
            self.act(Action::StartWave);
            return Ok(());
        }
        if kind == 3 {
            self.dirty = true;
            self.pager = None;
            self.drag = None;
            return Ok(());
        }
        if kind == 1 {
            self.drag = None
        }
        let scroll_slider = if let Some(drag) = &mut self.parameter_drag {
            match drag.resolve(dx, dy, kind == 1) {
                Axis::Pending => return Ok(()),
                Axis::Adjust => {
                    self.app.adjust_parameter(drag.key, (x - drag.left) / drag.width, kind == 1);
                    self.dirty = true;
                    return Ok(());
                }
                Axis::Scroll => true,
            }
        } else {
            false
        };
        let dx = if scroll_slider { 0. } else { dx };
        if self.pager.is_none() && dx.abs() > dy.abs() && dx.abs() > 10. {
            if let Some((frame, Target::Mini)) = self
                .hits
                .iter()
                .rev()
                .find(|(f, t)| inside(*f, sx, sy) && !matches!(t, Target::Shelf(..)))
            {
                self.pager = pager::Pager::new(&self.app, frame[2]);
                // Replace the static home capsule with the live pager once per gesture.
                self.dirty |= self.app.page == Page::Home;
            } else if self.app.page == Page::Full
                && self.menu.is_empty()
                && !self.hits.iter().any(|(f, t)| {
                    inside(*f, sx, sy)
                        && matches!(t, Target::Seek | Target::Slider(_) | Target::Param(_))
                })
            {
                if let Some(width) = self.layer.as_ref().and_then(paint::Layer::artwork_width) {
                    self.pager = pager::Pager::new(&self.app, ui::page_stride(width, false));
                }
            }
        }
        if let Some(pager) = &mut self.pager {
            pager.drag(dx, kind == 1, Instant::now());
            self.overlay_frame = true;
            return Ok(());
        }
        // Tiny finger movements and drags against a boundary change no pixels.
        self.dirty |= kind == 1;
        let hit = self
            .hits
            .iter()
            .rev()
            .find(|(f, t)| inside(*f, sx, sy) && !matches!(t, Target::Shelf(..)))
            .filter(|_| !scroll_slider)
            .cloned();
        if let Some(([left, _, w, _], target)) = &hit {
            let p = ((x - left) / w).clamp(0., 1.);
            match target {
                Target::Seek => {
                    let duration = self.app.observed_duration();
                    if kind == 1 && duration > 0. {
                        self.act(Action::SeekTo(p * duration))
                    }
                    return Ok(());
                }
                Target::Slider(s) => {
                    self.dirty = true;
                    let (min, max) = s.range();
                    s.set(&mut self.app.db.settings, min + (max - min) * p as f32);
                    self.app.save = true;
                    if kind == 1 {
                        self.app.pending.push(Effect::Sound)
                    }
                    return Ok(());
                }
                _ => (),
            }
        }
        // The mini player owns upward swipes, as on iOS. Never scroll
        // the shelf or list underneath it while deciding whether to open.
        if dy.abs() > 9. && matches!(&hit, Some((_, Target::Mini))) {
            if kind == 1 && dy < -42. && -dy > dx.abs() {
                self.open_mini();
            }
            return Ok(());
        }
        if dy > 10. && dy > dx.abs() && self.start_fold() {
            self.drag = Some((sx, sy, offset, start, base));
            self.pull_player(kind, y);
            return Ok(());
        }
        if dx.abs() > dy.abs() && dx.abs() > 10. {
            for (f, t) in &self.hits {
                if inside(*f, sx, sy) {
                    if let Target::Shelf(k, max) = t {
                        let position = (base - dx).clamp(0., *max);
                        let old = self.app.db.session.home_offsets.insert(*k, position);
                        self.dirty |= old.unwrap_or_default() != position;
                        return Ok(());
                    }
                }
            }
            if kind == 1 && dx.abs() > 54. {
                if self.app.page.is_player() {
                    self.act(if dx < 0. { Action::Next } else { Action::Prev })
                } else if dx > 0. {
                    self.back();
                }
            }
            return Ok(());
        }
        if scroll_slider || dy.abs() > 9. {
            let scroll = offset - dy;
            let next = scroll.clamp(0., self.max_scroll);
            self.dirty |= next != self.app.scroll;
            self.app.scroll = next;
            if kind == 1 {
                if self.app.page == Page::Home {
                    use ui::HomeRelease::*;
                    match ui::home_release(
                        self.viewport,
                        offset,
                        scroll,
                        -dy / (start.elapsed().as_millis().max(1) as f64),
                        scroll,
                    ) {
                        Settings => self.act(Action::Go(Page::Wave)),
                        Snap(y) => {
                            let to = y.min(self.max_scroll);
                            if (to - self.app.scroll).abs() > 1. {
                                self.snap = Some((Instant::now(), self.app.scroll, to));
                            } else {
                                self.app.scroll = to;
                            }
                        }
                        Free => {
                            let speed = (-dy / start.elapsed().as_secs_f64().max(0.06))
                                .clamp(-3600., 3600.);
                            if speed.abs() > 160. {
                                self.fling = Some((Instant::now(), speed));
                            }
                        }
                    }
                } else if !scroll_slider && offset < 2.
                    && dy > 78.
                    && (self.app.page.modal() || self.app.page.is_player())
                {
                    self.back();
                } else if self.max_scroll > 0.
                    && self.app.scroll > 0.
                    && self.app.scroll < self.max_scroll
                {
                    let speed =
                        (-dy / start.elapsed().as_secs_f64().max(0.06)).clamp(-3600., 3600.);
                    if speed.abs() > 160. {
                        self.fling = Some((Instant::now(), speed));
                    }
                } else if self.app.page == Page::Full && dy < -66. {
                    if let Some(action) = self.app.swipe_action() {
                        self.act(action)
                    }
                }
            }
            return Ok(());
        }
        if kind != 1 {
            return Ok(());
        }
        match hit {
            Some((_, Target::Mini)) => self.open_mini(),
            Some((_, Target::Cmd(a))) => self.act(a),
            Some((frame, Target::Edit(i, name, secret))) => {
                self.edit(e, i, &name, secret, frame)?
            }
            _ => self.menu.clear(),
        }
        Ok(())
    }
    fn set_interval(&mut self, ms: i64) {
        if self.interval == ms {
            return;
        }
        let period = libc::timespec {
            tv_sec: (ms / 1000) as _,
            tv_nsec: ((ms % 1000) * 1_000_000) as _,
        };
        let spec = libc::itimerspec {
            it_interval: period,
            it_value: period,
        };
        if unsafe { libc::timerfd_settime(self.fd, 0, &spec, null_mut()) } == 0 {
            self.interval = ms;
        }
    }

    fn interaction(&mut self) {
        self.activity_at = Instant::now();
        self.set_interval(16);
    }
    // Transport position is sampled only every 250 ms. Interpolate lyrics
    // locally without polling MediaPlayer or moving the playback clock.
    fn lyric_time(&self) -> f64 {
        let mut pos = self.app.db.queue.position;
        if self.app.db.settings.lyric_glow
            && self.app.playing
            && !self.mix.waiting
            && !self.app.loading
        {
            pos += self.updated.elapsed().as_secs_f64().min(0.25);
        }
        pos
    }
    fn tick(&mut self, e: &mut JNIEnv) -> Result<()> {
        self.system_events(e)?;
        self.step_fold();
        if self.active
            && self.hold_play
            && self.app.page == Page::Home
            && self
                .drag
                .is_some_and(|(_, _, _, start, _)| start.elapsed().as_millis() >= 380)
        {
            self.hold_play = false;
            self.drag = None;
            self.act(Action::StartWave);
        }
        if self.active {
            self.app.reconnect(false);
            self.poll_editor(e, false)?;
        }
        if self.active && self.app.page == Page::Search {
            self.app.poll_search(Instant::now());
        }
        let mut i = 0;
        while i < self.delayed.len() {
            if self.delayed[i].0 > Instant::now() {
                i += 1;
                continue;
            }
            let (_, request, attempt) = self.delayed.swap_remove(i);
            let needed = match &request.job {
                Job::Me => !self.app.busy && self.app.connection.checking,
                Job::Lyrics(id) => {
                    self.app.db.queue.current() == Some(id.as_str())
                        || matches!(&self.app.page,Page::Lyrics(s) if s==id)
                        || self.app.db.downloads.contains(id)
                }
                Job::Download(id) => self.app.downloading.contains(id),
                _ => self.app.current_search(&request.job),
            };
            if needed {
                self.submit(Work::Fetch(request), attempt);
            }
        }
        if self.app.poll_rank() && self.app.page == Page::Search {
            self.layout = None;
            self.dirty = true
        }
        if let Some((at, from, to)) = self.snap.take().filter(|_| self.app.page == Page::Home) {
            let target = to.min(self.max_scroll);
            self.app.scroll = performance::home_snap(from, target, at.elapsed().as_secs_f64());
            if (self.app.scroll - target).abs() > 0.25 {
                self.snap = Some((at, from, to));
            } else {
                self.app.scroll = target;
            }
            self.dirty = true;
        }
        if let Some((time, v)) = self.fling.take() {
            let dt = time.elapsed().as_secs_f64().min(0.05);
            let decay = (-6.8 * dt).exp();
            let floor = if self.app.page == Page::Home {
                self.viewport.min(self.max_scroll)
            } else {
                0.
            };
            self.app.scroll =
                (self.app.scroll + v * (1. - decay) / 6.8).clamp(floor, self.max_scroll);
            if self.active
                && v.abs() * decay > 24.
                && self.app.scroll > floor
                && self.app.scroll < self.max_scroll
            {
                self.fling = Some((Instant::now(), v * decay));
            }
            self.dirty = true;
        }
        self.dirty |= self.app.poll_import();
        self.dirty |= self.app.poll_replacements();
        self.app.poll_room();
        // Yield to the next frame when several catalog replies arrive together.
        let draining = Instant::now();
        while !self.active || draining.elapsed().as_millis() < 4 {
            let Ok((epoch, response)) = self.rx.try_recv() else {
                break;
            };
            if epoch != self.app.epoch {
                if let Reply::Audio(_, Some(old), _) = response {
                    self.retire(e, old.player);
                }
                continue;
            }
            if matches!(&response, Reply::Http(job, ..) if !self.app.current_search(job)) {
                continue;
            }
            if matches!(&response, Reply::Http(Job::Lyrics(id), ..)
                if self.app.db.queue.current() == Some(id.as_str()))
            {
                self.labels.words = None;
            }
            // Neither a stream reconnect nor an acknowledgement changes the scene.
            let hidden_widget = matches!(
                &response,
                Reply::Http(Job::WidgetState | Job::Widget(_), ..)
            ) && !matches!(self.app.page, Page::Widgets | Page::RevokeWidgets);
            // Search results are painted once ranking completes. Observing our
            // own playback echo or queueing a retry does not change any pixels.
            let redraw = match &response {
                Reply::Closed
                | Reply::Event(_)
                | Reply::Retry(..)
                | Reply::Art(..)
                | Reply::Audio(mix::Ticket::Next(_), ..) => false,
                Reply::Http(Job::PublishPlayback(_), ..) => false,
                Reply::Http(Job::Report, ..) => self.app.page == Page::Identity,
                Reply::Http(Job::Provider { .. } | Job::Search(_), status, ..) => *status != 200,
                _ => !hidden_widget,
            };
            if redraw {
                self.dirty = true;
                self.layout = None;
            }
            match response {
                Reply::Retry(at, request, attempt) => self.delayed.push((at, request, attempt)),
                Reply::Document(page, file) => self.document(e, page, file)?,
                Reply::Attachment(job, status, bytes) => {
                    if let Job::Support(serial, music::support::Task::Download(id, file)) = &job {
                        let desk = &self.app.db.session.support;
                        let name = desk
                            .selected
                            .as_ref()
                            .filter(|t| t.id == *id)
                            .and_then(|t| t.file(file))
                            .map(|f| music::support::safe_name(&f.name));
                        if let Some(name) = name.filter(|_| {
                            status == 200
                                && !bytes.is_empty()
                                && self.app.page == Page::Ticket(id.clone())
                                && desk.matches(
                                    *serial,
                                    &music::support::Task::Download(id.clone(), file.clone()),
                                )
                        }) {
                            self.app.receive(job, status, json!({"ok":true}));
                            self.picker(
                                e,
                                files::Operation::Write(bytes),
                                &name,
                                "application/octet-stream",
                            )?;
                        } else {
                            self.app.receive(job, status, Value::Null)
                        }
                    }
                }
                Reply::Http(job, status, v, cookie, rows) => {
                    if job == Job::UploadAvatar && (200..300).contains(&status) && v["ok"] != false
                    {
                        self.art.invalidate("@avatar");
                        let _ = fs::remove_file(library::cover(&self.app.dir, "@avatar"));
                        self.toast(e, "Аватар обновлён")?;
                    }
                    if job == Job::Me && self.app.busy {
                        self.app.connection.checking = false;
                        continue;
                    }
                    if (200..300).contains(&status)
                        && v["user"]["id"].as_str().is_some_and(|id| !id.is_empty())
                        && v["challenge"]["id"].as_str().is_none()
                        && matches!(job, Job::Me | Job::Auth(_))
                    {
                        if !cookie.is_empty() {
                            self.app.session.cookie = cookie;
                        } else if matches!(job, Job::Auth(_)) {
                            self.app.busy = false;
                            self.app.connection.checking = false;
                            self.app.notice = "Сервер не вернул сессию. Повтори вход".into();
                            continue;
                        }
                    }
                    self.app.receive_rows(job, status, v, rows);
                    if self.app.epoch != epoch {
                        self.delayed.clear();
                        self.stop(e);
                        self.pager = None;
                        self.profile_dirty = false;
                        self.app.position_dirty = false;
                        self.events = 0;
                        self.media.close(e, &self.activity);
                        self.picker = None;
                        self.close_editor(e, true);
                        self.menu.clear();
                        self.art = Default::default();
                        self.labels = Default::default();
                        self.layer = None;
                    }
                }
                Reply::Art(id, ticket, art, colors) => {
                    self.dirty |=
                        self.art
                            .finish(id, ticket, art, colors, self.app.db.queue.current());
                }
                Reply::Audio(ticket, audio, status) => {
                    self.audio_reply(e, ticket, audio, status)?
                }
                Reply::Event(s) => {
                    let old = self.app.live.remote().cloned();
                    let changed = self.app.live.observe(&s, &self.app.session.device);
                    if changed || old.as_ref() != self.app.live.remote() {
                        self.dirty = true;
                        self.layout = None;
                    }
                    if changed {
                        self.stop(e);
                        self.app.gen += 1;
                        self.app.loading = false;
                        self.app.playing = false;
                        s.mirror(&mut self.app.db.queue);
                        if !self.app.db.tracks.contains_key(&s.track_id) {
                            self.app.get(Job::Metadata(s.track_id))
                        }
                    }
                }
                Reply::Closed => self.events = now() + 25,
            }
        }
        if self.app.playing && now() >= self.next_route {
            self.next_route = now() + 1;
            if let Some(player) = &self.player {
                if let Ok(name) = media::routed_name(e, player) {
                    let output = live::PlaybackDevice::new(&self.output.name, &name);
                    if self.output != output {
                        self.output = output;
                        // Speaker and headphone routes may expose different
                        // virtualizer modes even for the same player session.
                        if self.app.db.settings.spatial_audio {
                            if let Some(fx) = self.virtualizer.take() {
                                mix::release(e, fx);
                            }
                            self.app.pending.push(Effect::Sound);
                        }
                        self.app.live.output_changed();
                        self.dirty = true;
                    }
                }
                clear(e);
            }
        }
        if self.app.online && !self.app.preview {
            if now() >= self.events {
                self.events = u64::MAX;
                self.task(Work::Events)
            }
            if let Some(body) = self.app.live.write(
                &self.app.db.queue,
                &self.app.session.device,
                self.app.playing,
            ) {
                self.app.send(Job::PublishPlayback(0), body)
            }
        }
        if self.app.db.browse.reports_pending() {
            self.app.sync_listening();
        }
        for effect in std::mem::take(&mut self.app.pending) {
            if self.effect(e, effect).is_err() {
                clear(e);
                self.toast(e, "Действие недоступно на этом устройстве")?;
            }
        }
        if self.sync_lamp(e).is_err() {
            clear(e);
        }
        self.poll_recovery(e)?;
        if self.blend(e).is_err() {
            clear(e);
            self.finish_tail(e);
        }
        if self.player.is_some() {
            let room = self.app.room_mix();
            if room != self.room_mix {
                self.apply_room(e, room)?;
            }
        }
        if self.app.sleep != 0 && self.app.sleep <= now() {
            self.app.sleep = 0;
            if self.app.playing || self.app.loading {
                self.act(Action::Toggle)
            }
        }
        let mut clock_frame = false;
        if self.updated.elapsed().as_millis() >= 250 {
            self.updated = Instant::now();
            self.app.sync_widgets(now());
            self.sample_buffer(e)?;
            self.poll_player(e)?;
            if self.sync_media(e).is_err() {
                let _ = e.exception_describe();
                clear(e);
            }
            let settled = self.app.db.poll_home();
            let home = self.app.page == Page::Home;
            let player = self.app.page.is_player();
            let playing = self.app.playing;
            if settled && home && self.app.scroll > 0. {
                self.layout = None;
                self.dirty = true;
            }
            clock_frame = self.active
                && ((playing && (player || self.last_playback_draw.elapsed().as_millis() >= 900))
                    || self.app.wave_loading);
        }
        if let Some(pager) = &mut self.pager {
            if !pager.advance(&mut self.app, Instant::now()) {
                self.pager = None;
                self.layout = None;
                self.dirty = true;
            }
        }
        let sliding = self.pager.is_some() && self.drag.is_none();
        clock_frame |= self.overlay_frame || sliding;
        self.overlay_frame = false;
        let moving = self.drag.is_some() || self.fling.is_some() || self.snap.is_some();
        if !moving
            && !sliding
            && self.edit.is_none()
            && self.activity_at.elapsed().as_millis() > 500
            && (((self.app.save || self.app.position_dirty) && now() >= self.save_at)
                || (self.profile_dirty && self.saved_profile_at.elapsed().as_secs() >= 90))
        {
            self.persist()
        }
        let visible = self.active && self.surface.is_some();
        let loading = self.app.loading || self.mix.waiting && self.app.playing;
        // Freeze the orbit at its current phase on pause. A late cover can
        // still finish fading without keeping a full-screen timer alive.
        let show_glow = visible
            && self.app.page == Page::Home
            && self.app.scroll == 0.
            && self.edit.is_none()
            && self.menu.is_empty()
            && self.app.services.is_none();
        let rotate = show_glow && (self.app.playing || loading || self.app.wave_loading);
        if rotate {
            self.orbit.resume(Instant::now());
        } else {
            self.orbit.pause(Instant::now());
        }
        let orbit = rotate || (show_glow && self.lights.blend.changing());
        clock_frame |= orbit && !moving && self.last_playback_draw.elapsed().as_millis() >= 30;
        // Avoid drawing extra frames for unrelated worker wakeups.
        let mut sheet_frame = false;
        if let Some(sheet) = self.app.services.as_mut() {
            sheet_frame = sheet.moving();
            if sheet.owner != self.app.page || sheet.step(Instant::now()) {
                self.app.services = None;
                sheet_frame = true;
            }
        }
        let animating = self.fold.as_ref().is_some_and(|fold| fold.settling())
            || self.reveal.is_some()
            || sheet_frame
            || self.app.page == Page::Full && self.cover_motion.moving();
        clock_frame |= visible
            && (animating || (loading && self.last_playback_draw.elapsed().as_millis() >= 48));
        let glow = visible
            && self.app.playing
            && !loading
            && self.app.db.settings.lyric_glow
            && self.fold.is_none()
            && self.app.services.is_none()
            && self.layer.as_ref().is_some_and(|layer| layer.has_lyrics());
        let at = self.lyric_time();
        let cue = glow
            .then(|| {
                let id = self.app.db.queue.current()?;
                let lyrics = self.app.db.lyrics.get(id)?;
                let index = lyrics.active(at)?;
                (lyrics.synced != Some(false) && !lyrics.timed()[index].text.trim().is_empty())
                    .then_some((id, index))
            })
            .flatten();
        if let Some((id, index)) = cue {
            if !moving && self.last_playback_draw.elapsed().as_millis() >= 30 {
                clock_frame |= self
                    .labels
                    .words
                    .as_ref()
                    .is_none_or(|line| line.animating(id, index, at));
            }
        }
        let touch = moving || self.activity_at.elapsed().as_millis() < 140;
        self.set_interval(performance::interval_ms(
            visible,
            touch || animating || sliding,
            self.mix.transitioning() || orbit || cue.is_some(),
            loading || self.edit.is_some(),
            self.app.playing,
        ));
        if visible && (self.dirty || clock_frame) {
            let clock_only = !self.dirty && (!moving || self.pager.is_some());
            self.dirty = false;
            self.draw(e, clock_only)?;
            if self.cover_motion.moving() {
                self.set_interval(16);
            }
            self.last_playback_draw = Instant::now();
        }
        Ok(())
    }
    fn persist(&mut self) {
        if !self.app.preview && self.app.signed() {
            let full = self.app.save
                || self.profile_dirty
                    && (!self.active || self.saved_profile_at.elapsed().as_secs() >= 90);
            let result = if full {
                self.app.db.save(&self.app.dir)
            } else if self.app.position_dirty {
                self.app.db.checkpoint(&self.app.dir)
            } else {
                return;
            };
            if result.is_err() {
                self.save_at = now() + 15;
                self.saved_profile_at = Instant::now();
                return;
            }
            if full {
                self.profile_dirty = false;
                self.saved_profile_at = Instant::now();
            }
        }
        self.app.save = false;
        self.app.position_dirty = false;
        self.save_at = now() + 3
    }
}
fn inside([x, y, w, h]: Frame, a: f64, b: f64) -> bool {
    a >= x && a <= x + w && b >= y && b <= y + h
}

type Activity = *mut ANativeActivity;
unsafe fn state<'a>(a: Activity) -> &'a mut Native {
    &mut *((*a).instance as *mut Native)
}
unsafe fn callback(a: Activity, f: impl FnOnce(&mut Native, &mut JNIEnv) -> Result<()>) {
    let mut e = JNIEnv::from_raw((*a).env.cast()).unwrap();
    let result = e.with_local_frame(120, |e| f(state(a), e));
    if result.is_err() {
        let _ = e.exception_describe();
        clear(&mut e);
    }
}
unsafe extern "C" fn timer(fd: i32, _: i32, data: *mut c_void) -> i32 {
    let mut ticks = 0u64;
    libc::read(fd, (&mut ticks as *mut u64).cast(), 8);
    callback(data.cast(), |s, e| s.tick(e));
    1
}
unsafe extern "C" fn input(_: i32, _: i32, data: *mut c_void) -> i32 {
    callback(data.cast(), |s, e| {
        s.interaction();
        let mut event = null_mut();
        while AInputQueue_getEvent(s.queue, &mut event) >= 0 {
            if AInputQueue_preDispatchEvent(s.queue, event) != 0 {
                continue;
            }
            let handled = match AInputEvent_getType(event) {
                2 => {
                    let _ = s.touch(
                        e,
                        AMotionEvent_getAction(event) & 255,
                        AMotionEvent_getX(event, 0) as f64 / s.scale,
                        AMotionEvent_getY(event, 0) as f64 / s.scale,
                    );
                    clear(e);
                    true
                }
                1 if AKeyEvent_getKeyCode(event) == 4 => {
                    if AKeyEvent_getAction(event) == 0 {
                        true
                    } else if s.edit.is_some() {
                        let _ = s.poll_editor(e, true);
                        clear(e);
                        true
                    } else {
                        s.back()
                    }
                }
                1 if s.edit.is_some() => {
                    let handled = s.edit_key(e, event).unwrap_or(false);
                    clear(e);
                    handled
                }
                _ => false,
            };
            AInputQueue_finishEvent(s.queue, event, handled as i32)
        }
        Ok(())
    });
    1
}
unsafe extern "C" fn attach(a: Activity, q: *mut AInputQueue) {
    state(a).queue = q;
    AInputQueue_attachLooper(q, ALooper_forThread(), -1, Some(input), a.cast())
}
unsafe extern "C" fn detach(a: Activity, q: *mut AInputQueue) {
    AInputQueue_detachLooper(q);
    state(a).queue = null_mut()
}
unsafe extern "C" fn window(a: Activity, w: *mut ANativeWindow) {
    callback(a, |s, e| {
        let surface = JObject::from_raw(ANativeWindow_toSurface(e.get_raw().cast(), w).cast());
        s.layout = None;
        s.surface = Some(e.new_global_ref(surface)?);
        s.dirty = true;
        Ok(())
    })
}
unsafe extern "C" fn redraw(a: Activity, _: *mut ANativeWindow) {
    // SurfaceHolder waits for this callback to finish before revealing the
    // window. Post a complete frame here, before media polling and network I/O.
    callback(a, |s, e| {
        s.layout = None;
        s.dirty = true;
        if s.active && s.surface.is_some() {
            s.system_events(e)?;
            s.dirty = false;
            s.draw(e, false)?;
            s.last_playback_draw = Instant::now();
        }
        Ok(())
    });
}
unsafe extern "C" fn lost(a: Activity, _: *mut ANativeWindow) {
    state(a).surface = None;
    state(a).layer = None;
    state(a).pager = None;
    state(a).fold = None;
    state(a).expand_mini = false;
    state(a).hold_play = false;
    state(a).drag = None;
}
unsafe extern "C" fn resume(a: Activity) {
    let s = state(a);
    s.app.reconnect(true);
    s.interaction();
    s.active = true;
    s.dirty = true;
    callback(a, |s,e| s.check_lamp_permission(e));
}
unsafe extern "C" fn pause(a: Activity) {
    let s = state(a);
    s.orbit.pause(Instant::now());
    s.hold_play = false;
    s.fold = None;
    s.expand_mini = false;
    s.pager = None;
    s.drag = None;
    s.fling = None;
    if let Some((_, _, to)) = s.snap.take() {
        s.app.scroll = to;
    }
    s.active = false;
    s.lamp.stop();
    s.app.checkpoint_listen(false);
    s.profile_dirty |= s.app.db.browse.reports_pending();
    s.persist();
}
unsafe extern "C" fn destroy(a: Activity) {
    callback(a, |s, e| {
        s.close_editor(e, true);
        s.stop(e);
        s.media.close(e, &s.activity);
        s.persist();
        Ok(())
    });
    let s = Box::from_raw((*a).instance as *mut Native);
    if let Some(wake) = &s.wake {
        ALooper_removeFd(ALooper_forThread(), wake.as_raw_fd());
    }
    ALooper_removeFd(ALooper_forThread(), s.fd);
    libc::close(s.fd);
    (*a).instance = null_mut();
}
#[no_mangle]
unsafe extern "C" fn ANativeActivity_onCreate(a: Activity, _: *mut c_void, _: usize) {
    let mut e = JNIEnv::from_raw((*a).env.cast()).unwrap();
    let vm = Arc::new(e.get_java_vm().unwrap());
    let activity = e
        .new_global_ref(JObject::from_raw((*a).clazz.cast()))
        .unwrap();
    let preview = (|| -> Result<bool> {
        let intent = e
            .call_method(&activity, "getIntent", "()Landroid/content/Intent;", &[])?
            .l()?;
        media::route(&mut e, &intent);
        let key = e.new_string("preview")?;
        Ok(e.call_method(
            intent,
            "getBooleanExtra",
            "(Ljava/lang/String;Z)Z",
            &[O(&key), Z(0)],
        )?
        .z()?)
    })()
    .unwrap_or(false);
    clear(&mut e);
    let root = PathBuf::from(
        CStr::from_ptr((*a).internalDataPath)
            .to_string_lossy()
            .as_ref(),
    )
    .join("native");
    let (channel, rx) = mpsc::channel();
    let raw = libc::eventfd(0, libc::EFD_CLOEXEC | libc::EFD_NONBLOCK);
    let wake = (raw >= 0).then(|| Arc::new(OwnedFd::from_raw_fd(raw)));
    let tx = io::Sender {
        channel,
        wake: wake.clone(),
    };
    let fd = libc::timerfd_create(
        libc::CLOCK_MONOTONIC,
        libc::TFD_CLOEXEC | libc::TFD_NONBLOCK,
    );
    let name = media::model_name(&mut e)
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "Android".into());
    clear(&mut e);
    let s = Box::new(Native {
        output: live::PlaybackDevice::new(&name, ""),
        next_route: 0,
        app: App::new(root, preview),
        media: Default::default(),
        lamp: Default::default(),
        frost: Default::default(),
        layer: None,
        fold: None,
        expand_mini: false,
        guide: None,
        hold_play: false,
        panel: None,
        reveal: None,
        cover_motion: Default::default(),
        labels: Default::default(),
        picker: None,
        reverb: None,
        room_mix: Default::default(),
        activity,
        fd,
        interval: 0,
        wake,
        activity_at: Instant::now(),
        last_playback_draw: Instant::now(),
        profile_dirty: false,
        saved_profile_at: Instant::now(),
        lights: Default::default(),
        rx,
        surface: None,
        // Hardware Canvas cannot replay Pictures before Android 9.
        hardware: (*a).sdkVersion >= 28,
        queue: null_mut(),
        scale: 1.,
        active: true,
        dirty: true,
        parameter_drag: None,
        drag: None,
        pager: None,
        overlay_frame: false,
        hits: vec![],
        viewport: 0.,
        max_scroll: 0.,
        queue_index: None,
        fling: None,
        snap: None,
        layout: None,
        field_index: 0,
        edit: None,
        menu: vec![],
        icons: HashMap::new(),
        art: Default::default(),
        orbit: Default::default(),
        artwork: io::pool(vm.clone(), tx.clone(), 2),
        player: None,
        mix: Default::default(),
        retired: mix::release_queue(vm.clone()),
        animation_start: Instant::now(),
        eq: None,
        virtualizer: None,
        stage: Default::default(),
        events: 0,
        updated: Instant::now(),
        save_at: 0,
        auth: io::pool(vm.clone(), tx.clone(), 1),
        http: io::pool(vm.clone(), tx.clone(), 3),
        transfers: io::pool(vm.clone(), tx.clone(), 1),
        delayed: Vec::new(),
        audio: io::pool(vm.clone(), tx.clone(), 2),
        stream: io::pool(vm, tx, 1),
    });
    (*a).instance = Box::into_raw(s).cast();
    state(a).set_interval(16);
    let c = &mut *(*a).callbacks;
    c.onNativeWindowCreated = Some(window);
    c.onNativeWindowDestroyed = Some(lost);
    c.onNativeWindowRedrawNeeded = Some(redraw);
    c.onNativeWindowResized = Some(redraw);
    c.onInputQueueCreated = Some(attach);
    c.onInputQueueDestroyed = Some(detach);
    c.onResume = Some(resume);
    c.onPause = Some(pause);
    c.onDestroy = Some(destroy);
    ALooper_addFd(ALooper_forThread(), fd, -1, 1, Some(timer), a.cast());
    if raw >= 0 {
        // timerfd and eventfd both drain with a single 64-bit read.
        ALooper_addFd(ALooper_forThread(), raw, -1, 1, Some(timer), a.cast());
    }
}
