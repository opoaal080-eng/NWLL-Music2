//! UIKit owns the event loop. Only the main thread touches App or view pointers.
//! NSURLSession completion handlers send owned Rust data back through a channel.
mod access;
mod artwork;
mod batch;
mod files;
mod live;
mod network;
mod player;
mod profile;
mod render;
mod replacement;
mod services;
mod support;
mod transfer;
mod view;
mod updates;
mod widgets;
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
    coach: usize,
    fold: render::Fold,
    underlay: Option<Owned>,
    visible: Option<(Page, usize, Obj)>,
    positions: std::collections::HashMap<(Page, usize), f64>,
    sleep_until: Option<Instant>,
    buttons: Vec<view::Action>,
    inputs: Vec<Obj>,
    controls: render::Controls,
    art: artwork::Artwork,
    files: files::Files,
    support_file: Option<(Owned, crate::offline::Staging)>,
    photo_picker: Option<(Owned, Option<String>)>,
    stack: Vec<(Page, usize)>,
    artist_tracks: Vec<String>,
    wave_loading: bool,
    import: transfer::Import,
    refill: crate::wave::Refill,
    live: live::Connection,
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
    rank_request: Option<std::sync::Arc<()>>,
    results_dirty: bool,
    rank_queue: Owned,
    wave: Vec<String>,
    tx: Sender<Reply>,
    rx: Receiver<Reply>,
    epoch: u64,
    session: Owned,
    public_session: Owned,
    update_rx: Option<Receiver<crate::updates::State>>,
    install: String,
    binding_revision: u64,
    last_recovery: Option<Instant>,
    device: String,
    output: crate::live::PlaybackDevice,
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
    widgets: widgets::Widgets,
    commands: Receiver<player::Command>,
    player: player::Player,
    last_size: (i32, i32),
    last_save: u64,
    checkpoint_dirty: bool,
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
    let mut scene = ClassBuilder::new(c"NWSceneDelegate", class!(UIResponder)).unwrap();
    scene.add_protocol(objc2::runtime::AnyProtocol::get(c"UIWindowSceneDelegate").unwrap());
    scene.add_method(
        sel!(scene:willConnectToSession:options:),
        connect_scene as extern "C" fn(&'static AnyObject, Sel, Obj, Obj, Obj),
    );
    scene.add_method(
        sel!(scene:openURLContexts:),
        open_contexts as extern "C" fn(&'static AnyObject, Sel, Obj, Obj),
    );
    scene.add_method(
        sel!(window),
        window as extern "C" fn(&'static AnyObject, Sel) -> Obj,
    );
    for event in [sel!(textViewDidChange:), sel!(helpChanged:)] {
        builder.add_method(
            event,
            render::help_changed as extern "C" fn(&'static AnyObject, Sel, Obj),
        );
    }
    builder.add_method(
        sel!(helpRefresh:),
        render::help_refresh as extern "C" fn(&'static AnyObject, Sel, Obj),
    );
    builder.add_method(
        sel!(profileChanged:),
        render::profile_changed as extern "C" fn(&'static AnyObject, Sel, Obj),
    );
    builder.add_method(
        sel!(searchChanged:),
        search_changed as extern "C" fn(&'static AnyObject, Sel, Obj),
    );
    builder.add_method(
        sel!(tap:),
        tap as extern "C" fn(&'static AnyObject, Sel, Obj),
    );
    builder.add_method(
        sel!(blend:),
        player::blend as extern "C" fn(&'static AnyObject, Sel, Obj),
    );
    builder.add_method(
        sel!(tick:),
        tick as extern "C" fn(&'static AnyObject, Sel, Obj),
    );
    scene.add_method(
        sel!(sceneWillResignActive:),
        resign_active as extern "C" fn(&'static AnyObject, Sel, Obj),
    );
    scene.add_method(
        sel!(sceneDidBecomeActive:),
        become_active as extern "C" fn(&'static AnyObject, Sel, Obj),
    );
    scene.add_method(
        sel!(sceneDidEnterBackground:),
        background as extern "C" fn(&'static AnyObject, Sel, Obj),
    );
    scene.add_method(
        sel!(sceneWillEnterForeground:),
        foreground as extern "C" fn(&'static AnyObject, Sel, Obj),
    );
    scene.register();
    builder.add_method(
        sel!(URLSession:dataTask:didReceiveData:),
        live::chunk as extern "C" fn(&'static AnyObject, Sel, Obj, Obj, Obj),
    );
    builder.add_method(
        sel!(URLSession:task:didCompleteWithError:),
        live::finished as extern "C" fn(&'static AnyObject, Sel, Obj, Obj, Obj),
    );
    builder.add_method(
        sel!(window),
        window as extern "C" fn(&'static AnyObject, Sel) -> Obj,
    );
    builder.add_method(
        sel!(documentInteractionControllerViewControllerForPreview:),
        support::presenter as extern "C" fn(&'static AnyObject, Sel, Obj) -> Obj,
    );
    for proto in [
        c"UIApplicationDelegate",
        c"NSURLSessionTaskDelegate",
        c"NSURLSessionDataDelegate",
        c"UIDocumentInteractionControllerDelegate",
    ] {
        if let Some(proto) = objc2::runtime::AnyProtocol::get(proto) {
            builder.add_protocol(proto);
        }
    }
    builder.add_method(
        sel!(URLSession:task:willPerformHTTPRedirection:newRequest:completionHandler:),
        network::redirect as extern "C" fn(&'static AnyObject, Sel, Obj, Obj, Obj, Obj, Obj),
    );
    builder.add_method(
        sel!(parameter:),
        render::parameter as extern "C" fn(&'static AnyObject, Sel, Obj),
    );
    builder.add_method(
        sel!(seekSlider:),
        render::slider as extern "C" fn(&'static AnyObject, Sel, Obj),
    );
    #[cfg(target_abi = "sim")]
    builder.add_method(
        sel!(probeMini:),
        render::probe::sample as extern "C" fn(&'static AnyObject, Sel, Obj),
    );
    builder.add_method(
        sel!(expandPlayer:),
        render::expand_player as extern "C" fn(&'static AnyObject, Sel, Obj),
    );
    builder.add_method(
        sel!(foldPlayer:),
        render::fold_player as extern "C" fn(&'static AnyObject, Sel, Obj),
    );
    builder.add_method(
        sel!(gestureRecognizerShouldBegin:),
        render::should_begin as extern "C" fn(&'static AnyObject, Sel, Obj) -> Bool,
    );
    builder.add_method(
        sel!(swipe:),
        render::swipe as extern "C" fn(&'static AnyObject, Sel, Obj),
    );
    builder.add_method(
        sel!(scrollViewWillBeginDragging:),
        render::begin_drag as extern "C" fn(&'static AnyObject, Sel, Obj),
    );
    builder.add_method(
        sel!(scrollViewWillEndDragging:withVelocity:targetContentOffset:),
        render::end_drag as extern "C" fn(&'static AnyObject, Sel, Obj, NSPoint, *mut NSPoint),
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
extern "C" fn resign_active(_: &AnyObject, _: Sel, _: Obj) {
    player::torch::visible(false);
    with_app(|a| {
        // Display links can stop when the scene leaves the foreground.
        a.fold.finish_opening();
        a.art.lighting.clock.pause(Instant::now());
    })
}
extern "C" fn become_active(_: &AnyObject, _: Sel, _: Obj) {
    player::torch::visible(true);
    with_app(|a| {
        a.sync_lamp();
        // iOS can discard repeating animations when the app is suspended.
        // Remount the home effects on the next draw, respecting any active swipe.
        if a.art.lighting.clock.resume(Instant::now()) && a.page == Page::Home {
            a.pending_draw = true;
        }
    })
}
extern "C" fn background(_: &AnyObject, _: Sel, _: Obj) {
    with_app(|a| unsafe {
        player::torch::visible(false);
        a.live.background = true;
        a.checkpoint_listen(false);
        a.sync_listening();
        a.sync_playback();
        a.save()
    })
}
extern "C" fn foreground(_: &AnyObject, _: Sel, _: Obj) {
    with_app(|a| unsafe {
        a.live.background = false;
        a.pending_draw |= a.refresh_output();
    })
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
extern "C" fn open_contexts(_: &AnyObject, _: Sel, _: Obj, contexts: Obj) {
    unsafe { handle_urls(contexts) }
}
unsafe fn handle_urls(contexts: Obj) {
    let context: Obj = msg_send![contexts, anyObject];
    if context.is_null() {
        return;
    }
    let url: Obj = msg_send![context, URL];
    with_app(|a| unsafe {
        let raw = string(msg_send![url, absoluteString]);
        let Some((page, draft)) =
            crate::preferences::widget_destination(&raw, a.db.queue.current().is_some())
        else {
            return;
        };
        if a.db.session.support.writing()
            || a.db.session.access.limited
            || a.db.session.services.widget_busy
            || a.db.session.services.import.saving
        {
            return;
        }
        if a.account.is_empty() {
            a.notice = "Сначала войди в аккаунт и снова нажми на виджет".into();
        } else {
            if page == Page::Widgets {
                a.db.session.services.widget_draft = draft;
                a.db.session.services.widget_message.clear();
                a.positions.remove(&(Page::Widgets, 0));
            }
            a.act(view::Action::Go(page));
        }
        a.draw();
    });
}
// Clear visible rows synchronously. Keep the existing debounce for nonempty input.
extern "C" fn search_changed(_: &AnyObject, _: Sel, field: Obj) {
    with_app(|a| unsafe {
        if a.page == Page::Search
            && a.inputs.first() == Some(&field)
            && crate::search::blank(&a.input(0))
        {
            a.refresh_results(true, true);
        }
    })
}
extern "C" fn tap(_: &AnyObject, _: Sel, sender: Obj) {
    unsafe {
        with_app(|a| {
            if let Some(action) = a.button_action(sender) {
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
            redraw |= a.poll_import();
            redraw |= a.poll_replacements();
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
            if let Some(rx) = &a.update_rx {
                if let Ok(result) = rx.try_recv() {
                    a.db.session.update = result;
                    a.update_rx = None;
                    if a.page == Page::Updates && matches!(a.db.session.update,crate::updates::State::Install(_)) {
                        let app: Obj = msg_send![class!(UIApplication), sharedApplication];
                        let state:isize = msg_send![app,applicationState];
                        if state == 0 { a.open_install(false); }
                    }
                    redraw |= a.page == Page::Updates;
                }
            }
            while let Ok(reply) = a.rx.try_recv() {
                if reply.epoch == a.epoch {
                    // Follow existing API traffic. An artwork CDN failure must not
                    // change the connection mark or disable local playback.
                    if reply
                        .request
                        .path
                        .strip_prefix(ORIGIN)
                        .is_some_and(|p| p.starts_with('/'))
                    {
                        let was_offline = a.db.session.api_offline;
                        match reply.status {
                            -1009 | -1005 | -1004 | -1003 => a.db.session.api_offline = true,
                            200..=499 => a.db.session.api_offline = false,
                            _ => {}
                        }
                        redraw |= was_offline != a.db.session.api_offline
                            && matches!(a.page, Page::Home | Page::Search);
                    }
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
            a.poll_room();
            redraw |= a.update_player();
            if a.db.browse.reports_pending() {
                a.sync_listening();
            }
            redraw |= a.sync_playback();
            a.update_widgets();
            if a.connected
                && a.player.playing
                && a.db.queue.wave
                && !a.wave_loading
                && a.db.session.services.room.is_empty()
            {
                if let Some((generation, query)) = a.refill.request(&a.db, now()) {
                    a.get(Job::Refill(generation, query))
                }
            }
            let bounds: NSRect = msg_send![&*a.root, bounds];
            let editing = a.inputs.iter().any(|field| {
                let focus: bool = msg_send![*field, isFirstResponder];
                focus
            });
            redraw |= a.db.poll_home() && a.page == Page::Home;
            let moving = a.moving();
            if !moving && a.visible.is_some() {
                redraw |= a.refresh_results(editing, redraw);
            }
            a.pending_draw |= redraw;
            if (a.pending_draw && !moving && (!editing || a.visible.is_none()))
                || a.last_size != (bounds.size.width as i32, bounds.size.height as i32)
            {
                a.draw()
            } else if a.page == Page::Home && !a.live.background {
                a.art.lighting.check_orbits();
            }
            a.sleep_clock();
            a.load_art();
            if !moving && now() > a.last_save + 4 {
                a.now_playing();
                if a.dirty {
                    a.save()
                } else {
                    a.last_save = now();
                    if (a.player.playing || a.checkpoint_dirty) && !a.account.is_empty() {
                        a.checkpoint_dirty = a.db.checkpoint(&a.dir).is_err();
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
extern "C" fn connect_scene(_: &AnyObject, _: Sel, scene: Obj, _: Obj, options: Obj) {
    unsafe {
        // Reconnecting the single scene must not recreate playback or its timers.
        let mut reattached = false;
        with_app(|a| {
            let _: () = msg_send![&*a.window, setWindowScene:scene];
            let _: () = msg_send![&*a.window, makeKeyAndVisible];
            a.pending_draw = true;
            reattached = true;
        });
        if !reattached {
            launch(scene);
        }
        handle_urls(msg_send![options, URLContexts]);
    }
}
unsafe fn launch(scene: Obj) {
    let app: Obj = msg_send![class!(UIApplication), sharedApplication];
    let delegate: Obj = msg_send![app, delegate];
    let win: Obj = msg_send![class!(UIWindow), alloc];
    let window: Owned = Retained::from_raw(msg_send![win,initWithWindowScene:scene]).unwrap();
    let vc: Owned = msg_send![class!(UIViewController), new];
    let root: Owned = msg_send![&*vc, view];
    let _: () = msg_send![&*window,setRootViewController:&*vc];
    let _: () = msg_send![&*window,setOverrideUserInterfaceStyle:2isize];
    let (tx, rx) = channel();
    let device = network::installation().unwrap_or_default();
    let mut a = App {
        delegate,
        window,
        root,
        scroll: None,
        coach: 0,
        fold: Default::default(),
        underlay: None,
        visible: None,
        positions: Default::default(),
        sleep_until: None,
        buttons: vec![],
        inputs: vec![],
        controls: Default::default(),
        art: Default::default(),
        files: Default::default(),
        support_file: None,
        photo_picker: None,
        stack: vec![],
        artist_tracks: vec![],
        wave_loading: false,
        import: Default::default(),
        refill: Default::default(),
        live: Default::default(),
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
        rank_request: None,
        results_dirty: false,
        rank_queue: {
            let queue: Owned = msg_send![class!(NSOperationQueue), new];
            let _: () = msg_send![&*queue,setMaxConcurrentOperationCount:1isize];
            queue
        },
        wave: vec![],
        tx,
        rx,
        epoch: 0,
        session: session(delegate),
        update_rx: None,
        public_session: {
            let config: Obj = msg_send![
                class!(NSURLSessionConfiguration),
                ephemeralSessionConfiguration
            ];
            let _: () = msg_send![config,setHTTPCookieStorage:null_mut::<AnyObject>()];
            let _: () = msg_send![config,setURLCredentialStorage:null_mut::<AnyObject>()];
            msg_send![class!(NSURLSession),sessionWithConfiguration:config,delegate:delegate,delegateQueue:null_mut::<AnyObject>()]
        },
        install: device.clone(),
        binding_revision: 0,
        last_recovery: None,
        device,
        output: player::current_output(),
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
        widgets: Default::default(),
        commands: player::controls(),
        player: Default::default(),
        last_size: (0, 0),
        last_save: 0,
        checkpoint_dirty: false,
        dirty: false,
        pending_draw: false,
    };
    #[cfg(target_abi = "sim")]
    if std::env::var_os("NIGHTWELL_CHECK_MINI").is_some() {
        render::probe::launch(a);
        return;
    }
    let last = network::secret("last").unwrap_or_default();
    if !last.is_empty() {
        a.open(&last)
    }
    let _: () = msg_send![&*a.window, makeKeyAndVisible];
    if a.ready_for_login() {
        a.get(Job::Me);
    }
    a.draw();
    APP.with(|s| *s.borrow_mut() = Some(a));
    let _: Obj = msg_send![class!(NSTimer),scheduledTimerWithTimeInterval:0.35f64,target:delegate,selector:sel!(tick:),userInfo:null_mut::<AnyObject>(),repeats:true];
}
impl App {
    fn save(&mut self) {
        self.checkpoint_dirty = false;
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
        self.stop_audio();
        self.live.reset();
        self.import = Default::default();
        self.refill = Default::default();
        self.positions.clear();
        self.stack.clear();
        self.artist_tracks.clear();
        self.wave_loading = false;
        self.autoplay_wave = false;
        self.art = Default::default();
        self.underlay = None;
        self.files = Default::default();
        self.support_file = None;
        self.photo_picker = None;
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
        self.device = self.install.clone();
        self.last_recovery = None;
        self.connected = false;
        self.db = Library::default();
        self.dirty = false;
        self.results.clear();
        self.rank_request = None;
        self.query.clear();
        self.lyric_query.clear();
        self.fast.clear();
        self.plan = Default::default();
        self.wave.clear();
        self.downloading.clear();
        self.widgets.reset();
        self.page = Page::Account;
        self.offset = 0;
        self.challenge = None;
        network::store("last", "");
    }
    fn ready_for_login(&mut self) -> bool {
        if self.install.is_empty() {
            if let Some(id) = network::installation() {
                self.install = id.clone();
                self.device = id;
            } else {
                self.busy = false;
                self.notice = "Разблокируй iPhone и повтори подключение".into();
                return false;
            }
        }
        true
    }
    fn save_binding(&mut self) {
        self.binding_revision += 1;
        let saved = crate::device::binding(&self.install, &self.device, &self.token);
        if !network::store(&format!("device:{}", self.account), &saved) {
            self.notice = "Не удалось сохранить ключ устройства в Keychain".into();
        }
    }
    unsafe fn register_device(&mut self) {
        self.busy = true;
        self.connected = false;
        let body = crate::device::registration("ios", &self.output.name, &self.device, &self.token);
        self.send(Job::Register, body);
    }
    unsafe fn open(&mut self, id: &str) {
        if self.account == id {
            return;
        }
        self.clear();
        self.account = id.into();
        if let Some(saved) = network::secret(&format!("device:{id}")) {
            (self.device, self.token) = crate::device::restore(&self.install, &saved);
        }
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
        if self
            .dir
            .parent()
            .is_some_and(|root| root.join(crate::ui::coach::MARKER).exists())
        {
            self.coach = crate::ui::coach::STEPS;
        }
        self.db = Library::load(&self.dir).unwrap_or_default();
        self.db.session.services.imported = self.db.transfer.ids();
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
        if crate::search::blank(&self.query) {
            self.results.clear();
            return;
        }
        // Snapshot only the fields used for ranking. Metadata, lyrics and
        // UIKit state never cross the queue boundary.
        let saved = || {
            self.db
                .lists
                .iter()
                .filter_map(|p| self.db.contents.get(&p.id))
                .flatten()
        };
        let owned = self
            .db
            .downloads
            .iter()
            .chain(&self.db.likes)
            .chain(saved())
            .cloned()
            .collect();
        let providers = remote
            .iter()
            .enumerate()
            .map(|(i, id)| (id.clone(), i as i64))
            .collect();
        let mut seen = HashSet::new();
        let tracks: Vec<_> = self
            .db
            .catalog
            .iter()
            .chain(&self.db.likes)
            .chain(&self.db.downloads)
            .chain(saved())
            .chain(&self.fast)
            .chain(remote)
            .filter(|id| seen.insert(*id))
            .filter_map(|id| self.db.tracks.get(id))
            .map(|t| (t.id.clone(), t.title.clone(), t.artist.clone()))
            .collect();
        let query = Query::new(&self.query);
        let token = std::sync::Arc::new(());
        let ticket = std::sync::Arc::downgrade(&token);
        self.rank_request = Some(token);
        let work = block2::RcBlock::new(move || {
            let fields = tracks
                .iter()
                .take_while(|_| ticket.strong_count() != 0)
                .map(|(id, title, artist)| (id, title.as_str(), artist.as_str()));
            let ranked = query.ordered_fields(fields, &owned, &providers, tracks.len());
            if ticket.strong_count() == 0 {
                return;
            }
            let ticket = ticket.clone();
            let ranked = RefCell::new(ranked);
            let apply = block2::RcBlock::new(move || {
                with_app(|app| unsafe {
                    if ticket.strong_count() == 0 {
                        return;
                    }
                    app.rank_request = None;
                    let ranked = ranked.take();
                    if app.results == ranked {
                        return;
                    }
                    app.results = ranked;
                    if app.page == Page::Search {
                        let editing = app
                            .inputs
                            .first()
                            .is_some_and(|field| msg_send![*field, isFirstResponder]);
                        if editing {
                            app.results_dirty = true;
                            if !app.moving() {
                                app.refresh_results(true, true);
                            }
                        } else {
                            app.pending_draw = true;
                        }
                    }
                })
            });
            unsafe {
                let main: Obj = msg_send![class!(NSOperationQueue), mainQueue];
                let _: () = msg_send![main,addOperationWithBlock:&*apply];
            }
        });
        unsafe {
            let _: () = msg_send![&*self.rank_queue,addOperationWithBlock:&*work];
        }
    }
    unsafe fn receive(&mut self, reply: Reply) -> bool {
        let Reply {
            effect,
            request,
            status,
            value: v,
            binding_revision,
            tracks,
            attempt,
            retry_after,
            ..
        } = reply;
        let internal = request.path.starts_with(&format!("{ORIGIN}/"));
        let rejected = internal && crate::device::rejected(status, &v);
        if internal && (status == 401 || rejected) && binding_revision != self.binding_revision {
            // A late reply for the previous credential cannot invalidate its replacement.
            return false;
        }
        if rejected && request.job != Job::Logout {
            if request.job == Job::Register {
                self.busy = false;
                if !self.account.is_empty() && !self.token.is_empty() {
                    // Retry once with the same ID, session and CSRF. Never replay a login.
                    self.token.clear();
                    self.save_binding();
                    self.register_device();
                    return true;
                }
            } else if matches!(request.job, Job::Me | Job::Auth(_)) {
                self.busy = false;
            } else if self.connected && !self.busy && !self.token.is_empty()
                && self.last_recovery.is_none_or(|t| t.elapsed() >= Duration::from_secs(30))
            {
                self.last_recovery = Some(Instant::now());
                self.busy = true;
                self.get(Job::Me);
                return true;
            } else if self.busy {
                return false;
            }
            self.notice = "Сервер отклонил ключ устройства. Повтори подключение".into();
            return true;
        }
        if let Job::Import(serial, task) = request.job {
            return self.import_reply(serial, task, status, v);
        }
        if matches!(
            request.job,
            Job::ReadPlayback(_) | Job::PlaybackDevices(_) | Job::PublishPlayback(_)
        ) {
            return self.live_reply(request.job, status, v);
        }
        if let Job::Refill(generation, _) = &request.job {
            use crate::wave::RefillResult;
            if status != 401 {
                let rows = if status == 200 {
                    serde_json::from_value(v["tracks"].clone()).unwrap_or_default()
                } else {
                    vec![]
                };
                match self.refill.receive(&mut self.db, *generation, rows, now()) {
                    RefillResult::Ignore => return false,
                    RefillResult::Exhausted => {
                        self.stop_audio();
                        self.notice =
                            "Не удалось пополнить подборку. Нажми «Далее», чтобы повторить".into();
                        return true;
                    }
                    RefillResult::Continue => {
                        self.next(false);
                        return true;
                    }
                    RefillResult::Added => {
                        self.dirty = true;
                        self.live.changed();
                        return true;
                    }
                }
            }
        }
        if status == 200
            && matches!(
                request.job,
                Job::Search(_) | Job::Provider { .. } | Job::Artists(_)
            )
        {
            for artist in v["artists"].as_array().into_iter().flatten().take(128) {
                self.remember_portrait(artist);
            }
        }
        if let Job::Search(query) = &request.job {
            if crate::search::blank(&self.query) || query != &self.query || status != 200 {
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
                if let Some(rows) = tracks {
                    let query = Query::new(&self.query);
                    let ids = self.db.merge(rows);
                    let relevant = ids
                        .iter()
                        .filter_map(|id| self.db.tracks.get(id))
                        .any(|t| query.score(&t.title, &t.artist) > 0);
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
            if let Some(seconds) = crate::offline::export_retry(status, attempt, retry_after) {
                let wait = Duration::from_secs_f64(seconds);
                self.delayed
                    .push((Instant::now() + wait, request, attempt + 1));
                return false;
            }
        }
        match &request.job {
            Job::Cover(id) => {
                self.art_reply(id, None, status, &request.path, &v);
                return false;
            }
            Job::PublicArt(id, step) => {
                self.art_reply(id, Some(step), status, &request.path, &v);
                return false;
            }
            Job::Portrait(name) => {
                self.portrait_reply(name, None, status, &v);
                return false;
            }
            Job::PhotoSearch(name, stage) => {
                self.portrait_reply(name, Some(*stage), status, &v);
                return false;
            }
            Job::Artist(_) if status == 200 => self.remember_portrait(&v["artist"]),
            _ => {}
        }
        if request.retry(status, attempt) {
            self.delayed.push((
                Instant::now() + Duration::from_millis(500),
                request,
                attempt + 1,
            ));
            return false;
        }
        if status != 401 {
            match request.job {
                Job::WidgetAuto => {
                    self.widgets.completed((200..300).contains(&status) && v["ok"] != false);
                    return false;
                }
                Job::WidgetState => {
                    widgets::nw_widget_reload();
                    let s = &mut self.db.session.services;
                    s.widget_busy = false;
                    s.widget_message = if (200..300).contains(&status) && v["ok"] != false {
                        "Данные отправлены на сервер Nightwell."
                    } else {
                        "Не удалось обновить данные виджета."
                    }
                    .into();
                    return self.page == Page::Widgets;
                }
                Job::Widget(revoke) => {
                    widgets::nw_widget_reload();
                    let s = &mut self.db.session.services;
                    s.widget_busy = false;
                    s.widget_message = if (200..300).contains(&status) && v["ok"] != false {
                        s.widget_draft.clear();
                        if revoke {
                            "Доступ всех виджетов отозван."
                        } else {
                            "Сервер подтвердил подключение."
                        }
                    } else {
                        "Сервер не подтвердил изменение."
                    }
                    .into();
                    return self.page == Page::Widgets;
                }
                Job::Together(code, task) => return self.room_reply(code, task, status, v),
                Job::Renewal => {
                    self.db.session.services.renewal = (status == 200).then(|| {
                        v["has_lava_subscription"] == true && v["auto_renewal"] == "active"
                    });
                    return self.page == Page::Subscription;
                }
                Job::Support(n, task) => return self.support_result(n, task, status, v, effect),
                Job::Devices(g) => {
                    return self
                        .db
                        .session
                        .access
                        .read_devices(g, status, v, &self.device)
                        && self.page == Page::Devices
                }
                Job::Family(g) => return self.family_result(g, status, v),
                Job::Manage(g, change) => return self.access_result(g, change, status, v),
                Job::Transfer(serial, step) => return self.batch_reply(serial, step, status, v),
                Job::ShareLink(serial) => return self.share_reply(serial, status, v),
                _ => {}
            }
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
        if request.job == Job::Quality {
            self.db.session.quality_available = v["options"]
                .as_array()
                .is_some_and(|options| options.iter().any(|o| o["id"] == "high"));
            return false;
        }
        let job = request.job;
        if matches!(job, Job::Me | Job::Auth(_) | Job::Register | Job::Logout) {
            self.busy = false
        }
        if let Job::Download(id) = &job {
            self.downloading.remove(id);
            if status==200 {self.widgets.saved+=1} else {self.widgets.failed+=1}
            if status != 401 && status != 200 {
                let b = &mut self.db.session.browse;
                let message = if status == 202 {
                    "Сервер не успел подготовить аудио".into()
                } else {
                    v["error"]
                        .as_str()
                        .map(|t| t.chars().take(100).collect())
                        .unwrap_or_else(|| format!("Ошибка загрузки ({status})"))
                };
                self.notice = message.clone();
                b.failed_downloads.insert(id.clone(), message);
                self.pump_downloads();
                return true;
            }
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
                if let Some(rows) = tracks {
                    if let Some(t) = rows.into_iter().find(|t| t.id == *id) {
                        self.db.merge(vec![t]);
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
        if job == Job::Report {
            let synced = self.db.browse.report_done(status, &v, now());
            self.checkpoint_dirty = true;
            if self.page == Page::Identity
                && self
                    .db
                    .session
                    .identity
                    .refresh_after_sync(synced && !self.db.browse.reports_pending())
            {
                self.get(Job::Statistics);
            }
            return self.page == Page::Identity;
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
                let end = rights.premium_until.max(rights.family_until);
                self.db.session.services.expiry = if end > now() + 300 && end < 253402300800 {
                    let fmt: Owned = msg_send![class!(NSDateFormatter), new];
                    let locale: Obj =
                        msg_send![class!(NSLocale),localeWithLocaleIdentifier:&*ns("ru_RU")];
                    let _: () = msg_send![&*fmt,setLocale:locale];
                    let _: () = msg_send![&*fmt,setDateStyle:3usize];
                    let date: Obj =
                        msg_send![class!(NSDate),dateWithTimeIntervalSince1970:end as f64];
                    format!(
                        "Активна до {}",
                        string(msg_send![&*fmt,stringFromDate:date])
                    )
                } else {
                    String::new()
                };
                if self.db.session.identity.remote.checked(family, allowed) {
                    self.get(Job::Statistics)
                }
                return matches!(
                    self.page,
                    Page::Likes | Page::Identity | Page::Account | Page::Subscription
                );
            }
            Job::Statistics if status != 401 => {
                use crate::identity::Remote;
                let rights = &self.db.session.browse;
                self.db.session.identity.remote =
                    if rights.premium_until.max(rights.family_until) <= now() {
                        Remote::Locked
                    } else if status == 200 {
                        self.db.account_statistics(v)
                    } else if status == 403 {
                        Remote::Locked
                    } else {
                        Remote::Failed
                    };
                if self.page == Page::Identity && self.db.session.identity.refresh_after_sync(false)
                {
                    self.get(Job::Statistics);
                }
                return self.page == Page::Identity;
            }
            Job::Daily => self.db.session.loading_daily = false,
            Job::SaveDaily(id, _) => {
                self.db.session.changing_daily.remove(id);
            }
            _ => {}
        }
        if job == Job::Register
            && status == 409
            && v["code"] == "device_limit"
            && !self.account.is_empty()
        {
            self.connected = false;
            self.busy = false;
            self.db.session.access.limited = true;
            self.notice.clear();
            self.act(view::Action::Go(Page::Devices));
            return true;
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
                    || job == Job::Daily && self.page != Page::Daily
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
            if status == 401 && job == Job::Me {
                self.clear();
                self.csrf.clear()
            } else if internal && status == 401 && !matches!(job, Job::Auth(_) | Job::Register)
                && self.connected && !self.busy
                && self.last_recovery.is_none_or(|t| t.elapsed() >= Duration::from_secs(30))
            {
                self.last_recovery = Some(Instant::now());
                self.busy = true;
                self.get(Job::Me);
                return false;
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
                    let authorized = v["user"]["is_admin"] == true;
                    if !authorized && self.db.session.support.admin {
                        self.db.session.support.reset(false);
                    }
                    self.db.session.support.authorized = authorized;
                    self.challenge = None;
                    self.email = v["user"]["email"].as_str().unwrap_or("").into();
                    self.register_device();
                } else if v.get("user") == Some(&Value::Null) {
                    self.clear()
                } else {
                    self.notice = "Не удалось проверить аккаунт".into()
                }
            }
            Job::Register => {
                let was_limited = self.db.session.access.limited;
                self.db.session.access.limited = false;
                if let Some(id) = v["device_id"].as_str().filter(|s| crate::device::valid_id(s)) {
                    self.device = id.into();
                }
                // A legacy successful registration may omit the token entirely.
                self.token = v["device_token"].as_str().unwrap_or_default().into();
                self.save_binding();
                self.connected = true;
                self.live.disabled = false;
                if self.page == Page::Devices {
                    if was_limited {
                        self.db.session.access.message = "Это устройство подключено".into();
                    }
                    self.refresh_access();
                }
                if self.page == Page::Support {
                    self.help_inbox()
                }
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
                if let Some(rows) = tracks {
                    let mut ids = self.db.merge(rows);
                    ids.retain(|id| {
                        self.db.tracks.get(id).is_some_and(|t| {
                            crate::collections::performers(&t.artist).iter().any(|a| {
                                crate::collections::key(a) == crate::collections::key(&name)
                            })
                        })
                    });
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
                } else if self.page == Page::Daily {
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
                if let Some(rows) = tracks {
                    let ids = self.db.merge(rows);
                    self.db.session.smart_tracks.insert(id, ids);
                }
            }
            Job::CreateSmart => self.get(Job::Smart),
            Job::ReadPlayback(_)
            | Job::Refill(..)
            | Job::PlaybackDevices(_)
            | Job::PublishPlayback(_)
            | Job::Together(..)
            | Job::WidgetAuto
            | Job::WidgetState
            | Job::Widget(_)
            | Job::Renewal
            | Job::Support(..)
            | Job::Devices(_)
            | Job::Family(_)
            | Job::Manage(..) => unreachable!(),
            Job::Avatar => {
                self.art.avatar_changed();
                return false;
            }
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
                    if self
                        .db
                        .session
                        .services
                        .nickname_draft
                        .as_deref()
                        .is_some_and(|name| name.trim() == self.db.nickname)
                    {
                        self.db.session.services.nickname_draft = None;
                    }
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
                if let Some(rows) = tracks {
                    self.db.catalog = self.db.merge(rows);
                    self.db.session.home = Default::default();
                    self.db.session.identity.invalidate_tracks();
                    for track in self.db.tracks.values_mut() {
                        self.db.session.credits.correct(track)
                    }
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
                    if let Some(rows) = tracks {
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
                if let Some(rows) = tracks {
                    self.db.playlist_snapshot(&id, rows, version);
                }
            }
            Job::Premium | Job::Access | Job::Statistics | Job::Seeded(..) => unreachable!(),
            Job::CopySource(id) => {
                if let (Some(rows), Some(p)) = (tracks, self.db.lists.iter().find(|p| p.id == id)) {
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
                let verified = if let Some(rows) = tracks {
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
                if let Some(mut rows) = tracks {
                    for t in &mut rows {
                        t.resolve_credit();
                        self.db.session.credits.correct(t)
                    }
                    self.wave = self.db.profile.arrange(
                        &rows,
                        self.db.queue.current().unwrap_or(""),
                        now(),
                    );
                    self.db.merge(rows);
                    if self.db.settings.clean {
                        self.wave.retain(|id| {
                            self.db
                                .tracks
                                .get(id)
                                .is_none_or(|t| t.explicit != Some(true))
                        })
                    }
                    if self.wave.is_empty() {
                        self.notice = "Подборка пока пуста".into()
                    } else if self.autoplay_wave {
                        self.report(true);
                        self.db.queue.start(&self.wave, 0, true);
                        self.start()
                    }
                    self.autoplay_wave = false;
                    if self.page == Page::Wave && !self.wave.is_empty() {
                        self.act(view::Action::Back)
                    }
                }
            }
            Job::Provider { .. } => return false,
            Job::Search(_) => {
                if let Some(rows) = tracks {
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
                self.db.session.browse.failed_downloads.remove(&id);
                self.get(Job::Lyrics(id.clone()));
                if let Ok(meta) = fs::metadata(audio(&self.dir, &id)) {
                    self.db.downloaded(id, meta.len());
                    let left = self.downloading.len() + self.db.session.browse.downloads.len();
                    self.notice =
                        if left == 0 && !self.db.session.browse.failed_downloads.is_empty() {
                            format!(
                                "Ошибок загрузки · {}. Подробнее в «Офлайн»",
                                self.db.session.browse.failed_downloads.len()
                            )
                        } else if left == 0 {
                            "Сохранено на устройстве".into()
                        } else {
                            format!("Осталось загрузить · {left}")
                        }
                }
            }
            Job::Import(..)
            | Job::Transfer(..)
            | Job::ShareLink(_)
            | Job::Alternatives(..)
            | Job::CheckList(..)
            | Job::Replace(_)
            | Job::Effects(..)
            | Job::PhotoSearch(..)
            | Job::Portrait(_)
            | Job::Quality
            | Job::Metadata(_)
            | Job::Report
            | Job::Logout
            | Job::PublicArt(..)
            | Job::Cover(_) => unreachable!(),
        }
        self.dirty = true;
        true
    }
}
