use nightwell_ios::{
    api::{Job, Request},
    library::Library,
    support::{safe_name, Desk, Outcome, Task, Upload, LIMIT},
};
use serde_json::{json, Value};

fn ticket(status: &str) -> Value {
    json!({"id":"t","subject":"Помощь","status":status,
           "messages":[{"author_role":"admin","body":"Ответ"}],
           "attachments":[{"id":"f","name":"фото.jpg","size":12}]})
}

fn open(d: &mut Desk, status: &str) {
    let job = Task::Open(d.admin, "t".into());
    let (n, _) = d.begin(&job).unwrap();
    assert_eq!(d.finish(n, &job, 200, ticket(status)), Outcome::Done);
}

#[test]
fn create_validates_trims_and_only_clears_after_confirmation() {
    let mut d = Desk::default();
    d.subject = "  Три  ".into();
    d.body = " вопрос ".into();
    assert!(d.begin(&Task::Create).is_none());
    d.subject = "  Тема  ".into();
    d.body = " мало ".into();
    assert!(d.begin(&Task::Create).is_none());
    d.body = " вопрос ".into();
    d.category = 1;
    let (n, payload) = d.begin(&Task::Create).unwrap();
    assert_eq!(
        payload,
        json!({"subject":"Тема","body":"вопрос","kind":"bug"})
    );
    assert!(d.writing() && d.begin(&Task::Create).is_none());
    assert_eq!(
        d.finish(n, &Task::Create, 200, json!({"id":".."})),
        Outcome::Done
    );
    assert!(!d.notice.is_empty());
    assert_eq!(d.body, " вопрос ");
    let (n, _) = d.begin(&Task::Create).unwrap();
    assert_eq!(
        d.finish(n, &Task::Create, 201, json!({"id":"t"})),
        Outcome::Created("t".into())
    );
    assert!(d.subject.is_empty() && d.body.is_empty() && d.category == 0);
}

#[test]
fn stale_requests_and_wrong_tickets_never_replace_current_conversation() {
    let mut d = Desk::default();
    let task = Task::Inbox(false);
    let (first, _) = d.begin(&task).unwrap();
    d.reset(false);
    let (second, _) = d.begin(&task).unwrap();
    let rows = json!({"tickets":[ticket("new"),{"id":"../x","subject":"X","status":"closed"}]});
    assert_eq!(d.finish(first, &task, 200, rows.clone()), Outcome::Stale);
    assert!(d.busy() && d.tickets.is_empty());
    d.finish(second, &task, 200, rows);
    assert_eq!(d.tickets.len(), 1);
    let wrong = Task::Open(false, "other".into());
    let (n, _) = d.begin(&wrong).unwrap();
    d.finish(n, &wrong, 200, ticket("new"));
    assert!(d.selected.is_none() && !d.notice.is_empty());
    for id in ["", ".", "..", "a/b", "a\\b", "a\nb"] {
        assert!(d.begin(&Task::Open(false, id.into())).is_none());
    }
}

#[test]
fn failed_reply_keeps_draft_until_success_or_closure() {
    let mut d = Desk::default();
    open(&mut d, "waiting_user");
    let reply = Task::Reply(false, "t".into());
    assert!(d.begin(&reply).is_none());
    d.reply = "  Не работает  ".into();
    assert!(d.begin(&Task::Reply(false, "other".into())).is_none());
    let (n, payload) = d.begin(&reply).unwrap();
    assert_eq!(payload, json!({"body":"Не работает"}));
    d.finish(n, &reply, 503, Value::Null);
    assert!(!d.reply.is_empty());
    let (n, _) = d.begin(&reply).unwrap();
    assert_eq!(
        d.finish(n, &reply, 200, json!({"ok":true})),
        Outcome::Reload("t".into())
    );
    assert!(d.reply.is_empty());
    d.reply = "ещё".into();
    d.upload = Upload::new("x", vec![1]);
    open(&mut d, "closed");
    assert!(d.upload.is_none() && d.reply.is_empty());
    d.reply = "Ещё".into();
    assert!(d.begin(&reply).is_none());
    assert!(d
        .begin(&Task::Download("t".into(), "missing".into()))
        .is_none());
    let get = Task::Download("t".into(), "f".into());
    let (n, _) = d.begin(&get).unwrap();
    assert_eq!(d.finish(n, &get, 200, json!({"ok":true})), Outcome::Preview);
}

#[test]
fn staff_mode_is_separate_and_requires_authorization() {
    let mut d = Desk::default();
    d.reset(true);
    assert!(!d.admin && d.begin(&Task::Inbox(true)).is_none());
    open(&mut d, "new");
    let set = Task::Status("t".into(), 1);
    assert!(d.begin(&set).is_none());
    d.authorized = true;
    d.reset(true);
    assert!(d.admin && d.selected.is_none());
    assert!(d.begin(&Task::Inbox(false)).is_none());
    open(&mut d, "closed");
    assert!(d.begin(&Task::Status("t".into(), 99)).is_none());
    let (n, body) = d.begin(&set).unwrap();
    assert_eq!(body, json!({"status":"in_progress"}));
    assert_eq!(
        d.finish(n, &set, 204, Value::Null),
        Outcome::Reload("t".into())
    );
    d.reset(false);
    assert!(d.selected.is_none() && !d.admin);
}

#[test]
fn attachment_size_filename_and_binary_framing() {
    assert!(Upload::new("empty", vec![]).is_none());
    assert!(Upload::new("big", vec![0; LIMIT + 1]).is_none());
    assert!(Upload::new("max", vec![0; LIMIT]).is_some());
    assert_eq!(safe_name(".."), "attachment");
    assert!(safe_name(&"я".repeat(200)).len() <= 160);
    let f = Upload::new("../a\\фото\"\r\n.jpg", vec![0, 255, 42]).unwrap();
    assert_eq!(f.name, "фото___.jpg");
    let body = f.multipart("test");
    assert!(body.starts_with(
        "--test\r\nContent-Disposition: form-data; name=\"file\"; filename=\"фото___.jpg\"\r\n"
            .as_bytes()
    ));
    assert!(body.ends_with(b"\r\n\r\n\x00\xff*\r\n--test--\r\n"));
}

#[test]
fn attachment_requires_current_ticket_and_preserves_reply() {
    let mut d = Desk::default();
    open(&mut d, "new");
    let task = Task::Upload("t".into());
    assert!(d.begin(&task).is_none());
    d.reply = "Текст".into();
    d.upload = Upload::new("a", vec![1]);
    assert!(d.begin(&Task::Upload("z".into())).is_none());
    let (n, _) = d.begin(&task).unwrap();
    d.finish(n, &task, 413, Value::Null);
    assert!(d.upload.is_some() && d.notice.contains("10"));
    let (n, _) = d.begin(&task).unwrap();
    assert_eq!(
        d.finish(n, &task, 201, Value::Null),
        Outcome::Reload("t".into())
    );
    assert!(d.upload.is_none());
    assert_eq!(d.reply, "Текст");
}

#[test]
fn support_routes_encode_identifiers_and_never_repeat_writes() {
    for (task, method, path) in [
        (Task::Inbox(true), "GET", "admin/tickets"),
        (Task::Create, "POST", "tickets"),
        (Task::Open(false, "a?b".into()), "GET", "tickets/a%3Fb"),
        (
            Task::Reply(true, "t".into()),
            "POST",
            "admin/tickets/t/messages",
        ),
        (
            Task::Status("t".into(), 0),
            "PATCH",
            "admin/tickets/t/status",
        ),
        (Task::Upload("t".into()), "POST", "tickets/t/attachments"),
        (
            Task::Download("t".into(), "a#b".into()),
            "GET",
            "tickets/t/attachments/a%23b",
        ),
    ] {
        let request = Request::new(Job::Support(1, task), Value::Null);
        assert!(request.path.ends_with(&format!("/api/support/{path}")));
        assert_eq!(request.method, method);
        assert_eq!(request.retry(503, 0), method == "GET");
    }
}

#[test]
fn ticket_drafts_and_files_stay_out_of_library_storage() {
    let mut db = Library::default();
    let before = serde_json::to_value(&db).unwrap();
    let d = &mut db.session.support;
    open(d, "new");
    d.subject = "личное".into();
    d.body = "черновик".into();
    d.upload = Upload::new("фото.jpg", vec![1, 2, 3]);
    assert_eq!(serde_json::to_value(&db).unwrap(), before);
}
