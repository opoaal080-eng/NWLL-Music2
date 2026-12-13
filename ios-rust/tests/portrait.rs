use nightwell_ios::{
    api::{Job, Request},
    portrait::{advance, Lookup::*, Next::*},
};
use serde_json::{json, Value};
const PIC: &str =
    "https://cdn-images.dzcdn.net/images/artist/1234567890abcdef1234567890abcdef/640x640.jpg";
#[test]
fn photo_is_an_exact_match_with_a_real_artist_image() {
    let artist = json!({"name":"Beyoncé","id":13,"picture_big":PIC});
    assert_eq!(
        advance(Artists, " BEYONCE ", &json!({"data":[artist,artist]})),
        Photo(PIC.into())
    );
    assert_eq!(
        advance(Artists, "Beyonce tribute", &json!({"data":[artist]})),
        Query(Tracks)
    );
    assert_eq!(advance(TrackArtist(15), "Beyonce", &artist), End);
    for url in [
        PIC.replace("artist", "album"),
        PIC.replace("dzcdn.net", "dzcdn.net.example"),
        PIC.replace("https", "http"),
        PIC.replace("1234567890abcdef", "0000000000000000"),
    ] {
        assert_eq!(
            advance(
                Artists,
                "A",
                &json!({"data":[{"name":"A","id":4,"picture_xl":url}]})
            ),
            Query(Detail(4))
        );
    }
}
#[test]
fn namesakes_require_a_clear_leader_or_one_artist_across_track_results() {
    let candidate = |id, fans| json!({"name":"Артист","id":id,"nb_fan":fans});
    let results = |fans| json!({"data":[candidate(1,200),candidate(2,fans)]});
    assert_eq!(advance(Artists, "артист", &results(999)), Query(Tracks));
    assert_eq!(advance(Artists, "артист", &results(1000)), Query(Detail(2)));
    assert_eq!(advance(Detail(2), "артист", &Value::Null), Query(Tracks));
    let tracks = |id| json!({"data":[{"artist":candidate(7,15)},{"artist":candidate(id,15)}]});
    assert_eq!(advance(Tracks, "Артист", &tracks(7)), Query(TrackArtist(7)));
    assert_eq!(advance(Tracks, "Артист", &tracks(8)), End);
    assert_eq!(
        advance(
            TrackArtist(7),
            "Артист",
            &json!({"id":7,"name":"Артист","picture_medium":PIC})
        ),
        Photo(PIC.into())
    );
}
#[test]
fn lookup_paths_keep_search_terms_separate_from_host_and_parameters() {
    let name = "A & B/#".to_string();
    let a = Request::new(Job::Portrait(name.clone()), Value::Null);
    let b = Request::new(Job::PhotoSearch(name, Artists), Value::Null);
    assert_eq!(
        a.path,
        "https://music.nightwell.fun/api/artists/avatar?name=A%20%26%20B%2F%23"
    );
    assert_eq!(
        b.path,
        "https://api.deezer.com/search/artist?q=A%20%26%20B%2F%23&limit=40"
    );
    assert_eq!(b.method, "GET");
}
