use super::*;
use crate::lyrics::Cues;
use objc2_foundation::NSRange;

#[derive(Default)]
pub(super) struct Lines {
    pub views: [Obj; 5],
    pub(super) index: Option<isize>,
    text: String,
    duration: f64,
    cues: Cues,
    prefix: Option<usize>,
    timer: Option<Owned>,
}
impl Drop for Lines {
    fn drop(&mut self) {
        if let Some(timer) = self.timer.take() {
            unsafe {
                let _: () = msg_send![&*timer, invalidate];
            }
        }
    }
}
impl Lines {
    pub unsafe fn start(&mut self, delegate: Obj) {
        self.timer = msg_send![class!(NSTimer),scheduledTimerWithTimeInterval:0.04f64,target:delegate,selector:sel!(syncWords:),userInfo:null_mut::<AnyObject>(),repeats:true];
    }
}
pub(crate) extern "C" fn sync_words(_: &AnyObject, _: Sel, _: Obj) {
    with_app(|a| unsafe {
        if a.player.playing && !a.finish_segment() {
            if let Some(pos) = a.player.time() {
                a.progress_at(pos)
            }
        }
    })
}
impl App {
    pub(super) unsafe fn show_words(&mut self, pos: f64) {
        if self.controls.lines.views[2].is_null() {
            return;
        }
        let Some(lyrics) = self
            .db
            .queue
            .current()
            .and_then(|id| self.db.lyrics.get(id))
        else {
            return;
        };
        let index = lyrics.active(pos).map_or(-1, |i| i as isize);
        let duration = self.duration();
        let state = &mut self.controls.lines;
        let text = lyrics
            .timed()
            .get(index as usize)
            .map_or("", |line| line.text.as_str());
        if state.index != Some(index) || state.duration != duration || state.text != text {
            state.text = text.to_owned();
            let change = state.index.map_or(0, |i| index - i);
            state.cues = lyrics.cues(index as usize, duration);
            state.index = Some(index);
            state.duration = duration;
            state.prefix = None;
            for (slot, v) in state.views.into_iter().enumerate() {
                if v.is_null() {
                    continue;
                }
                let row = lyrics.timed().get((index + slot as isize - 2) as usize);
                let text = row.map_or("", |r| r.text.as_str());
                let _: () = msg_send![v,setText:&*ns(text)];
                if change != 0 {
                    animation(
                        layer(v),
                        "transform.translation.y",
                        change.signum() as f64 * 15.,
                        0.,
                        0.22,
                        false,
                    );
                    animation(layer(v), "opacity", 0.48, 1., 0.2, false);
                }
            }
        }
        let Some(line) = lyrics.timed().get(index as usize) else {
            return;
        };
        let prefix = if self.db.settings.static_text {
            line.text.encode_utf16().count()
        } else {
            state.cues.highlighted(pos)
        };
        if state.prefix == Some(prefix) {
            return;
        }
        state.prefix = Some(prefix);
        let v = state.views[2];
        let raw: Obj = msg_send![class!(NSMutableAttributedString), alloc];
        let attr: Owned =
            Retained::from_raw(msg_send![raw,initWithString:&*ns(&line.text)]).unwrap();
        let all = NSRange::new(0, line.text.encode_utf16().count());
        let font: Obj = msg_send![v, font];
        let _: () = msg_send![&*attr,addAttribute:NSFontAttributeName,value:font,range:all];
        let _: () = msg_send![&*attr,addAttribute:NSForegroundColorAttributeName,value:color(0xffffff88),range:all];
        if prefix > 0 {
            let _: () = msg_send![&*attr,addAttribute:NSForegroundColorAttributeName,value:color(0xffffffff),range:NSRange::new(0,prefix)];
        }
        let _: () = msg_send![v,setAttributedText:&*attr];
    }
}
