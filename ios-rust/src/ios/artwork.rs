//! View slots are rebuilt with the UIKit hierarchy. Requests carry IDs,
//! never pointers, and only the current screen is updated on completion.
use super::*;
use std::collections::HashMap;
#[derive(Default)]
pub(super) struct Artwork {
    slots: Vec<Slot>,
    pending: HashSet<String>,
    pub metadata: HashSet<String>,
    pub checked: HashSet<String>,
    failed: HashMap<String, Instant>,
    portrait_checked: HashMap<String, Instant>,
    cache: HashMap<(String, bool), Owned>,
}
struct Slot {
    view: Obj,
    id: String,
    y: Option<f64>,
    large: bool,
    filled: bool,
}
impl Artwork {
    pub(super) fn displayed_image(&self,id:&str)->Option<Obj>{self.cache.get(&(id.to_owned(),false)).or_else(||self.cache.get(&(id.to_owned(),true))).map(|img|Retained::as_ptr(img) as Obj)}
    pub fn len(&self) -> usize {
        self.slots.len()
    }
    pub fn truncate(&mut self, n: usize) {
        self.slots.truncate(n)
    }
    pub fn reset(&mut self) {
        self.slots.clear()
    }
    pub fn bind(&mut self, view: Obj, id: &str, y: Option<f64>, side: f64) {
        if !id.is_empty() {
            self.slots.push(Slot {
                view,
                id: id.into(),
                y,
                large: side > 100.,
                filled: false,
            })
        }
    }
    unsafe fn paint(&mut self, i: usize, path: &Path) -> bool {
        let s = &mut self.slots[i];
        let key = (s.id.clone(), s.large);
        if !self.cache.contains_key(&key) {
            if !path.is_file() {
                return false;
            }
            let raw: Obj =
                msg_send![class!(UIImage),imageWithContentsOfFile:&*ns(&path.to_string_lossy())];
            if raw.is_null() {
                return false;
            }
            let size = if s.large { 1024. } else { 170. };
            let img: Option<Owned> =
                msg_send![raw,imageByPreparingThumbnailOfSize:NSSize::new(size,size)];
            let Some(img) = img else { return false };
            if s.large && self.cache.keys().filter(|(_, big)| *big).count() >= 3 {
                self.cache.retain(|(_, large), _| !*large);
            }
            if self.cache.len() >= 64 {
                self.cache.clear()
            }
            self.cache.insert(key.clone(), img);
        }
        let _: () = msg_send![s.view,setImage:&*self.cache[&key]];
        if !s.filled && s.large {
            render::animation(render::layer(s.view), "opacity", 0.52, 1., 0.18, false)
        }
        s.filled = true;
        true
    }
}
impl App {
    pub(super) unsafe fn load_art(&mut self) {
        let Some((_, _, scroll)) = self.visible else {
            return;
        };
        let bounds: NSRect = msg_send![scroll, bounds];
        for i in 0..self.art.slots.len() {
            let slot = &self.art.slots[i];
            if slot.filled
                || slot.y.is_some_and(|y| {
                    y < bounds.origin.y - 180. || y > bounds.origin.y + bounds.size.height + 120.
                })
            {
                continue;
            }
            let id = slot.id.clone();
            if crate::offline::local(&id) {
                self.art.paint(i, &cover(&self.dir, &id));
                self.art.slots[i].filled = true;
                continue;
            }
            if self.connected
                && !self.db.tracks.contains_key(&id)
                && id.len() == 32
                && id.bytes().all(|b| b.is_ascii_hexdigit())
                && !self.art.checked.contains(&id)
            {
                if self.art.metadata.len() < 3 && self.art.metadata.insert(id.clone()) {
                    self.get(Job::Metadata(id));
                }
                continue;
            }
            if self.art.pending.contains(&id)
                || self
                    .art
                    .failed
                    .get(&id)
                    .is_some_and(|t| t.elapsed() < Duration::from_secs(90))
            {
                continue;
            }
            if let Some(name) = id.strip_prefix("portrait:") {
                self.art.paint(i,&cover(&self.dir,&id));
                if self.connected&&self.art.pending.len()<4&&
                    !self.art.portrait_checked.get(&id).is_some_and(|t|t.elapsed()<Duration::from_secs(30)){
                    self.art.portrait_checked.insert(id.clone(),Instant::now());
                    self.art.pending.insert(id.clone());
                    self.get(Job::Portrait(name.into()));
                }
                continue;
            }
            if self.art.paint(i, &cover(&self.dir, &id))
                || !self.connected
                || self.art.pending.len() >= 4
            {
                continue;
            }
            let mut req = Request::new(Job::Cover(id.clone()), Value::Null);
            if let Some(raw) = self.db.tracks.get(&id).and_then(|t| t.cover_url.as_deref()) {
                if let Some(path) = crate::ui::cover_url(raw) {
                    req.path = path
                }
            }
            self.art.pending.insert(id);
            network::send(self, req, 0);
        }
    }
    pub(super) unsafe fn finish_art(&mut self, id: &str, ok: bool, path: &str) {
        let file = cover(&self.dir, id);
        let mut valid = ok;
        if ok {
            if id.starts_with("portrait:"){self.art.cache.retain(|(key,_),_|key!=id);}
            for i in 0..self.art.slots.len() {
                if self.art.slots[i].id == id {
                    valid &= self.art.paint(i, &file)
                }
            }
        }
        if !valid {
            let fallback = Request::new(Job::Cover(id.into()), Value::Null);
            if path != fallback.path && !id.starts_with("portrait:") {
                network::send(self, fallback, 0);
                return;
            }
            self.art.failed.insert(id.into(), Instant::now());
        }
        self.art.pending.remove(id);
        if self.db.queue.current()==Some(id){self.update_edge_glow();}
    }
}
