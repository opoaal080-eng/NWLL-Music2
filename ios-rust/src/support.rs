//! Account-scoped, memory-only support state, matching NativeSupportView.swift.
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;

pub const MAX_ATTACHMENT: usize = 10 * 1024 * 1024;
pub const STATUSES: [&str; 5] = ["new", "in_progress", "waiting_user", "resolved", "closed"];
pub fn filename(raw: &str) -> String {
    let name: String = raw.chars().take(120).map(|c| if c.is_control() || matches!(c, '/' | '\\' | '"' | ':' | ';') { '_' } else { c }).collect();
    let name = name.trim().trim_matches('.');
    if name.is_empty() { "attachment".into() } else { name.into() }
}
pub fn multipart(boundary: &str, name: &str, bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.is_empty() || bytes.len() > MAX_ATTACHMENT || boundary.is_empty() || !boundary.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') { return None; }
    let mut body = format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{}\"\r\nContent-Type: application/octet-stream\r\n\r\n", filename(name)).into_bytes();
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    Some(body)
}
pub const CATEGORIES: [(&str, &str, &str); 5] = [
    ("Вопрос", "question", "questionmark.circle"),
    ("Ошибка", "bug", "exclamationmark.triangle"),
    ("Предложение", "suggestion", "lightbulb"),
    ("Аккаунт", "account", "person.crop.circle"),
    ("Другое", "other", "ellipsis.circle"),
];
#[derive(Clone, Debug, Deserialize)]
pub struct Ticket {
    pub id: String,
    pub subject: String,
    pub status: String,
    #[serde(default)]
    pub messages: Option<Vec<Message>>,
    #[serde(default)]
    pub attachments: Option<Vec<Attachment>>,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Message {
    pub id: String,
    pub author_role: String,
    pub body: String,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Attachment {
    pub id: String,
    pub name: String,
    pub size: u64,
}
#[derive(Deserialize)]
pub struct TicketList {
    pub tickets: Vec<Ticket>,
}
#[derive(Default)]
pub struct Session {
    pub is_admin: bool,
    pub admin_mode: bool,
    pub attachment_busy: bool,
    pub status_menu: bool,
    pub tickets: Vec<Ticket>,
    pub details: HashMap<String, Ticket>,
    pub loading: bool,
    pub opening: Option<String>,
    pub writing: bool,
    pub subject: String,
    pub body: String,
    pub category: usize,
    pub choose_category: bool,
    pub replies: HashMap<String, String>,
}
pub fn status_name(status: &str) -> &str {
    match status {
        "new" => "Новое",
        "in_progress" => "В работе",
        "waiting_user" => "Ожидает ответа",
        "resolved" => "Решено",
        "closed" => "Закрыто",
        _ => status,
    }
}
pub fn create_body(subject: &str, body: &str, category: usize) -> Option<Value> {
    let subject = subject.trim();
    let body = body.trim();
    let n = subject.chars().count();
    let m = body.chars().count();
    if !(4..=200).contains(&n) || !(5..=10000).contains(&m) {
        return None;
    }
    Some(json!({"subject":subject,"body":body,"kind":CATEGORIES.get(category)?.1}))
}
pub fn reply_body(body: &str) -> Option<Value> {
    let body = body.trim();
    (1..=10000).contains(&body.chars().count()).then(|| json!({"body":body}))
}
/// Only account-owned ticket responses matching the requested ID can be displayed.
pub fn detail(value: Value, id: &str) -> Option<Ticket> {
    serde_json::from_value::<Ticket>(value).ok().filter(|t| t.id == id && !id.is_empty())
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{Job, Request, ORIGIN};
    #[test]
    fn multipart_is_binary_and_sanitizes_filename() {
        let bytes = [0, 255, 10, 13];
        let body = multipart("Nightwell-abc", "../bad\r\n\"name.jpg", &bytes).unwrap();
        assert!(body.windows(bytes.len()).any(|x| x == bytes));
        assert!(String::from_utf8_lossy(&body).contains("filename=\"_bad___name.jpg\""));
        assert!(multipart("x", "empty", &[]).is_none());
        assert!(multipart("x\r\n", "name", &bytes).is_none());
        assert!(multipart("x", "large", &vec![0; MAX_ATTACHMENT + 1]).is_none());
    }
    #[test]
    fn text_validation_and_contract() {
        assert!(create_body("abc", "Описание", 0).is_none());
        assert!(create_body("Тема", "   ", 0).is_none());
        assert!(create_body("Тема", "Описание", 9).is_none());
        assert_eq!(create_body(" Тема ", " Описание ", 1).unwrap(), json!({"subject":"Тема","body":"Описание","kind":"bug"}));
        assert!(reply_body(" ").is_none());
        assert!(reply_body(&"x".repeat(10001)).is_none());
        assert_eq!(reply_body(" Ответ ").unwrap(), json!({"body":"Ответ"}));
    }
    #[test]
    fn routes_and_retry_policy() {
        for (job, method, path) in [
            (Job::SupportList(false),"GET","support/tickets"),
            (Job::SupportList(true),"GET","support/admin/tickets"),
            (Job::SupportDetail(false,"a/b".into()),"GET","support/tickets/a%2Fb"),
            (Job::SupportCreate,"POST","support/tickets"),
            (Job::SupportReply(false,"a/b".into()),"POST","support/tickets/a%2Fb/messages"),
            (Job::SupportReply(true,"abc".into()),"POST","support/admin/tickets/abc/messages"),
            (Job::SupportStatus("abc".into()),"PATCH","support/admin/tickets/abc/status"),
            (Job::SupportUpload("abc".into()),"POST","support/tickets/abc/attachments"),
            (Job::SupportDownload("abc".into(),"f/1".into(),"file".into()),"GET","support/tickets/abc/attachments/f%2F1"),
        ] {
            let req = Request::new(job,json!({}));
            assert_eq!(req.path,format!("{ORIGIN}/api/{path}"));
            assert_eq!(req.method,method);
            assert_eq!(req.retry(503,0),method=="GET");
        }
    }
    #[test]
    fn ticket_detail_must_match_id_and_accept_optional_arrays() {
        let v = json!({"id":"one","subject":"Тема","status":"closed","messages":null});
        assert!(detail(v.clone(),"other").is_none());
        let ticket = detail(v,"one").unwrap();
        assert_eq!(status_name(&ticket.status),"Закрыто");
        assert!(ticket.attachments.is_none());
    }
}
