use super::*;
impl Draw<'_> {
    pub(super) fn transfer_status(&mut self) {
        let s = &self.m.db.session.browse.actions;
        if let Some(t) = s.transfer.as_ref().filter(|t| t.source == *self.m.page) {
            self.caption(if t.source == Queue {
                "Сохраняем очередь…"
            } else {
                "Добавляем треки…"
            })
        } else if let Some((_, msg)) = s.report.as_ref().filter(|(p, _)| p == self.m.page) {
            self.caption(msg)
        }
    }
    pub(super) fn selection_controls(&mut self) {
        let b = &self.m.db.session.browse;
        let s = &b.actions;
        let n = s.selected.as_ref().map_or(0, HashSet::len);
        let y = self.y;
        let w = self.w;
        self.panel([16., y, w - 32., 100.], 18., PANEL, 0xffffff15);
        self.text(
            [30., y + 5., w - 144., 44.],
            format!("Выбрано · {n}"),
            16.,
            0.32,
            WHITE,
        );
        let done = [w - 109., y + 5., 85., 44.];
        self.center(done, "Готово", 15., 0.25, WHITE);
        self.tap(done, SelectTracks, "Завершить выбор");
        let all = [25., y + 49., w - 160., 44.];
        let title = if s.all_visible(self.m.ids) {
            "Снять выбор"
        } else if b.query.as_deref().is_some_and(|q| !q.trim().is_empty()) {
            "Выбрать найденные"
        } else {
            "Выбрать все"
        };
        self.text(
            [30., all[1], all[2] - 5., 44.],
            title,
            14.,
            0.15,
            if self.m.ids.is_empty() { DIM } else { WHITE },
        );
        if !self.m.ids.is_empty() {
            self.tap(all, ToggleVisible, title)
        }
        let f = [w - 133., y + 49., 111., 44.];
        let color = if n > 0 { WHITE } else { DIM };
        self.symbol([f[0], f[1], 29., 44.], "ellipsis.circle", 17., color);
        self.center([f[0] + 29., f[1], 80., 44.], "Действия", 14., 0.24, color);
        if n > 0 {
            self.tap(f, SelectedMenu, "Действия с выбранными треками")
        }
        self.y += 110.;
    }
    pub(super) fn selectable_track(&mut self, id: &str, index: usize, on: bool) {
        let (title, artist) = self.names(id);
        let w = self.w;
        let y = self.y;
        let f = [16., y, w - 32., 60.];
        self.panel(f, 15., if on { GLASS } else { 0 }, 0);
        self.symbol(
            [19., y, 40., 60.],
            if on {
                "checkmark.circle.fill"
            } else {
                "circle"
            },
            21.,
            if on { WHITE } else { DIM },
        );
        self.cover([65., y + 8., 44., 44.], id, 10.);
        self.text([121., y + 8., w - 149., 23.], &title, 15., 0.25, WHITE);
        self.text([121., y + 31., w - 149., 20.], &artist, 13., 0.1, SOFT);
        let label = self.outline(
            f,
            self.m.track_state(id, index),
            format!(
                "{}, {title}, {artist}",
                if on {
                    "Снять выбор"
                } else {
                    "Выбрать"
                }
            ),
        );
        self.tap(f, ToggleTrack(id.into()), label);
        self.y += 65.
    }
    pub(super) fn queue_prompt(&mut self) {
        let snapshot = &self.m.db.session.browse.actions.queue_snapshot;
        let w = self.w;
        self.y += 12.;
        if let Some(id) = snapshot.first() {
            let (name, artist) = self.names(id);
            self.cover([20., self.y, 54., 54.], id, 12.);
            self.text([87., self.y, w - 109., 29.], name, 17., 0.28, WHITE);
            self.text([87., self.y + 29., w - 109., 23.], artist, 14., 0., SOFT);
            self.y += 62.;
        }
        if *self.m.page == SaveQueue {
            self.caption("Текущий и следующие треки, без истории");
            let local_count = snapshot
                .iter()
                .filter(|id| crate::offline::local(id))
                .count();
            if local_count > 0 {
                self.caption(&format!(
                    "Личные файлы останутся на устройстве · {local_count}"
                ))
            }
            if snapshot.len() > local_count {
                self.field("music.note.list", "Название плейлиста", "", false, None);
                self.primary("Сохранить", ConfirmQueueSave)
            }
        } else {
            self.caption("Текущий трек продолжит играть");
            let f = [18., self.y, w - 36., 48.];
            self.panel(f, 24., 0xff315628, 0);
            self.center(
                f,
                format!("Удалить следующие · {}", snapshot.len().saturating_sub(1)),
                16.,
                0.3,
                PINK,
            );
            self.tap(f, ConfirmQueueClear, "Удалить следующие треки");
            self.y += 60.;
        }
        self.entry("xmark", "Отмена", "", Back);
        self.y += 220.;
    }
}
