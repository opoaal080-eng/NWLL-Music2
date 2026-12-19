mod local;
use super::*;
pub use local::HomeCache;
use std::sync::Arc;

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum HomeFilter {
    #[default]
    All,
    Playlists,
    Tracks,
}

#[derive(Debug, PartialEq, Eq, Hash)]
pub struct HomeMix {
    pub name: String,
    pub ids: Vec<String>,
}

#[derive(Debug,Clone)]
pub struct HomeCard {
    pub title: String,
    pub subtitle: String,
    pub cover: Option<String>,
    pub action: Action,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum HomeSection {
    Personal,
    Recent,
    Daily,
    Suggested,
    Artists,
    ForYou,
    Similar,
    Styles,
    Discoveries,
    Searches,
}
impl HomeSection {
    pub fn title(self) -> &'static str {
        match self {
            Self::Personal => "Мои плейлисты",
            Self::Recent => "Недавно слушали",
            Self::Daily => "Подборки дня",
            Self::Suggested => "Рекомендуем сегодня",
            Self::Similar => "По твоим плейлистам",
            Self::ForYou => "Собрано для тебя",
            Self::Styles => "Жанры и версии",
            Self::Discoveries => "Открытия",
            Self::Searches => "По твоим запросам",
            Self::Artists => "Миксы по артистам",
        }
    }
}

#[derive(Debug,Clone)]
pub struct HomeShelf {
    pub section: HomeSection,
    pub cards: Vec<HomeCard>,
}
impl HomeShelf {
    pub fn featured(&self) -> bool {
        self.cards.len() == 1 && matches!(self.cards[0].action, Go(_))
    }
}

impl HomeCard {
    fn playlist(title: &str, ids: Option<&[String]>, page: Page) -> Self {
        Self {
            title: title.into(),
            subtitle: ids.map_or_else(|| "Плейлист".into(), |ids| track_count(ids.len())),
            cover: ids.and_then(|ids| ids.first().cloned()),
            action: Go(page),
        }
    }
}

fn songs(db: &MusicDb, section: HomeSection, ids: Vec<String>) -> HomeShelf {
    let mix = Arc::new(HomeMix {
        name: section.title().into(),
        ids,
    });
    let cards = mix
        .ids
        .iter()
        .enumerate()
        .map(|(i, id)| {
            let (title, subtitle) = track_names(db, id);
            HomeCard {
                title,
                subtitle,
                cover: Some(id.clone()),
                action: PlayShelf(mix.clone(), i),
            }
        })
        .collect();
    HomeShelf { section, cards }
}

// Limit preview work even when the catalog contains tens of thousands of songs.
// A playlist card still navigates to the full collection.
fn shelves(db: &MusicDb, online: bool, filter: HomeFilter) -> Vec<HomeShelf> {
    let mut rows = vec![];
    let playlists = filter != HomeFilter::Tracks;
    let tracks = filter != HomeFilter::Playlists;
    let downloaded: HashSet<_> = db.downloads.iter().collect();
    let available = |id: &String| (online && !crate::offline::local(id)) || downloaded.contains(id);
    let daily = &db.daily.playlists;
    if playlists {
        let mut cards = vec![];
        if !db.likes.is_empty() && (online || db.likes.iter().any(available)) {
            cards.push(HomeCard::playlist("Избранное", Some(&db.likes), Likes));
        }
        for p in db.browse.playlists(&db.lists).into_iter().take(32) {
            let ids = db.contents.get(&p.id).map(Vec::as_slice);
            if online || ids.is_some_and(|ids| ids.iter().any(available)) {
                cards.push(HomeCard::playlist(&p.name, ids, List(p.id.clone())));
            }
        }
        if !cards.is_empty() {
            rows.push(HomeShelf {
                section: HomeSection::Personal,
                cards,
            });
        }
    }

    let mut seen = HashSet::new();
    let recent: Vec<_> = db
        .history
        .iter()
        .filter(|id| available(id) && db.tracks.contains_key(*id) && seen.insert(*id))
        .take(32)
        .cloned()
        .collect();
    if tracks && !recent.is_empty() {
        rows.push(songs(db, HomeSection::Recent, recent));
    }
    let computed;
    let cache = &db.session.home;
    let feed = if let Some(feed) = &cache.ready {
        feed
    } else {
        // Standalone scenes have no event loop to poll a worker.
        computed = if cache.pending.is_some() {
            local::Local::default()
        } else {
            local::Snapshot::new(db, online, db.session.services.now).build()
        };
        &computed
    };
    let allowed = |id: &String| {
        available(id)
            && !db.profile.hidden.contains(id)
            && db.tracks.get(id).is_some_and(|t| {
                !(db.settings.clean && t.explicit == Some(true))
                    && !db
                        .profile
                        .hidden_artists
                        .contains(&crate::library::normalized(&t.artist))
            })
    };
    for (section, mixes, ids) in [
        (HomeSection::ForYou, Some(&feed.mixes), None),
        (HomeSection::Suggested, None, Some(&feed.picks)),
        (HomeSection::Artists, Some(&feed.artists), None),
        (HomeSection::Searches, None, Some(&feed.searches)),
        (HomeSection::Similar, Some(&feed.similar), None),
        (HomeSection::Styles, Some(&feed.styles), None),
        (HomeSection::Discoveries, None, Some(&feed.discoveries)),
    ] {
        if let Some(ids) = ids.filter(|_| tracks) {
            let ids: Vec<_> = ids
                .iter()
                .filter(|id| allowed(id) && seen.insert(*id))
                .cloned()
                .collect();
            if !ids.is_empty() {
                rows.push(songs(db, section, ids))
            }
        }
        if let Some(mixes) = mixes.filter(|_| playlists) {
            let mut cards = Vec::new();
            for mix in mixes {
                let current = if cache.pending.is_none() {
                    mix.clone()
                } else {
                    let ids: Vec<_> = mix.ids.iter().filter(|id| allowed(id)).cloned().collect();
                    if ids.is_empty() {
                        continue;
                    }
                    Arc::new(HomeMix {
                        name: mix.name.clone(),
                        ids,
                    })
                };
                let title = current
                    .name
                    .strip_prefix("Микс · ")
                    .unwrap_or(&current.name);
                cards.push(HomeCard::playlist(
                    title,
                    Some(&current.ids),
                    Mix(current.clone()),
                ));
            }
            if !cards.is_empty() {
                rows.push(HomeShelf { section, cards })
            }
        }
    }
    // Keep previously saved daily lists accessible without a feed request.
    if playlists {
        let cards: Vec<_> = daily
            .iter()
            .filter(|p| p.ids.iter().any(available))
            .take(32)
            .map(|p| HomeCard::playlist(&p.name, Some(&p.ids), Selection(p.id.clone())))
            .collect();
        if !cards.is_empty() {
            rows.push(HomeShelf {
                section: HomeSection::Daily,
                cards,
            });
        }
    }

    // Show actual cached tracks while a larger local ranking is in flight.
    // Avoid a synchronous catalog sort, including on the very first swipe.
    if rows.is_empty() && (cache.pending.is_some() || cache.awaiting_catalog) {
        let ids: Vec<_> = db
            .likes
            .iter()
            .chain(&db.downloads)
            .chain(&db.catalog)
            .filter(|id| allowed(id) && seen.insert(*id))
            .take(24)
            .cloned()
            .collect();
        if !ids.is_empty() {
            if tracks {
                rows.push(songs(db, HomeSection::Suggested, ids));
            } else {
                let mix = Arc::new(HomeMix {
                    name: "На твоей волне".into(),
                    ids,
                });
                rows.push(HomeShelf {
                    section: HomeSection::ForYou,
                    cards: vec![HomeCard::playlist(
                        &mix.name,
                        Some(&mix.ids),
                        Mix(mix.clone()),
                    )],
                });
            }
        }
    }
    rows
}

impl Draw<'_> {
    pub(super) fn home_feed(&mut self) {
        let filter = self.m.db.session.home_filter;
        let cache = &self.m.db.session.home;
        if cache.defer_shelves {
            // Reserve the snap target without allocating off-screen cards.
            self.y = self.h * 2.;
            return;
        }
        let sections = shelves(
            self.m.db,
            self.m.connected || cache.awaiting_catalog,
            filter,
        );
        self.y = self.h + 66.;
        if sections.is_empty() && (cache.pending.is_some() || cache.awaiting_catalog) {
            self.node([self.w / 2. - 15., self.y + 42., 30., 30.], Item::Spinner);
        } else if sections.is_empty() {
            let playlist = filter == HomeFilter::Playlists;
            self.center(
                [16., self.y + 38., self.w - 32., 38.],
                if playlist {
                    "Здесь будут твои плейлисты"
                } else {
                    "Здесь появится твоя музыка"
                },
                20.,
                0.35,
                WHITE,
            );
            self.y += 96.;
            self.primary(
                if playlist {
                    "К плейлистам"
                } else {
                    "Найти музыку"
                },
                Go(if playlist { Lists } else { Search }),
            );
        }
        for row in sections {
            let more = match row.section {
                HomeSection::Personal => Some(Lists),
                HomeSection::Recent => Some(History),
                HomeSection::Daily => Some(Daily),
                _ => None,
            };
            self.text(
                [20., self.y, self.w - 68., 38.],
                row.section.title(),
                22.,
                0.4,
                WHITE,
            );
            if let Some(page) = more {
                self.icon(
                    [self.w - 56., self.y - 3., 44., 44.],
                    "chevron.right",
                    15.,
                    SOFT,
                    Go(page),
                    row.section.title(),
                );
            }
            self.y += 48.;
            let height = if row.featured() {
                124.
            } else if row.section == HomeSection::Recent {
                (self.w * 0.29).clamp(102., 140.).round() + 52.
            } else {
                (self.w * 0.39).clamp(124., 186.).round() + 52.
            };
            self.node([0., self.y, self.w, height], Item::HomeShelf(row));
            self.y += height + 18.;
        }
        self.y = (self.y + 12.).max(2. * self.h);
        self.node([0., self.h, self.w, 58.], Item::HomeFilters(filter));
    }
}

#[derive(Debug, PartialEq)]
pub enum HomeRelease {
    Settings,
    Snap(f64),
    Free,
}

// Snap only at the boundary. A drag that began in the feed can never open
// settings, even if a fast fling would have taken it past the very top.
pub fn home_release(h: f64, start: f64, y: f64, velocity: f64, target: f64) -> HomeRelease {
    use HomeRelease::*;
    if start <= 1. && (y <= -50. || (y < -20. && velocity < -0.5)) {
        Settings
    } else if start < h - 1. {
        Snap(if velocity > 0.3 || (velocity >= -0.3 && y >= h * 0.26) {
            h
        } else {
            0.
        })
    } else if start <= h + 1. && (velocity < -0.3 || y < h * 0.74) {
        Snap(0.)
    } else if target < h || y < h {
        Snap(h)
    } else {
        Free
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::Track;
    use HomeRelease::*;

    #[test]
    fn drag_snaps_between_rhythm_and_feed_only_at_boundary() {
        assert_eq!(home_release(500., 0., 55., 0.1, 84.), Snap(0.));
        assert_eq!(home_release(500., 0., 45., 1.4, 890.), Snap(500.));
        assert_eq!(home_release(500., 0., 180., 0., 180.), Snap(500.));
        assert_eq!(home_release(500., 500., 482., -0.1, 468.), Snap(500.));
        assert_eq!(home_release(500., 500., 332., 0., 332.), Snap(0.));
        assert_eq!(home_release(500., 847., 625., -1., 64.), Snap(500.));
        assert_eq!(home_release(500., 780., 981., 0.7, 1250.), Free);
    }

    #[test]
    fn settings_need_a_deliberate_pull_from_the_top() {
        assert_eq!(home_release(500., 0., -13., -0.3, 0.), Snap(0.));
        assert_eq!(home_release(500., 0., -57., 0., 0.), Settings);
        assert_eq!(home_release(500., 0., -25., -0.9, 0.), Settings);
        assert_eq!(home_release(500., 500., -66., -1., 0.), Snap(0.));
        assert_ne!(home_release(500., 870., -70., -2., 0.), Settings);
    }

    fn library() -> MusicDb {
        let mut db = MusicDb::default();
        db.catalog = db.merge(
            (0..8)
                .map(|i| Track {
                    id: i.to_string(),
                    title: format!("Трек {i}"),
                    artist: if i < 7 {
                        "Группа"
                    } else {
                        "Другой"
                    }
                    .into(),
                    explicit: Some(i == 5),
                    ..Default::default()
                })
                .collect(),
        );
        db.history = vec!["2".into(), "1".into(), "2".into(), "missing".into()];
        db.likes = vec!["0".into(), "1".into()];
        db
    }

    #[test]
    fn filters_and_song_queue_preserve_section_order() {
        let db = library();
        let rows = shelves(&db, true, HomeFilter::Tracks);
        assert_eq!(rows.len(), 2);
        for row in &rows {
            let ids: Vec<_> = row.cards.iter().map(|c| c.cover.clone().unwrap()).collect();
            for (index, card) in row.cards.iter().enumerate() {
                let PlayShelf(mix, i) = &card.action else {
                    panic!()
                };
                assert_eq!(*i, index);
                assert_eq!(mix.ids, ids);
                assert_eq!(mix.name, row.section.title());
            }
        }
        let PlayShelf(mix, 1) = &rows[0].cards[1].action else {
            panic!()
        };
        assert_eq!(mix.ids, ["2", "1"]);
        assert!(rows[1]
            .cards
            .iter()
            .all(|c| !mix.ids.contains(c.cover.as_ref().unwrap())));
        let lists = shelves(&db, true, HomeFilter::Playlists);
        assert!(lists
            .iter()
            .flat_map(|r| &r.cards)
            .all(|c| matches!(c.action, Go(_))));
        assert_eq!(
            shelves(&db, true, HomeFilter::All).len(),
            rows.len() + lists.len()
        );
    }

    #[test]
    fn filter_hidden_and_explicit_recommendations_and_unavailable_offline_tracks() {
        let mut db = library();
        db.settings.clean = true;
        db.profile.hidden.insert("4".into());
        db.profile
            .hidden_artists
            .insert(crate::library::normalized("Другой"));
        for row in shelves(&db, true, HomeFilter::All) {
            for card in row.cards {
                match card.action {
                    PlayShelf(mix, _) | Go(Mix(mix)) => assert!(mix
                        .ids
                        .iter()
                        .all(|id| !matches!(id.as_str(), "4" | "5" | "7"))),
                    _ => {}
                }
            }
        }
        db.downloads = vec!["1".into(), "3".into()];
        let rows = shelves(&db, false, HomeFilter::Tracks);
        let ids: Vec<_> = rows
            .iter()
            .flat_map(|r| r.cards.iter().filter_map(|c| c.cover.as_deref()))
            .collect();
        assert_eq!(ids, ["1", "3"]);
        assert!(shelves(&MusicDb::default(), false, HomeFilter::All).is_empty());
    }
}
