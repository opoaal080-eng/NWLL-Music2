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
    Likes,
    Lists,
    Editor(Option<String>, bool),
    RemoveImport(String),
    List(String),
    Search,
    Wave,
    Downloads,
    Queue,
    SaveQueue,
    ClearQueue,
    Track(String),
    Lyrics(String),
    Add(String),
    Account,
    Services,
    Widgets,
    RevokeWidgets,
    Subscription,
    Features,
    Together,
    TransferList,
    Equalizer,

    Customize,
    Playback,
    Updates,
    About,
    Support,
    Compose,
    Ticket(String),
    Devices,
    ConfirmAccess(crate::access::Change),
    Identity,
    Stories(usize),
    StoryPicker,
    Daily,
    Selection(String),
    Mix(std::sync::Arc<HomeMix>),
    Smart,
    Rule(String),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LibraryTransition {
    Standard,
    RevealLikes,
    RevealSection,
    RevealProfile,
    DismissSheet,
}

impl Page {
    pub fn library_transition(&self, destination: &Self) -> LibraryTransition {
        match (self, destination) {
            (Home | Search, Account) => LibraryTransition::RevealProfile,
            (Library, Likes) => LibraryTransition::RevealLikes,
            (Library, Lists | Downloads | Daily | Smart | History | Artists) => {
                LibraryTransition::RevealSection
            }
            (source, target)
                if (source == &Services || source.settings())
                    && (target.collection() || matches!(target, Library | Lists | Catalog)) =>
            {
                LibraryTransition::DismissSheet
            }
            _ => LibraryTransition::Standard,
        }
    }

    /// The services sheet is transient. Selecting an action replaces it,
    /// preserving the caller and its scroll position as the back destination.
    pub fn record_navigation(
        &self,
        offset: usize,
        destination: &Self,
        stack: &mut Vec<(Page, usize)>,
    ) {
        if matches!(destination, Home | Search | Library) {
            stack.clear()
        } else if self != destination && *self != Services {
            if stack.len() >= 32 {
                stack.remove(0);
            }
            stack.push((self.clone(), offset))
        }
    }
    pub fn playback_source<'a>(&'a self, db: &'a MusicDb) -> &'a str {
        match self {
            Library | Likes => "Избранное",
            Wave => "Твой ритм",
            List(id) => db
                .lists
                .iter()
                .find(|p| &p.id == id)
                .map_or("", |p| &p.name),
            Mix(mix) => &mix.name,
            Selection(id) => db
                .daily
                .playlists
                .iter()
                .find(|p| &p.id == id)
                .map_or("", |p| &p.name),
            Rule(id) => db
                .session
                .smart
                .iter()
                .find(|p| &p.id == id)
                .map_or("", |p| &p.name),
            Queue => db.queue.source_name(),
            _ => "",
        }
    }
    pub fn scroll_title_visible(
        &self,
        offset: f64,
        artist_bottom: Option<f64>,
        visible: bool,
    ) -> bool {
        match self {
            Artist(_) => artist_bottom.is_some_and(|bottom| offset >= bottom),
            Likes | List(_) | Mix(_) | Selection(_) => offset >= 12. || (visible && offset > 0.5),
            _ => false,
        }
    }
    pub fn compact_rows(&self) -> bool {
        matches!(self, Likes | List(_) | Artist(_) | Selection(_) | Mix(_))
    }
    pub fn backdrop_lighting(&self) -> Option<crate::palette::Placement> {
        use crate::palette::Placement::*;
        match self {
            Home => Some(Perimeter),
            Search | Library | Lists => Some(Top),
            _ if self.collection() => Some(Top),
            _ if self.is_player() => Some(Bottom),
            _ => None,
        }
    }
    pub fn collection(&self) -> bool {
        matches!(
            self,
            Likes | History | List(_) | Artist(_) | Downloads | Selection(_) | Mix(_) | Rule(_)
        )
    }
    pub fn support_panel(&self) -> bool {
        matches!(self, Support | Compose | Ticket(_))
    }
    pub fn tall_sheet(&self) -> bool {
        self.profile_sheet() || *self == TransferList
    }
    pub fn profile_sheet(&self) -> bool {
        matches!(self, Widgets | Identity)
    }
    pub fn settings(&self) -> bool {
        matches!(self, Menu | Themes | Customize | Playback | Updates | About | Swipes)
    }
    pub fn modal(&self) -> bool {
        self.settings()
            || matches!(
                self,
                Account
                    | Services
                    | Widgets
                    | RevokeWidgets
                    | Subscription
                    | Features
                    | Together
                    | TransferList
                    | Equalizer
                    | Support
                    | Compose
                    | Ticket(_)
                    | Devices
                    | ConfirmAccess(_)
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
                    | SaveQueue
                    | ClearQueue
                    | Queue
            )
    }
    pub fn is_player(&self) -> bool {
        matches!(self, Self::Full | Self::Karaoke)
    }
}
#[derive(Clone, Debug)]
pub enum Action {
    Coach(bool),
    HomeFilterChoice(HomeFilter),
    PlayShelf(std::sync::Arc<HomeMix>, usize),
    Help(crate::support::Command),
    ThemeChoice(Theme),
    Back,
    CloseSettings,
    CheckUpdate,
    InstallLocal,
    RenewLocal,
    SetupLocal,
    DownloadUpdate,
    ShareUpdate,
    SaveNickname,
    RefreshAccess,
    AccessChange(crate::access::Change),
    ShareInvitation,
    Quality(usize),
    Mark(String),
    PlayMoment(String, u64),
    RemoveMoment(String, u64),
    PickAvatar,
    FavoriteArtist(String),
    RefreshDaily,
    SaveSelection(String),
    Preference(Setting),
    WidgetClaim,
    WidgetRevoke,
    WidgetRefresh,
    PremiumRefresh,
    InviteRoom,
    ManagePremium,
    RoomCommand(&'static str),
    Room(bool),
    LeaveRoom,
    SendToRoom,
    ImportList,
    TransferCommand(crate::transfer::Command),
    GlobalSound,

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
    BeatFlash,
    FlashMenu,
    SetFlashMode(crate::beat::Mode),
    SoundPreset(usize),
    SetRoom(Option<crate::dsp::RoomKind>),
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
    TrackOptions,
    ShuffleCollection,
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
    RetryDownloads,
    IdentitySource(bool),
    IdentityPeriod(usize),
    StoryPeriod(usize),
    StoryPage(usize),
    SelectCards(u8),
    ExportCards,
    ConfirmImportRemoval(String),
    ShareCollection,
    ShareHosted(Option<String>),
    SelectTracks,
    ToggleTrack(String),
    ToggleVisible,
    SelectedMenu,
    PlaySelected(bool),
    DownloadSelected,
    AddSelected(String),
    QueueMenu,
    EditQueue,
    ConfirmQueueSave,
    ConfirmQueueClear,
    MoveNext(usize, String),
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
    Remove(usize, String),
    Like(String),
    Download(String),
    Delete(String),
    Hide(String),
}
use Action::*;
use Page::*;
#[derive(Clone, Copy, Debug)]
pub enum Setting {
    Depth,
    Clean,
    Seamless,
    SpatialAudio,
    Cards,
    HomeLyrics,
    InlineLyrics,
    Kinetic,
    LyricGlow,
    AutoDownload,
}
mod access;
mod batch;
mod browse;
mod identity;
pub(crate) use screens::count as track_count;
mod rows;
pub use rows::Rows;
mod home;
mod panels;
mod personal;
pub use home::*;
mod player;
mod preferences;
mod replacement;
mod services;
pub use player::{mini_page, page_stride, LyricStyle, MiniPage, PlayerArt};
mod screens;
mod support;
mod transfer;

// All geometry is in iOS points. The scroll view and persistent chrome
// have independent coordinate spaces and hit targets.
pub type Frame = [f64; 4];
// Use the live, scrolled position. A circle inside the final mask must
// cover even the corner diagonally opposite a tile on the last row.
fn reveal_scale([x, y, w, h]: Frame, width: f64, height: f64, radius: f64) -> f64 {
    let (cx, cy) = (x + w / 2., y + h / 2.);
    let distance = cx.max(width - cx).hypot(cy.max(height - cy));
    distance / (radius * w.min(h).max(1.))
}
pub fn heart_reveal_scale(frame: Frame, width: f64, height: f64) -> f64 {
    reveal_scale(frame, width, height, 0.2)
}
pub fn section_reveal_scale(frame: Frame, width: f64, height: f64) -> f64 {
    reveal_scale(frame, width, height, 0.48)
}

pub type Color = u32; // RRGGBBAA
const TRACK_HEART_SIZE: f64 = 21.;
// The backdrop keeps the same blur strength independently of the clear player.
pub const MINI_BLUR_MASK: Color = 0xffffff1f;
// Preserve more of the scrolling row near the top edge, then fade the
// lettering before it crosses the mini player's two lines of text.
pub const MINI_ROW_MASK: [Color; 7] = [
    0xffffffff, 0xffffffdb, 0xffffff75, 0xffffff40, 0xffffff25, 0xffffff10, 0xffffff00,
];
pub const DOCK_BASE: Color = 0x101010ff;
// Reach the solid neutral background only at the bottom of the capsule.
pub const DOCK_BLEND: [Color; 5] = {
    let rgb = DOCK_BASE & 0xffffff00;
    [rgb, rgb | 0x10, rgb | 0x42, rgb | 0xac, DOCK_BASE]
};
// Neutral tint, from clear at the mini player's center to 40% at the safe edge.
pub const DOCK_GRADIENT: [Color; 5] = [0x1c1c1c00, 0x1c1c1c10, 0x1c1c1c33, 0x1c1c1c56, 0x1c1c1c66];
const WHITE: Color = 0xffffffff;
const SOFT: Color = 0xffffffac;
const DIM: Color = 0xffffff79;
const PANEL: Color = 0xffffff10;
const GLASS: Color = 0xffffff19;
const PINK: Color = 0xff648aff;
const INK: Color = 0x15151aff;
// Swift uses a dotless i followed by a separately colored combining dot.
pub const WORDMARK: &str = "Nı\u{0307}ghtwell";
pub const DOT_INDEX: usize = 2; // UTF-16 index for NSAttributedString
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionDot {
    Online,
    Limited,
    Offline,
    Checking,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackState {
    Playing,
    Paused,
}
#[derive(Debug)]
pub enum Item {
    CoachSpot(Frame),
    HomeFilters(HomeFilter),
    HomeShelf(HomeShelf),
    Wordmark(ConnectionDot),
    TrackOutline(TrackState),
    Rows(Rows),
    PlayedRows(Rows, Vec<usize>),
    Panel(Color, f64, Color),
    ThemeArt(Theme, bool),
    Logo,
    FavoriteHeart,
    SectionIcon(Page, &'static str, f64),
    Adjust(crate::preferences::Slider),
    Value(String, f64, Color),
    DockShade { blend: f64 },
    LibraryIcon(Color),
    MiniBackdropBlur,
    MiniPlayerOutline,
    ScrollTitle(String),
    Spinner,
    Deck,
    Text(String, f64, f64, Color, bool),
    Symbol(&'static str, f64, Color),
    Cover(String, f64),
    Tap(Action, String),
    Input(&'static str, String, bool),
    TextArea(String, bool),
    Story(crate::identity::Card),
    Fragment,
    Parameter(crate::personal::Parameter),
    Timeline,
    SleepClock,
    Ring,
    Time(bool),
    LiveLine,
    InlineLyric(PlayerArt),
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
    pub playback: &'a crate::live::Replica,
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
impl Model<'_> {
    pub fn connection_dot(&self) -> ConnectionDot {
        if self.db.session.access.limited {
            ConnectionDot::Limited
        } else if self.db.session.api_offline {
            ConnectionDot::Offline
        } else if self.connected {
            ConnectionDot::Online
        } else if self.busy {
            ConnectionDot::Checking
        } else {
            ConnectionDot::Offline
        }
    }

    pub fn track_state(&self, id: &str, index: usize) -> Option<TrackState> {
        if *self.page == Queue && index != self.db.queue.index {
            return None;
        }
        match self.active_track() {
            Some(active) => (active == id).then_some(TrackState::Playing),
            None => (self.db.queue.current() == Some(id)).then_some(TrackState::Paused),
        }
    }

    /// Only the active device can supply a title or a collection name.
    pub fn active_track(&self) -> Option<&str> {
        if let Some(remote) = self.playback.remote() {
            return Some(&remote.track_id);
        }
        self.db.queue.current().filter(|_| self.playing)
    }

    pub fn playing_caption(&self) -> Option<String> {
        let id = self.active_track()?;
        if let Some(caption) = self.playback.source_caption(&self.db.queue, self.playing) {
            return Some(caption);
        }
        let track = self.db.tracks.get(id)?;
        if track.title.trim().is_empty() {
            return None;
        }
        let (title, artist) = track_names(self.db, id);
        Some(if artist.is_empty() {
            format!("Играет {title}")
        } else {
            format!("Играет {title} · {artist}")
        })
    }

    pub fn device_track(&self, device: &crate::access::Device) -> Option<&str> {
        let active = match self.playback.remote() {
            Some(remote) => !device.current && device.id == remote.id,
            None => device.current,
        };
        if !active || device.blocked {
            return None;
        }
        self.active_track()
    }
}
pub struct Scene {
    /// Initial scroll position keeps the current song visible below the most recent ones.
    pub queue_focus: Option<f64>,
    pub sheet: Option<Frame>,
    pub viewport: Frame,
    pub fixed: Nodes,
    pub content: Nodes,
    pub height: f64,
    pub background: Option<String>,
    pub ambient: bool,
}
struct Draw<'a> {
    queue_focus: Option<f64>,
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
    fn heart(&mut self, f: Frame, id: &str, filled_color: Color, size: f64) {
        let liked = self.m.db.likes.iter().any(|s| s == id);
        self.icon(
            f,
            if liked { "heart.fill" } else { "heart" },
            size,
            if liked { filled_color } else { WHITE },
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
        self.node([20., y + 1., 42., 42.], Item::Logo);
        self.node(
            [71., y - 2., self.w - 182., 30.],
            Item::Wordmark(self.m.connection_dot()),
        );
        self.text(
            [71., y + 28., self.w - 174., 17.],
            "M U S I C",
            12.,
            0.1,
            SOFT,
        );
        if self.m.signed_in {
            self.tap([16., y, self.w - 134., 44.], Go(Home), "На главную")
        }
    }
    fn top(&mut self, y: f64) {
        let w = self.w;
        if !self.m.signed_in {
            return;
        }
        if matches!(self.m.page, Home | Search) {
            self.logo(y);
            let f = [w - 64., y, 44., 44.];
            self.node(f, Item::Avatar);
            self.tap(f, Go(Account), "Профиль");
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
            self.node([72., y, w - 144., 44.], Item::Route);
            if !self.m.notice.is_empty() {
                self.center(
                    [72., y + 23., w - 144., 20.],
                    self.m.notice,
                    12.,
                    0.12,
                    SOFT,
                );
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
                SaveQueue => "Сохранить очередь",
                ClearQueue => "Очистить очередь?",
                Track(_) => "Трек",
                Moments(_) => "Моменты",
                Replacement(_) => "Найти замену",
                Sound(_) => "Звук трека",
                Lyrics(_) => "Текст песни",
                Add(_) => "В плейлист",
                Account => "Профиль",
                Services | Subscription => return,
                Widgets => "Виджеты",
                RevokeWidgets => "Отозвать доступ?",
                Features => "Функции Premium",
                Together => "Слушать вместе",
                TransferList if self.m.db.session.services.import.manual.is_some() => {
                    "Найти вручную"
                }
                TransferList => "Перенос",
                Equalizer => "Общий эквалайзер",
                Support => "Поддержка",
                Compose => "Новое обращение",
                Ticket(_) => "Обращение",
                Devices => "Устройства и семья",
                ConfirmAccess(_) => "Подтверждение",
                Identity | Stories(_) => "Music Identity",
                StoryPicker => "Выбрать карточки",
                Daily => "Подборки",
                Smart => "Умные плейлисты",
                Mix(mix) => &mix.name,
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
                Updates => "Обновления",
                About => "О приложении",
                Themes => "Темы",
                Swipes => "Свайп вверх в плеере",
                RepeatCount(_) => "Умный повтор",
                Timer => "Таймер сна",
                Menu => "Настройки",
                _ => "",
            };
            if *self.m.page == TransferList {
                self.center([105., y, w - 210., 44.], title, 17., 0.3, WHITE);
                let f = [w - 113., y, 96., 44.];
                self.panel(f, 22., GLASS, 0xffffff22);
                self.center(f, "Закрыть", 16., 0.23, WHITE);
                self.tap(f, Back, "Закрыть");
                return;
            }
            if self.m.page.support_panel() {
                let back = *self.m.page != Support;
                let x = if back { 58. } else { 20. };
                if back {
                    self.icon(
                        [10., y, 44., 44.],
                        "chevron.left",
                        19.,
                        WHITE,
                        Back,
                        "К списку обращений",
                    )
                }
                self.text(
                    [x, y, w - x - 58., 44.],
                    title,
                    if w < 360. { 18. } else { 21. },
                    0.4,
                    WHITE,
                );
                self.icon(
                    [w - 56., y, 44., 44.],
                    "xmark",
                    17.,
                    WHITE,
                    Help(crate::support::Command::Close),
                    "Закрыть поддержку",
                );
                return;
            }
            if *self.m.page == Devices {
                for (x, icon, action, label) in [
                    (18., "chevron.left", Back, "Назад"),
                    (
                        w - 64.,
                        "arrow.clockwise",
                        RefreshAccess,
                        "Обновить устройства и семью",
                    ),
                ] {
                    let f = [x, y, 46., 46.];
                    self.panel(f, 23., GLASS, 0xffffff22);
                    if matches!(action, RefreshAccess)
                        && (self.m.db.session.access.busy() || self.m.busy || !self.m.signed_in)
                    {
                        self.symbol(f, icon, 18., DIM)
                    } else {
                        self.icon(f, icon, 18., WHITE, action, label)
                    }
                }
                self.center(
                    [66., y, w - 132., 44.],
                    title,
                    if w < 360. { 15. } else { 18. },
                    0.32,
                    WHITE,
                );
                return;
            }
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
                        "ellipsis",
                        19.,
                        WHITE,
                        QueueMenu,
                        "Действия с очередью",
                    )
                }
                self.icon([w - 60., y, 44., 44.], "xmark", 18., WHITE, Back, "Закрыть");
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
                if w < 390.
                    && !self.m.page.profile_sheet()
                    && !matches!(self.m.page, Account | Daily)
                {
                    self.text([18., y, w - 128., 44.], title, 18., 0.3, WHITE);
                } else {
                    let inset = if self.m.page.profile_sheet() {
                        102.
                    } else {
                        105.
                    };
                    let size = if self.m.page.profile_sheet() {
                        17.
                    } else {
                        18.
                    };
                    self.center([inset, y, w - 2. * inset, 44.], title, size, 0.3, WHITE);
                }
                let f = if self.m.page.profile_sheet() {
                    [w - 103., y, 86., 44.]
                } else {
                    [w - 106., y, 88., 44.]
                };
                self.panel(f, 22., GLASS, 0xffffff22);
                self.center(f, "Готово", 15., 0.3, WHITE);
                self.tap(f, Back, "Готово");
                return;
            }
            if matches!(self.m.page, Likes | List(_)) {
                self.icon(
                    [20., y, 44., 44.],
                    "chevron.left",
                    20.,
                    WHITE,
                    Back,
                    "Назад",
                );
                self.settings_gear(66., y);
                self.icon(
                    [w - 64., y, 44., 44.],
                    "line.3.horizontal",
                    23.,
                    WHITE,
                    Go(Services),
                    "Дополнительно",
                );
                let name = self.m.page.playback_source(self.m.db);
                self.node([110., y, w - 220., 44.], Item::ScrollTitle(name.into()));
                return;
            }
            if *self.m.page == Library {
                self.settings_gear(20., y)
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
            if matches!(self.m.page, History | Lists | Downloads) {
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
            let header = [57., y, w - 114., 44.];
            if matches!(self.m.page, Mix(_) | Selection(_)) {
                self.node(
                    header,
                    Item::ScrollTitle(self.m.page.playback_source(self.m.db).into()),
                );
                return;
            }
            if let Artist(name) = self.m.page {
                self.node(header, Item::ScrollTitle(name.clone()));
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
                return;
            }
            self.center(header, title, 20., 0.3, WHITE);
            if *self.m.page == Library {
                self.icon(
                    [w - 64., y, 44., 44.],
                    "line.3.horizontal",
                    21.,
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
                    Go(Menu),
                    "Меню",
                )
            }
        }
    }
    fn update_dot(&mut self, x: f64, y: f64) {
        self.panel([x - 5., y - 5., 10., 10.], 5., 0xff453aff, 0);
    }
    fn settings_gear(&mut self, x: f64, y: f64) {
        let available = self.m.db.session.update.has_update();
        self.icon(
            [x, y, 44., 44.], "gearshape", 21., WHITE, Go(Menu),
            if available { "Настройки, доступно обновление" } else { "Настройки" },
        );
        if available {
            self.update_dot(x + 33., y + 11.);
        }
    }
    fn dock(&mut self, bottom: f64, h: f64) {
        let w = self.w;
        let tab = bottom - 46.;
        let y = tab - h - 7.;
        let cy = y + h / 2.;
        let panel = [16., y, w - 32., h];
        // Home has no scrolling rows to obscure. Leave the entire capsule
        // clear and start the tab gradient at its lower edge.
        let home = *self.m.page == Home;
        if !home && self.m.db.theme != Theme::Terminal {
            self.node(panel, Item::MiniBackdropBlur);
        }
        let blend = if home { 0. } else { h / 2. };
        let start = y + h - blend;
        self.node([0., start, w, self.h - start], Item::DockShade { blend });
        let slot = (w - 16.) / 3.;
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
        ]
        .into_iter()
        .enumerate()
        {
            self.icon(
                [8. + slot * i as f64, tab, slot, 46.],
                icon,
                if i == selected { 24. } else { 22. },
                if i == selected { WHITE } else { DIM },
                Go(page),
                title,
            );
        }
        let library = [8. + slot * 2., tab, slot, 46.];
        let tint = if selected == 2 { WHITE } else { DIM };
        self.node(library, Item::LibraryIcon(tint));
        if self.m.db.session.update.has_update() && !matches!(self.m.page, Library | Likes | List(_)) {
            self.update_dot(library[0] + slot / 2. + 13., tab + 11.);
            self.tap(library, Go(Library), "Медиатека, доступно обновление");
        } else {
            self.tap(library, Go(Library), "Медиатека");
        }
        self.node(panel, Item::MiniPlayerOutline);
        let compact = panel[2] < 350. || h < 60.;
        let play_x = w - if h < 60. { 52. } else { 54. };
        let like_x = play_x - if compact { 46. } else { 51. };
        let side = if h < 60. { 34. } else { 42. };
        let id = self.m.db.queue.current();
        if id.is_none() {
            let x = 30. + side + 7.;
            let tw = play_x - x - 34.;
            self.cover([30., cy - side / 2., side, side], "", side * 0.29);
            self.text(
                [x, cy - 20., tw, 20.],
                "Выбери трек",
                if compact { 12. } else { 14. },
                0.3,
                WHITE,
            );
            self.text(
                [x, cy + 1., tw, 18.],
                "Nightwell Music",
                if compact { 10. } else { 12. },
                0.,
                SOFT,
            );
        }
        self.tap(
            [16., y, like_x - 38., h],
            Go(if id.is_some() { Full } else { Catalog }),
            "Открыть плеер",
        );
        if let Some(id) = id {
            self.heart([like_x - 22., cy - 22., 44., 44.], id, WHITE, 19.)
        }
        let play = [play_x - 22., cy - 22., 44., 44.];
        self.node(play, Item::Ring);
        self.play(
            play,
            17.,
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
pub fn scene(m: &Model<'_>, width: f64, height: f64, top: f64, bottom: f64) -> Scene {
    let compact = height < 510.;
    let full = m.page.is_player();
    let sheet = if m.page.support_panel() {
        let landscape = width > height;
        let safe_height = height - top - bottom;
        let h = (safe_height * if landscape { 0.94 } else { 0.88 }).min(618.);
        let w = if landscape {
            (width - 28.).min(760.)
        } else {
            (width - 40.).min(600.)
        };
        Some([(width - w) / 2., top + (safe_height - h) / 2., w, h])
    } else if m.page.settings() {
        let w = (width - 40.).min(520.);
        let y = if compact {
            top + 6.
        } else {
            (top + 67.).min(height * 0.17)
        };
        let end = if compact {
            height - bottom
        } else {
            height - (bottom + 69.).min(height * 0.14)
        };
        Some([(width - w) / 2., y, w, end - y])
    } else if m.page.tall_sheet() {
        let w = width.min(700.);
        let y = if compact { top } else { (top - 4.).max(12.) };
        Some([(width - w) / 2., y, w, height - y])
    } else if matches!(m.page, Services | Subscription) {
        let w = (width - 16.).min(510.);
        let goal: f64 = if *m.page == Subscription { 380. } else { 446. };
        let h = goal.min(height - top - 12.);
        Some([(width - w) / 2., height - h - 8., w, h])
    } else {
        None
    };
    let w = sheet.map_or(width.min(700.), |f| f[2]);
    let x = (width - w) / 2.;
    let capsule_height = if compact { 54. } else { 68. };
    let dock = if full || m.page.modal() || !m.signed_in {
        0.
    } else {
        capsule_height + 53.
    };
    let mut d = Draw {
        queue_focus: None,
        m,
        n: vec![],
        w,
        h: height,
        y: 0.,
    };
    let top = if let Some(f) = sheet {
        f[1] + if m.page.tall_sheet() { 16. } else { 12. }
    } else if compact {
        top
    } else if full || matches!(m.page, Account | Devices) {
        top + 8.
    } else {
        top + 5.
    };
    d.top(top);
    let over_list =
        dock > 0. && (m.page.collection() || matches!(m.page, Library | Search | Catalog | Lists));
    let underlap = if over_list { capsule_height } else { 0. };
    if dock > 0. {
        d.dock(
            height - bottom + if compact { 0. } else { 6. },
            capsule_height,
        )
    }
    let mut fixed = std::mem::take(&mut d.n);
    for (f, item) in &mut fixed {
        if matches!(item, Item::DockShade { .. }) {
            f[2] = width;
        } else {
            f[0] += x;
        }
    }
    let start = top
        + if !m.signed_in {
            0.
        } else if matches!(m.page, Services | Subscription) {
            5.
        } else if m.page.settings() || m.page.support_panel() {
            52.
        } else if m.page.tall_sheet() {
            55.
        } else if compact {
            46.
        } else if matches!(m.page, Home | Search | Library) {
            62.
        } else if matches!(m.page, Account | Devices | Identity | Widgets) {
            58.
        } else {
            56.
        };
    let end = sheet.map_or(
        height - bottom - dock + if !compact && dock > 0. { 6. } else { 0. },
        |f| f[1] + f[3] - if m.page.tall_sheet() { bottom } else { 0. },
    );
    let h = (end - start).max(64.);
    d.h = h;
    let focus = match m.page {
        Track(id) | Replacement(id) | Sound(id) | Moments(id) | Lyrics(id) => Some(id.as_str()),
        _ => m.db.queue.current(),
    };
    let ambient = matches!(m.page, Home | Full | Karaoke | Lyrics(_) | Track(_)) || !m.signed_in;
    if !m.notice.is_empty() && !full {
        d.center([14., d.y, w - 28., 32.], m.notice, 13., 0.15, 0xffcfbaff);
        d.y += 34.;
    }
    d.body();
    m.db.theme.apply(&mut d.n);
    m.db.theme.apply(&mut fixed);
    // Extend the scroll view behind the mini player. The same extra space after
    // the final row keeps its resting position above the mini player.
    Scene {
        queue_focus: d.queue_focus,
        sheet,
        viewport: [x, start, w, h + underlap],
        fixed,
        content: d.n,
        height: (d.y
            + if sheet.is_some() && *m.page != Subscription {
                22.
            } else {
                0.
            })
        .max(h)
            + underlap,
        background: focus.map(str::to_string),
        ambient,
    }
}

/// Only the Nightwell API receives session credentials. Known public CDNs
/// are loaded over HTTPS using an isolated session without a cookie jar.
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
    if host.contains('?') {
        return None;
    }
    [
        "dzcdn.net",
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
    pub fn heading_color(self) -> Color {
        if self == Self::Vice {
            0xffc457ff
        } else {
            self.accent()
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
                    *c = self.heading_color()
                }
                Item::Symbol("heart" | "heart.fill", TRACK_HEART_SIZE | 19., _) => {}
                Item::Symbol(_, _, c) | Item::LibraryIcon(c) if *c == WHITE => *c = self.accent(),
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
pub mod coach;
