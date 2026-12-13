//! Help desk state belongs only to the current signed-in session.
use crate::api::encode;
use serde::Deserialize;
use serde_json::{json, Value};

pub const LIMIT: usize = 10 * 1024 * 1024;
pub const CATEGORIES: [(&str, &str, &str); 5] = [
    ("question", "Вопрос", "questionmark.circle"),
    ("bug", "Ошибка", "exclamationmark.triangle"),
    ("suggestion", "Предложение", "lightbulb"),
    ("account", "Аккаунт", "person.crop.circle"),
    ("other", "Другое", "ellipsis.circle"),
];
pub const STATUSES: [(&str, &str, &str); 5] = [
    ("new", "Новое", "envelope"),
    ("in_progress", "В работе", "clock"),
    ("waiting_user", "Ожидает ответа", "bubble.left"),
    ("resolved", "Решено", "checkmark.circle"),
    ("closed", "Закрыто", "lock"),
];

#[derive(Deserialize)]
pub struct Ticket {
    pub id: String,
    pub subject: String,
    pub status: String,
    pub messages: Option<Vec<Message>>,
    pub attachments: Option<Vec<Attachment>>,
}
impl Ticket {
    pub fn status_label(&self) -> (&str, &'static str) {
        STATUSES
            .iter()
            .find(|row| row.0 == self.status)
            .map_or((&self.status, "questionmark.circle"), |row| (row.1, row.2))
    }
    pub fn file(&self, id: &str) -> Option<&Attachment> {
        self.attachments.as_ref()?.iter().find(|f| f.id == id)
    }
}
#[derive(Deserialize)]
pub struct Message {
    pub author_role: String,
    pub body: String,
}
#[derive(Deserialize)]
pub struct Attachment {
    pub id: String,
    pub name: String,
    pub size: usize,
}
pub struct Upload {
    pub name: String,
    pub bytes: Vec<u8>,
}
impl Upload {
    pub fn new(name: &str, bytes: Vec<u8>) -> Option<Self> {
        (1..=LIMIT).contains(&bytes.len()).then(|| Self {
            name: safe_name(name),
            bytes,
        })
    }
    pub fn multipart(&self, boundary: &str) -> Vec<u8> {
        let mut data=format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{}\"\r\nContent-Type: application/octet-stream\r\n\r\n",safe_name(&self.name)).into_bytes();
        data.extend_from_slice(&self.bytes);
        data.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
        data
    }
}
pub fn safe_name(name: &str) -> String {
    let mut s = String::new();
    for c in name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .trim_matches([' ', '.'])
        .chars()
    {
        if s.len() + c.len_utf8() > 160 {
            break;
        }
        s.push(if c.is_control() || matches!(c, '"' | ':' | '\u{202e}') {
            '_'
        } else {
            c
        })
    }
    if s.is_empty() {
        "attachment".into()
    } else {
        s
    }
}
fn valid(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 256
        && !matches!(id, "." | "..")
        && !id.contains(['/', '\\'])
        && !id.chars().any(|c| c.is_control() || c.is_whitespace())
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Task {
    Inbox(bool),
    Open(bool, String),
    Create,
    Reply(bool, String),
    Status(String, usize),
    Upload(String),
    Download(String, String),
}
impl Task {
    pub fn endpoint(&self) -> (&'static str, String) {
        let route = |admin: bool| {
            if admin {
                "support/admin/tickets"
            } else {
                "support/tickets"
            }
        };
        match self {
            Self::Inbox(admin) => ("GET", route(*admin).into()),
            Self::Open(admin, id) => ("GET", format!("{}/{}", route(*admin), encode(id))),
            Self::Create => ("POST", route(false).into()),
            Self::Reply(admin, id) => {
                ("POST", format!("{}/{}/messages", route(*admin), encode(id)))
            }
            Self::Status(id, _) => ("PATCH", format!("{}/{}/status", route(true), encode(id))),
            Self::Upload(id) => (
                "POST",
                format!("{}/{}/attachments", route(false), encode(id)),
            ),
            Self::Download(id, file) => (
                "GET",
                format!(
                    "{}/{}/attachments/{}",
                    route(false),
                    encode(id),
                    encode(file)
                ),
            ),
        }
    }
    pub fn writes(&self) -> bool {
        matches!(
            self,
            Self::Create | Self::Reply(..) | Self::Status(..) | Self::Upload(_)
        )
    }
}
#[derive(Default)]
pub struct Desk {
    pub authorized: bool,
    pub admin: bool,
    pub tickets: Vec<Ticket>,
    pub selected: Option<Ticket>,
    pub subject: String,
    pub body: String,
    pub category: usize,
    pub reply: String,
    pub upload: Option<Upload>,
    pub notice: String,
    serial: u64,
    pending: Option<Task>,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Stale,
    Done,
    Reload(String),
    Created(String),
    Preview,
}
pub fn can_create(subject: &str, body: &str) -> bool {
    subject.trim().chars().count() >= 4 && body.trim().chars().count() >= 5
}
impl Desk {
    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }
    pub fn writing(&self) -> bool {
        self.pending.as_ref().is_some_and(Task::writes)
    }
    pub fn matches(&self, n: u64, job: &Task) -> bool {
        self.serial == n && self.pending.as_ref() == Some(job)
    }
    pub fn clear_ticket(&mut self) {
        self.selected = None;
        self.reply.clear();
        self.upload = None;
        self.notice.clear();
        self.pending = None
    }
    pub fn reset(&mut self, admin: bool) {
        *self = Self {
            authorized: self.authorized,
            admin: admin && self.authorized,
            serial: self.serial,
            ..Default::default()
        }
    }
    pub fn writable(&self, id: &str) -> bool {
        self.selected
            .as_ref()
            .is_some_and(|t| t.id == id && t.status != "closed")
            && (!self.admin || self.authorized)
    }
    fn body_for(&self, task: &Task) -> Result<Value, &'static str> {
        if self.admin && !self.authorized {
            return Err("Режим администратора недоступен");
        }
        let current = |id: &str| valid(id) && self.selected.as_ref().is_some_and(|t| t.id == id);
        match task {
            Task::Inbox(mode) if *mode == self.admin => Ok(Value::Null),
            Task::Open(mode, id) if *mode == self.admin && valid(id) => Ok(Value::Null),
            Task::Create if !self.admin => {
                let subject = self.subject.trim();
                let body = self.body.trim();
                if subject.chars().count() < 4 {
                    return Err("Тема должна содержать хотя бы 4 символа");
                }
                if !can_create(subject, body) {
                    return Err("Добавь описание от 5 символов");
                }
                let category = CATEGORIES.get(self.category).ok_or("Выбери категорию")?;
                Ok(json!({"subject":subject,"body":body,"kind":category.0}))
            }
            Task::Reply(mode, id) if *mode == self.admin && current(id) && self.writable(id) => {
                let text = self.reply.trim();
                if text.is_empty() {
                    return Err("Введи сообщение");
                }
                Ok(json!({"body":text}))
            }
            Task::Status(id, i) if self.admin && current(id) => {
                let row = STATUSES.get(*i).ok_or("Неизвестный статус")?;
                Ok(json!({"status":row.0}))
            }
            Task::Upload(id)
                if current(id)
                    && self.writable(id)
                    && self
                        .upload
                        .as_ref()
                        .is_some_and(|u| (1..=LIMIT).contains(&u.bytes.len())) =>
            {
                Ok(Value::Null)
            }
            Task::Download(id, file)
                if current(id)
                    && valid(file)
                    && self
                        .selected
                        .as_ref()
                        .and_then(|t| t.file(file))
                        .is_some_and(|f| (1..=LIMIT).contains(&f.size)) =>
            {
                Ok(Value::Null)
            }
            _ => Err("Действие недоступно. Обнови обращение"),
        }
    }
    pub fn begin(&mut self, task: &Task) -> Option<(u64, Value)> {
        if self.busy() {
            return None;
        }
        match self.body_for(task) {
            Ok(body) => {
                self.serial = self.serial.wrapping_add(1);
                self.pending = Some(task.clone());
                self.notice.clear();
                Some((self.serial, body))
            }
            Err(msg) => {
                self.notice = msg.into();
                None
            }
        }
    }
    pub fn finish(&mut self, n: u64, task: &Task, status: isize, v: Value) -> Outcome {
        if !self.matches(n, task) {
            return Outcome::Stale;
        }
        self.pending = None;
        if (200..300).contains(&status) && v["ok"] != false {
            match task {
                Task::Inbox(_) => {
                    if let Ok(rows) = serde_json::from_value::<Vec<Ticket>>(v["tickets"].clone()) {
                        self.tickets = rows.into_iter().filter(|t| valid(&t.id)).collect();
                        return Outcome::Done;
                    }
                }
                Task::Open(_, id) => {
                    if let Ok(t) = serde_json::from_value::<Ticket>(v) {
                        if t.id == *id {
                            if t.status == "closed" {
                                self.upload = None;
                                self.reply.clear()
                            }
                            self.selected = Some(t);
                            return Outcome::Done;
                        }
                    }
                }
                Task::Create => {
                    if let Some(id) = v["id"].as_str().filter(|s| valid(s)) {
                        self.subject.clear();
                        self.body.clear();
                        self.category = 0;
                        return Outcome::Created(id.into());
                    }
                }
                Task::Reply(_, id) | Task::Status(id, _) if status == 204 || v["ok"] == true => {
                    if matches!(task, Task::Reply(..)) {
                        self.reply.clear()
                    }
                    return Outcome::Reload(id.clone());
                }
                Task::Upload(id) => {
                    self.upload = None;
                    return Outcome::Reload(id.clone());
                }
                Task::Download(..) if status == 200 && v["ok"] == true => return Outcome::Preview,
                _ => {}
            }
        }
        self.notice = if status == 413 {
            "Файл больше 10 МБ"
        } else if status == 403 {
            "Доступ к обращению запрещён"
        } else if task.writes() {
            "Отправка не подтверждена. Проверь переписку"
        } else {
            "Не удалось загрузить данные. Попробуй ещё раз"
        }
        .into();
        Outcome::Done
    }
}

#[derive(Clone, Debug)]
pub enum Command {
    Refresh,
    Switch(bool),
    CategoryMenu,
    Category(usize),
    Create,
    Reply(String),
    StatusMenu(String),
    Status(String, usize),
    AttachMenu(String),
    Pick(String, bool),
    SendFile(String),
    DiscardFile,
    Download(String, String),
    Close,
}
