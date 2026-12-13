use crate::library::Library as MusicDb;
use std::collections::HashSet;
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Page {
    Home,
    Library,
    Catalog,
    History,
    Artists,
    Artist(String),
    Full,
    Karaoke,
    RepeatCount(String),
    Swipes,
    Sound(String),
    Moments(String),
    Replacement(String),
    Themes,
    Timer,
    Menu,
    Services,
    Widgets,
    Likes,
    Lists,
    Editor(Option<String>, bool),
    RemoveImport(String),
    List(String),
    Search,
    Wave,
    Downloads,
    Queue,
    Track(String),
    Lyrics(String),
    Add(String),
    Account,
    Customize,
    Playback,
    About,
    Devices,
    Support,
    Premium,
    Together,
    Transfer,
    SupportCompose,
    SupportTicket(String),
    Identity,
    Stories(usize),
    StoryPicker,
    Daily,
    Selection(String),
    Smart,
    Rule(String),
}
impl Page {
    pub fn collection(&self) -> bool {
        matches!(
            self,
            Likes | History | List(_) | Artist(_) | Downloads | Selection(_) | Rule(_)
        )
    }
    pub fn settings(&self) -> bool {
        matches!(self, Menu | Themes | Customize | Playback | About | Swipes)
    }
    pub fn modal(&self) -> bool {
        self.settings()
            || matches!(
                self,
                Account
                    | Services
                    | Widgets
                    | Devices
                    | Support
                    | Premium
                    | Together
                    | Transfer
                    | SupportCompose
                    | SupportTicket(_)
                    | Identity
                    | Stories(_)
                    | StoryPicker
                    | Artists
                    | Smart
                    | Daily
                    | Editor(..)
                    | RemoveImport(_)
                    | Add(_)
                    | RepeatCount(_)
                    | Replacement(_)
                    | Moments(_)
                    | Sound(_)
                    | Wave
                    | Timer
                    | Lyrics(_)
                    | Queue
            )
    }
    pub fn overlay(&self)->bool { self.settings() || *self==Self::Services }
    pub fn is_player(&self) -> bool {
        matches!(self, Self::Full | Self::Karaoke)
    }
}
#[derive(Clone, Debug)]
pub enum Action {
    ThemeChoice(Theme),
    Back,
    CloseSettings,
    SaveNickname,
    AskRemoveDevice(String),
    ConfirmRemoveDevice(String),
    CancelRemoveDevice,
    RefreshDevices,
    FamilyTask(crate::api::FamilyAction),
    ConfirmFamily(crate::api::FamilyAction),
    CancelFamily,
    ShareFamilyInvite,
    RefreshSupport,
    TogetherCreate,
    TogetherJoin,
    TogetherLeave,
    TogetherShare,
    TogetherCopy,
    TogetherCommand(crate::together::Command),
    TogetherAdd(String),
    TogetherSettings(bool),
    TransferMode(crate::transfer::Mode),
    TransferNeural,
    TransferMethod(bool),
    PickTransferFile,
    TransferStart,
    TransferCancel,
    TransferSave,
    TransferReset,
    TransferRetry,
    TransferManual(usize),
    TransferChoose(usize,String),
    TransferSkip(usize),
    TogetherRhythmMenu,
    TogetherTastePreview,
    TogetherTasteToggle(String),
    TogetherTasteSend,
    TogetherGenerateRhythm,
    RefreshPremium,
    PremiumFeatures,
    PremiumTerms,
    PremiumConsent,
    StartPremiumCheckout,
    OpenPremiumCheckout,
    VerifyPremiumPayment,
    AskCancelPremium,
    ConfirmCancelPremium,
    DismissCancelPremium,
    SupportCategories,
    SupportCategory(usize),
    SendSupport,
    ReplySupport(String),
    SupportMode(bool),
    SupportStatusMenu,
    SetSupportStatus(String, String),
    PickSupportFile(String),
    OpenSupportFile(String, String),
    Quality(usize),
    Mark(String),
    PlayMoment(String, u64),
    RemoveMoment(String, u64),
    PickAvatar,
    FavoriteArtist(String),
    RefreshDaily,
    SaveSelection(String),
    Preference(Setting),
    SmartKind,
    CreateRule,
    HideArtist(String),
    FindReplacement(String),
    Audition(String),
    ReplacementMenu(String),
    ChooseRecording(u64, String, crate::replacement::Target),
    ConfirmRecording,
    CancelRecording,
    SeekTo(f64),
    SearchLyrics,
    ToggleLyrics,
    JumpLine(isize),
    SetCount(u8),
    SetSwipe(SwipeUp),
    Share(String),
    StartWave,
    PlayOne(String),
    OpenArtist(String),
    Minutes(u64),
    Filter(usize, usize),
    ResetWave,
    SoundEnabled,
    SoundPreset(usize),
    Acoustic(bool),
    Neutral,
    SaveSound,
    ResetSound,
    SaveClip,
    StartClip(usize),
    DeleteClip(usize),
    ClearClip,
    ClipFromNow,
    LoopClip,
    Sleep(u64),
    Go(Page),
    More(usize),
    Refresh,
    Login(bool),
    Code(bool),
    Cancel,
    Logout,
    Find,
    NewList,
    ConfirmDelete(String),
    Pin(String),
    Duplicate(String),
    ListAction(String, crate::browse::ListTask),
    SortMenu,
    Sort(crate::browse::Order),
    CollectionMenu(Option<String>),
    LocalSearch,
    ApplySearch,
    Period(u64),
    ShuffleAll,
    Rhythm(Option<String>),
    DownloadAll,
    PickFiles,
    RepairDownloads,
    IdentitySource(bool),
    IdentityPeriod(usize),
    StoryPeriod(usize),
    StoryPage(usize),
    SelectCards(u8),
    ExportCards,
    ConfirmImportRemoval(String),
    ShareCollection,
    Suggestion(String),
    ClearSearches,
    Change(String, String, bool),
    Play(usize),
    Toggle,
    Next,
    Prev,

    Repeat,
    Shuffle,
    Insert(String, bool),
    Remove(usize),
    Like(String),
    Download(String),
    Delete(String),
    Hide(String),
}
use Action::*;
use Page::*;
#[derive(Clone, Copy, Debug)]
pub enum Setting {
    Tabs,
    Cards,
    HomeLyrics,
    InlineLyrics,
    Kinetic,
    AutoDownload,
    Buffer,
    CoverStyle,
}
mod browse;
mod identity;
pub(crate) use screens::count as track_count;
mod panels;
mod personal;
mod player;
mod replacement;
pub use player::{page_stride, mini_transition};
mod screens;
mod support;
mod premium;
mod together;
mod transfer;

// All geometry is in iOS points. The scroll view and persistent chrome
// have independent coordinate spaces and hit targets.
pub type Frame = [f64; 4];
pub type Color = u32; // RRGGBBAA
const WHITE: Color = 0xffffffff;
const SOFT: Color = 0xffffffac;
const DIM: Color = 0xffffff79;
const PANEL: Color = 0xffffff10;
const GLASS: Color = 0xffffff19;
const PINK: Color = 0xff648aff;
const INK: Color = 0x15151aff;
#[derive(Debug)]
pub enum Item {
    Panel(Color, f64, Color),
    Text(String, f64, f64, Color, bool),
    Symbol(&'static str, f64, Color),
    Cover(String, f64),
    Tap(Action, String),
    Input(&'static str, String, bool),
    Story(crate::identity::Card),
    Fragment,
    Parameter(crate::personal::Parameter),
    Timeline,
    SleepClock,
    Ring,
    Time(bool),
    LiveLine,
    LyricLine(isize),
    Route,
    Avatar,
    Portrait(String),
}
pub type Nodes = Vec<(Frame, Item)>;
pub struct Model<'a> {
    pub db: &'a MusicDb,
    pub page: &'a Page,
    pub ids: &'a [String],
    pub offset: usize,
    pub query: &'a str,
    pub playing: bool,
    pub signed_in: bool,
    pub email: &'a str,
    pub challenge: bool,
    pub busy: bool,
    pub connected: bool,
    pub notice: &'a str,
    pub wave_loading: bool,
    pub minutes: Option<u64>,
    pub downloading: &'a HashSet<String>,
}
pub struct Scene {
    pub viewport: Frame,
    pub fixed: Nodes,
    pub content: Nodes,
    pub height: f64,
    pub background: Option<String>,
    pub ambient: bool,
}
struct Draw<'a> {
    m: &'a Model<'a>,
    n: Nodes,
    w: f64,
    h: f64,
    y: f64,
}
impl Draw<'_> {
    fn node(&mut self, f: Frame, item: Item) {
        self.n.push((f, item))
    }
    fn feature_segments(&mut self, options:&[(&str,bool,Action)]) {
        let w=self.w-40.;let y=self.y;
        self.panel([20.,y,w,40.],13.,GLASS,0);
        let cell=(w-6.)/options.len() as f64;
        for (i,(label,selected,action)) in options.iter().enumerate(){
            let f=[23.+cell*i as f64,y+3.,cell,34.];
            if *selected{self.panel(f,10.,0xffffff32,0);}
            self.center(f,*label,if options.len()>2{12.}else{14.},0.3,if *selected{WHITE}else{SOFT});
            self.tap(f,action.clone(),*label);
        }
        self.y+=49.;
    }
    fn panel(&mut self, f: Frame, r: f64, c: Color, border: Color) {
        self.node(f, Item::Panel(c, r, border))
    }
    fn text(&mut self, f: Frame, s: impl Into<String>, size: f64, weight: f64, c: Color) {
        self.node(f, Item::Text(s.into(), size, weight, c, false))
    }
    fn center(&mut self, f: Frame, s: impl Into<String>, size: f64, weight: f64, c: Color) {
        self.node(f, Item::Text(s.into(), size, weight, c, true))
    }
    fn symbol(&mut self, f: Frame, name: &'static str, size: f64, c: Color) {
        self.node(f, Item::Symbol(name, size, c))
    }
    fn cover(&mut self, f: Frame, id: &str, r: f64) {
        self.node(f, Item::Cover(id.into(), r))
    }
    fn tap(&mut self, f: Frame, a: Action, label: impl Into<String>) {
        self.node(f, Item::Tap(a, label.into()))
    }
    fn icon(&mut self, f: Frame, name: &'static str, size: f64, c: Color, a: Action, label: &str) {
        self.symbol(f, name, size, c);
        self.tap(f, a, label)
    }
    fn heart(&mut self, f: Frame, id: &str) {
        let liked = self.m.db.likes.iter().any(|s| s == id);
        self.icon(
            f,
            if liked { "heart.fill" } else { "heart" },
            21.,
            if liked { PINK } else { WHITE },
            Like(id.into()),
            if liked {
                "Убрать из избранного"
            } else {
                "В избранное"
            },
        )
    }
    fn play(&mut self, f: Frame, sz: f64, c: Color, a: Action) {
        let p = self.m.playing;
        self.icon(
            f,
            if p { "pause.fill" } else { "play.fill" },
            sz,
            c,
            a,
            if p {
                "Пауза"
            } else {
                "Воспроизвести"
            },
        )
    }
    fn logo(&mut self, y: f64) {
        self.panel([18., y + 1., 42., 42.], 12., 0x141418ff, 0xffffff36);
        self.center([18., y, 42., 44.], "N", 29., 0.62, WHITE);
        self.text(
            [70., y - 2., self.w - 173., 30.],
            "Nightwell",
            24.,
            0.4,
            WHITE,
        );
        self.text(
            [71., y + 26., self.w - 173., 17.],
            "M U S I C",
            11.,
            0.1,
            SOFT,
        );
        if self.m.signed_in {
            self.tap([16., y, self.w - 126., 44.], Go(Home), "На главную")
        }
    }
    fn top(&mut self, y: f64) {
        let w = self.w;
        if !self.m.signed_in {
            return;
        }
        if matches!(self.m.page, Home | Search) {
            self.logo(y);
            let x=w-64.;
            self.node([x,y,44.,44.],Item::Avatar);
            self.tap([x,y,44.,44.],Go(Account),"Профиль");
        } else if self.m.page.is_player() {
            self.panel([20., y, 44., 44.], 22., GLASS, 0xffffff20);
            self.icon(
                [20., y, 44., 44.],
                "chevron.down",
                18.,
                WHITE,
                Back,
                "Свернуть",
            );
            if self.m.notice.is_empty() {
                self.node([w / 2. - 22., y, 44., 44.], Item::Route);
            } else {
                self.node([66., y, 44., 44.], Item::Route);
                self.center([112., y, w - 178., 44.], self.m.notice, 13., 0.18, WHITE);
            }
            if let Some(id) = self.m.db.queue.current() {
                self.panel([w - 64., y, 44., 44.], 22., GLASS, 0xffffff20);
                self.icon(
                    [w - 64., y, 44., 44.],
                    "ellipsis",
                    20.,
                    WHITE,
                    Go(Track(id.into())),
                    "Действия с треком",
                )
            }
        } else {
            let title = match self.m.page {
                Library => "Медиатека",
                Catalog => "Все треки",
                History => "История",
                Artists => "Исполнители",
                Artist(name) => name,
                Likes => "Избранное",
                Lists => "Плейлисты",
                RemoveImport(_) => "Удалить трек?",
                Editor(None, _) => "Новый плейлист",
                Editor(_, true) => "Удалить плейлист?",
                Editor(_, false) => "Переименовать",
                List(id) => self
                    .m
                    .db
                    .lists
                    .iter()
                    .find(|p| p.id == *id)
                    .map_or("Плейлист", |p| &p.name),
                Wave => "Твой ритм",
                Downloads => "Офлайн",
                Queue => "Очередь",
                Track(_) => "Трек",
                Moments(_) => "Моменты",
                Replacement(_) => "Найти замену",
                Sound(_) => "Звук трека",
                Lyrics(_) => "Текст песни",
                Add(_) => "В плейлист",
                Account => "Профиль",
                Widgets => "Виджеты",
                Services => "",
                Devices => "Устройства и семья",
                Support => "Поддержка",
                Premium => "Nightwell Premium",
                Together => "Слушать вместе",
                Transfer => "Перенос плейлистов",
                SupportCompose => "Новое обращение",
                SupportTicket(_) => "Обращение",
                Identity | Stories(_) => "Music Identity",
                StoryPicker => "Выбрать карточки",
                Daily => "Подборки",
                Smart => "Умные плейлисты",
                Selection(id) => self
                    .m
                    .db
                    .daily
                    .playlists
                    .iter()
                    .find(|p| &p.id == id)
                    .map_or("Подборка", |p| &p.name),
                Rule(id) => self
                    .m
                    .db
                    .session
                    .smart
                    .iter()
                    .find(|p| &p.id == id)
                    .map_or("Плейлист", |p| &p.name),
                Customize => "Кастомизация",
                Playback => "Воспроизведение",
                About => "О приложении",
                Themes => "Темы",
                Swipes => "Свайп вверх в плеере",
                RepeatCount(_) => "Умный повтор",
                Timer => "Таймер сна",
                Menu => "Настройки",
                _ => "",
            };
            if matches!(self.m.page, Queue | Wave) {
                let wave = *self.m.page == Wave;
                let sub = if wave {
                    "Настрой свою подборку".to_string()
                } else {
                    format!("Треков · {}", self.m.db.queue.ids.len())
                };
                self.text([20., y, w - 142., 27.], title, 24., 0.4, WHITE);
                self.text([20., y + 27., w - 142., 17.], sub, 13., 0., SOFT);
                if wave {
                    self.icon(
                        [w - 110., y, 44., 44.],
                        "arrow.counterclockwise",
                        17.,
                        WHITE,
                        ResetWave,
                        "Сбросить",
                    )
                } else {
                    self.icon(
                        [w - 110., y, 44., 44.],
                        "moon.zzz",
                        19.,
                        WHITE,
                        Go(Timer),
                        "Таймер сна",
                    )
                }
                self.icon([w - 60., y, 44., 44.], "xmark", 18., WHITE, Back, "Закрыть");
                return;
            }
            if *self.m.page==Services {
                self.panel([w/2.-28.,y-4.,56.,4.],2.,0xffffff66,0);
                return;
            }
            if self.m.page.settings() {
                let x = if *self.m.page == Menu {
                    20.
                } else {
                    self.icon(
                        [10., y, 44., 44.],
                        "chevron.left",
                        19.,
                        WHITE,
                        Back,
                        "Назад",
                    );
                    58.
                };
                self.text([x, y, w - x - 60., 44.], title, 21., 0.4, WHITE);
                self.icon(
                    [w - 56., y, 44., 44.],
                    "xmark",
                    17.,
                    WHITE,
                    CloseSettings,
                    "Закрыть настройки",
                );
                return;
            }
            if matches!(self.m.page, Replacement(_) | Sound(_) | Moments(_)) {
                self.text([22., y, w - 92., 44.], title, 22., 0.4, WHITE);
                self.panel([w - 55., y + 5., 34., 34.], 17., PANEL, 0);
                self.icon([w - 60., y, 44., 44.], "xmark", 15., WHITE, Back, "Закрыть");
                return;
            }
            if matches!(self.m.page, Stories(_) | StoryPicker) {
                self.text([22., y, w - 92., 44.], title, 19., 0.35, WHITE);
                self.icon(
                    [w - 60., y, 44., 44.],
                    "xmark.circle.fill",
                    24.,
                    SOFT,
                    Back,
                    "Закрыть",
                );
                return;
            }
            if matches!(
                self.m.page,
                Account | Widgets | Daily | Artists | Smart | Timer | Identity
            ) {
                if w < 390. && !matches!(self.m.page, Account | Daily) {
                    self.text([18., y, w - 128., 44.], title, 18., 0.3, WHITE);
                } else {
                    self.center([105., y, w - 210., 44.], title, 18., 0.3, WHITE);
                }
                let f = [w - 102., y, 84., 44.];
                self.panel(f, 22., GLASS, 0xffffff22);
                self.center(f, "Готово", 15., 0.3, WHITE);
                self.tap(f, Back, "Готово");
                return;
            }
            if *self.m.page == Library {
                self.icon(
                    [18., y, 44., 44.],
                    "gearshape",
                    21.,
                    WHITE,
                    Go(Menu),
                    "Настройки",
                )
            } else {
                self.icon(
                    [10., y, 44., 44.],
                    "chevron.left",
                    20.,
                    WHITE,
                    Back,
                    "Назад",
                )
            }
            if matches!(self.m.page, Likes | List(_) | History | Lists | Downloads) {
                if *self.m.page == Lists && self.m.connected {
                    self.icon(
                        [w - 58., y, 44., 44.],
                        "plus",
                        21.,
                        WHITE,
                        Go(Editor(None, false)),
                        "Новый плейлист",
                    )
                }
                self.text([58., y, w - 120., 44.], "Медиатека", 16., 0.2, SOFT);
                return;
            }
            self.center([57., y, w - 114., 44.], title, 20., 0.3, WHITE);
            if let Artist(name) = self.m.page {
                let saved = self.m.db.artists.contains(name);
                self.icon(
                    [w - 54., y, 44., 44.],
                    if saved { "heart.fill" } else { "heart" },
                    21.,
                    if saved { PINK } else { WHITE },
                    FavoriteArtist(name.clone()),
                    if saved {
                        "Убрать исполнителя из избранного"
                    } else {
                        "В избранные исполнители"
                    },
                );
            } else if *self.m.page == Library {
                self.icon(
                    [w - 64., y, 44., 44.],
                    "line.3.horizontal",
                    24.,
                    WHITE,
                    Go(Services),
                    "Меню",
                );
            } else if !self.m.page.modal() {
                self.icon(
                    [w - 54., y, 44., 44.],
                    "line.3.horizontal",
                    21.,
                    WHITE,
                    Go(Services),
                    "Меню",
                )
            }
        }
    }
    fn dock(&mut self, bottom: f64, compact: bool) {
        let w = self.w;
        let h = if compact { 54. } else { 68. };
        let above = self.m.db.settings.tabs_above;
        let tab = if above {
            bottom - 50. - h
        } else {
            bottom - 46.
        };
        let slot = (w - 20.) / 3.;
        let selected = match self.m.page {
            Home | Wave => 0,
            Search => 1,
            _ => 2,
        };
        for (i, (page, icon, title)) in [
            (
                Home,
                if selected == 0 { "house.fill" } else { "house" },
                "Главная",
            ),
            (Search, "magnifyingglass", "Поиск"),
            (Library, "books.vertical", "Медиатека"),
        ]
        .into_iter()
        .enumerate()
        {
            self.icon(
                [10. + slot * i as f64, tab, slot, 46.],
                icon,
                if i == selected { 24. } else { 22. },
                if i == selected { WHITE } else { DIM },
                Go(page),
                title,
            );
        }
        let y = if above { bottom - h } else { tab - h - 4. };
        let cy = y + h / 2.;
        let panel = [16., y, w - 32., h];
        self.panel(panel, h / 2., 0xffffff13, 0xffffff45);
        let side = if compact { 34. } else { 42. };
        let id = self.m.db.queue.current();
        if id.is_none() {
            let x = 30. + side + 9.;
            let tw = w - x - 120.;
            self.cover([30., cy - side / 2., side, side], "", side * 0.29);
            self.text([x, cy - 19., tw, 20.], "Выбери трек", 14., 0.3, WHITE);
            self.text([x, cy + 2., tw, 17.], "Nightwell Music", 12., 0., SOFT);
        }
        self.tap(
            [16., y, w - 129., h],
            Go(if id.is_some() { Full } else { Catalog }),
            "Открыть плеер",
        );
        if let Some(id) = id {
            self.heart([w - 113., cy - 22., 44., 44.], id)
        }
        self.node([w - 64., cy - 18., 36., 36.], Item::Ring);
        self.play(
            [w - 68., cy - 22., 44., 44.],
            16.,
            WHITE,
            if id.is_some() { Toggle } else { StartWave },
        )
    }
    fn names(&self, id: &str) -> (String, String) {
        track_names(self.m.db, id)
    }
}
pub fn track_names(db: &MusicDb, id: &str) -> (String, String) {
    let Some(t) = db.tracks.get(id) else {
        return ("Без названия".into(), "Nightwell Music".into());
    };
    let mut title = t.title.trim();
    if let Some((base, ext)) = title.rsplit_once('.') {
        if ["mp3", "m4a", "wav", "flac", "aac", "ogg", "opus"]
            .contains(&ext.to_lowercase().as_str())
        {
            title = base.trim()
        }
    }
    let artist = t.artist.trim();
    for sep in [" - ", " — ", " – "] {
        if let Some((left, right)) = title.split_once(sep) {
            if left.trim().to_lowercase() == artist.to_lowercase() && !right.trim().is_empty() {
                title = right.trim();
                break;
            }
        }
    }
    (
        format!(
            "{}{}",
            title,
            if t.explicit == Some(true) {
                " 🅴"
            } else {
                ""
            }
        ),
        artist.into(),
    )
}
pub fn overlay_frame(page:&Page,width:f64,height:f64,top:f64,bottom:f64)->Option<Frame>{
 if !page.overlay(){return None;}
 let compact=height<510.;let w=(width-if *page==Services{16.}else{40.}).min(660.);let x=(width-w)/2.;
 let y=if compact{top+8.}else if *page==Services{height*0.47}else{top+64.};
 let end=if *page==Services{height-8.}else if compact{height-bottom-8.}else{height-bottom-70.};
 Some([x,y,w,(end-y).max(100.)])
}
pub fn scene(m: &Model<'_>, width: f64, height: f64, top: f64, bottom: f64) -> Scene {
    let compact = height < 510.;
    let overlay=overlay_frame(m.page,width,height,top,bottom);
    let w=overlay.map_or(width.min(700.),|f|f[2]);
    let x=(width-w)/2.;
    let top=overlay.map_or(top,|f|f[1]+12.);
    let bottom=overlay.map_or(bottom,|f|height-f[1]-f[3]+12.);
    let mut d = Draw {
        m,
        n: vec![],
        w,
        h: height,
        y: 0.,
    };
    let full = m.page.is_player();
    let dock = if full || m.page.modal() || !m.signed_in {
        0.
    } else if compact {
        108.
    } else {
        122.
    };
    let top = top + if full && !compact { 8. } else { 0. };
    d.top(top);
    if dock > 0. {
        d.dock(height - bottom, compact)
    }
    let mut fixed = std::mem::take(&mut d.n);
    for (f, _) in &mut fixed {
        f[0] += x
    }
    let start = top
        + if !m.signed_in {
            0.
        } else if *m.page==Services {20.} else if compact {
            46.
        } else {
            56.
        };
    let h = (height - bottom - start - dock).max(64.);
    d.h = h;
    let focus = m.db.queue.current();
    let ambient = matches!(m.page, Home | Full | Karaoke | Lyrics(_) | Track(_)) || !m.signed_in;
    if !m.notice.is_empty() && !full {
        d.center([14., d.y, w - 28., 32.], m.notice, 13., 0.15, 0xffcfbaff);
        d.y += 34.;
    }
    d.body();
    m.db.theme.apply(&mut d.n);
    m.db.theme.apply(&mut fixed);
    Scene {
        viewport: [x, start, w, h],
        fixed,
        content: d.n,
        height: d.y.max(h),
        background: focus.map(str::to_string),
        ambient,
    }
}

/// Only the Nightwell API receives session credentials. Known public CDNs
/// are loaded over HTTPS using an isolated session without a cookie jar.
pub fn artist_portrait_url(raw:&str)->Option<String>{
    use crate::api::ORIGIN;
    let raw=raw.trim();
    if raw.contains(['\\','@','#'])||raw.chars().any(|c|c.is_control()||c.is_whitespace()){return None;}
    if raw.starts_with('/')&&!raw.starts_with("//"){return Some(format!("{ORIGIN}{raw}"));}
    if raw.starts_with(&format!("{ORIGIN}/")){return Some(raw.into());}
    cover_url(raw)
}
pub fn cover_url(raw: &str) -> Option<String> {
    use crate::api::ORIGIN;
    let raw = raw.trim();
    if raw.contains(['\\', '@', '#']) || raw.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    if raw.starts_with("/api/") {
        return Some(format!("{ORIGIN}{raw}"));
    }
    if raw.starts_with(&format!("{ORIGIN}/api/")) {
        return Some(raw.into());
    }
    let host = raw.strip_prefix("https://")?.split_once('/')?.0;
    [
        "sndcdn.com",
        "mzstatic.com",
        "scdn.co",
        "ytimg.com",
        "audius.co",
        "audius.org",
        "yandex.net",
        "nightwell.fun",
    ]
    .iter()
    .any(|domain| host == *domain || host.ends_with(&format!(".{domain}")))
    .then(|| raw.into())
}

#[derive(Debug, Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Theme {
    #[default]
    Standard,
    Vice,
    Winter,
    Terminal,
}
impl Theme {
    pub fn name(self) -> &'static str {
        match self {
            Self::Standard => "Стандартная",
            Self::Vice => "Vice Nights",
            Self::Winter => "Winter Edition",
            Self::Terminal => "Terminal",
        }
    }
    pub fn accent(self) -> Color {
        match self {
            Self::Standard => WHITE,
            Self::Vice => 0xff54b1ff,
            Self::Winter => 0xe6ca96ff,
            Self::Terminal => 0x62ffc8ff,
        }
    }
    fn apply(self, nodes: &mut Nodes) {
        if self == Self::Standard {
            return;
        }
        for (_, item) in nodes {
            match item {
                Item::Panel(fill, r, border) => {
                    if self == Self::Terminal {
                        *r = r.min(4.0)
                    }
                    if *fill == WHITE {
                        *fill = self.accent()
                    }
                    if *border != 0 {
                        *border = (self.accent() & 0xffffff00) | (*border & 255)
                    }
                }
                Item::Text(_, size, _, c, _) if *size >= 20. && *c == WHITE => {
                    *c = if self == Self::Vice {
                        0xffc457ff
                    } else {
                        self.accent()
                    }
                }
                Item::Symbol(_, _, c) if *c == WHITE => *c = self.accent(),
                Item::Cover(_, r) if self == Self::Terminal => *r = 3.,
                _ => {}
            }
        }
    }
}

#[derive(Default, Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum SwipeUp {
    #[default]
    ShareTrack,
    ShowQueue,
    Text,
    Favorite,
    Audio,
    SleepTimer,
    Disabled,
}
impl SwipeUp {
    pub const OPTIONS: [(Self, &'static str, &'static str); 7] = [
        (Self::ShareTrack, "square.and.arrow.up", "Поделиться"),
        (Self::ShowQueue, "list.bullet", "Очередь"),
        (Self::Text, "text.bubble", "Текст песни"),
        (Self::Favorite, "heart", "В избранное / убрать"),
        (Self::Audio, "slider.vertical.3", "Звук трека"),
        (Self::SleepTimer, "moon.zzz", "Таймер сна"),
        (Self::Disabled, "nosign", "Ничего не делать"),
    ];
    pub fn action(self, id: &str) -> Option<Action> {
        Some(match self {
            Self::ShareTrack => Share(id.into()),
            Self::ShowQueue => Go(Queue),
            Self::Text => ToggleLyrics,
            Self::Favorite => Like(id.into()),
            Self::Audio => Go(Sound(id.into())),
            Self::SleepTimer => Go(Timer),
            Self::Disabled => return None,
        })
    }
}
