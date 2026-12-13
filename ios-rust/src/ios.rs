//! UIKit owns the event loop. Only the main thread touches App or view pointers.
//! NSURLSession completion handlers send owned Rust data back through a channel.
mod artwork;
mod files;
mod live;
mod together;
mod transfer;
mod network;
mod player;
mod profile;
mod render;
mod replacement;
mod view;
use crate::{api::*, library::*, playback::Recovery, search::Query};
use network::Reply;
use objc2::{
    class, msg_send,
    rc::Retained,
    runtime::{AnyObject, Bool, ClassBuilder, Sel},
    sel,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use serde_json::{json, Value};
use std::time::{Duration, Instant};
use std::{
    cell::RefCell,
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    ptr::null_mut,
    sync::mpsc::{channel, Receiver, Sender},
    time::{SystemTime, UNIX_EPOCH},
};
type Obj = *mut AnyObject;
type Owned = Retained<AnyObject>;
fn ns(value: &str) -> Retained<NSString> {
    NSString::from_str(value)
}
unsafe fn string(value: Obj) -> String {
    (value as *const NSString)
        .as_ref()
        .map(ToString::to_string)
        .unwrap_or_default()
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
unsafe fn uuid() -> String {
    let u: Obj = msg_send![class!(NSUUID), UUID];
    string(msg_send![u, UUIDString])
}
use crate::ui::Page;
struct App {
    delegate: Obj,
    window: Owned,
    root: Owned,
    scroll: Option<Owned>,
    overlay_backdrop: Option<Owned>,
    visible: Option<(Page, usize, Obj)>,
    positions: std::collections::HashMap<(Page, usize), f64>,
    sleep_until: Option<Instant>,
    buttons: Vec<view::Action>,
    inputs: Vec<Obj>,
    controls: render::Controls,
    art: artwork::Artwork,
    edge: render::Edge,
    files: files::Files,
    stack: Vec<(Page, usize)>,
    artist_tracks: Vec<String>,
    wave_loading: bool,
    autoplay_wave: bool,
    page: Page,
    offset: usize,
    notice: String,
    query: String,
    lyric_query: String,
    generation: u64,
    plan: crate::search::Plan,
    fast: Vec<String>,
    results: Vec<String>,
    wave: Vec<String>,
    tx: Sender<Reply>,
    rx: Receiver<Reply>,
    epoch: u64,
    session: Owned,
    public_session: Owned,
    device: String,
    live_stream: Option<Owned>,
    account: String,
    email: String,
    csrf: String,
    token: String,
    challenge: Option<(String, bool)>,
    connected: bool,
    busy: bool,
    db: Library,
    dir: PathBuf,
    delayed: Vec<(Instant, Request, u8)>,
    downloading: HashSet<String>,
    commands: Receiver<player::Command>,
    player: player::Player,
    last_size: (i32, i32),
    last_save: u64,
    dirty: bool,
    pending_draw: bool,
}
thread_local! {static APP:RefCell<Option<App>>=const{RefCell::new(None)};}
#[link(name = "UIKit", kind = "framework")]
extern "C" {
    fn UIApplicationMain(
        argc: i32,
        argv: *mut *mut i8,
        principal: Obj,
        delegate: *const NSString,
    ) -> i32;
}
#[no_mangle]
pub unsafe extern "C" fn main(argc: i32, argv: *mut *mut i8) -> i32 {
    let mut builder = ClassBuilder::new(c"NWRustDelegate", class!(UIResponder)).unwrap();
    builder.add_method(
        sel!(application:didFinishLaunchingWithOptions:),
        launch as extern "C" fn(&'static AnyObject, Sel, Obj, Obj) -> Bool,
    );
    builder.add_method(
        sel!(tap:),
        tap as extern "C" fn(&'static AnyObject, Sel, Obj),
    );
    builder.add_method(
        sel!(tick:),
        tick as extern "C" fn(&'static AnyObject, Sel, Obj),
    );
    builder.add_method(
        sel!(applicationDidEnterBackground:),
        background as extern "C" fn(&'static AnyObject, Sel, Obj),
    );
    builder.add_method(
        sel!(window),
        window as extern "C" fn(&'static AnyObject, Sel) -> Obj,
    );
    for proto in [c"UIApplicationDelegate", c"NSURLSessionTaskDelegate", c"NSURLSessionDataDelegate"] {
        if let Some(proto) = objc2::runtime::AnyProtocol::get(proto) {
            builder.add_protocol(proto);
        }
    }
    builder.add_method(
        sel!(URLSession:task:willPerformHTTPRedirection:newRequest:completionHandler:),
        network::redirect as extern "C" fn(&'static AnyObject, Sel, Obj, Obj, Obj, Obj, Obj),
    );
    builder.add_method(
        sel!(URLSession:dataTask:didReceiveResponse:completionHandler:),
        network::live_response as extern "C" fn(&'static AnyObject, Sel, Obj, Obj, Obj, Obj),
    );
    builder.add_method(
        sel!(URLSession:dataTask:didReceiveData:),
        network::live_data as extern "C" fn(&'static AnyObject, Sel, Obj, Obj, Obj),
    );
    builder.add_method(
        sel!(URLSession:task:didCompleteWithError:),
        network::live_complete as extern "C" fn(&'static AnyObject, Sel, Obj, Obj, Obj),
    );
    builder.add_method(
        sel!(parameter:),
        render::parameter as extern "C" fn(&'static AnyObject, Sel, Obj),
    );
    builder.add_method(
        sel!(seekSlider:),
        render::slider as extern "C" fn(&'static AnyObject, Sel, Obj),
    );
    builder.add_method(
        sel!(swipe:),
        render::swipe as extern "C" fn(&'static AnyObject, Sel, Obj),
    );
    builder.add_method(
        sel!(scrollViewDidScroll:),
        render::scrolled as extern "C" fn(&'static AnyObject, Sel, Obj),
    );
    builder.add_method(
        sel!(scrollViewDidEndDragging:willDecelerate:),
        render::released as extern "C" fn(&'static AnyObject, Sel, Obj, Bool),
    );
    builder.add_method(
        sel!(scrollViewDidEndDecelerating:),
        render::settled as extern "C" fn(&'static AnyObject, Sel, Obj),
    );
    builder.add_method(
        sel!(pageTap:),
        render::page_tap as extern "C" fn(&'static AnyObject, Sel, Obj),
    );
    builder.add_method(
        sel!(syncWords:),
        render::sync_words as extern "C" fn(&'static AnyObject, Sel, Obj),
    );
    builder.add_method(
        sel!(hold:),
        render::hold as extern "C" fn(&'static AnyObject, Sel, Obj),
    );
    builder.add_method(
        sel!(gestureRecognizer:shouldReceiveTouch:),
        render::receive_touch as extern "C" fn(&'static AnyObject, Sel, Obj, Obj) -> Bool,
    );
    builder.add_method(
        sel!(tapTimeline:),
        render::timeline as extern "C" fn(&'static AnyObject, Sel, Obj),
    );
    builder.add_method(
        sel!(endSeek:),
        render::end_seek as extern "C" fn(&'static AnyObject, Sel, Obj),
    );
    builder.add_method(
        sel!(imagePickerControllerDidCancel:),
        profile::cancel as extern "C" fn(&'static AnyObject, Sel, Obj),
    );
    builder.add_method(
        sel!(imagePickerController:didFinishPickingMediaWithInfo:),
        profile::picked as extern "C" fn(&'static AnyObject, Sel, Obj, Obj),
    );
    builder.add_method(
        sel!(documentPicker:didPickDocumentsAtURLs:),
        files::picked as extern "C" fn(&'static AnyObject, Sel, Obj, Obj),
    );
    builder.add_method(
        sel!(documentPickerWasCancelled:),
        files::cancelled as extern "C" fn(&'static AnyObject, Sel, Obj),
    );
    builder.register();
    UIApplicationMain(argc, argv, null_mut(), &*ns("NWRustDelegate"))
}
extern "C" fn window(_: &AnyObject, _: Sel) -> Obj {
    APP.with(|s| {
        s.try_borrow()
            .ok()
            .and_then(|s| s.as_ref().map(|a| Retained::as_ptr(&a.window) as Obj))
            .unwrap_or(null_mut())
    })
}
extern "C" fn background(_: &AnyObject, _: Sel, _: Obj) {
    with_app(|a| {unsafe{a.capture_transfer();}a.persist_transfer();a.save();})
}
fn with_app(f: impl FnOnce(&mut App)) {
    APP.with(|s| {
        if let Ok(mut state) = s.try_borrow_mut() {
            if let Some(a) = state.as_mut() {
                f(a)
            }
        }
    })
}
extern "C" fn tap(_: &AnyObject, _: Sel, sender: Obj) {
    unsafe {
        let i: isize = msg_send![sender, tag];
        with_app(|a| {
            if let Some(action) = a.buttons.get(i as usize).cloned() {
                a.act(action.clone());
                a.draw();
                if matches!(
                    action,
                    view::Action::LocalSearch | view::Action::Go(Page::Editor(_, false))
                ) {
                    if let Some(&v) = a.inputs.first() {
                        let _: bool = msg_send![v, becomeFirstResponder];
                    }
                }
                a.pulse(&action)
            }
        })
    }
}
extern "C" fn tick(_: &AnyObject, _: Sel, _: Obj) {
    unsafe {
        with_app(|a| {
            let mut redraw = a.run_commands();
            redraw |= a.poll_files();
            redraw |= a.poll_replacements();
            redraw |= a.poll_transfer();
            redraw |= a.tick_transfer();
            if matches!(
                a.db.session.identity.remote,
                crate::identity::Remote::Ready(_)
            ) && a
                .db
                .session
                .browse
                .premium_until
                .max(a.db.session.browse.family_until)
                <= now()
            {
                a.db.session.identity.remote = crate::identity::Remote::Locked;
                redraw |= a.page == Page::Identity;
            }
            let time = Instant::now();
            for (due, request, attempt) in std::mem::take(&mut a.delayed) {
                if matches!(&request.job,Job::Effects(_,key) if a.player.pending.as_ref()!=Some(key))
                {
                    continue;
                }
                if due <= time {
                    network::send(a, request, attempt)
                } else {
                    a.delayed.push((due, request, attempt))
                }
            }
            while let Ok(reply) = a.rx.try_recv() {
                if reply.epoch == a.epoch {
                    redraw |= a.receive(reply);
                }
            }
            if a.sleep_until.is_some_and(|t| t <= time) {
                a.sleep_until = None;
                a.player.interrupted = false;
                if a.player.playing {
                    a.toggle()
                }
                redraw = true;
            }
            // Recover if UIKit finished paging during an interrupted animation.
            if !a.moving() {
                redraw |= a.commit_page()
            }
            redraw |= a.update_player();
            a.tick_together();
            a.tick_live();
            let bounds: NSRect = msg_send![&*a.root, bounds];
            let editing = a.inputs.iter().any(|field| {
                let focus: bool = msg_send![*field, isFirstResponder];
                focus
            });
            if !a.moving() && a.visible.is_some() {
                redraw |= a.refresh_results(editing, redraw);
            }
            a.pending_draw |= redraw;
            if (a.pending_draw && !a.moving() && (!editing || a.visible.is_none()))
                || a.last_size != (bounds.size.width as i32, bounds.size.height as i32)
            {
                a.draw()
            }
            a.sleep_clock();
            a.load_art();
            a.update_edge_glow();
            if now() > a.last_save + 4 {
                a.now_playing();
                if a.dirty {
                    a.save()
                } else {
                    a.last_save = now();
                    if a.player.playing {
                        let _ = a.db.checkpoint(&a.dir);
                    }
                }
            }
        })
    }
}
unsafe fn session(delegate: Obj) -> Owned {
    let config: Obj = msg_send![
        class!(NSURLSessionConfiguration),
        defaultSessionConfiguration
    ];
    msg_send![class!(NSURLSession),sessionWithConfiguration:config,delegate:delegate,delegateQueue:null_mut::<AnyObject>()]
}
extern "C" fn launch(delegate: &AnyObject, _: Sel, _: Obj, _: Obj) -> Bool {
    unsafe {
        let delegate = delegate as *const _ as Obj;
        let screen: Obj = msg_send![class!(UIScreen), mainScreen];
        let bounds: NSRect = msg_send![screen, bounds];
        let win: Obj = msg_send![class!(UIWindow), alloc];
        let window: Owned = Retained::from_raw(msg_send![win,initWithFrame:bounds]).unwrap();
        let vc: Owned = msg_send![class!(UIViewController), new];
        let root: Owned = msg_send![&*vc, view];
        let _: () = msg_send![&*window,setRootViewController:&*vc];
        let _: () = msg_send![&*window,setOverrideUserInterfaceStyle:2isize];
        let (tx, rx) = channel();
        let mut device = network::secret("install");
        if device.is_empty() {
            device = format!("ios_{}", uuid().replace('-', ""));
            network::store("install", &device);
        }
        let mut a = App {
            delegate,
            window,
            root,
            scroll: None,
            overlay_backdrop: None,
            visible: None,
            positions: Default::default(),
            sleep_until: None,
            buttons: vec![],
            inputs: vec![],
            controls: Default::default(),
            art: Default::default(),
            edge: Default::default(),
            files: Default::default(),
            stack: vec![],
            artist_tracks: vec![],
            wave_loading: false,
            autoplay_wave: false,
            page: Page::Account,
            offset: 0,
            notice: "Подключение…".into(),
            query: String::new(),
            lyric_query: String::new(),
            generation: 0,
            plan: Default::default(),
            fast: vec![],
            results: vec![],
            wave: vec![],
            tx,
            rx,
            epoch: 0,
            session: session(delegate),
            public_session: {
                let config: Obj = msg_send![
                    class!(NSURLSessionConfiguration),
                    ephemeralSessionConfiguration
                ];
                let _: () = msg_send![config,setHTTPCookieStorage:null_mut::<AnyObject>()];
                let _: () = msg_send![config,setURLCredentialStorage:null_mut::<AnyObject>()];
                msg_send![class!(NSURLSession),sessionWithConfiguration:config,delegate:delegate,delegateQueue:null_mut::<AnyObject>()]
            },
            device,
            live_stream: None,
            account: String::new(),
            email: String::new(),
            csrf: String::new(),
            token: String::new(),
            challenge: None,
            connected: false,
            busy: true,
            db: Library::default(),
            dir: PathBuf::new(),
            delayed: vec![],
            downloading: HashSet::new(),
            commands: player::controls(),
            player: Default::default(),
            last_size: (0, 0),
            last_save: 0,
            dirty: false,
            pending_draw: false,
        };
        let last = network::secret("last");
        if !last.is_empty() {
            a.open(&last)
        }
        let _: () = msg_send![&*a.window, makeKeyAndVisible];
        a.draw();
        a.get(Job::Me);
        APP.with(|s| *s.borrow_mut() = Some(a));
        let _: Obj = msg_send![class!(NSTimer),scheduledTimerWithTimeInterval:0.35f64,target:delegate,selector:sel!(tick:),userInfo:null_mut::<AnyObject>(),repeats:true];
        Bool::YES
    }
}
impl App {
    fn save(&mut self) {
        if self.account.is_empty() {
            self.dirty = false;
            self.last_save = now();
            return;
        }
        self.last_save = now();
        self.dirty = self.db.save(&self.dir).is_err();
        if self.dirty {
            self.notice = "Ошибка сохранения медиатеки".into()
        }
    }
    unsafe fn clear(&mut self) {
        self.capture_transfer();
        self.transfer_cancel();
        self.persist_transfer();
        self.stop_audio();
        if let Some(task) = self.live_stream.take() { let _: () = msg_send![&*task, cancel]; }
        self.positions.clear();
        self.stack.clear();
        self.artist_tracks.clear();
        self.wave_loading = false;
        self.autoplay_wave = false;
        self.art = Default::default();
        self.edge = Default::default();
        if let Some(base)=self.overlay_backdrop.take(){let _:()=msg_send![&*base,removeFromSuperview];}
        self.files = Default::default();
        self.visible = None;
        self.sleep_until = None;
        self.save();
        self.epoch += 1;
        let _: () = msg_send![&*self.session, invalidateAndCancel];
        self.session = session(self.delegate);
        self.delayed.clear();
        self.account.clear();
        self.email.clear();
        self.token.clear();
        self.connected = false;
        self.db = Library::default();
        self.dirty = false;
        self.results.clear();
        self.query.clear();
        self.lyric_query.clear();
        self.fast.clear();
        self.plan = Default::default();
        self.wave.clear();
        self.downloading.clear();
        self.page = Page::Account;
        self.offset = 0;
        self.challenge = None;
        network::store("last", "");
    }
    unsafe fn open(&mut self, id: &str) {
        if self.account == id {
            return;
        }
        self.clear();
        self.account = id.into();
        self.token = network::secret(&format!("device:{id}"));
        network::store("last", id);
        let home = std::env::var_os("HOME").expect("iOS sandbox");
        self.dir = scoped(
            &PathBuf::from(home).join("Library/Application Support/Nightwell"),
            ORIGIN,
            id,
        );
        if fs::create_dir_all(&self.dir).is_err() {
            self.notice = "Нет доступа к локальной медиатеке".into()
        }
        self.db = Library::load(&self.dir).unwrap_or_default();
        self.db.session.transfer=crate::transfer::Session::restore(&self.dir);
        self.audit_audio();
        self.page = Page::Home;
    }
    unsafe fn get(&self, job: Job) {
        self.send(job, Value::Null)
    }
    unsafe fn send(&self, job: Job, body: Value) {
        network::send(self, Request::new(job, body), 0)
    }
    unsafe fn poll_provider(&mut self) {
        if let Some(step) = self.plan.next(now() as f64) {
            let request = Request::new(
                Job::Provider {
                    generation: self.generation,
                    priority: step.priority,
                    query: step.query,
                    provider: step.provider,
                },
                Value::Null,
            );
            self.delayed.push((
                Instant::now() + Duration::from_secs_f64(step.wait),
                request,
                0,
            ));
        }
    }
    fn search(&mut self, remote: &[String]) {
        let mut ids = self.db.catalog.clone();
        ids.extend(
            self.db
                .likes
                .iter()
                .chain(&self.db.downloads)
                .chain(
                    self.db
                        .lists
                        .iter()
                        .filter_map(|p| self.db.contents.get(&p.id))
                        .flatten(),
                )
                .chain(&self.fast)
                .chain(remote)
                .cloned(),
        );
        let owned = self
            .db
            .downloads
            .iter()
            .chain(&self.db.likes)
            .chain(
                self.db
                    .lists
                    .iter()
                    .filter_map(|p| self.db.contents.get(&p.id))
                    .flatten(),
            )
            .cloned()
            .collect();
        let providers = remote
            .iter()
            .enumerate()
            .map(|(i, id)| (id.clone(), i as i64))
            .collect();
        self.results = Query::new(&self.query).ordered(
            ids.iter().filter_map(|id| self.db.tracks.get(id)),
            &owned,
            &providers,
            140,
        );
    }
    unsafe fn receive_premium(&mut self, job: Job, status: isize, v: Value) -> bool {
        let success = (200..300).contains(&status) && v["ok"] != false && status != 202;
        let s = &mut self.db.session.premium;
        if !success {
            s.busy = false;
            s.checkout_preflight = false;
            if matches!(job, Job::PremiumStatus | Job::PremiumAccess) { s.failed = true; }
            if job == Job::PremiumRenewal { s.renewal = None; }
            self.notice = v["error"].as_str().unwrap_or("Не удалось выполнить запрос Premium").into();
            return self.page == Page::Premium;
        }
        match job {
            Job::PremiumStatus => {
                if let Ok(value) = serde_json::from_value::<crate::premium::Status>(v) {
                    s.status = Some(value);
                    self.get(Job::PremiumAccess);
                } else {
                    s.failed = true; s.busy = false; s.checkout_preflight = false;
                }
            }
            Job::PremiumAccess => {
                if let Ok(value) = serde_json::from_value::<crate::premium::Access>(v) {
                    s.access = Some(value);
                    s.busy = false;
                    s.failed = false;
                    let active = s.active(now());
                    let preflight = std::mem::take(&mut s.checkout_preflight);
                    if active {
                        s.payment_url = None;
                        s.consent = false;
                        if s.family(now()) { s.renewal = None; }
                        else { s.busy = true; self.get(Job::PremiumRenewal); }
                        self.get(Job::Premium);
                        self.get(Job::Access);
                    } else if preflight && self.page == Page::Premium && s.can_checkout(now()) {
                        s.busy = true;
                        self.send(Job::PremiumCheckout, json!({}));
                    } else { s.renewal = None; }
                } else {
                    s.failed = true; s.busy = false; s.checkout_preflight = false;
                }
            }
            Job::PremiumRenewal => {
                s.renewal = serde_json::from_value(v).ok();
                s.busy = false;
            }
            Job::PremiumCheckout => {
                s.busy = false;
                s.payment_url = v["confirmation_url"].as_str().and_then(crate::premium::payment_url);
                self.notice = if s.payment_url.is_some() { "Счёт создан. Открой страницу оплаты" } else { "Сервер вернул неверную ссылку оплаты" }.into();
            }
            Job::PremiumVerify => {
                s.busy = false;
                self.refresh_premium(false);
            }
            Job::PremiumCancel => {
                s.busy = false;
                self.notice = if v["auto_renewal"] == "disabled" { "Будущие списания отключены. Оплаченный период сохранён." } else { "Сервер не подтвердил отключение автопродления" }.into();
                self.refresh_premium(false);
            }
            _ => {}
        }
        self.page == Page::Premium
    }
    unsafe fn receive(&mut self, reply: Reply) -> bool {
        let Reply {
            effect,
            request,
            status,
            value: v,
            attempt,
            retry_after,
            ..
        } = reply;
        if matches!(request.job, Job::LiveEvent | Job::LiveEnd) {
            return self.receive_live(request.job, status, v);
        }
        if let Job::Search(query) = &request.job {
            if query != &self.query || status != 200 {
                return false;
            }
        }
        if let Job::Provider {
            generation,
            priority,
            ..
        } = &request.job
        {
            if *generation != self.generation {
                return false;
            }
            if status != 401 {
                if let Some(rows) = serde_json::from_value::<Vec<Track>>(v["tracks"].clone())
                    .ok()
                    .filter(|_| (200..300).contains(&status))
                {
                    let query = Query::new(&self.query);
                    let relevant = rows.iter().any(|t| query.score(&t.title, &t.artist) > 0);
                    let ids = self.db.merge(rows);
                    self.plan.received(
                        *priority,
                        ids,
                        relevant,
                        v["search_pending"] == true,
                        v["search_retry_after"].as_f64(),
                        now() as f64,
                    );
                    self.search(&self.plan.results());
                    self.dirty = true;
                } else {
                    self.plan.failed(*priority, now() as f64)
                }
                self.poll_provider();
                return self.page == Page::Search;
            }
        }
        if let Job::Lyrics(id) = &request.job {
            if matches!(
                v["status"].as_str(),
                Some("loading" | "pending" | "unavailable")
            ) {
                if attempt < 5
                    && (self.page == Page::Lyrics(id.clone())
                        || self.db.queue.current() == Some(id)
                        || self.db.downloads.contains(id))
                {
                    let wait = v["retry_after"].as_f64().unwrap_or(2.).clamp(1., 60.);
                    self.delayed.push((
                        Instant::now() + Duration::from_secs_f64(wait),
                        request,
                        attempt + 1,
                    ));
                }
                return false;
            }
        }
        if matches!(&request.job,Job::Effects(id,key) if self.player.pending.as_ref()!=Some(key) || self.db.queue.current()!=Some(id))
        {
            return false;
        }
        if let Job::Download(_) | Job::Effects(..) = &request.job {
            if attempt < 7 && matches!(status, 202 | 429 | 503) {
                let wait = Duration::from_secs_f64(delay(attempt + 1, retry_after, status == 202));
                self.delayed
                    .push((Instant::now() + wait, request, attempt + 1));
                return false;
            }
        }
        if let Job::Cover(id) = &request.job {
            self.finish_art(id, status == 200, &request.path);
            return false;
        }
        if matches!(&request.job,Job::TransferProvider(..))&&status!=401{return self.transfer_provider_reply(request.job,status,v);}
        if request.retry(status, attempt) {
            self.delayed.push((
                Instant::now() + Duration::from_millis(500),
                request,
                attempt + 1,
            ));
            return false;
        }
        if status != 401
            && matches!(
                &request.job,
                Job::CheckList(..) | Job::Alternatives(..) | Job::Replace(_)
            )
        {
            return self.replacement_reply(request.job, status, v);
        }
        if matches!(&request.job, Job::Effects(..)) && status != 401 {
            return self.effect_ready(effect);
        }
        if let Job::Portrait(name) = &request.job {
            let id = format!("portrait:{name}");
            if let Some(url) = v["image_url"].as_str().and_then(crate::ui::artist_portrait_url) {
                let mut req = Request::new(Job::Cover(id), Value::Null);
                req.path = url;
                network::send(self, req, 0)
            } else {
                self.finish_art(&id, false, "")
            }
            return false;
        }
        if request.job == Job::Quality {
            self.db.session.quality_available = v["options"]
                .as_array()
                .is_some_and(|options| options.iter().any(|o| o["id"] == "high"));
            return false;
        }
        let job = request.job;
        if matches!(&job,Job::TransferCatalog(..)|Job::TransferCommit(_)) && status!=401 {return self.receive_transfer(job,status,v);}
        if matches!(&job,Job::TogetherCreate|Job::TogetherJoin(_)|Job::TogetherRead(_)|Job::TogetherCommand(_)|Job::TogetherAdd(_)|Job::TogetherSettings(_)|Job::TogetherLeave(_)|Job::TogetherRhythm(..)|Job::TogetherBatchAdd(_)) && status!=401 {return self.receive_together(job,status,v);}
        if matches!(&job, Job::LiveRead(_) | Job::LiveQueue | Job::LiveWrite(_)) && status != 401 {
            return self.receive_live(job, status, v);
        }
        if matches!(&job, Job::PremiumStatus | Job::PremiumAccess | Job::PremiumRenewal | Job::PremiumCheckout | Job::PremiumVerify | Job::PremiumCancel) && status != 401 {
            return self.receive_premium(job, status, v);
        }
        if status != 401 && matches!(&job, Job::SupportList(true) | Job::SupportDetail(true, _) | Job::SupportReply(true, _) | Job::SupportStatus(_))
            && (!self.db.session.support.is_admin || !self.db.session.support.admin_mode) {
            return false;
        }
        if matches!(job, Job::Me | Job::Auth(_) | Job::Register | Job::Logout) {
            self.busy = false
        }
        if let Job::Download(id) = &job {
            self.downloading.remove(id);
            if status != 401 {
                self.pump_downloads()
            }
        }
        if matches!(job, Job::Wave(_)) {
            self.wave_loading = false;
        }
        if let Job::Metadata(id) = &job {
            self.art.metadata.remove(id);
            self.art.checked.insert(id.clone());
            if status == 200 && !self.db.tracks.contains_key(id) {
                if let Ok(rows) = serde_json::from_value::<Vec<Track>>(v["tracks"].clone()) {
                    if let Some(t) = rows.into_iter().find(|t| t.id == *id) {
                        self.db.tracks.insert(id.clone(), t);
                        self.dirty = true;
                        return true;
                    }
                }
            }
            return false;
        }
        if matches!(job, Job::Lyrics(_)) && !matches!(self.page, Page::Lyrics(_)) && status != 200 {
            return false;
        }
        if let Job::ShareCollection(fallback) = &job {
            if status != 401 {
                let hosted = if (200..300).contains(&status) && v["ok"] != false {
                    v["path"].as_str().and_then(crate::api::collection_link)
                } else { None };
                let value = hosted.as_deref().unwrap_or(fallback);
                if value.is_empty() {
                    self.notice = "Не получилось создать ссылку: список пуст".into();
                    return true;
                }
                self.share_item(&*ns(value) as *const _ as Obj);
                return false;
            }
        }
        if job == Job::Report {
            return false;
        }
        if job == Job::Logout {
            self.clear();
            self.csrf.clear();
            let cookies: Obj = msg_send![class!(NSHTTPCookieStorage), sharedHTTPCookieStorage];
            let url: Obj = msg_send![class!(NSURL),URLWithString:&*ns(ORIGIN)];
            let list: Obj = msg_send![cookies,cookiesForURL:url];
            if !list.is_null() {
                let n: usize = msg_send![list, count];
                for i in 0..n {
                    let cookie: Obj = msg_send![list,objectAtIndex:i];
                    let _: () = msg_send![cookies,deleteCookie:cookie];
                }
            }
            self.notice.clear();
            self.busy = true;
            self.get(Job::Me);
            return true;
        }
        match &job {
            Job::Artists(_) => self.db.session.syncing_artists = false,
            Job::SupportList(_) => self.db.session.support.loading = false,
            Job::SupportDetail(_, id) => {
                if self.db.session.support.opening.as_ref() == Some(id) {
                    self.db.session.support.opening = None;
                }
            }
            Job::SupportCreate | Job::SupportReply(..) | Job::SupportStatus(_) => self.db.session.support.writing = false,
            Job::SupportUpload(_) | Job::SupportDownload(..) => self.db.session.support.attachment_busy = false,
            Job::RemoveDevice(_) => self.db.session.device_removing = None,
            Job::Family => self.db.session.family_busy = false,
            Job::FamilyChange(_) if !(200..300).contains(&status) || v["ok"] == false || status == 202 => self.db.session.family_busy = false,
            Job::Create => {
                self.db.session.browse.editing.remove("");
            }
            Job::Rename(id) | Job::DeleteList(id) => {
                self.db.session.browse.editing.remove(id);
            }
            Job::Seeded(serial, _) if status != 401 => {
                let rows = if status == 200 {
                    serde_json::from_value(v["tracks"].clone()).unwrap_or_default()
                } else {
                    vec![]
                };
                return self.complete_mix(*serial, rows);
            }
            Job::Premium | Job::Access if status != 401 => {
                let family = job == Job::Access;
                let expiry = if status == 200 && v["premium"] == true {
                    v["expires_at"]
                        .as_f64()
                        .map(|t| t as u64)
                        .unwrap_or_else(|| if family { now() + 300 } else { 0 })
                } else {
                    0
                };
                if family {
                    self.db.session.browse.family_until = expiry
                } else {
                    self.db.session.browse.premium_until = expiry
                }
                let rights = &self.db.session.browse;
                let allowed = rights.premium_until.max(rights.family_until) > now();
                if self.db.session.identity.remote.checked(family, allowed) {
                    self.get(Job::Statistics)
                }
                return matches!(self.page, Page::Likes | Page::Identity);
            }
            Job::Statistics if status != 401 => {
                use crate::identity::Remote;
                let rights = &self.db.session.browse;
                self.db.session.identity.remote =
                    if rights.premium_until.max(rights.family_until) <= now() {
                        Remote::Locked
                    } else if status == 200 {
                        serde_json::from_value(v)
                            .map(Remote::Ready)
                            .unwrap_or(Remote::Failed)
                    } else if status == 403 {
                        Remote::Locked
                    } else {
                        Remote::Failed
                    };
                return self.page == Page::Identity;
            }
            Job::Daily => self.db.session.loading_daily = false,
            Job::SaveDaily(id, _) => {
                self.db.session.changing_daily.remove(id);
            }
            _ => {}
        }
        let legacy_registration = job == Job::Register && status == 404;
        if !legacy_registration
            && (!(200..300).contains(&status)
                || v["ok"] == false
                || status == 202
                || (job == Job::Register && v["ok"] != true))
        {
            if matches!(
                job,
                Job::CopySource(_) | Job::CopyCreate | Job::CopyAdd(..) | Job::CopyVerify(_)
            ) {
                if let Some(plan) = self
                    .db
                    .session
                    .browse
                    .copying
                    .take()
                    .filter(|p| !p.dest.is_empty() && status != 401)
                {
                    self.get(Job::Lists);
                    self.get(Job::Playlist(plan.dest));
                    self.notice = "Копирование прервано. Проверь новый плейлист".into();
                    return true;
                }
            }
            if status != 401
                && (matches!(job, Job::Artist(_) | Job::Avatar)
                    || matches!(job, Job::Artists(_))
                        && !matches!(self.page, Page::Artist(_) | Page::Artists)
                    || job == Job::Profile && self.page != Page::Account)
            {
                return false;
            }
            if let Job::Like(id, wanted) = &job {
                if (400..500).contains(&status) && self.db.pending.get(id) == Some(wanted) {
                    self.db.favorite(id.clone(), !*wanted);
                    self.db.pending.remove(id);
                    self.dirty = true;
                }
            }
            if status == 401 && !matches!(job, Job::Auth(_)) {
                self.clear();
                self.csrf.clear()
            }
            self.notice = v["error"]
                .as_str()
                .or(v["message"].as_str())
                .map(String::from)
                .unwrap_or_else(|| format!("Ошибка сервера ({status})"));
            return true;
        }
        if let Some(csrf) = v["csrf"]
            .as_str()
            .filter(|_| matches!(job, Job::Me | Job::Auth(_)))
        {
            self.csrf = csrf.into()
        }
        let tracks = || serde_json::from_value::<Vec<Track>>(v["tracks"].clone());
        let version = v["playlist_order_version"].as_u64().unwrap_or_default();
        match job {
            Job::Me | Job::Auth(_) => {
                self.notice.clear();
                if let Some(id) = v["challenge"]["id"].as_str() {
                    self.challenge = Some((id.into(), v["challenge"]["action"] == "register"));
                    self.notice = format!(
                        "Код отправлен на {}",
                        v["challenge"]["email_hint"].as_str().unwrap_or("почту")
                    );
                } else if let Some(id) = v["user"]["id"].as_str().filter(|s| !s.is_empty()) {
                    self.open(id);
                    self.db.session.support.is_admin = v["user"]["is_admin"] == true;
                    if !self.db.session.support.is_admin && self.db.session.support.admin_mode {
                        self.db.session.support = Default::default();
                        if matches!(self.page, Page::SupportTicket(_) | Page::SupportCompose) { self.page = Page::Support; }
                    }
                    self.challenge = None;
                    self.email = v["user"]["email"].as_str().unwrap_or("").into();
                    let mut body =
                        json!({"name":"Nightwell iOS","platform":"ios","device_id":self.device});
                    if !self.token.is_empty() {
                        body["device_token"] = json!(self.token)
                    }
                    self.busy = true;
                    self.connected = false;
                    self.send(Job::Register, body);
                } else if v.get("user") == Some(&Value::Null) {
                    self.clear()
                } else {
                    self.notice = "Не удалось проверить аккаунт".into()
                }
            }
            Job::Register => {
                if let Some(token) = v["device_token"].as_str() {
                    self.token = token.into();
                    if !network::store(&format!("device:{}", self.account), token) {
                        self.notice = "Keychain недоступен".into()
                    }
                }
                if v["device_token"].is_null() {
                    self.token.clear()
                }
                self.connected = true;
                self.sync_artists();
                for j in [
                    Job::Tracks,
                    Job::Likes,
                    Job::Lists,
                    Job::Profile,
                    Job::Quality,
                ] {
                    self.get(j)
                }
                for (id, &want) in self
                    .db
                    .pending
                    .iter()
                    .filter(|(id, _)| !crate::offline::local(id))
                {
                    self.get(Job::Like(id.clone(), want))
                }
            }
            Job::Artists(batch) => {
                if !self.db.artists.sync(&self.account, &batch, &v) {
                    return false;
                }
                if !self.db.artists.pending.is_empty() {
                    self.sync_artists()
                }
            }
            Job::Artist(name) => {
                if let Ok(rows) = tracks() {
                    let ids = self.db.merge(
                        rows.into_iter()
                            .filter(|t| {
                                crate::collections::performers(&t.artist).iter().any(|a| {
                                    crate::collections::key(a) == crate::collections::key(&name)
                                })
                            })
                            .collect(),
                    );
                    if self.page == Page::Artist(name) {
                        let mut seen: HashSet<_> = self.artist_tracks.iter().cloned().collect();
                        self.artist_tracks
                            .extend(ids.into_iter().filter(|id| seen.insert(id.clone())));
                    }
                }
            }
            Job::Daily => {
                if let Ok(reply) = serde_json::from_value(v) {
                    self.db.set_daily(reply)
                } else {
                    self.notice = "Не удалось прочитать подборки".into()
                }
            }
            Job::SaveDaily(id, saved) => {
                if let Some(p) = self.db.daily.playlists.iter_mut().find(|p| p.id == id) {
                    if saved.is_some() {
                        p.saved = false;
                        p.saved_playlist_id = None
                    } else if let Some(value) = v["id"].as_str().filter(|s| !s.is_empty()) {
                        p.saved = true;
                        p.saved_playlist_id = Some(value.into())
                    } else {
                        self.notice = "Обнови подборки, чтобы проверить сохранение".into()
                    }
                }
                self.get(Job::Lists)
            }
            Job::Smart => {
                if let Ok(rows) = serde_json::from_value(v["playlists"].clone()) {
                    self.db.session.smart = rows
                }
            }
            Job::SmartTracks(id) => {
                if let Ok(rows) = tracks() {
                    let ids = self.db.merge(rows);
                    self.db.session.smart_tracks.insert(id, ids);
                }
            }
            Job::CreateSmart => self.get(Job::Smart),
            Job::SupportList(_) => {
                if let Ok(rows) = serde_json::from_value::<crate::support::TicketList>(v) {
                    self.db.session.support.tickets = rows.tickets.into_iter().filter(|t| !t.id.is_empty()).collect();
                } else { self.notice = "Не удалось прочитать список обращений".into(); }
                return self.page == Page::Support;
            }
            Job::SupportDetail(_, id) => {
                if let Some(ticket) = crate::support::detail(v, &id) {
                    self.db.session.support.details.insert(id.clone(), ticket);
                } else { self.notice = "Не удалось прочитать обращение".into(); }
                return self.page == Page::SupportTicket(id);
            }
            Job::SupportCreate => {
                if let Some(id) = v["id"].as_str().filter(|id| !id.is_empty()) {
                    let id = id.to_owned();
                    let s = &mut self.db.session.support;
                    s.subject.clear();
                    s.body.clear();
                    s.category = 0;
                    s.choose_category = false;
                    s.loading = true;
                    self.get(Job::SupportList(false));
                    if self.page == Page::SupportCompose {
                        // Replace compose rather than putting it behind the new ticket.
                        self.page = Page::SupportTicket(id.clone());
                        self.offset = 0;
                        self.db.session.support.opening = Some(id.clone());
                        self.get(Job::SupportDetail(false, id));
                    }
                    self.notice = "Обращение отправлено".into();
                } else { self.notice = "Сервер не вернул номер обращения. Обнови список перед повтором".into(); }
            }
            Job::SupportReply(admin, id) => {
                self.db.session.support.replies.remove(&id);
                self.db.session.support.opening = Some(id.clone());
                self.db.session.support.loading = true;
                self.get(Job::SupportDetail(admin, id));
                self.get(Job::SupportList(admin));
                self.notice = "Сообщение отправлено".into();
            }
            Job::SupportStatus(id) => {
                self.db.session.support.opening = Some(id.clone());
                self.db.session.support.loading = true;
                self.get(Job::SupportDetail(true, id));
                self.get(Job::SupportList(true));
                self.notice = "Статус изменён".into();
            }
            Job::SupportUpload(id) => {
                self.db.session.support.opening = Some(id.clone());
                self.get(Job::SupportDetail(self.db.session.support.admin_mode, id));
                self.notice = "Файл прикреплён".into();
            }
            Job::SupportDownload(id, _, _) => {
                if self.page == Page::SupportTicket(id) {
                    if let Some(file) = effect { self.open_support_file(file); }
                    else { self.notice = "Не удалось открыть вложение".into(); }
                }
            }
            Job::Devices => {
                self.db.session.devices = v;
                if self.db.session.device_confirmation.as_ref().is_some_and(|id| !self.db.session.devices["devices"].as_array().is_some_and(|rows| rows.iter().any(|d| crate::api::removable_device(d) == Some(id.as_str())))) {
                    self.db.session.device_confirmation = None;
                }
            }
            Job::RemoveDevice(_) => {
                self.get(Job::Devices);
                self.get(Job::Family);
                self.notice = "Устройство отключено".into();
            }
            Job::Family => {
                self.db.session.family = v;
                if self.db.session.family_confirmation.as_ref().is_some_and(|a| !a.allowed(&self.db.session.family)) {
                    self.db.session.family_confirmation = None;
                }
            }
            Job::FamilyChange(action) => {
                use crate::api::FamilyAction as F;
                self.db.session.family_confirmation = None;
                if action == F::CreateInvite {
                    self.db.session.family_invite = v["invite_url"].as_str().and_then(crate::api::collection_link)
                        .filter(|url| crate::api::family_token(url).is_some());
                    self.notice = if self.db.session.family_invite.is_some() { "Приглашение создано" } else { "Сервер не вернул корректную ссылку" }.into();
                } else {
                    self.db.session.family_invite = None;
                    self.notice = match action {
                        F::Accept => "Ты присоединился к семье",
                        F::Revoke(_) => "Приглашение отозвано",
                        F::RemoveMember(_) => "Участник исключён",
                        F::Leave => "Ты вышел из семьи",
                        F::Dissolve => "Семья распущена",
                        _ => "Семейный доступ обновлён",
                    }.into();
                }
                self.get(Job::Family);
                self.get(Job::Access);
                self.get(Job::Premium);
                self.get(Job::Devices);
            }
            Job::Avatar => return self.page == Page::Account || self.page == Page::Home,
            Job::UploadAvatar => {
                self.notice = "Аватар обновлён".into();
                self.get(Job::Profile)
            }
            Job::Profile | Job::Nickname => {
                if v["user_id"] != self.account {
                    return false;
                }
                if let Some(name) = v["nickname"].as_str() {
                    self.db.nickname = name.to_owned()
                }
                if job == Job::Nickname {
                    self.notice = "Ник сохранён".into()
                }
                self.db.avatar = v["avatar_url"].as_str().and_then(|path| {
                    if path.starts_with('/') && !path.starts_with("//") {
                        Some(format!("{ORIGIN}{path}"))
                    } else if path.starts_with(&format!("{ORIGIN}/")) {
                        Some(path.to_string())
                    } else {
                        None
                    }
                });
                if let Some(path) = &self.db.avatar {
                    let mut request = Request::new(Job::Avatar, Value::Null);
                    request.path = path.clone();
                    network::send(self, request, 0);
                }
            }
            Job::Tracks => {
                if let Ok(rows) = tracks() {
                    self.db.catalog = self.db.merge(rows);
                    if self.page == Page::Search {
                        self.search(&self.plan.results())
                    }
                }
            }
            Job::Likes => {
                if let Ok(ids) = serde_json::from_value(v["ids"].clone()) {
                    self.db.sync_likes(ids)
                }
            }
            Job::Lists => {
                if let Ok(lists) = serde_json::from_value(v["playlists"].clone()) {
                    self.db.lists = lists;
                    self.db
                        .browse
                        .pins
                        .retain(|id| self.db.lists.iter().any(|p| p.id == *id))
                }
            }
            Job::LoadList(id) => {
                if let Some((_, task)) = self
                    .db
                    .session
                    .browse
                    .task
                    .as_ref()
                    .filter(|(list, _)| list == &id)
                    .cloned()
                {
                    self.db.session.browse.task = None;
                    if let Ok(rows) = tracks() {
                        self.db.playlist_snapshot(&id, rows, version);
                        self.run_list_action(id, task)
                    } else {
                        self.notice = "Не удалось прочитать плейлист".into()
                    }
                } else {
                    return false;
                }
            }
            Job::Playlist(id) => {
                if let Ok(rows) = tracks() {
                    self.db.playlist_snapshot(&id, rows, version);
                }
            }
            Job::Premium | Job::Access | Job::Statistics | Job::Seeded(..) | Job::PremiumStatus | Job::PremiumAccess | Job::PremiumRenewal | Job::PremiumCheckout | Job::PremiumVerify | Job::PremiumCancel | Job::LiveRead(_) | Job::LiveQueue | Job::LiveWrite(_) | Job::LiveEvent | Job::LiveEnd | Job::TogetherCreate | Job::TogetherJoin(_) | Job::TogetherRead(_) | Job::TogetherCommand(_) | Job::TogetherAdd(_) | Job::TogetherSettings(_) | Job::TogetherLeave(_) | Job::TogetherRhythm(..) | Job::TogetherBatchAdd(_) | Job::TransferCatalog(..) | Job::TransferCommit(_) | Job::TransferProvider(..) => unreachable!(),
            Job::CopySource(id) => {
                if let (Ok(rows), Some(p)) = (tracks(), self.db.lists.iter().find(|p| p.id == id)) {
                    let name = crate::browse::copy_name(&p.name, &self.db.lists);
                    let ids = self.db.playlist_snapshot(&id, rows, version);
                    if let Some(plan) = self
                        .db
                        .session
                        .browse
                        .copying
                        .as_mut()
                        .filter(|s| s.source == id)
                    {
                        plan.prepare(
                            ids.clone(),
                            v["playlist_order_version"].as_u64().unwrap_or_default(),
                        );
                        self.send(Job::CopyCreate, json!({"name":name}))
                    }
                } else {
                    self.db.session.browse.copying = None;
                    self.notice = "Не удалось прочитать плейлист".into()
                }
            }
            Job::CopyCreate => {
                let created = serde_json::from_value::<Playlist>(v)
                    .ok()
                    .filter(|p| !p.id.is_empty() && !self.db.lists.iter().any(|l| l.id == p.id));
                if let (Some(p), Some(plan)) = (created, self.db.session.browse.copying.as_mut()) {
                    if p.id == plan.source {
                        self.db.session.browse.copying = None;
                        return false;
                    }
                    plan.dest = p.id.clone();
                    self.db.lists.push(p);
                    self.copy_next()
                } else {
                    self.db.session.browse.copying = None;
                    self.notice = "Сервер не подтвердил создание копии".into();
                    self.get(Job::Lists)
                }
            }
            Job::CopyAdd(id, _) => {
                if self
                    .db
                    .session
                    .browse
                    .copying
                    .as_ref()
                    .is_some_and(|p| p.dest == id)
                {
                    self.copy_next()
                }
                return false;
            }
            Job::CopyVerify(id) => {
                let plan = self.db.session.browse.copying.take();
                let verified = if let Ok(rows) = tracks() {
                    let ids = self.db.merge(rows);
                    let ok = plan.is_some_and(|p| p.dest == id && p.verified(&ids));
                    self.db.contents.insert(id, ids);
                    ok
                } else {
                    false
                };
                self.notice = if verified {
                    "Копия создана"
                } else {
                    "Проверь копию. Сервер подтвердил не все треки"
                }
                .into();
                self.get(Job::Lists)
            }
            Job::Create | Job::Rename(_) => {
                let id = if let Job::Rename(id) = job {
                    Some(id)
                } else {
                    None
                };
                if self.page == Page::Editor(id.clone(), false) {
                    self.act(view::Action::Back)
                }
                if let Ok(updated) = serde_json::from_value::<Playlist>(v) {
                    if !updated.id.is_empty() && id.is_none_or(|id| id == updated.id) {
                        if let Some(p) = self.db.lists.iter_mut().find(|p| p.id == updated.id) {
                            *p = updated
                        } else {
                            self.db.lists.push(updated)
                        }
                    }
                }
                self.get(Job::Lists)
            }
            Job::DeleteList(id) => {
                self.db.lists.retain(|p| p.id != id);
                self.db.contents.remove(&id);
                self.db.preferred.lists.remove(&id);
                self.db.browse.pins.retain(|v| *v != id);
                self.stack
                    .retain(|(p, _)| !matches!(p,Page::List(v)|Page::Editor(Some(v),_) if *v==id));
                if matches!(&self.page,Page::List(v)|Page::Editor(Some(v),_) if *v==id) {
                    self.act(view::Action::Back)
                }
                self.get(Job::Lists);
            }
            Job::Edit(id) => self.get(Job::Playlist(id)),
            Job::Like(id, want) => {
                if self.db.pending.get(&id) == Some(&want) {
                    self.db.pending.remove(&id);
                    if want && self.db.settings.auto_download && !self.db.downloads.contains(&id) {
                        self.act(view::Action::Download(id))
                    }
                    self.get(Job::Likes)
                }
            }
            Job::Wave(settings) => {
                if settings != self.db.wave_settings {
                    return false;
                }
                if let Ok(rows) = tracks() {
                    self.wave = self.db.profile.arrange(
                        &rows,
                        self.db.queue.current().unwrap_or(""),
                        now(),
                    );
                    self.db.merge(rows);
                    if self.wave.is_empty() {
                        self.notice = "Подборка пока пуста".into()
                    } else if self.autoplay_wave {
                        self.report(true);
                        self.db.queue.start(&self.wave, 0, true);
                        self.start();
                        self.claim_live_playback()
                    }
                    self.autoplay_wave = false;
                    if self.page == Page::Wave && !self.wave.is_empty() {
                        self.act(view::Action::Back)
                    }
                }
            }
            Job::Provider { .. } => return false,
            Job::Search(_) => {
                if let Ok(rows) = tracks() {
                    let ids = self.db.merge(rows);
                    self.fast = ids;
                    self.search(&self.plan.results())
                }
            }
            Job::Lyrics(id) => {
                if let Ok(text) = serde_json::from_value::<Lyrics>(v) {
                    let visible = matches!(&self.page,Page::Lyrics(track) if track==&id)
                        || (self.page.is_player() || self.page == Page::Home)
                            && self.db.queue.current() == Some(&id);
                    if text.timed().is_empty()
                        && (text.plain.as_deref().is_none_or(|s| s.trim().is_empty())
                            || self
                                .db
                                .lyrics
                                .get(&id)
                                .is_some_and(|old| !old.timed().is_empty()))
                    {
                        return false;
                    }
                    self.db.lyrics.insert(id, text);
                    self.dirty = true;
                    return visible;
                }
            }
            Job::Download(id) => {
                self.get(Job::Lyrics(id.clone()));
                if let Ok(meta) = fs::metadata(audio(&self.dir, &id)) {
                    self.db.downloaded(id, meta.len());
                    let left = self.downloading.len() + self.db.session.browse.downloads.len();
                    self.notice = if left == 0 {
                        "Сохранено на устройстве".into()
                    } else {
                        format!("Осталось загрузить · {left}")
                    }
                }
            }
            Job::Alternatives(..)
            | Job::CheckList(..)
            | Job::Replace(_)
            | Job::Effects(..)
            | Job::Portrait(_)
            | Job::Quality
            | Job::Metadata(_)
            | Job::Report
            | Job::ShareCollection(_)
            | Job::Logout
            | Job::Cover(_) => unreachable!(),
        }
        self.dirty = true;
        true
    }
}
