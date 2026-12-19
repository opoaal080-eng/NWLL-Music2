//! Playlist matching runs on the shared Rust worker. Only requests use Android I/O.
use std::sync::mpsc::Sender;
fn uuid() -> String {
    use std::io::Read;
    let mut b = [0u8; 16];
    if fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut b))
        .is_err()
    {
        b = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
            .to_be_bytes();
    }
    b[6] = (b[6] & 15) | 64;
    b[8] = (b[8] & 63) | 128;
    let h = format!("{:032x}", u128::from_be_bytes(b));
    format!(
        "{}-{}-{}-{}-{}",
        &h[..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..]
    )
}
use super::*;
use music::transfer::{
    self as engine,
    worker::{Event, Work, Worker},
    Command, Draft, Task,
};
#[derive(Default)]
pub(super) struct Import {
    serial: u64,
    worker: Option<Worker>,
    reply: Option<Sender<(isize, Value)>>,
}
impl App {
    pub(super) fn stop_import(&mut self) {
        self.import = Import {
            serial: self.import.serial.wrapping_add(1),
            ..Default::default()
        };
        let p = &mut self.db.session.services.import;
        p.busy = false;
        p.counts = None;
        p.progress.clear();
    }
    fn start_import(&mut self, work: Work) {
        self.stop_import();
        let p = &mut self.db.session.services.import;
        p.busy = true;
        p.progress = "Ищем треки…".into();
        self.import.worker = Some(Worker::start(self.dir.join("transfer-v2.json"), work));
    }
    fn close_manual(&mut self) {
        let s = &mut self.db.session.services;
        if s.import.manual.take().is_some() && self.page == Page::TransferList {
            self.fields.clear();
            self.scroll = 0.;
        }
        s.import.choices.clear();
        s.import.query.clear();
        s.import.progress.clear();
        s.imported = self.db.transfer.ids();
        self.db.transfer.remember(&mut self.db.imports);
        self.save = true;
    }
    pub(super) fn import_action(&mut self, cmd: Command) {
        use Command::*;
        let input = self.input(0);
        let p = &mut self.db.session.services.import;
        if self.page != Page::TransferList || p.saving || p.busy && cmd != Stop {
            return;
        }
        let d = &mut self.db.transfer;
        if p.manual.is_none() && d.editable() && !self.fields.is_empty() {
            d.name = input.trim().into()
        }
        if !self.online && matches!(cmd, Start | Retry | Save | Lookup(true) | Choose(_)) {
            self.notice = "Для этого нужна сеть".into();
            return;
        }
        match cmd {
            History => p.history_open = !p.history_open,
            Missing => p.missing_open = !p.missing_open,
            ShareMissing => {
                let text = d.missing_text();
                if !text.is_empty() {
                    self.pending.push(Effect::Share(text));
                }
            }
            Mode(i) => {
                d.mode = [
                    engine::Mode::Safe,
                    engine::Mode::Balanced,
                    engine::Mode::Wide,
                ][i]
            }
            Neural(i) => d.neural = i == 1,
            Start if !p.rows.is_empty() && d.editable() => {
                let work = Work::Match(
                    Draft {
                        request_id: uuid(),
                        name: d.name.clone(),
                        mode: d.mode,
                        neural: d.neural,
                        ..Default::default()
                    },
                    p.rows.clone(),
                );
                self.start_import(work)
            }
            Stop => {
                self.stop_import();
                self.notice = "Поиск остановлен".into()
            }
            Retry if d.frozen.is_none() => {
                let work = Work::Retry(d.clone());
                self.start_import(work)
            }
            Save => {
                if d.frozen.is_none() {
                    d.name = input.trim().into()
                }
                match d.commit() {
                    Ok(body) => {
                        if self.session.account.is_empty() || self.db.save(&self.dir).is_err() {
                            self.notice = "Не удалось сохранить черновик".into();
                            return;
                        }
                        self.db.session.services.import.saving = true;
                        self.send(Job::Import(self.import.serial, Task::Commit), body)
                    }
                    Err(e) => self.notice = e.into(),
                }
            }
            Manual(i) if d.editable() => {
                let Some(item) = d.items.get(i).filter(|i| i.hit.id.is_none()) else {
                    return;
                };
                self.fields.clear();
                self.scroll = 0.;

                p.manual = Some(i);
                p.query = format!("{} {}", item.original.artist, item.original.title);
                let work = Work::Manual(p.query.clone(), false);
                self.start_import(work)
            }
            Lookup(remote) if p.manual.is_some() => {
                let q = input.trim();
                if !(1..=600).contains(&q.chars().count()) {
                    self.notice = "Введи запрос до 600 символов".into();
                    return;
                }
                p.query = q.into();
                p.choices.clear();
                self.start_import(Work::Manual(q.into(), remote))
            }
            Choose(n) => {
                let Some(i) = p.manual else { return };
                let Some(t) = p.choices.get(n).cloned() else {
                    return;
                };
                if let Some(list) = d.playlist.clone().filter(|_| !d.saved.contains(&t.id)) {
                    p.saving = true;
                    let task = Task::Add(list, t.id);
                    self.send(Job::Import(self.import.serial, task), json!({}))
                } else if d.choose(i, &t.id) {
                    self.db.merge(vec![t]);
                    self.close_manual()
                }
            }
            Skip => {
                if let Some(row) = p.manual.and_then(|i| d.items.get_mut(i)) {
                    row.skipped = true
                }
                self.close_manual()
            }
            Close => self.close_manual(),
            _ => {}
        }
    }
    pub(super) fn poll_import(&mut self) -> bool {
        let mut redraw = false;
        while let Some(w) = &self.import.worker {
            let event = match w.events.try_recv() {
                Ok(e) => e,
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(_) => Event::Failed("Поиск прерван".into()),
            };
            let p = &mut self.db.session.services.import;
            match event {
                Event::Request(task, reply) => {
                    self.import.reply = Some(reply);
                    self.get(Job::Import(self.import.serial, task));
                    break;
                }
                Event::Progress(update) => {
                    p.counts = Some((update.checked, update.total, update.matched));
                    p.progress = update.label;
                    redraw = true;
                    continue;
                }
                Event::Failed(text) => p.progress = text,
                Event::Choices(rows) => {
                    p.progress = if rows.is_empty() {
                        "Ничего не найдено"
                    } else {
                        "Выбери нужную запись"
                    }
                    .into();
                    p.choices = rows
                }
                Event::Matched(draft, rows) => {
                    p.progress.clear();
                    p.missing_open = false;
                    self.db.session.services.imported = draft.ids();
                    draft.remember(&mut self.db.imports);
                    self.db.transfer = draft;
                    let new = rows
                        .into_iter()
                        .filter(|t| !self.db.tracks.contains_key(&t.id))
                        .collect();
                    self.db.merge(new);
                    self.save = true
                }
            }
            self.import.worker = None;
            self.db.session.services.import.busy = false;
            redraw = true;
            break;
        }
        redraw && self.page == Page::TransferList
    }
    pub(super) fn import_reply(
        &mut self,
        serial: u64,
        task: Task,
        status: isize,
        v: Value,
    ) -> bool {
        if serial != self.import.serial {
            return false;
        }
        if let Some(reply) = self.import.reply.take() {
            let _ = reply.send((status, v));
            return false;
        }
        let p = &mut self.db.session.services.import;
        if !p.saving {
            return false;
        }
        p.saving = false;
        if !(200..300).contains(&status) || v["ok"] == false {
            p.progress = "Сохранение прервано. Можно повторить.".into();
            return true;
        }
        match task {
            Task::Commit => {
                if let Err(e) = self.db.transfer.confirm(v) {
                    p.progress = e.into();
                    return true;
                }
            }
            Task::Add(_, id) => {
                if let Some(i) = p.manual {
                    if self.db.transfer.choose(i, &id) {
                        if let Some(t) = p.choices.iter().find(|t| t.id == id).cloned() {
                            self.db.merge(vec![t]);
                        }
                    }
                }
            }
            _ => return false,
        }
        self.close_manual();
        self.save = true;
        self.get(Job::Lists);
        if let Some(id) = &self.db.transfer.playlist {
            self.get(Job::Playlist(id.clone()))
        }
        self.page == Page::TransferList
    }
}
