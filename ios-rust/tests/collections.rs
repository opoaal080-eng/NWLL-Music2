use nightwell_ios::{
    api::{Job, Request},
    collections::{performers, Artists},
    library::Library,
};
use serde_json::{json, Value};

#[test]
fn artist_sync_respects_account_and_newer_offline_edits() {
    let mut artists = Artists::default();
    assert!(artists.toggle("Кино"));
    let batch = artists.pending.clone();
    assert!(artists.toggle(" киНО "));
    assert!(artists.toggle("Луна"));
    let response =
        json!({"account_id":"a","artists":[{"name":"Кино"},{"name":"ДДТ"},{"name":"ддт"}]});
    assert!(!artists.sync("b", &batch, &response));
    assert_eq!(artists.names, ["Луна"]);
    assert!(artists.sync("a", &batch, &response));
    assert_eq!(artists.names, ["Луна", "ДДТ"]);
    assert_eq!(artists.pending.len(), 2);
    assert_eq!(
        performers("Кино, ДДТ (feat. Луна)"),
        ["Кино", "ДДТ", "Луна"]
    );
}
#[test]
fn daily_cache_is_independent_of_favorites_and_personal_lists() {
    let mut db: Library = serde_json::from_value(json!({"likes":["a"],"downloads":["b"]})).unwrap();
    assert!(db.artists.names.is_empty());
    let daily = json!({"date":"2026-12-12","playlists":[{"id":"d","name":"Вечер","tracks":[{"id":"x","title":"Трек","artist":"Кино"}],"saved":true,"saved_playlist_id":"my-copy"}]});
    db.set_daily(serde_json::from_value(daily).unwrap());
    let restored: Library = serde_json::from_slice(&serde_json::to_vec(&db).unwrap()).unwrap();
    assert_eq!(restored.daily.playlists[0].ids, ["x"]);
    assert_eq!(restored.tracks["x"].artist, "Кино");
    assert_eq!(restored.likes, ["a"]);
    assert!(restored.lists.is_empty() && restored.artists.names.is_empty());
    let remove = Request::new(
        Job::SaveDaily("d".into(), Some("my-copy".into())),
        Value::Null,
    );
    assert_eq!(remove.method, "DELETE");
    assert!(remove.path.ends_with("/api/playlists/my-copy"));
    let save = Request::new(
        Job::SaveDaily("day/1".into(), None),
        json!({"track_ids":["x"]}),
    );
    assert!(save
        .path
        .ends_with("/api/daily-public-playlists/day%2F1/save"));
    assert_eq!(save.method, "POST");
}
