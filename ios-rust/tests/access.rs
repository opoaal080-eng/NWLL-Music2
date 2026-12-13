use nightwell_ios::{
    access::{token, Access, Change::*},
    api::{Job, Request, ORIGIN},
    library::Library,
};
use serde_json::{json, Value};

fn devices() -> Value {
    json!({"limit":2,"count":3,"devices":[
        {"id":"current","name":"iPhone","platform":"ios","current":true,"blocked":false},
        {"id":"install","name":"iPad","platform":"ios","current":false,"blocked":false},
        {"id":"other","name":"PC","platform":"windows","current":false,"blocked":true}
    ]})
}
fn family(role: &str) -> Value {
    let group = if role.is_empty() {
        Value::Null
    } else {
        json!({"role":role,"available_invites":1,"pending_invites":[{"id":"pending","expires_at":1900000000}],
          "members":[{"account_id":"a","role":"owner"},{"account_id":"b","role":"member"}]})
    };
    json!({"family":group,"access":{"source":"family","billing_owner":role=="owner","premium":true}})
}
fn loaded(role: &str) -> Access {
    let mut state = Access::default();
    let g = state.refresh().unwrap();
    assert!(state.read_devices(g, 200, devices(), "install"));
    assert!(state.read_family(
        g,
        200,
        family(role),
        if role == "owner" { "a" } else { "b" }
    ));
    state
}
#[test]
fn remove_other_device_only_after_both_reads_complete() {
    let mut a = Access::default();
    let g = a.refresh().unwrap();
    assert!(a.read_devices(g, 200, devices(), "install"));
    let other = Unlink("other".into());
    assert!(!a.allows(&other));
    assert!(a.read_family(g, 409, json!({"code":"device_limit"}), "a"));
    assert!(a.allows(&other));
    assert!(!a.allows(&Unlink("install".into())));
    assert!(!a.allows(&Unlink("current".into())));
    assert!(!a.allows(&Unlink("absent".into())));
    assert!(!a.allows(&Invite));
}
#[test]
fn device_limit_does_not_require_family_access() {
    let mut a = Access::default();
    a.limited = true;
    let g = a.refresh().unwrap();
    assert!(a.read_devices(g, 200, devices(), "install"));
    assert!(!a.busy());
    assert!(a.allows(&Unlink("other".into())));
    assert!(!a.read_family(g, 200, family("owner"), "a"));
    assert!(!a.allows(&Dissolve));
}
#[test]
fn permissions_match_owner_and_member_roles() {
    let owner = loaded("owner");
    for action in [
        Dissolve,
        Invite,
        Remove("b".into()),
        Revoke("pending".into()),
    ] {
        assert!(owner.allows(&action));
    }
    for action in [
        Remove("a".into()),
        Remove("x".into()),
        Revoke("x".into()),
        Leave,
        Join,
    ] {
        assert!(!owner.allows(&action));
    }
    let member = loaded("member");
    assert!(member.allows(&Leave));
    for action in [
        Invite,
        Dissolve,
        Remove("b".into()),
        Revoke("pending".into()),
        Join,
    ] {
        assert!(!member.allows(&action));
    }
    let alone = loaded("");
    assert!(alone.allows(&Join));
    assert!(!alone.allows(&Invite));
}
#[test]
fn cannot_remove_self_even_if_role_data_is_inconsistent() {
    let mut a = loaded("owner");
    let g = a.refresh().unwrap();
    let mut f = family("owner");
    f["family"]["available_invites"] = json!(0);
    a.read_family(g, 200, f, "b");
    a.read_devices(g, 503, Value::Null, "install");
    assert!(!a.allows(&Remove("b".into())));
    assert!(!a.allows(&Invite));
    assert!(!a.allows(&Unlink("other".into())));
}
#[test]
fn accept_only_exact_tokens_and_nightwell_links() {
    let code = format!("{}_-", "a".repeat(41));
    for v in [
        code.clone(),
        format!(" {ORIGIN}/#invite={code}\n"),
        format!("{ORIGIN}/family#invite={code}"),
    ] {
        assert_eq!(token(&v), Some(code.as_str()));
    }
    for v in [
        format!("{ORIGIN}.example/#invite={code}"),
        format!("http://music.nightwell.fun/#invite={code}"),
        format!("{ORIGIN}/?invite={code}"),
        format!("{ORIGIN}/#invite={code}&x=4"),
        "b".repeat(42),
        "=".repeat(43),
        "e".repeat(44),
    ] {
        assert_eq!(token(&v), None);
    }
}
#[test]
fn invitation_never_enters_library_or_action_history() {
    let mut db = Library::default();
    db.session.access = loaded("owner");
    let a = &mut db.session.access;
    let link = format!("{ORIGIN}/#invite={}", "Q".repeat(43));
    let g = a.begin(&Invite).unwrap();
    assert_eq!(
        a.finish(g, &Invite, 201, &json!({"invite_url":link})),
        Some(true)
    );
    assert_eq!(a.invitation(), Some(link.as_str()));
    assert!(!serde_json::to_string(&db).unwrap().contains("#invite="));
    db.session.access.dismiss();
    assert!(db.session.access.invitation().is_none());
}
#[test]
fn stale_and_duplicate_callbacks_never_finish_a_new_change() {
    let mut a = loaded("owner");
    let g = a.begin(&Dissolve).unwrap();
    assert!(a.refresh().is_none());
    assert!(a.begin(&Invite).is_none());
    assert_eq!(a.finish(g - 1, &Dissolve, 200, &json!({"ok":true})), None);
    assert_eq!(a.finish(g, &Leave, 200, &json!({"ok":true})), None);
    assert!(a.busy());
    assert_eq!(a.finish(g, &Dissolve, -1001, &Value::Null), Some(false));
    assert_eq!(a.finish(g, &Dissolve, 200, &json!({"ok":true})), None);
    let next = a.refresh().unwrap();
    assert!(!a.read_devices(g, 200, devices(), "install"));
    assert!(a.read_devices(next, 200, devices(), "install"));
}
#[test]
fn changes_require_valid_server_responses() {
    let mut a = loaded("");
    let g = a.begin(&Join).unwrap();
    assert_eq!(a.finish(g, &Join, 200, &json!({"ok":true})), Some(false));
    let g = a.begin(&Join).unwrap();
    assert_eq!(a.finish(g, &Join, 200, &family("member")), Some(true));
    let mut a = loaded("owner");
    let g = a.begin(&Invite).unwrap();
    assert_eq!(
        a.finish(
            g,
            &Invite,
            200,
            &json!({"invite_url":"https://other.invalid"})
        ),
        Some(false)
    );
    assert!(a.invitation().is_none());
}
#[test]
fn malformed_or_duplicate_device_data_disables_unlinking() {
    let mut a = Access::default();
    a.limited = true;
    for id in ["other", "..", "x/y"] {
        let g = a.refresh().unwrap();
        let mut v = devices();
        v["devices"][0]["id"] = json!(id);
        v["devices"][0]["current"] = json!(false);
        a.read_devices(g, 200, v, "install");
        assert!(!a.allows(&Unlink(id.into())));
    }
}
#[test]
fn writes_use_scoped_endpoints_never_retry_and_removals_require_confirmation() {
    for (action, method, path) in [
        (Unlink("a?b".into()), "DELETE", "devices/a%3Fb"),
        (Invite, "POST", "family/invitations"),
        (Join, "POST", "family/invitations/accept"),
        (Revoke("abc".into()), "DELETE", "family/invitations/abc"),
        (Remove("b".into()), "DELETE", "family/members/b"),
        (Leave, "POST", "family/leave"),
        (Dissolve, "DELETE", "family"),
    ] {
        assert_eq!(
            action.confirmation().is_some(),
            !matches!(action, Invite | Join)
        );
        let req = Request::new(Job::Manage(9, action), json!({}));
        assert_eq!(req.path, format!("{ORIGIN}/api/{path}"));
        assert_eq!(req.method, method);
        assert!(!req.retry(503, 0))
    }
}
