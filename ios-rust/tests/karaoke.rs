use nightwell_ios::{lyrics::Lyrics, playback::Queue, ui::*};
use serde_json::json;

#[test]
fn absolute_word_times_survive_cache_and_seek() {
    let input = json!({"lines":[{"time":2,"text":" 🎧  Синий свет!","words":[
        {"text":"🎧 ","start":2.25},{"text":"Синий","time":2.75},{"text":" свет!","start_ms":3200}
    ]},{"time":5,"text":"Дальше"}]});
    let l: Lyrics = serde_json::from_value(input).unwrap();
    let cached: Lyrics = serde_json::from_slice(&serde_json::to_vec(&l).unwrap()).unwrap();
    let c = cached.cues(0, 0.);
    assert!(c.exact);
    assert_eq!(cached.active(1.99), None);
    assert_eq!(cached.active(5.), Some(1));
    assert_eq!(c.highlighted(2.), 0);
    assert_eq!(c.highlighted(2.25), 3);
    assert_eq!(
        c.highlighted(3.2),
        " 🎧  Синий свет!".encode_utf16().count()
    );
    assert_eq!(c.highlighted(2.99), " 🎧  Синий".encode_utf16().count());
}
#[test]
fn invalid_optional_timing_falls_back_to_weighted_legacy_lines() {
    for words in [
        json!(null),
        json!("invalid"),
        json!([{"text":"не совпало","start":1}]),
        json!([{"text":"Я","time":1.8},{"text":"продолжаю","time":1.6}]),
        json!([{"text":"Я","time":1},{"text":"продолжаю","time":12}]),
    ] {
        let l:Lyrics=serde_json::from_value(json!({"lines":[{"time":3,"text":"конец"},{"time":1,"text":"Я продолжаю","words":words}]})).unwrap();
        let c = l.cues(0, 10.);
        assert!(!c.exact);
        assert_eq!(c.highlighted(1.), 1);
        assert_eq!(c.highlighted(1.9), 11);
        assert_eq!(l.current(1.2), Some("Я продолжаю"));
    }
}
#[test]
fn plain_and_final_line_have_sensible_boundaries() {
    let plain: Lyrics =
        serde_json::from_value(json!({"plain":"Без таймкодов","lines":[]})).unwrap();
    assert_eq!(plain.current(99.), None);
    let l: Lyrics =
        serde_json::from_value(json!({"lines":[{"time":5,"text":"свет свет"}]})).unwrap();
    assert_eq!(l.cues(0, 0.).highlighted(6.), 4);
    assert_eq!(l.cues(0, 6.).highlighted(5.6), 9);
    assert_eq!(l.cues(0, 180.).highlighted(7.), 9);
}
fn queue() -> Queue {
    let mut q = Queue::default();
    q.start(&["a".into(), "b".into(), "c".into()], 0, false);
    q
}
#[test]
fn counted_repeat_is_cancelled_by_manual_steps() {
    let mut q = queue();
    q.set_count(3);
    for remain in [2, 1] {
        assert!(q.advance(true, 0));
        assert_eq!(q.current(), Some("a"));
        assert_eq!(q.remaining, remain);
    }
    assert!(q.advance(true, 0));
    assert_eq!(q.current(), Some("b"));
    q.set_count(20);
    assert!(q.advance(false, 0));
    assert_eq!(q.remaining, 0);
    assert_eq!(q.current(), Some("c"));
}
#[test]
fn shuffle_swipe_preview_matches_action_and_respects_manual_order() {
    let mut q = queue();
    q.cycle_shuffle();
    q.cycle_shuffle();
    assert!(q.smart_shuffle);
    assert!(q.insert("c", true));
    let preview = q.next_index(150);
    assert!(q.advance(false, 150));
    assert_eq!(preview, Some(q.index));
    assert_eq!(q.current(), Some("c"));
    assert!(q.advance(false, 1));
    assert_eq!(q.current(), Some("b"));
    q.cycle_shuffle();
    assert!(!q.smart_shuffle && !q.shuffle);
}
#[test]
fn full_and_mini_paging_commits_only_the_displayed_track() {
    let mut q = queue();
    q.select(1);
    let pages = q.swipe_pages(0);
    assert_eq!(pages, [0, 1, 2]);
    for w in [191., 264., 306.9, 380.] {
        let target = |offset| q.swipe_target(&pages, "b", 1, w, offset);
        assert_eq!(target(0.), Some(0));
        assert_eq!(target(w), None);
        assert_eq!(target(w * 1.6), None);
        assert_eq!(target(2. * w), Some(2));
        assert_eq!(target(f64::NAN), None);
    }
    q.select(2);
    assert_eq!(q.swipe_target(&pages, "b", 1, 300., 0.), None);
    assert_eq!(q.swipe_pages(0), [1, 2]);
    q.select(0);
    assert_eq!(q.swipe_pages(0), [0, 1]);
}
#[test]
fn swipe_preferences() {
    assert!(matches!(
        SwipeUp::default().action("id"),
        Some(Action::Share(_))
    ));
    assert!(SwipeUp::Disabled.action("x").is_none());
}
