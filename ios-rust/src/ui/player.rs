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

/// Mini-player pages crossfade in place instead of moving a square cover
/// across the narrow text viewport. Reversing the gesture reverses the fade.
pub fn mini_transition(page: usize, offset: f64, stride: f64, reduced: bool) -> (f64,f64) {
    if !offset.is_finite() || !stride.is_finite() || stride <= 0. {return (0.,0.);}
    let distance = page as f64 - offset / stride;
    let t = (1. - distance.abs()).clamp(0.,1.);
    let alpha = t*t*(3.-2.*t);
    let shift = if reduced {0.} else {distance.clamp(-1.,1.)*8.};
    (alpha,shift)
}
/// Lay out the inline lyric between the unchanged cover and lifted metadata.
pub fn inline_player_spacing(art_bottom:f64, original_title:f64)->(f64,f64,f64){
    let available=(original_title-art_bottom).max(0.);
    let height=42_f64.min(available);
    let margin=((available-height)/2.).clamp(0.,6.);
    (art_bottom+margin,height,art_bottom+height+2.*margin)
}
#[cfg(test)]
mod transition_tests {
    use super::*;
    #[test] fn inline_spacing_preserves_artwork_and_equal_gaps(){
        for (bottom,title) in [(300.,396.),(420.,490.),(500.,550.)]{
            let (y,h,t)=inline_player_spacing(bottom,title);
            assert!((y-bottom-(t-y-h)).abs()<1e-8);
            assert!(t<=title&&y>=bottom);
        }
    }
    #[test] fn mini_cover_stays_inside_slot_and_reverses() {
        for width in [180.,250.,360.] {
            assert_eq!(mini_transition(0,0.,width,false),(1.,0.));
            assert_eq!(mini_transition(1,width,width,false),(1.,0.));
            assert_eq!(mini_transition(0,width,width,false).0,0.);
            for i in 0..=100 {
                let x=width*i as f64/100.;
                let (a,dx)=mini_transition(0,x,width,false);
                let (b,dy)=mini_transition(1,x,width,false);
                assert!((a+b-1.).abs()<1e-10);
                assert!(12.+dx>=4. && 12.+dy>=4.);
                assert!((a-mini_transition(1,width-x,width,false).0).abs()<1e-10);
            }
            assert_eq!(mini_transition(1,width/2.,width,true).1,0.);
        }
    }
}

impl Draw<'_> {
    pub(super) fn home(&mut self) {
        let w = self.w;
        let h = self.h - self.y;
        let side = if h < 340. { 68. } else { 88. };
        let current = self.m.db.queue.current().is_some();
        let action = if current { Toggle } else { StartWave };
        let (x, y) = if h < 235. {
            let y = self.y + (h - 68.) / 2.;
            self.center([0., y, w * 0.43, 68.], "Твой ритм", 29., 0.4, WHITE);
            self.icon(
                [w * 0.75, y + 10., 52., 48.],
                "slider.horizontal.3",
                23.,
                WHITE,
                Go(Wave),
                "Настроить ритм",
            );
            (w / 2. - 34., y)
        } else {
            let y = self.y + h * 0.45 - side / 2. + 18.;
            self.center(
                [12., y - 76., w - 24., 56.],
                "Твой ритм",
                if w < 355. { 38. } else { 44. },
                0.42,
                WHITE,
            );
            let label = if self.m.wave_loading {
                "Подбираем…"
            } else {
                "Настроить"
            };
            self.symbol(
                [w / 2. - 62., y + side + 14., 30., 44.],
                "slider.horizontal.3",
                16.,
                SOFT,
            );
            self.text(
                [w / 2. - 26., y + side + 14., 113., 44.],
                label,
                15.,
                0.12,
                SOFT,
            );
            self.tap(
                [w / 2. - 80., y + side + 14., 160., 44.],
                Go(Wave),
                "Настроить ритм",
            );
            if current && !self.m.db.settings.hide_home && h > 390. {
                self.node([24., self.h - 78., w - 48., 60.], Item::LiveLine)
            }
            (w / 2. - side / 2., y)
        };
        self.panel([x, y, side, side], side / 2., 0xffffff22, 0xffffff55);
        self.play([x, y, side, side], side * 0.36, WHITE, action);
        self.y = (y + side + 58.).min(self.h);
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
        let middle = inset + box_w / 2.;
        let art_y = if wide { 4. } else { 0. };
        let karaoke = *self.m.page == Karaoke;
        let lyrics = self.m.db.lyrics.get(id);
        let timed = lyrics.is_some_and(|l| !l.timed().is_empty());
        let mut controls_start = start;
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
            let inline =
                (clip.is_some() || !self.m.db.settings.hide_inline) && box_h >= 280. && !wide;
            let reserved = if inline { 60. } else { 0. };
            let side = box_w.min(box_h - reserved).min(510.)
                * if self.m.db.settings.immersive {
                    1.
                } else if inline {
                    0.90
                } else {
                    0.96
                };
            let y = art_y + (box_h - side - reserved) / 2.;
            let art = [middle - side / 2., y, side, side];
            self.cover(art, id, 24f64.min(side * 0.12));
            if let Some((_, label)) = clip.filter(|_| inline) {
                let f = [inset, y + side + 6., box_w, 54.];
                self.center([inset, f[1], box_w, 29.], label, 16., 0.28, WHITE);
                self.center(
                    [inset, f[1] + 29., box_w, 22.],
                    "Играть трек целиком",
                    13.,
                    0.1,
                    SOFT,
                );
                self.tap(f, ClearClip, "Играть трек целиком")
            } else if inline && timed {
                // Keep artwork and bottom toolbar fixed. Raise only the
                // lyric/metadata/seek/transport group, with equal clear gaps.
                let art_bottom = y + side;
                let (line_y, line_height, title_y) = inline_player_spacing(art_bottom, start);
                controls_start = title_y;
                let f = [inset, line_y, box_w, line_height];
                self.node(f, Item::LiveLine);
                self.tap(f, ToggleLyrics, "Текст песни")
            }
        }
        let toolbar_y = start + details + seek + button + 3. * gap;
        let start = controls_start;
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
            12.5,
            0.2,
            SOFT,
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
        self.heart(like, id);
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
        self.y = toolbar_y;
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
        self.heart([w - 62., self.y + 18., 44., 44.], id);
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
