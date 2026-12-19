//! Build recommendations from the device's catalog without issuing search
//! requests. Only plain metadata is sent to the worker, never UIKit objects.
use super::*;
use crate::{collections::performers, library::normalized, search::key};
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::mpsc::{channel, Receiver, TryRecvError};

#[derive(Default)]
pub struct HomeCache {
    key: Option<u64>,
    // Coalesce updates while the previous snapshot is being ranked.
    refresh: Option<(bool, u64)>,
    pub awaiting_catalog: bool,
    pub defer_shelves: bool,
    pub(super) pending: Option<Receiver<Local>>,
    pub(super) ready: Option<Local>,
}

#[derive(Default)]
pub(super) struct Local {
    pub mixes: Vec<Arc<HomeMix>>,
    pub styles: Vec<Arc<HomeMix>>,
    pub artists: Vec<Arc<HomeMix>>,
    pub similar: Vec<Arc<HomeMix>>,
    pub picks: Vec<String>,
    pub discoveries: Vec<String>,
    pub searches: Vec<String>,
}

struct Entry {
    id: String,
    artist: String,
    title: String,
    album: String,
    genre: String,
}

pub(super) struct Snapshot {
    entries: Vec<Entry>,
    day: u64,
    likes: HashSet<String>,
    history: HashSet<String>,
    favorites: Vec<String>,
    queries: Vec<String>,
    hidden_artists: HashSet<String>,
    taste: HashMap<String, f64>,
    repeats: Vec<String>,
    playlists: Vec<(String, HashSet<String>)>,
}

fn hash<T: Hash>(value: T) -> u64 {
    let mut h = DefaultHasher::new();
    value.hash(&mut h);
    h.finish()
}

impl MusicDb {
    pub fn invalidate_home_catalog(&mut self) {
        self.session.home.key = None;
    }

    // The catalog replacement also clears the key for same-size metadata edits.
    pub fn refresh_home(&mut self, online: bool, now: u64) {
        if self.session.home.pending.is_some() {
            self.session.home.refresh = Some((online, now));
            return;
        }
        let lists: Vec<_> = self
            .lists
            .iter()
            .filter_map(|p| self.contents.get(&p.id).map(|ids| (&p.name, ids)))
            .take(12)
            .collect();
        let stamp = hash((
            online,
            now / 86400,
            self.settings.clean,
            self.catalog.len(),
            &self.likes,
            &self.downloads,
            &self.artists.names,
            &self.browse.recent,
            lists,
            self.history.len() / 8,
            &self.profile.hidden.iter().collect::<Vec<_>>(),
            &self.profile.hidden_artists.iter().collect::<Vec<_>>(),
        ));
        if self.session.home.key == Some(stamp) {
            return;
        }
        let input = Snapshot::new(self, online, now);
        let (tx, rx) = channel();
        if std::thread::Builder::new()
            .name("Nightwell Home".into())
            .spawn(move || {
                let _ = tx.send(input.build());
            })
            .is_ok()
        {
            self.session.home.key = Some(stamp);
            self.session.home.pending = Some(rx);
        }
    }

    pub fn poll_home(&mut self) -> bool {
        let cache = &mut self.session.home;
        let Some(rx) = &cache.pending else {
            return false;
        };
        match rx.try_recv() {
            Ok(result) => cache.ready = Some(result),
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => cache.key = None,
        }
        cache.pending = None;
        if let Some((online, now)) = cache.refresh.take() {
            self.refresh_home(online, now);
        }
        true
    }
}

impl Snapshot {
    pub(super) fn new(db: &MusicDb, online: bool, now: u64) -> Self {
        let mut seen = HashSet::new();
        let downloads: HashSet<_> = db.downloads.iter().collect();
        let saved = db
            .lists
            .iter()
            .filter_map(|p| db.contents.get(&p.id))
            .flatten();
        let entries = db
            .likes
            .iter()
            .chain(&db.history)
            .chain(&db.downloads)
            .chain(&db.catalog)
            .chain(saved)
            .filter(|id| {
                (online && !crate::offline::local(id) || downloads.contains(id))
                    && seen.insert(*id)
                    && !db.profile.hidden.contains(*id)
                    && !db.profile.blocked(id, now)
            })
            .filter_map(|id| db.tracks.get(id))
            .filter(|t| !(db.settings.clean && t.explicit == Some(true)))
            .map(|t| Entry {
                id: t.id.clone(),
                artist: t.artist.clone(),
                title: t.title.clone(),
                album: t.album.clone().unwrap_or_default(),
                genre: t
                    .metadata
                    .get("genre")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .into(),
            })
            .collect();
        Self {
            entries,
            day: now / 86400,
            likes: db.likes.iter().cloned().collect(),
            history: db.history.iter().cloned().collect(),
            favorites: db.artists.names.clone(),
            queries: db.browse.recent.clone(),
            hidden_artists: db.profile.hidden_artists.clone(),
            taste: db.profile.taste.clone(),
            repeats: db.browse.ranked(30, now),
            playlists: db
                .lists
                .iter()
                .filter_map(|p| {
                    db.contents
                        .get(&p.id)
                        .map(|ids| (p.name.clone(), ids.iter().cloned().collect()))
                })
                .take(12)
                .collect(),
        }
    }

    pub(super) fn build(self) -> Local {
        let mut out = Local::default();
        let mut weights = HashMap::<String, i32>::new();
        let mut albums = HashSet::new();
        for name in &self.favorites {
            weights.insert(normalized(name), 12);
        }
        for t in &self.entries {
            let boost = if self.likes.contains(&t.id) {
                4
            } else if self.history.contains(&t.id) {
                1
            } else {
                continue;
            };
            for a in performers(&t.artist) {
                *weights.entry(normalized(&a)).or_default() += boost;
            }
            if !t.album.is_empty() {
                albums.insert((normalized(&t.artist), normalized(&t.album)));
            }
        }
        let queries: Vec<_> = self
            .queries
            .iter()
            .take(8)
            .map(|q| key(q))
            .filter(|q| q.len() >= 2)
            .collect();
        let mut recordings = HashSet::new();
        let mut pool = vec![];
        for t in &self.entries {
            let full = normalized(&t.artist);
            let credits = performers(&t.artist);
            if self.hidden_artists.contains(&full)
                || credits
                    .iter()
                    .any(|a| self.hidden_artists.contains(&normalized(a)))
            {
                continue;
            }
            let title = key(&t.title);
            if title.is_empty() || !recordings.insert((full.clone(), title.clone())) {
                continue;
            }
            let artist = credits.first().cloned().unwrap_or_default();
            let primary = normalized(&artist);
            let fields = if queries.is_empty() {
                String::new()
            } else {
                format!(
                    "{} {} {} {}",
                    key(&t.artist),
                    title,
                    key(&t.album),
                    key(&t.genre)
                )
            };
            let hit = queries.iter().any(|q| {
                q.split_whitespace()
                    .all(|word| fields.split_whitespace().any(|s| s.starts_with(word)))
            });
            let affinity = credits
                .iter()
                .filter_map(|a| weights.get(&normalized(a)))
                .copied()
                .max()
                .unwrap_or(0);
            let liked = self.likes.contains(&t.id);
            let heard = self.history.contains(&t.id);
            let taste = self.taste.get(&full).copied().unwrap_or_default();
            let score = affinity.min(18)
                + (taste * 3.) as i32
                + 8 * i32::from(hit)
                + 5 * i32::from(albums.contains(&(full, normalized(&t.album))))
                + 3 * i32::from(liked)
                - 4 * i32::from(heard);
            let random = hash((self.day, &t.id));
            pool.push(Candidate {
                t,
                artist,
                primary,
                score,
                random,
                hit,
                liked,
                heard,
                known: affinity > 0 || taste > 0.,
                style: style(&title, &t.genre, credits.len() > 1),
            });
        }
        // Daily, deterministic tie-breaking keeps rows still while scrolling.
        pool.sort_by_key(|c| (std::cmp::Reverse(c.score), c.random));
        let ordered: Vec<_> = pool.iter().collect();
        let mut used = HashSet::new();
        out.searches = pick(&ordered, |c| c.hit && !c.heard, 24, &mut used);
        out.picks = pick(&ordered, |c| !c.heard, 40, &mut used);
        out.discoveries = pick(
            &ordered,
            |c| !c.known && !c.heard && !c.liked,
            32,
            &mut used,
        );
        let mut lists = HashSet::new();
        let mut covers = HashSet::new();
        let mut add = |dest: &mut Vec<Arc<HomeMix>>, name: &str, mut ids: Vec<String>| {
            if ids.len() < 3 {
                return;
            }
            let mut signature = ids.clone();
            signature.sort();
            if !lists.insert(signature) {
                return;
            }
            if let Some(i) = ids.iter().position(|id| !covers.contains(id)) {
                ids.swap(0, i);
            }
            covers.insert(ids[0].clone());
            dest.push(Arc::new(HomeMix {
                name: name.into(),
                ids,
            }));
        };
        let mix = |test: fn(&Candidate) -> bool| pick(&ordered, test, 50, &mut HashSet::new());
        add(&mut out.mixes, "На твоей волне", mix(|_| true));
        // A second daily selection samples a different part of a large
        // catalog even for a brand-new account without a listening history.
        if ordered.len() >= 60 {
            let skip: HashSet<_> = out.picks.iter().chain(&out.searches).collect();
            let ids = pick(
                &ordered,
                |c| !skip.contains(&c.t.id) && !c.heard,
                30,
                &mut HashSet::new(),
            );
            add(&mut out.mixes, "За пределами привычного", ids);
        }
        add(
            &mut out.mixes,
            "Знакомые голоса",
            mix(|c| c.known && !c.liked && !c.heard),
        );
        add(
            &mut out.mixes,
            "Новые имена",
            mix(|c| !c.known && !c.heard && !c.liked),
        );
        add(&mut out.mixes, "По следам поисков", mix(|c| c.hit));
        add(&mut out.mixes, "Любимые треки", mix(|c| c.liked));
        let allowed: HashSet<_> = pool.iter().map(|c| &c.t.id).collect();
        add(
            &mut out.mixes,
            "На повторе за месяц",
            self.repeats
                .iter()
                .filter(|id| allowed.contains(*id))
                .take(50)
                .cloned()
                .collect(),
        );

        // Find catalog neighbors of each saved playlist, excluding its own
        // tracks. No playlist names or listening data leave the device.
        let by_id: HashMap<_, _> = pool.iter().map(|c| (&c.t.id, c.primary.as_str())).collect();
        for (name, seeds) in &self.playlists {
            let artists: HashSet<_> = seeds
                .iter()
                .filter_map(|id| by_id.get(id).copied())
                .filter(|a| !a.is_empty())
                .collect();
            if artists.is_empty() {
                continue;
            }
            let ids = pick(
                &ordered,
                |c| artists.contains(c.primary.as_str()) && !seeds.contains(&c.t.id),
                40,
                &mut HashSet::new(),
            );
            add(&mut out.similar, &format!("В духе «{name}»"), ids);
        }
        let mut artists: HashMap<&str, Vec<String>> = HashMap::new();
        let mut styles: HashMap<&str, Vec<String>> = HashMap::new();
        for c in &pool {
            if !matches!(
                c.primary.as_str(),
                "" | "unknown" | "неизвестныйисполнитель"
            ) {
                artists.entry(&c.primary).or_default().push(c.t.id.clone());
            }
            if let Some(label) = c.style {
                styles.entry(label).or_default().push(c.t.id.clone());
            }
        }
        for c in &pool {
            if let Some(label) = c.style {
                if let Some(mut ids) = styles.remove(label) {
                    ids.truncate(50);
                    add(&mut out.styles, label, ids);
                }
            }
            if out.artists.len() < 24 {
                if let Some(mut ids) = artists
                    .remove(c.primary.as_str())
                    .filter(|ids| ids.len() >= 2)
                {
                    ids.truncate(60);
                    out.artists.push(Arc::new(HomeMix {
                        name: format!("Микс · {}", c.artist),
                        ids,
                    }));
                }
            }
        }
        out
    }
}

struct Candidate<'a> {
    t: &'a Entry,
    artist: String,
    primary: String,
    score: i32,
    random: u64,
    hit: bool,
    liked: bool,
    heard: bool,
    known: bool,
    style: Option<&'static str>,
}

// First pass limits consecutive artists; the second fills sparse collections.
fn pick(
    pool: &[&Candidate],
    test: impl Fn(&Candidate) -> bool,
    limit: usize,
    used: &mut HashSet<String>,
) -> Vec<String> {
    let mut ids = vec![];
    let mut artists = HashSet::new();
    for diverse in [true, false] {
        for &c in pool {
            if test(c) && !used.contains(&c.t.id) && (!diverse || artists.insert(&c.primary)) {
                used.insert(c.t.id.clone());
                ids.push(c.t.id.clone());
                if ids.len() == limit {
                    return ids;
                }
            }
        }
    }
    ids
}

fn style(title: &str, genre: &str, duet: bool) -> Option<&'static str> {
    for w in title.split_whitespace() {
        match w {
            "remix" | "remiks" | "bootleg" => return Some("Ремиксы"),
            "acoustic" | "akustika" | "unplugged" => return Some("Акустика"),
            "live" | "kontsert" => return Some("Живой звук"),
            "instrumental" | "instrumentalnaya" => return Some("Без слов"),
            "slowed" | "reverb" => return Some("Slowed & Reverb"),
            "sped" | "nightcore" => return Some("В ускорении"),
            _ => {}
        }
    }
    if duet {
        return Some("Совместные треки");
    }
    match key(genre).as_str() {
        "hip hop" | "rap" | "hiphop" | "rep" => Some("Хип-хоп"),
        "rock" | "rok" | "alternative rock" => Some("Рок"),
        "dance" | "electronic" | "edm" | "house" => Some("Электроника"),
        "pop" | "pop music" => Some("Поп-музыка"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::{Playlist, Track};

    fn catalog() -> MusicDb {
        let mut db = MusicDb::default();
        db.catalog = db.merge(
            (0..400)
                .map(|i| Track {
                    id: i.to_string(),
                    title: if i >= 390 {
                        format!("Полночь {i} (Remix)")
                    } else {
                        format!("Песня {i}")
                    },
                    artist: format!("Артист {}", i % 40),
                    ..Default::default()
                })
                .collect(),
        );
        db
    }

    #[test]
    fn catalog_search_reaches_the_tail_and_track_rows_are_disjoint() {
        let mut db = catalog();
        db.history = db.catalog[..38].to_vec();
        db.browse.remember("polnoch");
        let feed = Snapshot::new(&db, true, 86400).build();
        assert_eq!(feed.searches.len(), 10);
        assert!(feed
            .searches
            .iter()
            .all(|id| id.parse::<usize>().unwrap() >= 390));
        assert_eq!(feed.picks.len(), 40);
        let rows = shelves(&db, true, HomeFilter::Tracks);
        assert_eq!(
            rows.iter()
                .find(|r| r.section == HomeSection::Recent)
                .unwrap()
                .cards
                .len(),
            32
        );
        let mut seen = HashSet::new();
        for row in rows {
            for card in row.cards {
                assert!(seen.insert(card.cover.unwrap()));
            }
        }
        // The ten search hits are exactly the ten remixes. Only show this
        // playlist once, then verify the genre shelf without the query.
        assert!(feed.mixes.iter().any(|m| m.name == "По следам поисков"));
        assert!(!feed.styles.iter().any(|m| m.name == "Ремиксы"));
        db.browse.recent.clear();
        let other = Snapshot::new(&db, true, 86400).build();
        let remix = other.styles.iter().find(|m| m.name == "Ремиксы").unwrap();
        assert_eq!(remix.ids.len(), 10);
    }

    #[test]
    fn personal_mixes_match_saved_artists_without_copying_seed_songs() {
        let mut db = catalog();
        db.likes = vec!["0".into()];
        db.artists.names = vec!["Артист 1".into()];
        db.lists.push(Playlist {
            id: "a".into(),
            name: "В дорогу".into(),
        });
        db.contents
            .insert("a".into(), vec!["0".into(), "40".into()]);
        let feed = Snapshot::new(&db, true, 0).build();
        assert_eq!(feed.similar.len(), 1);
        assert_eq!(feed.similar[0].ids.len(), 8);
        for id in &feed.similar[0].ids {
            assert_eq!(db.tracks[id].artist, "Артист 0");
            assert!(!db.contents["a"].contains(id));
        }
        let familiar = feed
            .mixes
            .iter()
            .find(|m| m.name == "Знакомые голоса")
            .unwrap();
        assert!(familiar.ids.iter().all(|id| matches!(
            db.tracks[id].artist.as_str(),
            "Артист 0" | "Артист 1"
        ) && !db.likes.contains(id)));
        assert_eq!(feed.artists.len(), 24);
    }

    #[test]
    fn stable_within_a_day_and_usable_without_server_lists_or_history() {
        let db = catalog();
        let today = Snapshot::new(&db, true, 20).build();
        let later = Snapshot::new(&db, true, 86399).build();
        let tomorrow = Snapshot::new(&db, true, 86400).build();
        assert_eq!(today.picks, later.picks);
        assert_ne!(today.picks, tomorrow.picks);
        assert_eq!(today.discoveries.len(), 32);
        assert!(today.mixes.len() >= 2);
        let unique: HashSet<_> = today
            .mixes
            .iter()
            .map(|m| {
                let mut ids = m.ids.clone();
                ids.sort();
                ids
            })
            .collect();
        assert_eq!(unique.len(), today.mixes.len());
    }

    #[test]
    fn background_cache_respects_offline_and_clean_mode() {
        let mut db = catalog();
        db.downloads = db.catalog[..12].to_vec();
        db.tracks.get_mut("0").unwrap().explicit = Some(true);
        db.settings.clean = true;
        db.profile.hidden.insert("1".into());
        db.refresh_home(false, 0);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !db.poll_home() {
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let feed = db.session.home.ready.as_ref().unwrap();
        assert_eq!(feed.picks.len(), 10);
        for id in feed
            .picks
            .iter()
            .chain(feed.mixes.iter().flat_map(|m| &m.ids))
        {
            assert!(db.downloads.contains(id));
            assert_ne!(id, "0");
            assert_ne!(id, "1");
        }
        db.refresh_home(false, 1);
        assert!(db.session.home.pending.is_none());
        db.refresh_home(true, 1);
        assert!(db.session.home.pending.is_some());
    }
}
