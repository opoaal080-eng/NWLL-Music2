use super::*;
/// UIKit snaps to its viewport width. Include the gutter in that width
/// while retaining the original artwork size inside each page.
pub fn page_stride(width: f64, mini: bool) -> f64 {
    if mini {
        width
    } else {
        width + 12.
    }
}

/// The horizontal pager supplies gesture progress only. Keep the whole
/// thumbnail inside the capsule even halfway between two pages.
pub struct MiniPage {
    pub artwork: Frame,
    pub text_window: Frame,
    pub text_x: f64,
    pub opacity: f64,
}

pub fn mini_page(width: f64, height: f64, distance: f64, reduced: bool) -> MiniPage {
    let side = if height < 60. { 34. } else { 42. };
    let text_width = (width - side - 29.).max(0.);
    let d = distance.clamp(-1., 1.);
    let t = d.abs();
    let shift = if reduced { 0. } else { d };
    MiniPage {
        artwork: [14. + 5. * shift, (height - side) / 2., side, side],
        text_window: [side + 21., 0., text_width, height],
        text_x: shift * (text_width + 8.),
        opacity: 1. - t * t * (3. - 2. * t),
    }
}

/// HomeLyricLine uses the same rounded bold face in both lyrics modes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LyricStyle(pub f64);
impl LyricStyle {
    pub const HOME: Self = Self(22.);
    pub const INLINE: Self = Self(19.);
    pub const MIN_SCALE: f64 = 0.72;
    pub const LINES: isize = 2;

    pub fn spacing(kinetic: bool) -> f64 {
        if kinetic {
            4.
        } else {
            0.
        }
    }

    /// UIKit's single-line autosizing cannot reliably fit two lines.
    /// Measure only when the lyric changes, never as the highlight moves.
    pub fn fit(self, mut fits: impl FnMut(f64) -> bool) -> f64 {
        let mut high = self.0;
        if fits(high) {
            return high;
        }
        let mut low = high * Self::MIN_SCALE;
        for _ in 0..6 {
            let mid = (low + high) / 2.;
            if fits(mid) {
                low = mid;
            } else {
                high = mid;
            }
        }
        low
    }
}

/// The transport and track details stay in place as the lyric comes and goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayerArt {
    pub large: Frame,
    pub small: Frame,
    pub line: Frame,
}

impl PlayerArt {
    pub fn new([x, y, width, height]: Frame) -> Self {
        let square = |side: f64, reserved: f64| {
            [
                x + (width - side) / 2.,
                y + (height - side - reserved) / 2.,
                side,
                side,
            ]
        };
        let large = square(width.min(height) * 0.96, 0.);
        // Swift allows 62 pt before scaling, then centers a 6 pt gap and 54 pt line.
        let small = square(width.min((height - 62.).max(0.)) * 0.90, 60.);
        let line = [x + 8., small[1] + small[3] + 6., width - 16., 54.];
        Self { large, small, line }
    }

    pub fn frame(self, visible: bool) -> Frame {
        if visible {
            self.small
        } else {
            self.large
        }
    }
}

impl Draw<'_> {
    pub(super) fn home(&mut self) {
        let w = self.w;
        let h = self.h - self.y;
        let wide = w > h * 1.12 && h < 450.;
        let side = if wide { 68. } else { 88. };
        let current = self.m.db.queue.current().is_some();
        let x = (w - side) / 2.;
        let cy = self.y + h / 2. + if wide { -10. } else { 31. };
        let y = cy - side / 2.;
        let title = if self.m.db.theme == Theme::Terminal {
            "> Твой ритм"
        } else {
            "Твой ритм"
        };
        if wide {
            self.center([12., cy - 18., x - 24., 36.], title, 29., 0.4, WHITE);
            if current && !self.m.db.settings.hide_home {
                self.node([x + side + 12., cy - 35., x - 24., 70.], Item::LiveLine)
            }
        } else {
            self.center([10., y - 76., w - 20., 54.], title, 44., 0.4, WHITE);
            if current && !self.m.db.settings.hide_home && h > 370. {
                self.node([24., self.h - 78., w - 48., 60.], Item::LiveLine)
            }
        }
        let f = [x, y, side, side];
        self.panel(f, side / 2., 0xffffff09, 0);
        if self.m.wave_loading {
            self.node(f, Item::Spinner);
            self.center(
                [x - 21., y + side + 3., side + 42., 20.],
                "Подбираем…",
                12.,
                0.23,
                SOFT,
            )
        } else {
            self.play(
                f,
                if wide { 25. } else { 31. },
                WHITE,
                if current { Toggle } else { StartWave },
            )
        }
        self.symbol(
            [w / 2. - 16., self.h - 17., 32., 15.],
            "chevron.compact.up",
            15.,
            0xffffff66,
        );
        self.home_feed();
    }
    pub(super) fn full(&mut self) {
        let q = &self.m.db.queue;
        let Some(id) = q.current() else {
            self.center([0., 30., self.w, 50.], "Выбери трек", 21., 0.3, WHITE);
            return;
        };
        // Reserve every transport row first. The artwork takes only the remaining space.
        let (w, h) = (self.w, self.h);
        let wide = w > 500. && h < 480.;
        let compact = wide || h < 505.;
        let inset = if compact { 18. } else { 26. };
        let left = if wide { w * 0.43 + 10. } else { inset };
        let width = w - left - inset;
        let cx = left + width / 2.;
        let details = if compact { 52. } else { 58. };
        let seek = if compact { 44. } else { 50. };
        let button = if compact { 54. } else { 68. };
        let pill = if compact { 44. } else { 50. };
        let rows = details + seek + button + pill;
        let gap = if wide {
            ((h - rows - 8.) / 4.).clamp(0., 14.)
        } else if compact {
            8.
        } else {
            14.
        };
        let start = if wide {
            (h - rows - 3. * gap) / 2.
        } else {
            h - rows - 3. * gap - 4.
        };
        let box_w = if wide { left - 2. * inset } else { width };
        let box_h = if wide { h - 8. } else { start - gap };
        let art_y = if wide { 4. } else { 0. };
        let karaoke = *self.m.page == Karaoke;
        let lyrics = self.m.db.lyrics.get(id);
        let timed = lyrics.is_some_and(|l| !l.timed().is_empty());
        if karaoke {
            if timed {
                let n = if box_h >= 338. {
                    5
                } else if box_h >= 164. {
                    3
                } else {
                    1
                };
                let row = (box_h / (n as f64 + 0.55)).min(86.);
                let mut y = art_y + (box_h - row * (n as f64 + 0.55)).max(0.) / 2.;
                for rel in -(n / 2)..=n / 2 {
                    let height = if rel == 0 { row * 1.55 } else { row };
                    let f = [inset, y, box_w, height];
                    self.node(f, Item::LyricLine(rel));
                    self.tap(f, JumpLine(rel), "Перейти к строке");
                    y += height;
                }
            } else {
                let f = [inset, art_y, box_w, box_h];
                let text = lyrics
                    .and_then(|l| l.plain.as_deref())
                    .filter(|s| !s.trim().is_empty());
                self.center(
                    f,
                    text.unwrap_or("Текст пока недоступен"),
                    if text.is_some() { 20. } else { 16. },
                    0.3,
                    SOFT,
                );
                self.tap(f, Go(Lyrics(id.into())), "Открыть текст песни");
            }
        } else {
            let clip = self
                .m
                .db
                .session
                .clip_label
                .as_ref()
                .filter(|(track, _)| track == id);
            let layout = PlayerArt::new([inset, art_y, box_w, box_h]);
            let clip = clip.filter(|_| box_h >= 280. && !wide);
            let inline = lyrics.filter(|l| {
                clip.is_none()
                    && !self.m.db.settings.hide_inline
                    && box_h >= 160.
                    && l.synced != Some(false)
                    && !l.timed().is_empty()
            });
            let showing = inline.is_some_and(|l| l.inline_visible(q.position, self.m.playing));
            let art = layout.frame(showing || clip.is_some());
            self.cover(art, id, 24f64.min(art[2] * 0.12));
            if let Some((_, label)) = clip {
                let f = [inset, layout.line[1], box_w, 54.];
                self.center([inset, f[1], box_w, 29.], label, 16., 0.28, WHITE);
                self.center(
                    [inset, f[1] + 29., box_w, 22.],
                    "Играть трек целиком",
                    13.,
                    0.1,
                    SOFT,
                );
                self.tap(f, ClearClip, "Играть трек целиком")
            } else if inline.is_some() {
                self.node(layout.line, Item::InlineLyric(layout));
            }
        }
        self.y = start;
        let (name, artist) = self.names(id);
        let tw = width - 106.;
        self.text(
            [left, start, tw, 26.],
            name,
            if compact { 17. } else { 20. },
            0.4,
            WHITE,
        );
        let chip = [
            left,
            start + details - 25.,
            (artist.chars().count() as f64 * 7.2 + 40.).clamp(55., tw),
            25.,
        ];
        self.panel(chip, 12.5, PANEL, 0);
        self.text(
            [left + 10., chip[1], chip[2] - 29., 25.],
            &artist,
            12.,
            0.23,
            0xffffffc2,
        );
        self.symbol(
            [left + chip[2] - 19., chip[1], 14., 25.],
            "chevron.right",
            9.,
            SOFT,
        );
        self.tap(
            [left, start + details - 34., tw, 34.],
            if crate::offline::local(id) {
                Go(Downloads)
            } else {
                OpenArtist(artist)
            },
            if crate::offline::local(id) {
                "Открыть офлайн"
            } else {
                "Открыть исполнителя"
            },
        );
        let right = left + width;
        let dislike = [right - 98., start + (details - 44.) / 2., 44., 44.];
        let like = [right - 44., dislike[1], 44., 44.];
        for f in [dislike, like] {
            self.panel(f, 22., GLASS, 0xffffff1c)
        }
        let hidden = self.m.db.profile.hidden.contains(id);
        self.icon(
            dislike,
            if hidden {
                "hand.thumbsdown.fill"
            } else {
                "hand.thumbsdown"
            },
            19.,
            if hidden { WHITE } else { SOFT },
            Hide(id.into()),
            if hidden {
                "Вернуть в рекомендации"
            } else {
                "Не рекомендовать"
            },
        );
        self.heart(like, id, WHITE, TRACK_HEART_SIZE);
        self.y += details + gap;
        self.node([left, self.y, width, seek - 14.], Item::Timeline);
        self.node([left, self.y + seek - 16., 80., 16.], Item::Time(false));
        self.node(
            [right - 80., self.y + seek - 16., 80., 16.],
            Item::Time(true),
        );
        self.y += seek + gap;
        let cy = self.y + button / 2.;
        let slot = (width - button) / 4.;
        for (x, name, size, c, a, label) in [
            (
                left + slot / 2.,
                "shuffle",
                19.,
                if q.shuffle { WHITE } else { DIM },
                Shuffle,
                "Перемешать",
            ),
            (
                left + slot * 1.5,
                "backward.end",
                22.,
                WHITE,
                Prev,
                "Предыдущий",
            ),
            (
                right - slot * 1.5,
                "forward.end",
                22.,
                WHITE,
                Next,
                "Следующий",
            ),
            (
                right - slot / 2.,
                if q.repeat == 2 { "repeat.1" } else { "repeat" },
                19.,
                if q.repeat > 0 || q.remaining > 0 {
                    WHITE
                } else {
                    DIM
                },
                Repeat,
                "Повтор. Удерживайте для умного повтора",
            ),
        ] {
            self.icon(
                [x - slot / 2., cy - 24., slot, 48.],
                name,
                size,
                c,
                a,
                label,
            )
        }
        if q.smart_shuffle {
            self.symbol(
                [left + slot / 2. + 7., cy - 19., 13., 13.],
                "sparkle",
                10.,
                WHITE,
            )
        }
        if q.remaining > 0 {
            let f = [right - slot / 2. + 6., cy - 20., 17., 14.];
            self.panel(f, 7., WHITE, 0);
            self.center(f, q.remaining.to_string(), 10., 0.4, INK);
        }
        let circle = [cx - button / 2., self.y, button, button];
        self.panel(circle, button / 2., 0xffffff32, 0xffffff36);
        self.play(circle, if compact { 21. } else { 25. }, WHITE, Toggle);
        self.y += button + gap;
        let tools = [left, self.y, width, pill];
        self.panel(tools, pill / 2., GLASS, 0xffffff28);
        let mut actions = vec![(
            if karaoke {
                "text.bubble.fill"
            } else {
                "text.bubble"
            },
            ToggleLyrics,
            "Текст песни",
        )];
        if karaoke {
            actions.push(("magnifyingglass", Go(Lyrics(id.into())), "Найти строку"))
        }
        actions.push(("list.bullet", Go(Queue), "Очередь"));
        actions.push(("slider.vertical.3", Go(Sound(id.into())), "Звук трека"));
        let slot = width / actions.len() as f64;
        for (i, (icon, action, title)) in actions.into_iter().enumerate() {
            self.icon(
                [left + slot * i as f64, self.y, slot, pill],
                icon,
                if compact { 17. } else { 20. },
                WHITE,
                action,
                title,
            )
        }
        self.y = h;
    }
    pub(super) fn options(&mut self, id: &str) {
        let w = self.w;
        self.cover([20., self.y + 6., 68., 68.], id, 14.);
        let (name, artist) = self.names(id);
        self.text([102., self.y + 14., w - 170., 26.], name, 18., 0.35, WHITE);
        self.text([102., self.y + 40., w - 170., 24.], &artist, 14., 0., SOFT);
        self.heart(
            [w - 62., self.y + 18., 44., 44.],
            id,
            PINK,
            TRACK_HEART_SIZE,
        );
        self.y += 92.;
        let active = self.m.db.queue.current() == Some(id);
        self.primary(
            if active {
                "Открыть плеер"
            } else {
                "Слушать"
            },
            if active { Go(Full) } else { PlayOne(id.into()) },
        );
        self.entry(
            "text.line.first.and.arrowtriangle.forward",
            "Слушать следующим",
            "",
            Insert(id.into(), true),
        );
        self.entry("text.append", "В очередь", "", Insert(id.into(), false));
        if crate::offline::local(id) {
            self.entry("slider.vertical.3", "Звук трека", "", Go(Sound(id.into())));
            self.entry("bookmark", "Моменты", "", Go(Moments(id.into())));
            self.entry(
                "square.and.arrow.up",
                "Поделиться файлом",
                "",
                Share(id.into()),
            );
            self.entry(
                "trash",
                "Удалить из приложения",
                "",
                Go(RemoveImport(id.into())),
            );
            return;
        }
        if self.m.connected {
            self.entry(
                "text.badge.plus",
                "Добавить в плейлист",
                "",
                Go(Add(id.into())),
            )
        }
        if self.m.db.downloads.iter().any(|v| v == id) {
            self.entry("trash", "Удалить загрузку", "", Delete(id.into()))
        } else if self.m.downloading.contains(id) {
            self.center([0., self.y, w, 48.], "Скачивание…", 15., 0., SOFT);
            self.y += 48.
        } else if self.m.connected {
            self.entry("arrow.down.circle", "Скачать", "", Download(id.into()))
        }
        self.entry("square.and.arrow.up", "Поделиться", "", Share(id.into()));
        self.entry("music.mic", "Исполнитель", "", OpenArtist(artist));
        self.entry("text.bubble", "Текст песни", "", Go(Lyrics(id.into())));
        self.entry("slider.vertical.3", "Звук трека", "", Go(Sound(id.into())));
        self.entry("bookmark", "Моменты", "", Go(Moments(id.into())));
        self.entry(
            "arrow.triangle.2.circlepath",
            "Найти замену",
            "",
            FindReplacement(id.into()),
        );
        let hidden = self.m.db.profile.hidden.contains(id);
        self.entry(
            "eye.slash",
            if hidden {
                "Вернуть в подборки"
            } else {
                "Скрыть из подборок"
            },
            "",
            Hide(id.into()),
        );
    }
}
