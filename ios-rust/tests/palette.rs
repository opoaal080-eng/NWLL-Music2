use nightwell_ios::palette::{extract, Placement, SIDE};
#[test]
fn artwork_clusters_keep_hues_and_ignore_a_white_logo() {
    let n = SIDE * SIDE;
    let mut image = [175, 23, 19, 255].repeat(n / 2);
    image.extend([8, 45, 177, 255].repeat(n / 3));
    image.extend([255, 255, 255, 255].repeat(n / 6));
    let [a, b] = extract(&image).unwrap();
    assert!(a[0] > 0.6 && a[2] < 0.1);
    assert!(b[2] > 0.6 && b[0] < 0.1);
    let [a, b] = extract(&[8, 45, 177, 255].repeat(n)).unwrap();
    assert_eq!(b, a.map(|x| x * 0.66));
}
#[test]
fn neutral_and_transparent_artwork_do_not_gain_unrelated_hues() {
    for grey in [0, 15, 127, 255] {
        let [a, b] = extract(&[grey, grey, grey, 255].repeat(SIDE * SIDE)).unwrap();
        assert_eq!(a, [a[0]; 3]);
        assert_eq!(b, a.map(|x| x * 0.68));
    }
    assert!(extract(&[255, 0, 0, 10].repeat(SIDE * SIDE)).is_none());
    assert!(extract(&[]).is_none());
}
#[test]
fn swift_end_lights_are_mirrored_and_home_follows_the_perimeter() {
    use Placement::*;
    for (w, h) in [(393., 852.), (852., 393.), (1024., 1366.)] {
        for tick in 0..96 {
            let t = tick as f64 / 96.;
            for i in 0..6 {
                let [x, y] = Perimeter.light(i, w, h, t, false).center;
                assert!(x == 0. || x == w || y == 0. || y == h);
            }
            for i in 0..4 {
                let [x, y] = Top.light(i, w, h, t, false).center;
                let [u, v] = Bottom.light(i, w, h, t, false).center;
                assert_eq!(x, u);
                assert!((h - y - v).abs() < 0.0001);
                assert!(y < h * 0.18);
            }
        }
        assert_eq!(Top.light(0, w, h, 0.2, true).center, [0.5 * w, 0.]);
        assert_eq!(Bottom.light(0, w, h, 0.4, true).center, [0.5 * w, h]);
    }
}
