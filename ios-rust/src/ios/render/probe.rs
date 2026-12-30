//! Simulator-only playback UI check. No real session or audio requests.
use super::*;

thread_local! {
    static SAMPLES: RefCell<Vec<f64>> = const { RefCell::new(Vec::new()) };
}

pub(crate) unsafe fn launch(mut a: App) {
    let id = "local_mini_test";
    a.account = "simulator".into();
    a.busy = false;
    a.coach = ui::coach::STEPS;
    a.page = Page::Home;
    a.dir = PathBuf::from(std::env::var_os("HOME").unwrap()).join("tmp");
    eprintln!("mini: preparing local screen");
    a.db.queue.ids.push(id.into());
    a.db.tracks.insert(
        id.into(),
        serde_json::from_value(json!({
            "id": id, "title": "Test", "artist": "Nightwell", "duration": 30
        }))
        .unwrap(),
    );
    let delegate = a.delegate;
    let _: () = msg_send![&*a.window, makeKeyAndVisible];
    a.draw();
    APP.with(|s| *s.borrow_mut() = Some(a));
    let _: Obj = msg_send![class!(NSTimer),scheduledTimerWithTimeInterval:0.5f64,target:delegate,selector:sel!(probeMini:),userInfo:null_mut::<AnyObject>(),repeats:false];
}

pub(crate) extern "C" fn sample(_: &AnyObject, _: Sel, timer: Obj) {
    with_app(|a| unsafe {
        if a.page == Page::Home {
            eprintln!("mini: opening player");
            assert!(!a.controls.carousel.view.is_null());
            a.open_mini();
            let _: Obj = msg_send![class!(NSTimer),scheduledTimerWithTimeInterval:0.016f64,target:a.delegate,selector:sel!(probeMini:),userInfo:null_mut::<AnyObject>(),repeats:true];
            return;
        }
        let view = a.scroll.as_ref().unwrap();
        let v = Retained::as_ptr(view) as Obj;
        if a.fold.expanding() {
            let presented: Obj = msg_send![layer(v), presentationLayer];
            if !presented.is_null() {
                let frame: NSRect = msg_send![presented, frame];
                let alpha: f32 = msg_send![presented, opacity];
                let y = frame.origin.y;
                if alpha > 0.2 && y > 1. && y < a.fold.mini.unwrap()[1] {
                    SAMPLES.with(|list| list.borrow_mut().push(y));
                }
            }
            return;
        }
        let _: () = msg_send![timer, invalidate];
        let samples = SAMPLES.with(|list| list.take());
        let frame: NSRect = msg_send![v, frame];
        let bounds: NSRect = msg_send![&*a.root, bounds];
        let complete = a.page == Page::Full
            && frame.size == bounds.size
            && frame.origin.y == 0.
            && samples.windows(2).any(|p| p[0] > p[1]);
        let result = if complete { "expanded" } else { "incomplete" };
        fs::write(
            a.dir.join("mini-frames.txt"),
            format!("{result} y={samples:?} final={frame:?}\n"),
        )
        .unwrap();
    });
}
