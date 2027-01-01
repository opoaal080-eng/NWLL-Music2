use super::*;
use crate::personal::{Parameter as P, PRESETS};

impl Draw<'_> {
    pub(super) fn personal(&mut self, id: &str) {
        let (title, artist) = self.names(id);
        self.cover([20., self.y, 52., 52.], id, 12.);
        self.text([84., self.y, self.w - 104., 28.], title, 17., 0.32, WHITE);
        self.text(
            [84., self.y + 27., self.w - 104., 23.],
            artist,
            14.,
            0.1,
            SOFT,
        );
        self.y += 66.;
        if matches!(self.m.page, Sound(_)) {
            self.sound(id)
        } else {
            self.moments(id)
        }
    }
    fn choices(&mut self, options: &[(&str, bool, Action)]) {
        let width = (self.w - 32.) / options.len() as f64;
        for (i, (name, on, action)) in options.iter().enumerate() {
            let f = [20. + i as f64 * width, self.y, width - 8., 44.];
            self.panel(f, 22., if *on { WHITE } else { GLASS }, 0);
            self.center(f, *name, 14., 0.26, if *on { INK } else { WHITE });
            self.tap(f, action.clone(), *name)
        }
        self.y += 54.
    }
    fn parameter(&mut self, p: P) {
        let h = if matches!(p, P::Band(_)) { 44. } else { 68. };
        self.node([22., self.y, self.w - 44., h], Item::Parameter(p));
        self.y += h;
    }
    fn sound(&mut self, id: &str) {
        let state = &self.m.db.session;
        let s = state.editor.profile;
        self.toggle_row("Индивидуальный звук", s.enabled, SoundEnabled);
        if let Some((_, msg)) = state.audio_status.as_ref().filter(|(track, _)| track == id) {
            self.caption(msg)
        }
        if s.enabled {
            if self.m.db.queue.current() != Some(id) {
                self.note("После сохранения эффекты включатся при воспроизведении этого трека.", 13., 3);
            }
            self.choices(&std::array::from_fn::<_, 3, _>(|i| {
                let (title, speed, pitch) = PRESETS[i];
                (title, speed == s.speed && pitch == s.pitch, SoundPreset(i))
            }));
            for p in [P::Speed, P::Pitch, P::Volume] {
                self.parameter(p)
            }
            self.heading("Пространство");
            use crate::dsp::RoomKind::{Acoustic, Concert};
            let room = s.acoustic_mix.filter(|d| *d > 0.).map(|_| s.room_kind);
            let off = if self.w < 360. { "Выкл." } else { "Без эффекта" };
            self.choices(&[
                (off, room.is_none(), SetRoom(None)),
                ("Acoustic", room == Some(Acoustic), SetRoom(Some(Acoustic))),
                ("Концерт", room == Some(Concert), SetRoom(Some(Concert))),
            ]);
            if room.is_some() {
                self.parameter(P::Depth)
            }
            self.toggle_row("Фонарик в такт", s.beat_flash, BeatFlash);
            if s.beat_flash {
                use crate::beat::Mode::{Active, Standard};
                let open = state.editor.flash_menu;
                let label = s.flash_mode.label();
                let row = [20., self.y, self.w - 40., 46.];
                self.panel(row, 16., PANEL, 0);
                self.text([34., self.y, self.w - 205., 46.], "Режим", 15., 0.18, WHITE);
                self.node([self.w - 176., self.y, 116., 46.], Item::Value(label.into(), 14., SOFT));
                self.symbol([self.w - 54., self.y, 24., 46.],
                    if open { "chevron.up" } else { "chevron.down" }, 12., SOFT);
                self.tap(row, FlashMenu, format!("Режим фонарика, {label}"));
                self.y += 54.;
                if open {
                    self.choices(&[Standard, Active].map(|mode| {
                        (mode.label(), s.flash_mode == mode, SetFlashMode(mode))
                    }));
                }
                let detail = match s.flash_mode {
                    Standard => "На сильных ударах, до двух вспышек в секунду.",
                    Active => "Короткие вспышки в такт басу и ударным, до трёх в секунду.",
                };
                self.note(detail, 12., 1);
            }
            self.note("Только при открытом приложении. Не включай при чувствительности к вспышкам.", 12., 2);
            if !s.beat_flash {
                self.note("Android требует доступ к микрофону для анализа звука плеера. Микрофон не записывается.", 12., 3);
            }
            self.text(
                [20., self.y, self.w - 164., 44.],
                "Эквалайзер",
                20.,
                0.38,
                WHITE,
            );
            let f = [self.w - 140., self.y, 120., 44.];
            self.center(f, "Нейтральный", 14., 0.18, SOFT);
            self.tap(f, Neutral, "Обнулить эквалайзер");
            self.y += 46.;
            for i in 0..5 {
                self.parameter(P::Band(i))
            }
        }
        self.y += 14.;
        if s.enabled {
            self.primary("Сохранить", SaveSound);
        }
        self.entry(
            "arrow.counterclockwise",
            "Сбросить настройки",
            "",
            ResetSound,
        );
    }
    fn moment(&mut self, title: &str, detail: &str, play: Action, remove: Action) {
        let y = self.y;
        let w = self.w;
        self.panel([16., y, w - 32., 62.], 16., PANEL, 0);
        self.symbol([22., y, 38., 62.], "play.fill", 16., WHITE);
        self.text([62., y + 6., w - 140., 27.], title, 16., 0.24, WHITE);
        self.text([62., y + 32., w - 140., 22.], detail, 13., 0.12, SOFT);
        self.tap(
            [16., y, w - 86., 62.],
            play,
            format!("Включить {title}, {detail}"),
        );
        self.icon(
            [w - 68., y + 6., 50., 50.],
            "trash",
            16.,
            SOFT,
            remove,
            "Удалить момент",
        );
        self.y += 68.;
    }
    fn moments(&mut self, id: &str) {
        let db = self.m.db;
        let e = &db.session.editor;
        let current = db.queue.current() == Some(id);
        if let Some((_, name)) = db
            .session
            .clip_label
            .as_ref()
            .filter(|(track, _)| track == id && current)
        {
            self.entry("play.circle", "Играть целиком", name, ClearClip)
        }
        if e.duration >= 1. {
            self.panel([14., self.y, self.w - 28., 187.], 18., PANEL, 0);
            self.y += 8.;
            self.parameter(P::Start);
            self.parameter(P::End);
            self.node([22., self.y, self.w - 44., 36.], Item::Fragment);
            self.y += 56.;
            if current {
                self.entry("scope", "Начать с текущей позиции", "", ClipFromNow)
            }
            self.field(
                "bookmark",
                "Название момента (необязательно)",
                &e.name,
                false,
                None,
            );
        } else {
            self.caption("Для выбора границ нужна длительность трека");
            self.entry("play", "Включить трек", "", PlayMoment(id.into(), 0));
        }
        self.toggle_row("Зацикливать", e.looping, LoopClip);
        if e.duration >= 1. {
            self.y += 8.;
            self.primary("Сохранить момент", SaveClip);
        }
        if let Some(clips) = db.clips.get(id).filter(|v| !v.is_empty()) {
            self.heading("Сохранённые моменты");
            for (i, c) in clips.iter().enumerate() {
                self.moment(&c.name, &c.range(), StartClip(i), DeleteClip(i))
            }
        }
        if current {
            self.entry("bookmark", "Поставить закладку", "", Mark(id.into()))
        }
        if let Some(times) = db.moments.get(id).filter(|v| !v.is_empty()) {
            self.heading("Закладки");
            for &t in times {
                self.moment(
                    &crate::playback::clock(t as f64),
                    "До конца трека",
                    PlayMoment(id.into(), t),
                    RemoveMoment(id.into(), t),
                )
            }
        }
    }
}
