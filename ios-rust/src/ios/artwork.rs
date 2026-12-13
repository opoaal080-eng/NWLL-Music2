//! View slots are rebuilt with the UIKit hierarchy. Requests carry IDs,
//! never pointers, and only the current screen is updated on completion.
use super::*;
use std::collections::HashMap;
#[derive(Default)]
pub(super) struct Artwork {
    pub(super) lighting: render::Lighting,
    slots: Vec<Slot>,
    system: Option<(String, Owned)>,
    pending: HashSet<String>,
    portraits: HashMap<String, String>,
    searching: HashSet<String>,
    pub metadata: HashSet<String>,
    pub checked: HashSet<String>,
    failed: HashMap<String, Instant>,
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
    pub(super) unsafe fn now_playing_cover(&mut self, dir: &Path, id: &str) -> Option<&Owned> {
        if self.system.as_ref().is_none_or(|(track, _)| track != id) {
            self.system = None;
            let file = cover(dir, id);
            if !file.is_file() {
                return None;
            }
            let raw: Obj =
                msg_send![class!(UIImage),imageWithContentsOfFile:&*ns(&file.to_string_lossy())];
            if raw.is_null() {
                return None;
            }
            let image: Option<Owned> =
                msg_send![raw,imageByPreparingThumbnailOfSize:NSSize::new(512.,512.)];
            let image = image?;
            let size: NSSize = msg_send![&*image, size];
            if !(size.width > 0. && size.height > 0.) {
                return None;
            }
            // MediaPlayer may invoke this block off the main thread. The block
            // owns only an immutable, already decoded thumbnail.
            let request =
                block2::RcBlock::new(move |_: NSSize| -> Obj { Retained::as_ptr(&image) as Obj });
            let raw: Obj = msg_send![class!(MPMediaItemArtwork), alloc];
            let artwork = Retained::from_raw(
                msg_send![raw,initWithBoundsSize:size,requestHandler:&*request],
            )?;
            self.system = Some((id.to_owned(), artwork));
        }
        self.system.as_ref().map(|(_, image)| image)
    }
    pub fn len(&self) -> usize {
        self.slots.len()
    }
    pub fn truncate(&mut self, n: usize) {
        self.slots.truncate(n)
    }
    pub fn reset(&mut self) {
        self.lighting.unmount();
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
    pub(super) fn remember_portrait(&mut self, artist: &Value) {
        if let (Some(name), Some(url)) = (
            artist["name"].as_str(),
            artist["image_url"].as_str().and_then(crate::ui::cover_url),
        ) {
            if self.art.portraits.len() >= 512 {
                self.art.portraits.clear();
            }
            self.art
                .portraits
                .insert(crate::collections::key(name), url);
        }
    }
    pub(super) unsafe fn portrait_step(&mut self, name: &str, next: crate::portrait::Next) {
        let id = format!("portrait:{name}");
        if !self.art.pending.contains(&id) {
            return;
        }
        match next {
            crate::portrait::Next::Photo(url) => {
                let mut req = Request::new(Job::Cover(id), Value::Null);
                req.path = url;
                network::send(self, req, 0);
            }
            crate::portrait::Next::Query(stage)
                if self.connected && self.art.slots.iter().any(|slot| slot.id == id) =>
            {
                self.art.searching.insert(id);
                self.get(Job::PhotoSearch(name.into(), stage));
            }
            _ => {
                self.art.searching.remove(&id);
                self.art.failed.insert(id.clone(), Instant::now());
                self.art.pending.remove(&id);
            }
        }
    }
    pub(super) unsafe fn portrait_reply(
        &mut self,
        name: &str,
        stage: Option<crate::portrait::Lookup>,
        status: isize,
        v: &Value,
    ) {
        use crate::portrait::{Lookup, Next};
        let next = if let Some(stage) = stage {
            if status == 200 {
                crate::portrait::advance(stage, name, v)
            } else {
                Next::End
            }
        } else if matches!(status, 401 | 403 | 429) || name.trim().is_empty() {
            Next::End
        } else {
            let url = (status == 200)
                .then(|| v["image_url"].as_str().and_then(crate::ui::cover_url))
                .flatten()
                .or_else(|| {
                    self.art
                        .portraits
                        .get(&crate::collections::key(name))
                        .cloned()
                });
            url.map(Next::Photo).unwrap_or(Next::Query(Lookup::Artists))
        };
        self.portrait_step(name, next);
    }
    pub(super) unsafe fn load_art(&mut self) {
        let Some((_, _, scroll)) = self.visible else {
            return;
        };
        self.art.lighting.update(&self.dir);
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
                || self.art.failed.get(&id).is_some_and(|t| {
                    t.elapsed()
                        < Duration::from_secs(if id.starts_with("portrait:") { 25 } else { 90 })
                })
            {
                continue;
            }
            let file = cover(&self.dir, &id);
            if id.starts_with("portrait:")
                && self.connected
                && file
                    .metadata()
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.elapsed().ok())
                    .is_some_and(|age| age > Duration::from_secs(86400))
            {
                if self.art.pending.len() < 4 {
                    self.art.cache.retain(|(key, _), _| key != &id);
                    self.art.paint(i, &file);
                    self.art.pending.insert(id.clone());
                    self.get(Job::Portrait(id["portrait:".len()..].into()));
                }
                continue;
            }
            if self.art.paint(i, &file) || !self.connected || self.art.pending.len() >= 4 {
                continue;
            }
            if let Some(name) = id.strip_prefix("portrait:") {
                self.art.pending.insert(id.clone());
                self.get(Job::Portrait(name.into()));
                continue;
            }
            self.request_cover(id);
        }
    }
    pub(super) unsafe fn request_cover(&mut self, id: String) {
        if !self.connected
            || crate::offline::local(&id)
            || self.art.pending.contains(&id)
            || self
                .art
                .failed
                .get(&id)
                .is_some_and(|t| t.elapsed() < Duration::from_secs(90))
        {
            return;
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
    pub(super) unsafe fn finish_art(&mut self, id: &str, ok: bool, path: &str) {
        let file = cover(&self.dir, id);
        let mut valid = ok;
        if ok {
            self.art.lighting.invalidate(id);
            self.art.cache.retain(|(key, _), _| key != id);
            for i in 0..self.art.slots.len() {
                if self.art.slots[i].id == id {
                    valid &= self.art.paint(i, &file)
                }
            }
        }
        if let Some(name) = id.strip_prefix("portrait:") {
            let searched = self.art.searching.remove(id);
            if !valid && !searched {
                self.portrait_step(
                    name,
                    crate::portrait::Next::Query(crate::portrait::Lookup::Artists),
                );
                return;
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
        if valid && self.db.queue.current() == Some(id) {
            self.art.system = None;
            self.now_playing();
        }
    }
}
