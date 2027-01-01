#![cfg_attr(not(target_os = "android"), allow(dead_code, unused_imports))]
use music::{
    api::{Job, Request, ORIGIN},
    browse,
    library::{self, Library},
    live,
    ui::{self, Action, Frame, Item, Page},
};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};
mod actions;
mod collections;
mod connection;
mod decode;
mod dock;
mod feed;
mod hls;
mod listening;
mod pager;
mod parameter_drag;
mod performance;
mod ranking;
mod replacement;
mod requests;
mod rooms;
mod services;
mod spatial;
mod streaming;
mod timeline;
mod transfer;
mod transition;
mod widgets;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pick {
    List,
    Audio,
    Avatar,
    Attachment,
}

#[cfg(target_os = "android")]
mod android;
mod reply;

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn uuid() -> String {
    use std::io::Read;
    let mut b = [0u8; 16];
    if fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut b))
        .is_err()
    {
        b = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
            .to_be_bytes();
    }
    b[6] = (b[6] & 15) | 64;
    b[8] = (b[8] & 63) | 128;
    let h = format!("{:032x}", u128::from_be_bytes(b));
    format!(
        "{}-{}-{}-{}-{}",
        &h[..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..]
    )
}
fn random() -> usize {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .subsec_nanos() as usize
}

#[derive(Default, Clone)]
struct Session {
    // Metadata only for the next playback request. Never persisted with login data.
    output: live::PlaybackDevice,
    source: String,
    device: String,
    token: String,
    cookie: String,
    csrf: String,
    account: String,
    email: String,
}
impl Session {
    fn load(dir: &std::path::Path) -> Self {
        let v: Value = fs::read(dir.join("session.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let field = |k: &str| v[k].as_str().unwrap_or("").to_string();
        let mut s = Self {
            output: Default::default(),
            source: String::new(),
            device: field("device"),
            account: field("account"),
            token: field("token"),
            cookie: field("cookie"),
            csrf: field("csrf"),
            email: field("email"),
        };
        s.ensure_android_id(dir);
        s
    }
    fn save(&self, dir: &std::path::Path) {
        let s = json!({"device":self.device,"token":self.token,"cookie":self.cookie,"csrf":self.csrf,"account":self.account,"email":self.email});
        let _ = library::atomic(&dir.join("session.json"), s.to_string().as_bytes());
    }
}

enum Effect {
    Http(Request),
    Pick(Pick),
    Widget(bool),
    Menu(Vec<(String, Action)>),
    Url(String),
    Export(Vec<music::identity::Card>),

    Play(u64),
    Pause,
    Resume,
    Seek(f64),
    Stop,
    Share(String),
    Alert(String),
    Sort,
    Options,
    Sound,
    LampPermission,
}
struct App {
    root: PathBuf,
    coach: usize,
    dir: PathBuf,
    db: Library,
    session: Session,
    page: Page,
    history: Vec<(Page, f64)>,
    services: Option<services::Sheet>,
    scroll: f64,
    library_tab: Option<(Page, f64, Vec<(Page, f64)>)>,
    query: String,
    ranking: ranking::Ranking,
    results: Vec<String>,
    artist: Vec<String>,
    fields: Vec<String>,
    challenge: Option<(String, bool)>,
    notice: String,
    busy: bool,
    online: bool,
    connection: connection::Connection,
    playing: bool,
    loading: bool,
    duration: f64,
    clock: timeline::Clock,
    listening: listening::SessionTime,
    wave_loading: bool,
    refill: music::wave::Refill,
    live: live::Replica,
    widgets: widgets::Sync,
    downloading: HashSet<String>,
    pending: Vec<Effect>,
    preview: bool,
    epoch: u64,
    sleep: u64,
    save: bool,
    position_dirty: bool,
    gen: u64,
    next_seed: usize,
    import: transfer::Import,
    autoplay: bool,
    clip: Option<music::personal::ActiveClip>,
    list_target: Option<String>,
    copy: Option<String>,
}
impl App {
    fn new(root: PathBuf, preview: bool) -> Self {
        let _ = fs::create_dir_all(&root);
        let session = if preview {
            Session {
                account: "preview".into(),
                ..Session::default()
            }
        } else {
            Session::load(&root)
        };
        Self::from_session(root, preview, session)
    }
    fn from_session(root: PathBuf, preview: bool, session: Session) -> Self {
        let dir = library::scoped(&root, ORIGIN, &session.account);
        let signed = !session.account.is_empty();
        let mut db = if signed && !preview {
            Library::load(&dir).unwrap_or_default()
        } else {
            Library::default()
        };
        if preview {
            use library::{Playlist, Track};
            db.catalog = db.merge(
                (0..24)
                    .map(|i| Track {
                        id: format!("{:032x}", i + 1),
                        title: [
                            "Северный свет",
                            "Далеко",
                            "Пульс",
                            "Невесомость",
                            "До утра",
                            "Облака",
                        ][i % 6]
                            .into(),
                        artist: format!("Nightwell · {}", i / 6 + 1),
                        duration: Some(213.),
                        ..Track::default()
                    })
                    .collect(),
            );
            db.likes = db.catalog[..12].to_vec();
            db.queue.start_from(&db.likes, 0, false, "Избранное");
            db.lists.push(Playlist {
                id: "1".into(),
                name: "В дороге".into(),
            });
            db.contents.insert("1".into(), db.likes.clone());
            db.refresh_home(true, now());
        }
        let mut s = Self {
            coach: if preview || root.join(ui::coach::MARKER).is_file() {
                ui::coach::STEPS
            } else {
                0
            },
            root,
            dir,
            db,
            session,
            page: if signed { Page::Home } else { Page::Account },
            history: vec![],
            services: None,
            scroll: 0.,
            library_tab: None,
            query: String::new(),
            ranking: Default::default(),
            results: vec![],
            artist: vec![],
            fields: vec![],
            challenge: None,
            notice: String::new(),
            busy: false,
            online: preview,
            connection: Default::default(),
            playing: false,
            loading: false,
            duration: 0.,
            clock: Default::default(),
            listening: Default::default(),
            wave_loading: false,
            refill: Default::default(),
            live: Default::default(),
            downloading: Default::default(),
            pending: vec![],
            preview,
            widgets: Default::default(),
            epoch: 0,
            sleep: 0,
            save: false,
            position_dirty: false,
            gen: 0,
            next_seed: random(),
            import: Default::default(),
            autoplay: true,
            clip: None,
            list_target: None,
            copy: None,
        };
        if !preview {
            if signed {
                s.db.session.home.awaiting_catalog = true;
                s.db.refresh_home(true, now());
            }
            s.check_connection()
        }
        s
    }
    fn signed(&self) -> bool {
        !self.session.account.is_empty()
    }
    fn send(&mut self, job: Job, body: Value) {
        if !self.preview {
            self.pending.push(Effect::Http(Request::new(job, body)))
        }
    }
    fn get(&mut self, job: Job) {
        self.send(job, Value::Null)
    }
    fn ids(&self) -> Vec<String> {
        use Page::*;
        let db = &self.db;
        let ids: &[String] = match &self.page {
            Library | Likes => &db.likes,
            Catalog => &db.catalog,
            History => &db.history,
            Downloads => &db.downloads,
            Queue => &db.queue.ids,
            Search if !music::search::blank(&self.query) => &self.results,
            Mix(m) => &m.ids,
            Artist(_) => &self.artist,
            List(id) => db.contents.get(id).map(Vec::as_slice).unwrap_or_default(),
            Selection(id) => db
                .daily
                .playlists
                .iter()
                .find(|p| &p.id == id)
                .map(|p| p.ids.as_slice())
                .unwrap_or_default(),
            Rule(id) => db
                .session
                .smart_tracks
                .get(id)
                .map(Vec::as_slice)
                .unwrap_or_default(),
            TransferList => &db.session.services.imported,
            _ => &[],
        };
        if self.page.collection() {
            browse::project(db, &self.page, ids, self.online, now())
        } else {
            ids.to_vec()
        }
    }
    fn model<'a>(&'a self, ids: &'a [String]) -> ui::Model<'a> {
        ui::Model {
            db: &self.db,
            page: &self.page,
            ids,
            offset: 0,
            query: &self.query,
            playing: self.playing,
            playback: &self.live,
            signed_in: self.signed(),
            email: &self.session.email,
            challenge: self.challenge.is_some(),
            busy: self.busy || (self.signed() && self.connection.checking),
            connected: self.online,
            notice: &self.notice,
            wave_loading: self.wave_loading,
            minutes: (self.sleep > 0).then(|| self.sleep.saturating_sub(now()).div_ceil(60)),
            downloading: &self.downloading,
        }
    }
    fn observed_duration(&self) -> f64 {
        let id = self.db.queue.current();
        let catalog = timeline::catalog(id.and_then(|id| self.db.tracks.get(id)));
        let expected = if self.duration > 0. && id.is_some_and(music::offline::local) {
            0.
        } else {
            catalog
        };
        timeline::duration(
            self.clock.length(self.duration, expected),
            expected,
            self.db.queue.position,
        )
    }
    fn reset_account(&mut self) {
        // Preserve the installation ID without loading the departing library again.
        if !self.preview {
            self.session.remember_binding(&self.root);
        }
        let guest = Session {
            device: self.session.device.clone(),
            ..Session::default()
        };
        guest.save(&self.root);
        let mut app = Self::from_session(self.root.clone(), false, guest);
        app.pending.clear();
        app.connection = Default::default();
        app.epoch = self.epoch + 1;
        app.pending.push(Effect::Stop);
        *self = app;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ui::{Action::*, Page};
    fn app() -> App {
        App::new(std::env::temp_dir(), true)
    }
    #[test]
    fn home_uses_cached_content_before_registration_and_updates_after_a_race() {
        let mut a = app();
        a.db = Library::default();
        a.db.session.home.awaiting_catalog = true;
        a.online = false;
        a.db.refresh_home(false, now());
        let initial = ui::scene(&a.model(&[]), 411., 914., 35., 32.);
        assert!(!initial
            .content
            .iter()
            .any(|(_, i)| matches!(i,Item::Text(t,..) if t.contains("Здесь появится"))));
        a.online = true;
        a.receive(
            Job::Tracks,
            200,
            json!({"tracks":(0..10).map(|i|json!({
            "id":format!("{:032x}",i+1),"artist":"Artist","title":format!("Song {i}")
        })).collect::<Vec<_>>()}),
        );
        let sections = |a: &App| {
            ui::scene(&a.model(&[]), 411., 914., 35., 32.)
                .content
                .into_iter()
                .filter(|(_, i)| matches!(i, Item::HomeShelf(_)))
                .count()
        };
        assert!(sections(&a) > 0);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        let mut completed = 0;
        while completed < 2 {
            completed += usize::from(a.db.poll_home());
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert!(sections(&a) > 0);
        a.receive(Job::Tracks, 200, json!({"error":"bad response"}));
        assert_eq!(a.db.catalog.len(), 10);
        a.online = false;
        a.db.session.home.awaiting_catalog = true;
        assert!(sections(&a) > 0);
    }
    #[test]
    fn preview_is_isolated_and_empty_query_never_lists_catalog() {
        let mut a = app();
        a.act(Go(Page::Search));
        assert!(a.ids().is_empty());
        a.fields = vec!["Пульс".into()];
        a.act(Find);
        assert!(!a.ids().is_empty());
        assert!(a.pending.is_empty());
        a.fields = vec!["  ".into()];
        a.act(Find);
        assert!(a.ids().is_empty());
    }
    #[test]
    fn library_scroll_survives_tab_change_but_not_restart() {
        let mut a = app();
        a.act(Go(Page::Library));
        a.act(Go(Page::Likes));
        a.scroll = 150.;
        a.act(Go(Page::Search));
        a.act(Go(Page::Library));
        assert_eq!(a.page, Page::Likes);
        assert_eq!(a.scroll, 150.);
        a.act(Back);
        assert_eq!(a.page, Page::Library);
        assert_eq!(app().page, Page::Home);
    }
    #[test]
    fn collection_playback_and_queue() {
        let mut a = app();
        a.act(Go(Page::Likes));
        a.act(Play(2));
        assert_eq!(a.db.queue.source_name(), "Избранное");
        let id = a.db.likes[2].clone();
        assert_eq!(a.db.queue.current(), Some(id.as_str()));
        a.act(Like(id.clone()));
        assert!(!a.db.likes.contains(&id));
        a.act(Next);
        assert_eq!(a.db.queue.index, 3);
        a.act(Prev);
        assert_eq!(a.db.queue.index, 2);
        a.act(SeekTo(33.));
        assert_eq!(a.db.queue.position, 33.);
    }
    #[test]
    fn layouts_at_phone_sizes() {
        let mut a = app();
        for p in [
            Page::Account,
            Page::Home,
            Page::Library,
            Page::Likes,
            Page::Full,
            Page::Menu,
            Page::Queue,
            Page::Search,
            Page::Playback,
            Page::Wave,
            Page::Identity,
            Page::Themes,
        ] {
            a.act(Go(p));
            let ids = a.ids();
            let scene = ui::scene(&a.model(&ids), 411., 914., 35., 32.);
            assert!(!scene.content.is_empty());
            assert!(scene.height >= scene.viewport[3]);
        }
    }

    #[test]
    fn clips_loop_only_while_active_and_marks_are_unique() {
        let mut a = app();
        let id = a.db.queue.current().unwrap().to_string();
        a.act(Go(Page::Moments(id.clone())));
        a.db.session.editor.start = 2.;
        a.db.session.editor.end = 5.;
        a.db.session.editor.looping = true;
        a.fields = vec!["Момент".into()];
        a.act(SaveClip);
        a.act(StartClip(0));
        assert_eq!(a.db.queue.position, 2.);
        assert!(!a.clip_boundary(4.99));
        assert!(a.clip_boundary(5.));
        assert!(a.playing);
        a.act(ClearClip);
        assert!(!a.clip_boundary(5.));
        a.db.queue.position = 19.75;
        a.act(Mark(id.clone()));
        a.act(Mark(id.clone()));
        assert_eq!(a.db.moments[&id], vec![19]);
    }
    #[test]
    fn save_queue_requires_confirmation() {
        let mut a = app();
        a.act(Go(Page::Queue));
        a.act(Go(Page::SaveQueue));
        assert!(a.db.session.browse.actions.transfer.is_none());
        a.fields = vec!["Подборка".into()];
        a.preview = false;
        a.act(ConfirmQueueSave);
        assert!(a.db.session.browse.actions.transfer.is_some());
    }
    #[test]
    fn room_join_seeks_and_ignores_outdated_room() {
        let mut a = app();
        a.page = Page::Together;
        let code = "abcdef0123456789abcdef01";
        let id = a.db.catalog[1].clone();
        a.receive(Job::Together(code.into(),"join"),200,json!({"room":{"code":code,"playing":false,"members":[{},{}],"position_ms":2500,"track":{"id":id,"title":"Test","artist":"Nightwell","duration":213.0}}}));
        assert_eq!(a.db.session.services.room, code);
        assert_eq!(a.db.session.services.members, 2);
        assert_eq!(a.db.queue.current(), Some(id.as_str()));
        assert_eq!(a.db.queue.position, 2.5);
        assert!(!a.playing);
        a.db.session.services.room_busy = true;
        a.receive(
            Job::Together("0123456789abcdef01234567".into(), "read"),
            404,
            json!({}),
        );
        assert_eq!(a.db.session.services.room, code);
        assert!(a.db.session.services.room_busy);
    }

    #[test]
    fn track_save_is_pinned_above_scrolling_controls() {
        let mut a = app();
        let id = a.db.queue.current().unwrap().to_string();
        a.act(Go(Page::Sound(id)));
        for enabled in [false, true] {
            if enabled {
                a.act(SoundEnabled);
            }
            for (w, h) in [(320., 568.), (411., 914.), (640., 360.)] {
                let ids = a.ids();
                let scene = ui::scene(&a.model(&ids), w, h, 35., 32.);
                let save = scene.fixed.iter().find(|(_, i)| matches!(i, Item::Tap(SaveSound, _))).unwrap().0;
                let close = scene.fixed.iter().find(|(_, i)| matches!(i, Item::Tap(Back, _))).unwrap().0;
                assert!(save[0] > 0. && save[2] >= 100. && save[3] >= 44.);
                assert!(save[0] + save[2] < close[0]);
                assert!(save[1] + save[3] <= scene.viewport[1]);
                assert_eq!(scene.content.iter().any(|(_, i)| matches!(i, Item::Tap(SaveSound, _))), enabled);
            }
        }
    }

    #[test]
    fn preview_restores_on_cancel_and_saved_effects_survive_reload() {
        use music::personal::Parameter::{Band, Volume};
        let mut a = app();
        let id = a.db.queue.current().unwrap().to_string();
        let original = a.track_volume();
        let changes = |a: &mut App| {
            a.act(Go(Page::Sound(id.clone())));
            a.act(SoundEnabled);
            a.pending.clear();
            a.act(SoundPreset(1));
            assert!(matches!(a.pending.as_slice(), [Effect::Sound]));
            a.pending.clear();
            a.adjust_parameter(Volume, 0.4, false);
            assert!(a.pending.is_empty());
            a.adjust_parameter(Volume, 0.5, true);
            assert_eq!(a.track_volume(), original / 2.);
            a.adjust_parameter(Band(1), 0.75, true);
            assert!(matches!(a.pending.as_slice(), [Effect::Sound]));
            let p = a.active_sound();
            assert_eq!((p.speed, p.pitch, p.bands[1]), (0.8, -2., 3.));
            assert!(!a.db.sound.contains_key(&id));
        };
        changes(&mut a);
        a.pending.clear();
        a.act(Back);
        assert!(matches!(a.pending.as_slice(), [Effect::Sound]));
        assert_eq!(a.track_volume(), original);
        assert!(!a.active_sound().enabled);
        changes(&mut a);
        a.act(SaveSound);
        assert!(a.save);
        let dir = std::env::temp_dir().join(format!("nightwell-profile-{}", random()));
        fs::create_dir(&dir).unwrap();
        a.db.save(&dir).unwrap();
        a.db = Library::load(&dir).unwrap();
        fs::remove_dir_all(&dir).unwrap();
        let p = a.active_sound();
        assert_eq!((p.enabled, p.speed, p.pitch, p.volume, p.bands[1]), (true, 0.8, -2., 0.5, 3.));
        a.act(Next);
        a.act(Go(Page::Sound(id.clone())));
        a.pending.clear();
        a.adjust_parameter(Volume, 0.1, true);
        a.act(SoundPreset(2));
        a.act(SaveSound);
        assert!(!a.pending.iter().any(|fx| matches!(fx, Effect::Sound)));
        assert_eq!(a.track_volume(), original);
        assert_eq!(a.db.sound[&id].volume, 0.1);
    }

    #[test]
    fn acoustic_preview_restores_on_back_and_saves_per_track() {
        let mut a = app();
        let id = a.db.queue.current().unwrap().to_string();
        a.act(Go(Page::Sound(id.clone())));
        a.act(SoundEnabled);
        a.act(SetRoom(Some(music::dsp::RoomKind::Acoustic)));
        a.act(Neutral);
        let ids = a.ids();
        let scene = ui::scene(&a.model(&ids), 1080. / 2.625, 2400. / 2.625, 35., 32.);
        assert!(scene.content.iter().any(|(_, item)| matches!(
            item,
            ui::Item::Parameter(music::personal::Parameter::Depth)
        )));
        assert_eq!(a.room_mix().depth, 45.);
        a.act(Back);
        assert_eq!(a.room_mix().depth, 0.);
        a.act(Go(Page::Sound(id.clone())));
        a.act(SoundEnabled);
        a.act(SetRoom(Some(music::dsp::RoomKind::Acoustic)));
        a.db.session
            .editor
            .change(music::personal::Parameter::Depth, 60.);
        assert_eq!(a.room_mix().depth, 60.);
        a.act(SaveSound);
        assert_eq!(a.room_mix().depth, 60.);
        a.act(Next);
        assert_eq!(a.room_mix().depth, 0.);
        a.act(Go(Page::Sound(id)));
        assert_eq!(a.room_mix().depth, 0.);
    }

    #[test]
    fn both_rooms_leave_headroom_without_losing_volume_after_preview_or_skip() {
        use music::dsp::RoomKind::{Acoustic, Concert};
        let mut a = app();
        let id = a.db.queue.current().unwrap().to_string();
        let original = a.track_volume();
        a.act(Go(Page::Sound(id.clone())));
        a.act(SoundEnabled);
        for kind in [Acoustic, Concert] {
            a.act(SetRoom(Some(kind)));
            let target = a.track_volume();
            assert!(target > 0. && target < 0.8 * original);
            a.act(SetRoom(Some(kind)));
            assert_eq!(a.track_volume(), target);
            a.act(SetRoom(None));
            assert_eq!(a.track_volume(), original);
        }
        a.act(SetRoom(Some(Concert)));
        let preview = a.track_volume();
        a.act(SaveSound);
        assert_eq!(a.track_volume(), preview);
        a.act(Next);
        assert_eq!(a.track_volume(), original);
    }

    #[test]
    fn concert_preview_and_track_switch() {
        use music::dsp::RoomKind::{Acoustic, Concert};
        let mut a = app();
        let id = a.db.queue.current().unwrap().to_string();
        a.act(Go(Page::Sound(id.clone())));
        a.act(SoundEnabled);
        a.act(SetRoom(Some(Concert)));
        assert_eq!(a.room_mix().kind, Concert);
        a.db.session.editor.change(music::personal::Parameter::Depth, 45.);
        a.act(SaveSound);
        assert_eq!(a.room_mix().depth, 45.);
        a.act(Go(Page::Sound(id.clone())));
        a.act(SetRoom(Some(Acoustic)));
        assert_eq!(a.room_mix().kind, Acoustic);
        a.act(Back);
        assert_eq!(a.room_mix().kind, Concert);
        a.act(Next);
        assert_eq!(a.room_mix().depth, 0.);
        a.act(Go(Page::Sound(id)));
        a.act(SetRoom(Some(Concert)));
        assert_eq!(a.room_mix().depth, 0.);
    }

    #[test]
    fn spatial_switch_is_in_playback_and_not_the_equalizer() {
        let mut a = app();
        for (page, count) in [(Page::Playback, 1), (Page::Equalizer, 0)] {
            a.act(Go(page));
            let ids = a.ids();
            let scene = ui::scene(&a.model(&ids), 360., 800., 28., 24.);
            let switches = scene.content.iter().filter(|(_, item)| {
                matches!(item, Item::Tap(Preference(ui::Setting::SpatialAudio), _))
            }).count();
            assert_eq!(switches, count);
        }
    }

    #[test]
    fn lamp_picker_opens_only_for_enabled_tracks_and_remembers_the_mode() {
        use music::beat::Mode;
        let mut a = app();
        let id = a.db.queue.current().unwrap().to_string();
        a.act(Go(Page::Sound(id.clone())));
        a.act(SoundEnabled);
        let menu = |a: &App| {
            let ids = a.ids();
            let scene = ui::scene(&a.model(&ids), 320., 568., 24., 0.);
            let mut rows = (0, 0);
            for (_, item) in scene.content {
                match item {
                    Item::Tap(FlashMenu, _) => rows.0 += 1,
                    Item::Tap(SetFlashMode(_), _) => rows.1 += 1,
                    _ => {}
                }
            }
            rows
        };
        a.act(FlashMenu);
        assert_eq!(menu(&a), (0, 0));
        a.act(BeatFlash);
        assert_eq!(menu(&a), (1, 0));
        a.act(FlashMenu);
        assert_eq!(menu(&a), (1, 2));
        a.act(SetFlashMode(Mode::Active));
        assert_eq!(menu(&a), (1, 0));
        a.act(SaveSound);
        assert_eq!(a.db.sound[&id].flash_mode, Mode::Active);
        a.act(Go(Page::Sound(id.clone())));
        assert_eq!(a.db.session.editor.profile.flash_mode, Mode::Active);
        a.act(BeatFlash);
        assert_eq!(menu(&a), (0, 0));
        a.act(ResetSound);
        assert!(!a.db.sound.contains_key(&id));
    }

    #[test]
    fn lamp_is_opt_in_for_one_track_and_resets() {
        let mut a = app();
        let id = a.db.queue.current().unwrap().to_string();
        a.act(Go(Page::Sound(id.clone())));
        if !a.db.session.editor.profile.enabled { a.act(SoundEnabled); }
        assert!(!a.db.session.editor.profile.beat_flash);
        a.pending.clear();
        a.act(BeatFlash);
        assert!(a.pending.iter().any(|e| matches!(e, Effect::LampPermission)));
        a.act(SaveSound);
        assert!(a.db.sound[&id].beat_flash);
        assert!(!a.db.sound.iter().any(|(other,p)| other != &id && p.beat_flash));
        a.act(Go(Page::Sound(id.clone())));
        a.act(ResetSound);
        assert!(!a.db.sound.contains_key(&id));
    }

    #[test]
    fn spatial_audio_is_global_persistent_and_independent_of_track_effects() {
        let mut a = app();
        let room = a.room_mix();
        let level = a.track_volume();
        assert!(!a.db.settings.spatial_audio);
        for on in [true, false] {
            a.save = false;
            a.pending.clear();
            a.act(Preference(ui::Setting::SpatialAudio));
            let json = serde_json::to_string(&a.db.settings).unwrap();
            let saved: music::collections::Preferences = serde_json::from_str(&json).unwrap();
            assert_eq!(saved.spatial_audio, on);
            assert!(a.save && a.pending.iter().any(|e| matches!(e, Effect::Sound)));
            assert_eq!(a.room_mix(), room);
            assert_eq!(a.track_volume() < level, on);
        }
    }

    #[test]
    fn lyric_glow_switch_does_not_change_word_timing() {
        let mut a = app();
        a.db.settings.static_text = true;
        assert!(a.db.settings.lyric_glow);
        for enabled in [false, true] {
            a.save = false;
            a.act(Preference(ui::Setting::LyricGlow));
            assert_eq!(a.db.settings.lyric_glow, enabled);
            assert!(a.db.settings.static_text && a.save);
        }
    }

    #[test]
    fn home_filters_enter_above_the_player_and_snap_to_the_feed() {
        let mut a = app();
        a.act(Go(Page::Home));
        for (w, h) in [(320., 568.), (411., 914.), (820., 1180.), (844., 390.)] {
            let ids = a.ids();
            let scene = ui::scene(&a.model(&ids), w, h, 35., 32.);
            let dock = dock::Dock::from_nodes(&scene.fixed).unwrap();
            let mini = ui::coach::dock_frame(w, h, 32.);
            assert_eq!(dock.middle, mini[1] + mini[3] * 0.5);
            assert_eq!(dock.fade, mini[3] * 0.5);
            let clip = dock.content_viewport(scene.viewport, true, h);
            let (filter, _) = scene
                .content
                .iter()
                .find(|(_, item)| matches!(item, Item::HomeFilters(_)))
                .unwrap();
            assert_eq!(clip[1] + clip[3], dock.middle - dock.fade);
            assert!(filter[1] >= clip[3]);
            assert_eq!(filter[1] - scene.viewport[3], 0.);
            assert!(filter[3] <= clip[3]);
            assert!(scene.height - scene.viewport[3] >= filter[1]);
            assert_eq!(
                dock.content_viewport(scene.viewport, false, h)[3],
                h - clip[1]
            );
        }
    }

    #[test]
    fn blur_starts_at_capsule_middle_across_tabs() {
        let mut a = app();
        for page in [
            Page::Home,
            Page::Library,
            Page::Search,
            Page::Likes,
            Page::Lists,
            Page::Artist("Nightwell".into()),
        ] {
            a.act(Go(page));
            for (w, h) in [(320., 568.), (411., 914.), (820., 1180.)] {
                let ids = a.ids();
                let scene = ui::scene(&a.model(&ids), w, h, 35., 32.);
                let dock = dock::Dock::from_nodes(&scene.fixed).unwrap();
                let (panel, _) = scene
                    .fixed
                    .iter()
                    .find(|(_, item)| matches!(item, Item::MiniPlayerOutline))
                    .unwrap();
                assert_eq!(dock.middle, panel[1] + panel[3] / 2.);
                assert_eq!(dock.middle + dock.fade, panel[1] + panel[3]);
            }
        }
        a.act(Go(Page::Full));
        assert!(
            dock::Dock::from_nodes(&ui::scene(&a.model(&[]), 411., 914., 35., 32.).fixed).is_none()
        );
    }
    #[test]
    fn upward_swipe_uses_all_saved_actions() {
        use ui::SwipeUp::*;
        let mut a = app();
        let id = a.db.queue.current().unwrap().to_string();
        for (setting, _, _) in ui::SwipeUp::OPTIONS {
            a.act(SetSwipe(setting));
            let action = a.swipe_action();
            match setting {
                ShareTrack => assert!(matches!(action,Some(Share(s)) if s == id)),
                ShowQueue => assert!(matches!(action, Some(Go(Page::Queue)))),
                Text => assert!(matches!(action, Some(ToggleLyrics))),
                Favorite => assert!(matches!(action,Some(Like(s)) if s == id)),
                Audio => assert!(matches!(action,Some(Go(Page::Sound(s))) if s == id)),
                SleepTimer => assert!(matches!(action, Some(Go(Page::Timer)))),
                Disabled => assert!(action.is_none()),
            }
        }
        a.db.queue.ids.clear();
        a.act(SetSwipe(ShowQueue));
        assert!(a.swipe_action().is_none());
    }
    #[test]
    fn prepared_track_keeps_history_and_does_not_restart_the_decoder() {
        let mut a = app();
        a.preview = false;
        a.online = false;
        a.db.queue.advance(true, 0);
        a.begin_track(true, true);
        assert_eq!(a.db.history[0], a.db.queue.current().unwrap());
        assert!(!a.loading && a.pending.is_empty());
    }
    #[test]
    fn transport_only_changes_the_checkpoint() {
        let mut a = app();
        a.act(Toggle);
        a.act(SeekTo(35.));
        a.act(Toggle);
        assert!(a.position_dirty && !a.save);
        a.act(Next);
        assert!(a.save);
    }
    #[test]
    fn source_caption_follows_play_and_pause() {
        let mut a = app();
        assert_eq!(a.model(&[]).playing_caption(), None);
        a.act(Toggle);
        assert_eq!(
            a.model(&[]).playing_caption().as_deref(),
            Some("Играет Избранное")
        );
        a.act(Toggle);
        assert_eq!(a.model(&[]).playing_caption(), None);
    }
}
