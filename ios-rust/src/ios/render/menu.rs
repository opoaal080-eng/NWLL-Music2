//! Use the native menu presentation anchored to each ellipsis. Handlers capture
//! stable IDs and an account epoch, never a pointer into the rendered scene.
use super::*;
use Action::*;
struct Menu {
    children: Owned,
    epoch: u64,
}
impl Menu {
    unsafe fn new(epoch: u64) -> Self {
        Self {
            children: msg_send![class!(NSMutableArray), new],
            epoch,
        }
    }
    unsafe fn item(&self, title: &str, icon: &str, action: Action) {
        let epoch = self.epoch;
        let destructive = matches!(
            action,
            Go(Page::ClearQueue)
                | Delete(_)
                | Change(_, _, false)
                | Go(Page::Editor(_, true))
                | Go(Page::RemoveImport(_))
        );
        let handler = block2::RcBlock::new(move |_: Obj| {
            with_app(|app| {
                if app.epoch != epoch {
                    return;
                }
                app.act(action.clone());
                app.draw();
                app.pulse(&action)
            })
        });
        let image: Obj = msg_send![class!(UIImage),systemImageNamed:&*ns(icon)];
        let item: Obj = msg_send![class!(UIAction),actionWithTitle:&*ns(title),image:image,identifier:null_mut::<AnyObject>(),handler:&*handler];
        if destructive {
            let _: () = msg_send![item,setAttributes:2usize];
        }
        let _: () = msg_send![&*self.children,addObject:item];
    }
    unsafe fn group(&self, title: &str, icon: &str, sub: Menu) {
        let image: Obj = msg_send![class!(UIImage),systemImageNamed:&*ns(icon)];
        let menu: Obj = msg_send![class!(UIMenu),menuWithTitle:&*ns(title),image:image,identifier:null_mut::<AnyObject>(),options:0usize,children:&*sub.children];
        let _: () = msg_send![&*self.children,addObject:menu];
    }
    unsafe fn attach(self, button: Obj) {
        let menu: Obj = msg_send![class!(UIMenu),menuWithTitle:&*ns(""),children:&*self.children];
        let _: () = msg_send![button,setMenu:menu];
        let _: () = msg_send![button,setShowsMenuAsPrimaryAction:true];
    }
}
impl App {
    pub(super) unsafe fn replacement_menu(&self, b: Obj, id: &str) {
        use crate::replacement::Target;
        let m = Menu::new(self.epoch);
        let s = &self.db.session.replacement;
        for target in self.db.targets(&s.original, id, self.connected) {
            let icon = match target {
                Target::Queue => "list.bullet",
                Target::Likes => "heart",
                Target::List(_) => "music.note.list",
            };
            m.item(
                &target.label(&self.db),
                icon,
                ChooseRecording(s.serial, id.to_owned(), target),
            )
        }
        m.attach(b)
    }
    pub(super) unsafe fn artist_menu(&self, b: Obj, names: Vec<String>) {
        let menu = Menu::new(self.epoch);
        for name in names {
            menu.item(&name, "person.crop.circle", OpenArtist(name.clone()))
        }
        menu.attach(b)
    }
    pub(super) unsafe fn track_menu(&self, b: Obj, id: &str) {
        // Defer building actions, playlist entries and SF Symbols until the
        // ellipsis is opened. Reopening must reflect the current library.
        let epoch = self.epoch;
        let id = id.to_owned();
        let provider = block2::RcBlock::new(move |complete: &block2::Block<dyn Fn(Obj)>| {
            let mut items = None;
            with_app(|app| {
                if app.epoch == epoch {
                    items = Some(app.track_actions(&id).children);
                }
            });
            let items = items.unwrap_or_else(|| msg_send![class!(NSArray), new]);
            complete.call((Retained::as_ptr(&items) as Obj,));
        });
        let deferred: Obj =
            msg_send![class!(UIDeferredMenuElement),elementWithUncachedProvider:&*provider];
        let menu = Menu::new(epoch);
        let _: () = msg_send![&*menu.children,addObject:deferred];
        menu.attach(b);
    }
    unsafe fn track_actions(&self, id: &str) -> Menu {
        let menu = Menu::new(self.epoch);
        let db = &self.db;
        let player = self.page.is_player();
        if crate::offline::local(id) {
            if player {
                menu.item("Таймер сна", "moon.zzz", Go(Page::Timer))
            } else {
                menu.item(
                    "Играть следующим",
                    "text.line.first.and.arrowtriangle.forward",
                    Insert(id.into(), true),
                );
                menu.item(
                    "Добавить в очередь",
                    "text.badge.plus",
                    Insert(id.into(), false),
                );
                let liked = db.likes.iter().any(|v| v == id);
                menu.item(
                    if liked {
                        "Убрать из избранного"
                    } else {
                        "В избранное"
                    },
                    if liked { "heart.fill" } else { "heart" },
                    Like(id.into()),
                )
            }
            menu.item(
                "Звук трека",
                "slider.vertical.3",
                Go(Page::Sound(id.into())),
            );
            menu.item("Моменты", "bookmark", Go(Page::Moments(id.into())));
            menu.item("Поделиться файлом", "square.and.arrow.up", Share(id.into()));
            menu.item(
                "Удалить из приложения",
                "trash",
                Go(Page::RemoveImport(id.into())),
            );
            return menu;
        }
        if player {
            let quality = Menu::new(self.epoch);
            for (i, name) in ["Авто", "Низкое", "Среднее", "Высокое"]
                .into_iter()
                .enumerate()
            {
                quality.item(
                    name,
                    if db.settings.quality == i {
                        "checkmark"
                    } else {
                        "waveform"
                    },
                    Quality(i),
                );
            }
            menu.group("Качество звука", "waveform", quality);
            menu.item("Таймер сна", "moon.zzz", Go(Page::Timer));
            menu.item(
                if self.page == Page::Karaoke {
                    "Обложка"
                } else {
                    "Текст песни"
                },
                "text.alignleft",
                ToggleLyrics,
            );
        } else {
            menu.item(
                "Играть следующим",
                "text.line.first.and.arrowtriangle.forward",
                Insert(id.into(), true),
            );
            menu.item(
                "Добавить в очередь",
                "text.badge.plus",
                Insert(id.into(), false),
            );
        }
        menu.item(
            "Твой ритм по треку",
            "waveform.path",
            Rhythm(Some(id.into())),
        );
        let tools = Menu::new(self.epoch);
        tools.item(
            "Звук трека",
            "slider.vertical.3",
            Go(Page::Sound(id.into())),
        );
        tools.item("Моменты", "bookmark", Go(Page::Moments(id.into())));
        tools.item(
            "Найти замену",
            "arrow.triangle.2.circlepath",
            FindReplacement(id.into()),
        );
        if !player {
            tools.item("Текст песни", "text.bubble", Go(Page::Lyrics(id.into())))
        }
        menu.group("Этот трек", "music.note", tools);
        let (_, artist) = ui::track_names(db, id);
        let names = crate::collections::performers(&artist);
        if names.len() > 1 {
            let people = Menu::new(self.epoch);
            for name in names {
                people.item(&name, "person.crop.circle", OpenArtist(name.clone()))
            }
            menu.group("Исполнители", "person.2", people)
        } else if !artist.is_empty() {
            menu.item(
                "Открыть исполнителя",
                "person.crop.circle",
                OpenArtist(artist.clone()),
            )
        }
        if !player {
            let liked = db.likes.iter().any(|s| s == id);
            menu.item(
                if liked {
                    "Убрать из избранного"
                } else {
                    "В избранное"
                },
                if liked { "heart.fill" } else { "heart" },
                Like(id.into()),
            );
        }
        if db.downloads.iter().any(|v| v == id) {
            menu.item("Удалить загрузку", "trash", Delete(id.into()))
        } else if self.connected && !self.downloading.contains(id) {
            menu.item("Скачать", "arrow.down.to.line", Download(id.into()))
        }
        menu.item("Поделиться", "square.and.arrow.up", Share(id.into()));
        menu.item(
            if db.profile.hidden.contains(id) {
                "Вернуть в рекомендации"
            } else {
                "Не рекомендовать"
            },
            "hand.thumbsdown",
            Hide(id.into()),
        );
        if !artist.is_empty() {
            menu.item(
                if db
                    .profile
                    .hidden_artists
                    .contains(&crate::library::normalized(&artist))
                {
                    "Вернуть исполнителя"
                } else {
                    "Не рекомендовать исполнителя"
                },
                "person.crop.circle.badge.xmark",
                HideArtist(artist),
            )
        }
        if self.connected {
            let lists = Menu::new(self.epoch);
            for list in db.lists.iter().take(30) {
                lists.item(
                    &list.name,
                    "music.note.list",
                    Change(list.id.clone(), id.into(), true),
                );
            }
            if db.lists.len() > 30 {
                lists.item("Все плейлисты", "list.bullet", Go(Page::Add(id.into())))
            }
            lists.item("Создать плейлист", "plus", Go(Page::Lists));
            menu.group("Добавить в плейлист", "text.badge.plus", lists);
            if let Page::List(list) = &self.page {
                menu.item(
                    "Убрать из плейлиста",
                    "trash",
                    Change(list.clone(), id.into(), false),
                )
            }
        }
        menu
    }
}
impl App {
    pub(super) unsafe fn track_options(&self, b: Obj) {
        let m = Menu::new(self.epoch);
        let state = &self.db.session.browse;
        m.item(
            if state.actions.selected.is_some() {
                "Завершить выбор"
            } else {
                "Выбрать треки"
            },
            "checkmark.circle",
            SelectTracks,
        );
        m.item("Перемешать все", "shuffle", ShuffleCollection);
        if state.query.as_deref().is_some_and(|q| !q.trim().is_empty()) && !state.shown.is_empty() {
            m.item("Слушать найденное", "play.fill", Play(0));
            m.item("Перемешать найденное", "shuffle", ShuffleAll);
        }
        m.attach(b)
    }
    pub(super) unsafe fn sort_menu(&self, b: Obj) {
        use crate::browse::Order::*;
        let m = Menu::new(self.epoch);
        let prefs = &self.db.browse;
        let s = &self.db.session.browse;
        let lists = self.page == Page::Lists;
        let current = if lists && prefs.alphabetical {
            Title
        } else {
            prefs.order(&self.page)
        };
        let entitled = self.page != Page::Likes || s.family_until.max(s.premium_until) > now();
        m.item(
            if self.page == Page::Likes {
                "Недавно добавленные"
            } else {
                "Исходный порядок"
            },
            if current == Original || !entitled {
                "checkmark"
            } else {
                "list.bullet"
            },
            Sort(Original),
        );
        if entitled {
            m.item(
                "По названию",
                if current == Title {
                    "checkmark"
                } else {
                    "textformat.abc"
                },
                Sort(Title),
            );
            if !lists {
                m.item(
                    "По исполнителю",
                    if current == Artist {
                        "checkmark"
                    } else {
                        "person"
                    },
                    Sort(Artist),
                )
            }
        } else {
            m.item("Другие виды сортировки · Premium", "lock", Sort(Title))
        }
        m.attach(b)
    }
    pub(super) unsafe fn queue_menu(&self, b: Obj) {
        let m = Menu::new(self.epoch);
        let s = &self.db.session.browse.actions;
        let queue = self.db.queue.from_current();
        if queue.len() > 1 || s.editing_queue {
            m.item(
                if s.editing_queue {
                    "Готово"
                } else {
                    "Редактировать очередь"
                },
                if s.editing_queue {
                    "checkmark"
                } else {
                    "list.bullet"
                },
                EditQueue,
            );
        }
        if self.connected
            && s.transfer.is_none()
            && queue.iter().any(|id| !crate::offline::local(id))
        {
            m.item(
                "Сохранить в плейлист",
                "plus.square.on.square",
                Go(Page::SaveQueue),
            );
        }
        if queue.len() > 1 {
            m.item("Удалить все следующие треки", "trash", Go(Page::ClearQueue))
        }
        m.item("Таймер сна", "moon.zzz", Go(Page::Timer));
        m.attach(b)
    }
    pub(super) unsafe fn selected_menu(&self, b: Obj) {
        let s = &self.db.session.browse.actions;
        let Some(selected) = s.selected.as_ref() else {
            return;
        };
        let m = Menu::new(self.epoch);
        m.item("Слушать выбранное", "play.fill", PlaySelected(false));
        m.item("Перемешать", "shuffle", PlaySelected(true));
        if self.connected && selected.iter().any(|id| !crate::offline::local(id)) {
            if selected
                .iter()
                .any(|id| !crate::offline::local(id) && !self.db.downloads.contains(id))
            {
                m.item("Скачать выбранное", "arrow.down.to.line", DownloadSelected);
            }
            if s.transfer.is_none() {
                let targets = Menu::new(self.epoch);
                let mut any = false;
                for list in self.db.browse.playlists(&self.db.lists) {
                    if matches!(&self.page,Page::List(id) if id==&list.id) {
                        continue;
                    }
                    targets.item(&list.name, "music.note.list", AddSelected(list.id.clone()));
                    any = true;
                }
                if any {
                    m.group("Добавить в плейлист", "text.badge.plus", targets)
                }
            }
        }
        m.attach(b)
    }
    unsafe fn add_share_choices(&self, m: &Menu, id: Option<&str>, text: Action) {
        if !self.connected {
            m.item("Поделиться", "square.and.arrow.up", text);
            return;
        }
        let choices = Menu::new(self.epoch);
        if self.db.session.browse.actions.share.is_none() {
            choices.item(
                if id.is_some() {
                    "Ссылка на весь плейлист"
                } else {
                    "Ссылка на всё избранное"
                },
                "link",
                ShareHosted(id.map(str::to_owned)),
            );
        }
        choices.item("Список треков", "text.alignleft", text);
        m.group("Поделиться", "square.and.arrow.up", choices)
    }
    pub(super) unsafe fn collection_menu(&self, b: Obj, id: Option<&str>) {
        let m = Menu::new(self.epoch);
        if let Some(id) = id {
            let pin = self.db.browse.pins.iter().any(|v| v == id);
            m.item(
                if pin {
                    "Открепить"
                } else {
                    "Закрепить"
                },
                if pin { "pin.slash" } else { "pin" },
                Pin(id.into()),
            );
            if self.connected {
                m.item("Создать копию", "doc.on.doc", Duplicate(id.into()))
            }
            if self.page == Page::Lists {
                use crate::browse::ListTask;
                m.item(
                    "Твой ритм по плейлисту",
                    "waveform.path",
                    ListAction(id.into(), ListTask::Rhythm),
                );
                if self.connected {
                    m.item(
                        "Скачать",
                        "arrow.down.to.line",
                        ListAction(id.into(), ListTask::Download),
                    )
                }
                self.add_share_choices(&m, Some(id), ListAction(id.into(), ListTask::Share));
            }
        }
        if self.page != Page::Lists {
            m.item(
                if self.db.session.browse.actions.selected.is_some() {
                    "Завершить выбор"
                } else {
                    "Выбрать треки"
                },
                "checkmark.circle",
                SelectTracks,
            );
            m.item("Твой ритм", "waveform.path", Rhythm(None));
            if self.connected {
                m.item("Скачать всё", "arrow.down.to.line", DownloadAll)
            }
            self.add_share_choices(&m, id, ShareCollection);
        }
        if let Some(id) = id.filter(|_| self.connected) {
            m.item(
                "Переименовать",
                "pencil",
                Go(Page::Editor(Some(id.into()), false)),
            );
            m.item(
                "Удалить плейлист",
                "trash",
                Go(Page::Editor(Some(id.into()), true)),
            );
        }
        m.attach(b)
    }
}

impl App {
    pub(super) unsafe fn help_menu(&self, b: Obj, cmd: &crate::support::Command) -> bool {
        use crate::support::{Command as C, CATEGORIES, STATUSES};
        let m = Menu::new(self.epoch);
        match cmd {
            C::CategoryMenu => {
                for (i, (_, name, icon)) in CATEGORIES.iter().enumerate() {
                    m.item(
                        name,
                        if self.db.session.support.category == i {
                            "checkmark"
                        } else {
                            icon
                        },
                        Help(C::Category(i)),
                    )
                }
            }
            C::StatusMenu(id) => {
                for (i, (key, name, icon)) in STATUSES.iter().enumerate() {
                    let current = self
                        .db
                        .session
                        .support
                        .selected
                        .as_ref()
                        .is_some_and(|t| t.status == *key);
                    m.item(
                        name,
                        if current { "checkmark" } else { icon },
                        Help(C::Status(id.clone(), i)),
                    )
                }
            }
            C::AttachMenu(id) => {
                m.item(
                    "Выбрать из файлов",
                    "folder",
                    Help(C::Pick(id.clone(), false)),
                );
                m.item(
                    "Выбрать из галереи",
                    "photo",
                    Help(C::Pick(id.clone(), true)),
                );
            }
            _ => return false,
        }
        m.attach(b);
        true
    }
}

impl App {
    pub(super) unsafe fn preference_menu(&self, b: Obj, action: &Action) -> bool {
        if !matches!(action, Go(Page::Swipes)) {
            return false;
        }
        let m = Menu::new(self.epoch);
        for (v, icon, title) in crate::ui::SwipeUp::OPTIONS {
            m.item(
                title,
                if self.db.swipe_up == v {
                    "checkmark"
                } else {
                    icon
                },
                SetSwipe(v),
            )
        }
        m.attach(b);
        true
    }
}
