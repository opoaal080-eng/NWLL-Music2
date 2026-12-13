use nightwell_ios::{library::Track, transfer::*};
use serde_json::Value;
#[test]
fn swift_parity() {
    let model: Value = serde_json::from_str(include_str!(
        "../../scripts/fixtures/transfer-model-v2.json"
    ))
    .unwrap();
    for v in model["parity"].as_array().unwrap() {
        let features = serde_json::from_value(v["features"].clone()).unwrap();
        assert!((predict(&features) - v["probability"].as_f64().unwrap()).abs() < 1e-6);
    }
}
#[test]
fn swift_recall() {
    let cases: Vec<Value> =
        serde_json::from_str(include_str!("../../scripts/fixtures/transfer-recall.json")).unwrap();
    let mut failed = vec![];
    for mut v in cases {
        let rows: Vec<Track> = serde_json::from_value(v["candidates"].take()).unwrap();
        v["query"]["id"] = "".into();
        let q: Track = serde_json::from_value(v["query"].take()).unwrap();
        let mode = match v["mode"].as_str() {
            Some("safe") => Mode::Safe,
            Some("balanced") => Mode::Balanced,
            _ => Mode::Wide,
        };
        let hit = Catalog::new(&rows).find(&q, mode, true);
        if hit.id.as_deref() != v["expected"].as_str() {
            failed.push((v["name"].clone(), hit))
        }
    }
    assert!(failed.is_empty(), "{failed:?}");
}
