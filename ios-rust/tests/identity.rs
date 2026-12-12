use nightwell_ios::{
    api::{Job, Request},
    identity::{Calendar, Remote, Statistics},
    library::{Library, Track},
};
use serde_json::json;
#[test]
fn periods_use_local_midnights_and_include_offline_plays() {
    let mut db = Library::default();
    let today = 900 * 86400;
    let mut days = std::array::from_fn(|i| today - (6 - i as u64) * 86400);
    days[3] += 3600;
    db.session.identity.clock = Calendar {
        days,
        now: today + 1,
        month: today - 31 * 86400,
        year: today - 365 * 86400,
        thirty: today - 29 * 86400,
        annual: today - 364 * 86400,
        first_weekday: 3,
    };
    for (id, artist) in [("local_1", "Луна"), ("a", "Кино"), ("b", "Кино")] {
        db.tracks.insert(
            id.into(),
            Track {
                id: id.into(),
                artist: artist.into(),
                title: format!("Трек {id}"),
                ..Default::default()
            },
        );
    }
    db.browse.listen("a", "1", today - 380 * 86400, 100.);
    db.browse.listen("b", "2", today - 80 * 86400, 200.);
    db.browse.listen("a", "3", days[3] - 1, 50.);
    db.browse.listen("b", "4", days[3], 50.);
    db.browse.listen("local_1", "5", today, 150.);
    db.browse.listen("local_1", "5", today, 180.);
    db.browse.listen("a", "6", today + 2, 500.);
    let c = &db.session.identity.clock;
    assert_eq!(db.summary(0).seconds, 580.);
    assert_eq!(db.summary(c.year).seconds, 480.);
    let month = db.summary(c.month);
    assert_eq!(month.week, [0., 0., 50., 50., 0., 0., 180.]);
    assert_eq!(month.plays, 3);
    assert_eq!(month.tracks.len(), 3);
    assert_eq!(month.artists[0], ("Луна".into(), 180.));
    let cards = db.stories();
    assert_eq!(cards[1].value, "Луна");
    assert_eq!(cards[2].value, "Трек local_1");
    assert_eq!(cards[3].value, "3 трека");
    db.session.identity.story_period = 2;
    assert_eq!(db.stories()[1].value, "Кино");
}
#[test]
fn premium_statistics_require_both_checks_and_stay_out_of_library_snapshot() {
    let mut state = Remote::Checking(0);
    assert!(!state.checked(true, true));
    assert!(!state.checked(true, true));
    assert!(state.checked(false, true));
    assert!(!state.checked(false, true));
    assert!(matches!(state, Remote::Loading));
    state = Remote::Checking(0);
    assert!(!state.checked(false, false));
    assert!(!state.checked(true, false));
    assert!(matches!(state, Remote::Locked));
    let request = Request::new(Job::Statistics, json!(null));
    assert_eq!(request.method, "GET");
    assert!(request.path.ends_with("/api/premium/statistics"));
    let data:Statistics=serde_json::from_value(json!({"seconds":7300,"sessions":2,"months":[{"month":"2026-12","seconds":7300}],"artists":[{"artist":"A","seconds":7200}],"tracks":[{"title":"PRIVATE_ACCOUNT_TRACK","artist":"A","seconds":3600}]})).unwrap();
    assert_eq!(data.tracks[0].name, "PRIVATE_ACCOUNT_TRACK");
    let mut db = Library::default();
    db.session.identity.remote = Remote::Ready(data);
    assert!(!serde_json::to_string(&db)
        .unwrap()
        .contains("PRIVATE_ACCOUNT_TRACK"));
}
