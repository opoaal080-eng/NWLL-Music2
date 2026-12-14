use nightwell_ios::{
    api::{Job, Request, ORIGIN},
    covers::{self, Fallback::*},
    library::{cover, Track},
};
use serde_json::{json, Value};
use std::fs;

const DIRECT: &str = "https://i1.sndcdn.com/art.jpg";
const IMAGE: &str =
    "https://cdn-images.dzcdn.net/images/cover/1234567890abcdef1234567890abcdef/1000x1000.jpg";

fn track() -> Track {
    Track {
        id: "single".into(),
        title: "Sunrise".into(),
        artist: "Artist".into(),
        duration: Some(180.),
        ..Default::default()
    }
}
#[test]
fn try_nightwell_before_any_public_request() {
    let mut t = track();
    t.cover_url = Some("/api/covers/single".into());
    t.metadata.insert("artwork_url".into(), json!(DIRECT));
    let primary = Request::new(Job::Cover(t.id.clone()), Value::Null);
    assert_eq!(primary.path, format!("{ORIGIN}/api/covers/single"));
    assert_eq!(covers::server_url(&t), Some(primary.path));
    for status in [200, 401, 403, 429, 500, -1009] {
        assert_eq!(covers::next(&t, None, status, &Value::Null), None);
    }
    let direct = covers::next(&t, None, 404, &Value::Null).unwrap();
    assert_eq!(direct, Direct(DIRECT.into()));
    let req = Request::new(
        Job::PublicArt(t.id.clone(), direct.clone()),
        json!({"private":1}),
    );
    assert_eq!(req.path, DIRECT);
    assert_eq!(req.method, "GET");
    assert!(req.body.is_null());
    assert_eq!(covers::next(&t, Some(&direct), 200, &Value::Null), None);
    assert!(matches!(
        covers::next(&t, Some(&direct), 404, &Value::Null),
        Some(Search(_))
    ));
    t.id = "local_123".into();
    assert_eq!(covers::next(&t, None, 404, &Value::Null), None);
}

#[test]
fn match_artist_title_duration_and_valid_album_image() {
    let mut t = track();
    t.cover_url = Some("https://example.org?.sndcdn.com/photo".into());
    let search = covers::next(&t, None, 404, &Value::Null).unwrap();
    assert_eq!(
        search.url(),
        "https://api.deezer.com/search?q=Artist%20Sunrise&limit=12"
    );
    let row = json!({"artist":{"name":"artist"},"title":"Sunrise","duration":180,"album":{"cover_xl":IMAGE}});
    for (field, invalid) in [
        ("/artist/name", json!("Different")),
        ("/title", json!("Sunrise remix")),
        ("/duration", json!(220)),
        (
            "/album/cover_xl",
            json!(IMAGE.replace("dzcdn.net", "dzcdn.net.example.org")),
        ),
        (
            "/album/cover_xl",
            json!(IMAGE.replace("1234567890abcdef", "0000000000000000")),
        ),
    ] {
        let mut bad = row.clone();
        *bad.pointer_mut(field).unwrap() = invalid;
        assert_eq!(
            covers::next(&t, Some(&search), 200, &json!({"data":[bad]})),
            None
        );
    }
    let album = covers::next(&t, Some(&search), 200, &json!({"data":[row]})).unwrap();
    assert_eq!(album, Album(IMAGE.into()));
    assert_eq!(covers::next(&t, Some(&album), 404, &Value::Null), None);
}

#[test]
fn late_public_download_cannot_overwrite_the_server_file() {
    let dir = std::env::temp_dir().join(format!(
        "nw-cover-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&dir).unwrap();
    let id = "single";
    let public = covers::external_file(&dir, id);
    fs::write(&public, b"public").unwrap();
    assert_eq!(covers::displayed(&dir, id), public);
    fs::write(cover(&dir, id), b"server").unwrap();
    fs::write(&public, b"late").unwrap();
    assert_eq!(fs::read(covers::displayed(&dir, id)).unwrap(), b"server");
    fs::remove_dir_all(&dir).unwrap();
}
