use super::*;
use crate::{
    lyrics::{Cues, WordGlow, GLOW_COLOR, GLOW_SECONDS},
    ui::{LyricStyle, PlayerArt},
};
use objc2_core_foundation::CGAffineTransform;
use objc2_foundation::NSRange;

#[link(name = "UIKit", kind = "framework")]
extern "C" {
    static UIFontDescriptorSystemDesignRounded: *const NSString;
    static NSParagraphStyleAttributeName: *const NSString;
}

pub(super) unsafe fn lyric_label(
    parent: Obj,
    frame: Frame,
    kinetic: bool,
    style: LyricStyle,
) -> Obj {
    let v = label(parent, frame, style.0, 0.4, 0xffffffff, 1);
    let bold: Obj = msg_send![v, font];
    let descriptor: Obj = msg_send![bold, fontDescriptor];
    let rounded: Obj =
        msg_send![descriptor,fontDescriptorWithDesign:UIFontDescriptorSystemDesignRounded];
    if !rounded.is_null() {
        let font: Obj = msg_send![class!(UIFont),fontWithDescriptor:rounded,size:style.0];
        let _: () = msg_send![v,setFont:font];
    }
    let _: () = msg_send![v,setNumberOfLines:LyricStyle::LINES];
    let _: () = msg_send![v,setLineBreakMode:0isize];
    let _: () = msg_send![v,setAdjustsFontSizeToFitWidth:false];
    if kinetic {
        let _: () = msg_send![v,setClipsToBounds:false];
        let l = layer(v);
        let _: () = msg_send![l,setShadowColor:cg(0xffffffff)];
        let _: () = msg_send![l,setShadowOffset:NSSize::new(0.,0.)];
        let _: () = msg_send![l,setShadowRadius:8f64];
        let _: () = msg_send![l,setShadowOpacity:0.19f32];
    }
    v
}

unsafe fn apply_lyric_typography(
    style: LyricStyle,
    v: Obj,
    attr: &AnyObject,
    all: NSRange,
    kinetic: bool,
    new_line: bool,
) {
    let paragraph: Owned = msg_send![class!(NSMutableParagraphStyle), new];
    let spacing = LyricStyle::spacing(kinetic);
    let _: () = msg_send![&*paragraph,setAlignment:1isize];
    let _: () = msg_send![&*paragraph,setLineSpacing:spacing];
    let _: () =
        msg_send![attr,addAttribute:NSParagraphStyleAttributeName,value:&*paragraph,range:all];
    let base: Obj = msg_send![v, font];
    let font = if new_line {
        let bounds: NSRect = msg_send![v, bounds];
        let limit = NSSize::new(bounds.size.width, 100000.);
        let size = style.fit(|size| {
            let candidate: Obj = msg_send![base,fontWithSize:size];
            let _: () = msg_send![attr,addAttribute:NSFontAttributeName,value:candidate,range:all];
            // Use line fragments and font leading, including Cyrillic and emoji fallback.
            let rect: NSRect = msg_send![attr,boundingRectWithSize:limit,options:3usize,context:null_mut::<AnyObject>()];
            let line: f64 = msg_send![candidate, lineHeight];
            rect.size.height
                <= (line * LyricStyle::LINES as f64 + spacing)
                    .ceil()
                    .min(bounds.size.height)
                && rect.size.width <= bounds.size.width + 0.5
        });
        let fitted: Obj = msg_send![base,fontWithSize:size];
        let _: () = msg_send![v,setFont:fitted];
        fitted
    } else {
        base
    };
    let _: () = msg_send![attr,addAttribute:NSFontAttributeName,value:font,range:all];
}

/// Transform the carousel's outer view; its paging offsets, swipe targets
/// and artwork cache stay intact while lyrics appear or disappear.
struct Inline {
    host: Obj,
    button: Obj,
    layout: PlayerArt,
    base: NSRect,
}

impl Inline {
    unsafe fn present(&self, visible: bool, animated: bool) {
        let [_, y, side, _] = self.layout.frame(visible);
        let scale = side / self.base.size.width;
        let dy = y + side / 2. - (self.base.origin.y + self.base.size.height / 2.);
        let host = self.host;
        let button = self.button;
        let _: () = msg_send![button,setUserInteractionEnabled:visible];
        let update = move || {
            let transform = CGAffineTransform {
                a: scale,
                d: scale,
                ty: dy,
                ..Default::default()
            };
            let _: () = msg_send![host,setTransform:transform];
            let offset = CGAffineTransform {
                a: 1.,
                d: 1.,
                ty: if visible { 0. } else { 6. },
                ..Default::default()
            };
            let _: () = msg_send![button,setTransform:offset];
            let _: () = msg_send![button,setAlpha:if visible {1f64} else {0f64}];
        };
        if animated && !UIAccessibilityIsReduceMotionEnabled().as_bool() {
            let changes = block2::RcBlock::new(update);
            // Ease in/out, allow interaction and reverse interrupted transitions in place.
            let options = (1usize << 1) | (1usize << 2);
            let _: () = msg_send![class!(UIView),animateWithDuration:0.28f64,delay:0f64,options:options,animations:&*changes,completion:None::<&block2::Block<dyn Fn(Bool)>>];
        } else {
            update();
        }
    }
}

#[derive(Default)]
pub(super) struct Lines {
    pub views: [Obj; 5],
    inline: Option<Inline>,
    pub(super) visible: bool,
    pub(super) index: Option<isize>,
    text: String,
    duration: f64,
    cues: Cues,
    prefix: Option<usize>,
    glow: Option<WordGlow>,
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
    pub(super) unsafe fn mount_inline(&mut self, parent: Obj, layout: PlayerArt) {
        let carousel = self.controls.carousel.view;
        if carousel.is_null() {
            return;
        }
        let host: Obj = msg_send![carousel, superview];
        let base: NSRect = msg_send![host, frame];
        if base.size.width <= 0. {
            return;
        }
        let f = layout.line;
        let button = add(parent, msg_send![class!(UIButton), new], f);
        let _: () = msg_send![button,setAccessibilityLabel:&*ns("Текст песни")];
        let _: () = msg_send![button,setTag:self.buttons.len() as isize];
        let _: () =
            msg_send![button,addTarget:self.delegate,action:sel!(tap:),forControlEvents:64usize];
        self.buttons.push(Action::ToggleLyrics);
        let lines = &mut self.controls.lines;
        lines.views[2] = lyric_label(
            button,
            [0., 0., f[2], f[3]],
            self.db.settings.lyric_glow || !self.db.settings.static_text,
            LyricStyle::INLINE,
        );
        let inline = Inline {
            host,
            button,
            layout,
            base,
        };
        inline.present(lines.visible, false);
        lines.inline = Some(inline);
    }

    pub(super) unsafe fn show_words(&mut self, pos: f64) {
        if self.controls.lines.views[2].is_null() {
            return;
        }
        let lyrics = self
            .db
            .queue
            .current()
            .and_then(|id| self.db.lyrics.get(id));
        let state = &mut self.controls.lines;
        let mut entering = false;
        if let Some(inline) = &state.inline {
            let visible = lyrics.is_some_and(|l| l.inline_visible(pos, self.player.playing));
            if visible != state.visible {
                inline.present(visible, true);
                state.visible = visible;
                entering = visible;
            }
            // Leave the previous text intact until it finishes fading out.
            if !visible && (state.index.is_some() || self.player.playing) {
                return;
            }
        }
        let Some(lyrics) = lyrics else {
            return;
        };
        let index = lyrics.active(pos).map_or(-1, |i| i as isize);
        let duration = self.duration();
        let state = &mut self.controls.lines;
        let text = lyrics
            .timed()
            .get(index as usize)
            .map_or("", |line| line.text.as_str());
        let glow = self.db.settings.lyric_glow;
        if state.index != Some(index) || state.duration != duration || state.text != text {
            let new_phrase = state.index != Some(index) || state.text != text;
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
                if glow {
                    if slot == 2 {
                        let l = layer(v);
                        let _: () = msg_send![v,setClipsToBounds:false];
                        let _: () = msg_send![l,setShadowColor:cg(GLOW_COLOR)];
                        let _: () = msg_send![l,setShadowOffset:NSSize::new(0.,0.)];
                        let _: () = msg_send![l,setShadowRadius:7f64];
                        let _: () = msg_send![l,setShadowOpacity:0.32f32];
                    }
                    if new_phrase && self.player.playing && !text.is_empty() {
                        let l = layer(v);
                        let direction = if change < 0 { -1. } else { 1. };
                        if slot == 2 {
                            animation(l, "transform.scale", 0.94, 1., GLOW_SECONDS, false);
                        }
                        let distance = if slot == 2 { 10. } else { 6. };
                        animation(
                            l,
                            "transform.translation.y",
                            direction * distance,
                            0.,
                            GLOW_SECONDS,
                            false,
                        );
                        animation(l, "opacity", 0.32, 1., 0.26, false);
                    }
                } else if change != 0 && !entering {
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
        let word = glow.then(|| state.cues.glow(pos));
        let prefix = if let Some(word) = word {
            word.end
        } else if self.db.settings.static_text {
            line.text.encode_utf16().count()
        } else {
            state.cues.highlighted(pos)
        };
        let new_word = state.prefix != Some(prefix);
        if !new_word && state.glow == word {
            return;
        }
        state.glow = word;
        let new_line = state.prefix.is_none();
        state.prefix = Some(prefix);
        let v = state.views[2];
        let raw: Obj = msg_send![class!(NSMutableAttributedString), alloc];
        let attr: Owned =
            Retained::from_raw(msg_send![raw,initWithString:&*ns(&line.text)]).unwrap();
        let all = NSRange::new(0, line.text.encode_utf16().count());
        let style = match self.page {
            Page::Home => Some(LyricStyle::HOME),
            Page::Full if state.inline.is_some() => Some(LyricStyle::INLINE),
            _ => None,
        };
        if let Some(style) = style {
            apply_lyric_typography(
                style,
                v,
                &attr,
                all,
                self.db.settings.lyric_glow || !self.db.settings.static_text,
                new_line,
            );
        } else {
            let font: Obj = msg_send![v, font];
            let _: () = msg_send![&*attr,addAttribute:NSFontAttributeName,value:font,range:all];
        }
        let dim = if glow {
            crate::lyrics::UPCOMING_COLOR
        } else if style.is_some() {
            0xffffff8c
        } else {
            0xffffff88
        };
        let bright = if style.is_some() && self.db.settings.static_text {
            0xffffffeb
        } else {
            0xffffffff
        };
        let _: () = msg_send![&*attr,addAttribute:NSForegroundColorAttributeName,value:color(dim),range:all];
        if let Some(word) = word {
            for (start, end, tint) in word.spans() {
                if end > start {
                    let _: () = msg_send![&*attr,addAttribute:NSForegroundColorAttributeName,value:color(tint),range:NSRange::new(start,end-start)];
                }
            }
            if new_word && prefix > 0 && self.player.playing {
                animation(layer(v), "shadowOpacity", 0.56, 0.32, 0.28, false);
            }
        } else if prefix > 0 {
            let _: () = msg_send![&*attr,addAttribute:NSForegroundColorAttributeName,value:color(bright),range:NSRange::new(0,prefix)];
        }
        let _: () = msg_send![v,setAttributedText:&*attr];
    }
}
