use super::*;
use crate::{offline::local, playback::clock};

impl Draw<'_> {
    fn recording(&mut self, id: &str, preview: bool) {
        let (title, artist) = self.names(id);
        let y = self.y;
        let w = self.w;
        let playing = self.m.db.queue.current() == Some(id) && self.m.playing;
        let right = if preview { 77. } else { 30. };
        self.cover([27., y + 6., 48., 48.], id, 11.);
        self.text([86., y + 1., w - 86. - right, 22.], title, 16., 0.28, WHITE);
        self.text([86., y + 23., w - 86. - right, 18.], artist, 13., 0.1, SOFT);
        if let Some(t) = self.m.db.tracks.get(id) {
            let mut hints = vec![];
            if let Some(source) = t.source.as_deref().filter(|s| !s.is_empty()) {
                hints.push(source.into())
            }
            if let Some(d) = t.duration.filter(|n| *n > 0.) {
                hints.push(clock(d))
            }
            if self.m.db.downloads.iter().any(|v| v == id) {
                hints.push("На устройстве".into())
            }
            self.text(
                [86., y + 41., w - 86. - right, 18.],
                hints.join(" · "),
                12.,
                0.14,
                DIM,
            )
        }
        if preview {
            self.icon(
                [w - 71., y + 5., 48., 50.],
                if playing {
                    "pause.circle"
                } else {
                    "play.circle"
                },
                29.,
                WHITE,
                Audition(id.into()),
                if playing {
                    "Пауза"
                } else {
                    "Послушать"
                },
            );
        }
        self.y += 60.;
    }
    pub(super) fn replacement(&mut self, id: &str) {
        let db = self.m.db;
        let state = &db.session.replacement;
        let w = self.w;
        self.recording(id, false);
        self.y += 8.;
        if let Some((new, target)) = &state.selected {
            self.heading("Заменить трек?");
            self.caption(&target.label(db));
            self.panel([16., self.y, w - 32., 74.], 18., PANEL, 0);
            self.y += 7.;
            self.recording(new, false);
            self.y += 24.;
            self.primary("Заменить", ConfirmRecording);
            self.entry("xmark", "Отмена", "", CancelRecording);
            return;
        }
        if let Some(change) = &state.pending {
            self.heading("Заменяем трек…");
            self.caption(&change.target.label(db));
            self.recording(&change.new, false);
            return;
        }
        if !state.message.is_empty() {
            self.caption(&state.message)
        }
        if state.searching || state.worker.is_some() {
            self.caption("Ищем другую запись…")
        }
        if !state.scanning.is_empty() {
            self.caption("Проверяем плейлисты…")
        }
        if state.results.is_empty() {
            if !state.searching && state.worker.is_none() {
                self.caption("Подходящих записей пока нет")
            }
        } else {
            self.caption("Послушай варианты и выбери, где заменить трек");
        }
        for (_, new) in &state.results {
            let targets = db.targets(id, new, self.m.connected);
            let f = [
                16.,
                self.y,
                w - 32.,
                if targets.is_empty() { 108. } else { 132. },
            ];
            self.panel(f, 18., PANEL, 0xffffff0f);
            self.y += 7.;
            self.recording(new, true);
            if targets.is_empty() {
                let text = if !self.m.connected || local(new) {
                    "Доступно для прослушивания"
                } else {
                    "Здесь можно только послушать"
                };
                self.center([24., self.y, w - 48., 34.], text, 13., 0.1, SOFT);
            } else {
                let b = [28., self.y + 9., w - 56., 44.];
                self.panel(b, 22., WHITE, 0);
                self.center(b, "Заменить", 15., 0.28, INK);
                let a = if targets.len() == 1 {
                    ChooseRecording(state.serial, new.clone(), targets[0].clone())
                } else {
                    ReplacementMenu(new.clone())
                };
                self.tap(b, a, "Заменить")
            }
            self.y = f[1] + f[3] + 12.;
        }
        if !state.searching && state.worker.is_none() {
            self.entry(
                "arrow.clockwise",
                "Повторить поиск",
                "",
                FindReplacement(id.into()),
            );
        }
    }
}
