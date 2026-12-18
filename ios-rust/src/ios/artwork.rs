//! View slots are rebuilt with the UIKit hierarchy. Requests carry IDs,
//! never pointers, and only the current screen is updated on completion.
use super::*;
use crate::covers::thumbnails::{Key, Thumbnails, LARGE, SHELF, SMALL, SYSTEM};
use crate::covers::{self, Fallback};
use std::collections::HashMap;
const AVATAR: &str = "profile:avatar";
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
    server_checks: HashMap<String, Instant>,
    cache: Thumbnails<Owned>,
    decoder: Option<Owned>,
}
struct Slot {
    view: Obj,
    id: String,
    y: Option<f64>,
    size: u16,
    shelf: Option<(Obj, f64)>,
    filled: bool,
    recheck: bool,
}
impl Slot {
    unsafe fn display(&mut self, image: &Owned) {
        let _: () = msg_send![self.view,setImage:&**image];
        if !self.filled && self.size != SMALL {
            render::animation(render::layer(self.view), "opacity", 0.52, 1., 0.18, false)
        }
        self.filled = true;
    }
}

impl Artwork {
    pub(super) unsafe fn now_playing_cover(&mut self, dir: &Path, id: &str) -> Option<&Owned> {
        if self.system.as_ref().is_none_or(|(track, _)| track != id) {
            self.system = None;
            let key = (id.to_owned(), SYSTEM);
            let image = match self.cache.get(&key) {
                Some(cached) => cached.clone()?,
                None => {
                    self.prepare(key, &covers::displayed(dir, id));
                    return None;
                }
            };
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
    pub(super) fn remove_slots(&mut self, range: std::ops::Range<usize>) {
        self.slots.drain(range);
    }
    pub fn reset(&mut self) {
        self.lighting.unmount();
        self.slots.clear()
    }
    pub fn bind(&mut self, view: Obj, id: &str, y: Option<f64>, side: f64) {
        self.bind_size(view, id, y, if side > 100. { LARGE } else { SMALL });
    }
    pub(super) fn bind_shelf(&mut self, view: Obj, id: &str, y: f64, scroll: Obj, x: f64) {
        if id.is_empty() {
            return;
        }
        self.bind_size(view, id, Some(y), SHELF);
        self.slots.last_mut().unwrap().shelf = Some((scroll, x));
    }
    fn bind_size(&mut self, view: Obj, id: &str, y: Option<f64>, size: u16) {
        if !id.is_empty() {
            self.slots.push(Slot {
                view,
                id: id.into(),
                y,
                size,
                shelf: None,
                filled: false,
                recheck: false,
            })
        }
    }
    pub(super) fn bind_avatar(&mut self, view: Obj) {
        self.bind(view, AVATAR, None, 58.);
    }
    pub(super) fn avatar_changed(&mut self) {
        self.cache.invalidate(AVATAR);
        for slot in self.slots.iter_mut().filter(|s| s.id == AVATAR) {
            slot.filled = false;
        }
    }
    unsafe fn paint(&mut self, i: usize, path: &Path) -> bool {
        let slot = &mut self.slots[i];
        let key = (slot.id.clone(), slot.size);
        match self.cache.get(&key) {
            Some(Some(image)) => {
                slot.display(image);
                true
            }
            Some(None) => false,
            None => self.prepare(key, path),
        }
    }
    unsafe fn prepare(&mut self, key: Key, path: &Path) -> bool {
        if !path.is_file() {
            return false;
        }
        let Some(ticket) = self.cache.request(key.clone()) else {
            return true;
        };
        let queue = self.decoder.get_or_insert_with(|| {
            let q: Owned = msg_send![class!(NSOperationQueue), new];
            let _: () = msg_send![&*q,setMaxConcurrentOperationCount:2isize];
            q
        });
        let file = path.to_string_lossy().into_owned();
        // Only immutable image data crosses queues. Never capture the view
        // or a slot index, both can change while scrolling or switching tabs.
        let work = block2::RcBlock::new(move || {
            if ticket.strong_count() == 0 {
                return;
            }
            let raw: Obj = msg_send![class!(UIImage),imageWithContentsOfFile:&*ns(&file)];
            let side = f64::from(key.1);
            let image: Option<Owned> = if raw.is_null() {
                None
            } else {
                msg_send![raw,imageByPreparingThumbnailOfSize:NSSize::new(side,side)]
            };
            let key = key.clone();
            let ticket = ticket.clone();
            let apply = block2::RcBlock::new(move || {
                with_app(|app| {
                    if !app.art.cache.finish(key.clone(), &ticket, image.clone()) {
                        return;
                    }
                    let Some(image) = &image else { return };
                    if key.1 == SYSTEM {
                        if app.db.queue.current() == Some(key.0.as_str()) {
                            app.now_playing();
                        }
                        return;
                    }
                    for slot in &mut app.art.slots {
                        if slot.id == key.0 && slot.size == key.1 {
                            slot.display(image);
                        }
                    }
                })
            });
            let main: Obj = msg_send![class!(NSOperationQueue), mainQueue];
            let _: () = msg_send![main,addOperationWithBlock:&*apply];
        });
        let _: () = msg_send![&**queue,addOperationWithBlock:&*work];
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
        let slots = &self.art.slots;
        self.art.cache.cancel_unused(|key| {
            if key.1 == SYSTEM {
                return self.db.queue.current() == Some(key.0.as_str());
            }
            slots
                .iter()
                .any(|slot| slot.id == key.0 && slot.size == key.1)
        });
        self.art.lighting.update(&self.dir);
        let bounds: NSRect = msg_send![scroll, bounds];
        for i in 0..self.art.slots.len() {
            let slot = &self.art.slots[i];
            if (slot.filled && !slot.recheck)
                || slot.shelf.is_some_and(|(s, x)| {
                    let b: NSRect = msg_send![s, bounds];
                    x < b.origin.y - 180. || x > b.origin.y + b.size.width + 180.
                })
                || slot.y.is_some_and(|y| {
                    y < bounds.origin.y - 180. || y > bounds.origin.y + bounds.size.height + 120.
                })
            {
                continue;
            }
            if slot.filled {
                if self.connected && self.art.pending.len() < 4 {
                    self.request_cover(slot.id.clone());
                }
                continue;
            }
            let id = slot.id.clone();
            if id == AVATAR {
                self.art.paint(i, &self.dir.join("avatar.art"));
                continue;
            }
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
            if !id.starts_with("portrait:") {
                if self.art.pending.contains(&id)
                    || self
                        .art
                        .failed
                        .get(&id)
                        .is_some_and(|t| t.elapsed() < Duration::from_secs(90))
                {
                    continue;
                }
                let file = covers::displayed(&self.dir, &id);
                if self.art.paint(i, &file) {
                    // Older builds stored provider images in the primary cache too.
                    let recheck = file != cover(&self.dir, &id)
                        || self
                            .db
                            .tracks
                            .get(&id)
                            .and_then(covers::direct_url)
                            .is_some();
                    self.art.slots[i].recheck = recheck;
                    if recheck && self.art.pending.len() < 4 {
                        self.request_cover(id);
                    }
                } else if self.art.pending.len() < 4 {
                    self.request_cover(id);
                }
                continue;
            }
            if self.art.pending.contains(&id)
                || self
                    .art
                    .failed
                    .get(&id)
                    .is_some_and(|t| t.elapsed() < Duration::from_secs(25))
            {
                continue;
            }
            let file = cover(&self.dir, &id);
            if self.connected
                && file
                    .metadata()
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.elapsed().ok())
                    .is_some_and(|age| age > Duration::from_secs(86400))
            {
                if self.art.pending.len() < 4 {
                    self.art.cache.invalidate(&id);
                    self.art.paint(i, &file);
                    self.art.pending.insert(id.clone());
                    self.get(Job::Portrait(id["portrait:".len()..].into()));
                }
                continue;
            }
            if self.art.paint(i, &file) || !self.connected || self.art.pending.len() >= 4 {
                continue;
            }
            self.art.pending.insert(id.clone());
            self.get(Job::Portrait(id["portrait:".len()..].into()));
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
        if self
            .art
            .server_checks
            .get(&id)
            .is_some_and(|t| t.elapsed() < Duration::from_secs(900))
        {
            return;
        }
        let mut req = Request::new(Job::Cover(id.clone()), Value::Null);
        if let Some(path) = self.db.tracks.get(&id).and_then(covers::server_url) {
            req.path = path;
        }
        self.art.pending.insert(id);
        network::send(self, req, 0);
    }

    pub(super) unsafe fn art_reply(
        &mut self,
        id: &str,
        step: Option<&Fallback>,
        status: isize,
        path: &str,
        json: &Value,
    ) {
        if !self.art.pending.contains(id) {
            return;
        }
        let mut ok = status == 200 && !matches!(step, Some(Fallback::Search(_)));
        if !id.starts_with("portrait:") {
            if step.is_none() && !ok && !matches!(status, 401 | 403 | 429) {
                let canonical = Request::new(Job::Cover(id.into()), Value::Null);
                if path != canonical.path {
                    network::send(self, canonical, 0);
                    return;
                }
            }
            if step.is_some() && cover(&self.dir, id).is_file() {
                // A server image arrived during the public request.
                ok = true;
            }
            if !ok {
                let cached = covers::displayed(&self.dir, id);
                if cached.is_file() {
                    // Old builds could save an HTML error page as artwork.
                    let image: Obj = msg_send![class!(UIImage),imageWithContentsOfFile:&*ns(&cached.to_string_lossy())];
                    if !image.is_null() {
                        self.art.pending.remove(id);
                        self.art.server_checks.insert(id.into(), Instant::now());
                        return;
                    }
                    // Only discard an undecodable cache entry after the server lookup.
                    let _ = std::fs::remove_file(cached);
                }
                if let Some(next) = self
                    .db
                    .tracks
                    .get(id)
                    .and_then(|track| covers::next(track, step, status, json))
                {
                    self.get(Job::PublicArt(id.into(), next));
                    return;
                }
            }
            if ok
                && (step.is_some()
                    || self
                        .db
                        .tracks
                        .get(id)
                        .and_then(covers::direct_url)
                        .is_some())
            {
                self.art.server_checks.insert(id.into(), Instant::now());
            }
        }
        let file = covers::displayed(&self.dir, id);
        let mut valid = ok;
        if ok {
            self.art.lighting.invalidate(id);
            self.art.cache.invalidate(id);
            for i in 0..self.art.slots.len() {
                if self.art.slots[i].id == id {
                    self.art.slots[i].recheck = step.is_some() && file != cover(&self.dir, id);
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
            self.art.server_checks.remove(id);
            self.art.failed.insert(id.into(), Instant::now());
        }
        self.art.pending.remove(id);
        if valid && self.db.queue.current() == Some(id) {
            self.art.system = None;
            self.now_playing();
        }
    }
}
