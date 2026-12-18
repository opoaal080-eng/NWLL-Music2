use super::*;
use std::ffi::{c_char, CString};
extern "C" {
    fn nw_widget_snapshot(
        id: *const c_char,
        title: *const c_char,
        artist: *const c_char,
        file: *const c_char,
        playing: i32,
        vice: i32,
    );
    pub(super) fn nw_widget_reload();
    fn nw_widget_download(total: i32, saved: i32, failed: i32);
}

#[derive(Default)]
pub(super) struct Widgets {
    last: Option<(String, String, String, bool, bool)>,
    local: Option<PathBuf>,
    next: u64,
    pending: bool,
    dirty: bool,
    pub(super) saved: i32,
    pub(super) failed: i32,
    counts: Option<(i32, i32, i32)>,
}
impl Widgets {
    pub(super) unsafe fn reset(&mut self) {
        *self = Self::default();
        nw_widget_download(0, 0, 0);
        let empty = c"".as_ptr();
        nw_widget_snapshot(empty, empty, empty, empty, 0, 0);
    }
    pub(super) unsafe fn completed(&mut self, ok: bool) {
        self.pending = false;
        if ok {
            nw_widget_reload()
        } else {
            self.dirty = true;
            self.next = now() + 60
        }
    }
}
impl App {
    pub(super) unsafe fn update_widgets(&mut self) {
        let w = &mut self.widgets;
        let remaining = self.downloading.len() + self.db.session.browse.downloads.len();
        let counts = (remaining as i32 + w.saved + w.failed, w.saved, w.failed);
        if w.counts != Some(counts) {
            if counts.0 > 0 || w.counts.is_none() {
                nw_widget_download(counts.0, w.saved, w.failed)
            }
            w.counts = Some(counts);
            if remaining == 0 {
                w.saved = 0;
                w.failed = 0
            }
        }
        let t = self
            .db
            .queue
            .current()
            .and_then(|id| self.db.tracks.get(id));
        let (id, title, artist) = t.map_or(("", "", ""), |t| {
            (t.id.as_str(), t.title.as_str(), t.artist.as_str())
        });
        let playing = self.player.playing && t.is_some();
        let vice = self.db.theme == crate::ui::Theme::Vice;
        let changed = w.last.as_ref().is_none_or(|(a, b, c, p, v)| {
            a != id || b != title || c != artist || *p != playing || *v != vice
        });
        if changed {
            w.last = Some((id.into(), title.into(), artist.into(), playing, vice));
            w.dirty = true;
            w.next = 0;
        }
        if changed || w.next <= now() {
            w.next = now() + 2;
            let file = if id.is_empty() {
                PathBuf::new()
            } else {
                crate::covers::displayed(&self.dir, id)
            };
            let file = file.is_file().then_some(file);
            if changed || w.local != file {
                let cs = |s: &str| CString::new(s.replace('\0', "")).unwrap_or_default();
                let path = file.as_deref().and_then(Path::to_str).unwrap_or_default();
                nw_widget_snapshot(
                    cs(id).as_ptr(),
                    cs(title).as_ptr(),
                    cs(artist).as_ptr(),
                    cs(path).as_ptr(),
                    playing as i32,
                    vice as i32,
                );
                w.local = file;
            }
            if self.connected && !self.account.is_empty() && w.dirty && !w.pending {
                w.dirty = false;
                w.pending = true;
                let public = !crate::offline::local(id);
                let body = if public {
                    json!({"track_id":id.chars().take(100).collect::<String>(),"title":title.chars().take(180).collect::<String>(),"artist":artist.chars().take(180).collect::<String>(),"playing":playing,"theme":if vice{"vice"}else{"standard"}})
                } else {
                    json!({"track_id":"","title":"","artist":"","playing":false})
                };
                self.send(Job::WidgetAuto, body);
            }
        }
    }
}
