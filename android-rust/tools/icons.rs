// Build the Nightwell glyphs as Android VectorDrawables. Paths use a shared
// 24-point grid. Each symbol can include both an outline and solid detail.
use std::{env, fs, io, path::Path};

const HEART: &str = "M12 5.6 C8 -0.1 1.4 3.2 1.4 9 C1.4 13.7 6.2 17.8 11.1 21.1 Q12 21.7 12.9 21.1 C17.8 17.8 22.6 13.7 22.6 9 C22.6 3.2 16 -0.1 12 5.6 Z";
const PLAY: &str = "M5 3.8 Q5 1.4 7.2 2.6 L21 10.6 Q23.1 12 21 13.4 L7.2 21.4 Q5 22.6 5 20.2 Z";
const SHINE: &str = "M14.4 6.1 C15.6 12 16.4 12.8 22 14 Q23.3 14.5 22 15 C16.4 16.1 15.6 17 14.4 22.7 Q13.9 23.8 13.4 22.7 C12.3 17 11.4 16.1 5.8 15 Q4.5 14.5 5.8 14 C11.4 12.8 12.3 12 13.4 6.1 Q13.9 5 14.4 6.1 Z";
const STAR: &str = "M12 1.6 L15.2 8.3 L22.7 9.3 L17.2 14.6 L18.6 22 L12 18.4 L5.4 22 L6.8 14.6 L1.3 9.3 L8.8 8.3 Z";
const DISLIKE: &str = "M17 3.4 H7 Q4.5 3.4 3.8 6 L2 12.4 Q1.6 15 4.1 15 H9 L8.2 19.3 C7.7 22 10 23.2 11.5 21 L16.7 13.8 H20.5 Q22 13.8 22 12.3 V5 Q22 3.4 20.5 3.4 Z";
const BUBBLE: &str = "M6 17.7 Q2 17.7 2 13.7 V6.5 Q2 2.5 6 2.5 H18 Q22 2.5 22 6.5 V13.7 Q22 17.7 18 17.7 H11 L6 22 Z";
const CIRCLE: &str = "M12 1.8 A10.2 10.2 0 1 1 12 22.2 A10.2 10.2 0 1 1 12 1.8 Z";
const PEOPLE: &str = "M15.5 11 A4.2 4.2 0 1 0 15.5 2.6 A4.2 4.2 0 1 0 15.5 11 Z M9.4 21 Q7.9 21 8.2 19.6 C9.8 11.8 21.2 11.8 22.8 19.6 Q23.1 21 21.6 21 Z M6 11.7 A3.3 3.3 0 1 0 6 5.1 A3.3 3.3 0 1 0 6 11.7 Z M7.2 14.8 Q2.5 14.6 1.2 19 Q0.9 20.2 2.2 20.2 H5";
const FOLDER: &str = "M1.6 6 Q1.6 3.6 4 3.6 H9 L12 6.6 H20 Q22.4 6.6 22.4 9 V18 Q22.4 20.4 20 20.4 H4 Q1.6 20.4 1.6 18 Z";
const REPEAT: &str = "M2 12 V10 Q2 6 6 6 H20 L16.5 2.6 M20 6 L16.5 9.4 M22 12 V14 Q22 18 18 18 H4 L7.5 14.6 M4 18 L7.5 21.4";
const PLUS: &str = "M12 6.7 V17.3 M6.7 12 H17.3";
const CHECK: &str = "M7 12 L10.6 15.8 L17.2 8.4";

struct Set<'a>(&'a Path);
impl Set<'_> {
    fn draw(&self, names: &str, width: f32, stroke: &str, fill: &str) -> io::Result<()> {
        let mut xml = String::from(
            r##"<vector xmlns:android="http://schemas.android.com/apk/res/android"
    android:width="24dp" android:height="24dp" android:viewportWidth="24" android:viewportHeight="24">"##,
        );
        if names == "favorite" {
            xml.push_str(&format!(
                r##"
    <group android:pivotX="12" android:pivotY="12" android:rotation="-11">
        <path android:pathData="{HEART}">
            <aapt:attr xmlns:aapt="http://schemas.android.com/aapt" name="android:fillColor">
                <gradient android:type="linear" android:startX="2" android:startY="1"
                    android:endX="21" android:endY="22" android:startColor="#ECD2FF"
                    android:centerColor="#C284FA" android:endColor="#8348D9"/>
            </aapt:attr>
        </path>
    </group>"##
            ));
        }
        if !fill.is_empty() {
            xml.push_str(&format!(
                r##"
    <path android:fillColor="#FFFFFFFF" android:fillType="evenOdd" android:pathData="{fill}"/>"##
            ));
        }
        if !stroke.is_empty() {
            xml.push_str(&format!(r##"
    <path android:strokeColor="#FFFFFFFF" android:strokeWidth="{width}" android:strokeLineCap="round"
        android:strokeLineJoin="round" android:pathData="{stroke}"/>"##));
        }
        xml.push_str("\n</vector>\n");
        for name in names.split_whitespace() {
            let path = self.0.join(format!("nw_{}.xml", name.replace('.', "_")));
            fs::write(path, &xml)?;
        }
        Ok(())
    }
    fn line(&self, names: &str, d: &str) -> io::Result<()> {
        self.draw(names, 1.9, d, "")
    }
    fn solid(&self, names: &str, d: &str) -> io::Result<()> {
        self.draw(names, 0., "", d)
    }
}

fn generate(dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let v = Set(dir);
    // Main navigation and player.
    v.draw("brand", 4.4, "M4 19.6 V4.4 L20 19.6 V4.4", "")?;
    v.draw("house.fill",2.3,"M1.4 11 L11 2.8 Q12 2 13 2.8 L22.6 11 M18.8 7.7 V4.6",
        "M4 11.1 L12 4.4 L20 11.1 V20 Q20 22 18 22 H15 V15.5 Q15 14.5 14 14.5 H10 Q9 14.5 9 15.5 V22 H6 Q4 22 4 20 Z")?;
    v.draw("house",2.1,"M1.4 11 L11 2.8 Q12 2 13 2.8 L22.6 11 M18.8 7.7 V4.6 M4.3 9 V20 Q4.3 21.5 6 21.5 H9.3 V15 H14.7 V21.5 H18 Q19.7 21.5 19.7 20 V9","")?;
    v.draw(
        "magnifyingglass",
        2.4,
        "M18.5 10.4 A8.1 8.1 0 1 1 2.3 10.4 A8.1 8.1 0 1 1 18.5 10.4 Z M16.2 16.2 L22 22",
        "",
    )?;
    v.draw(
        "library",
        1.65,
        "M2 2 H5.6 V22 H2 Z M8.7 2 H12.3 V22 H8.7 Z M15 3.9 L18.2 3.1 L22.8 20.9 L19.6 21.7 Z",
        "",
    )?;
    v.draw(
        "line.3.horizontal",
        2.3,
        "M1.7 6.5 H22.3 M1.7 12 H22.3 M1.7 17.5 H22.3",
        "",
    )?;
    v.draw("chevron.left", 3.1, "M16.4 2.9 L7.3 12 L16.4 21.1", "")?;
    v.draw("chevron.right", 3.1, "M7.6 2.9 L16.7 12 L7.6 21.1", "")?;
    v.draw("chevron.down", 2.7, "M2.6 7.5 L12 16.9 L21.4 7.5", "")?;
    v.draw(
        "chevron.up chevron.compact.up",
        2.7,
        "M2.6 16.5 L12 7.1 L21.4 16.5",
        "",
    )?;
    v.draw("ellipsis", 4.3, "M3 12 h0.01 M12 12 h0.01 M21 12 h0.01", "")?;
    v.draw("heart", 2.15, HEART, "")?;
    v.solid("heart.fill", HEART)?;
    v.solid("favorite", "")?;
    v.line("play", PLAY)?;
    v.solid("play.fill", PLAY)?;
    v.draw("pause", 2.4, "M7 3.5 V20.5 M17 3.5 V20.5", "")?;
    v.draw("pause.fill", 5.5, "M7.1 4.8 V19.2 M16.9 4.8 V19.2", "")?;
    v.draw(
        "forward.end",
        2.4,
        "M20.6 3.6 V20.4 M4 4.8 Q4 3.3 5.3 4.2 L17 11.4 Q18 12 17 12.6 L5.3 19.8 Q4 20.7 4 19.2 Z",
        "",
    )?;
    v.draw("backward.end",2.4,"M3.4 3.6 V20.4 M20 4.8 Q20 3.3 18.7 4.2 L7 11.4 Q6 12 7 12.6 L18.7 19.8 Q20 20.7 20 19.2 Z","")?;
    v.draw(
        "forward.end.fill",
        3.,
        "M21 3.6 V20.4",
        "M3 4 Q3 2 5 3.4 L18 11 Q19.6 12 18 13 L5 20.6 Q3 22 3 20 Z",
    )?;
    v.draw(
        "backward.end.fill",
        3.,
        "M3 3.6 V20.4",
        "M21 4 Q21 2 19 3.4 L6 11 Q4.4 12 6 13 L19 20.6 Q21 22 21 20 Z",
    )?;
    v.draw("shuffle",2.3,"M1.5 6 H4 C9 6 12 18 17 18 H22 M18.5 14.6 L22 18 L18.5 21.4 M1.5 18 H4 Q6.1 18 9 14.3 M14.5 8.1 Q16 6 18 6 H22 M18.5 2.6 L22 6 L18.5 9.4","")?;
    v.draw("repeat", 2.2, REPEAT, "")?;
    v.draw(
        "repeat.1",
        2.1,
        &format!("{REPEAT} M10.7 10.8 L12.4 9 V15"),
        "",
    )?;
    v.line("hand.thumbsdown", &format!("{DISLIKE} M17 3.5 V13.6"))?;
    v.solid(
        "hand.thumbsdown.fill",
        &format!("{DISLIKE} M16.2 3.5 H17.9 V13.8 H16.2 Z"),
    )?;
    v.line(
        "text.bubble bubble.left",
        &format!("{BUBBLE} M6 8 H18 M6 12 H13.6"),
    )?;
    v.solid(
        "text.bubble.fill",
        &format!("{BUBBLE} M6 7 H18 V9 H6 Z M6 11 H14 V13 H6 Z"),
    )?;
    v.line(
        "quote.bubble",
        &format!("{BUBBLE} M7.5 8 H9 V10.5 L7.5 12 M14 8 H15.5 V10.5 L14 12"),
    )?;
    v.draw("list.bullet",2.1,"M8.2 5 H22 M8.2 12 H22 M8.2 19 H22","M1 5 a1.6 1.6 0 1 0 3.2 0 a1.6 1.6 0 1 0 -3.2 0 M1 12 a1.6 1.6 0 1 0 3.2 0 a1.6 1.6 0 1 0 -3.2 0 M1 19 a1.6 1.6 0 1 0 3.2 0 a1.6 1.6 0 1 0 -3.2 0")?;
    v.line("slider.vertical.3","M4 2 V12 M4 17 V22 M12 2 V7 M12 12 V22 M20 2 V14 M20 19 V22 M2 12 H6 V17 H2 Z M10 7 H14 V12 H10 Z M18 14 H22 V19 H18 Z")?;
    v.line("slider.horizontal.3","M2 4 H12 M17 4 H22 M2 12 H7 M12 12 H22 M2 20 H14 M19 20 H22 M12 2 H17 V6 H12 Z M7 10 H12 V14 H7 Z M14 18 H19 V22 H14 Z")?;
    // Library, profile and devices.
    v.draw("music.note.list",1.9,"M2 5 H10 M2 9.5 H10 M2 14 H10","M14 4 Q14 3 15 2.8 L22 1.3 V7 L16 8.3 V17.6 C16 22.5 8.3 24 8.3 19 C8.3 16.8 10.1 15.5 14 15 Z")?;
    v.solid("music.note","M9 4.1 L21 1.5 V16.8 C21 21.3 14.3 22 14.3 18 C14.3 15.7 16 15 19 14.5 V7 L11 8.8 V19 C11 23.2 4.3 24 4.3 20 C4.3 17.9 6 17 9 16.6 Z")?;
    v.line(
        "music.mic",
        "M9.8 8.5 A6.2 6.2 0 1 1 15.5 14.2 L5 22 L2 19 Z M10 8 L16 14 M6 20 L8 22",
    )?;
    v.draw(
        "arrow.down.to.line",
        2.4,
        "M12 2 V17 M4.5 10 L12 17.5 L19.5 10 M4 22 H20",
        "",
    )?;
    v.solid("sparkle", "M12 0.6 C14 10 14 10 23.4 12 C14 14 14 14 12 23.4 C10 14 10 14 0.6 12 C10 10 10 10 12 0.6 Z")?;
    v.solid("sparkles",&format!("{SHINE} M5 3.7 Q5.6 8 9.6 8.3 Q5.5 9 5 13 Q4.5 9 0.5 8.3 Q4.4 8 5 3.7 M10.2 0.4 Q10.6 3.1 13.2 3.3 Q10.9 3.5 10.2 6.2 Q9.6 3.6 7.3 3.3 Q9.8 3.1 10.2 0.4") )?;
    v.draw(
        "waveform waveform.path",
        1.8,
        "M1 12 H4 L5 8 L7.2 18 L9.3 4 L12 22 L14.5 2 L16.7 18 L19 8 L20 12 H23",
        "",
    )?;
    v.draw(
        "clock.arrow.circlepath",
        2.1,
        "M2.4 11 A9.8 9.8 0 1 1 5 18.9 M0.9 8.6 L2.4 12 L5.3 9.6 M12 6 V12 L15.6 16",
        "",
    )?;
    v.draw("person.2", 1.7, PEOPLE, "")?;
    v.draw(
        "person.2.slash",
        1.7,
        &format!("{PEOPLE} M2 1.8 L22 22"),
        "",
    )?;
    v.line("person.2.wave.2","M13 11 A3 3 0 1 0 13 5 A3 3 0 1 0 13 11 M7.6 20 C8 12 18 12 18.4 20 Z M5 12 A2.3 2.3 0 1 0 5 7.4 A2.3 2.3 0 1 0 5 12 M6 15 Q2 15 1 19 H4 M18 5 Q20 8 18 11 M21 2 Q24.5 8 21 14")?;
    v.line(
        "person.crop.circle",
        &format!("{CIRCLE} M12 13 A4 4 0 1 0 12 5 A4 4 0 1 0 12 13 M5 19 Q12 11 19 19"),
    )?;
    v.solid("person.crop.circle.fill",&format!("{CIRCLE} M12 13 A4 4 0 1 0 12 5 A4 4 0 1 0 12 13 M5.4 19 Q12 10.8 18.6 19 Q12 24 5.4 19"))?;
    v.line("person.crop.circle.badge.minus","M2 12 A10 10 0 1 1 12 22 M12 12 A3.5 3.5 0 1 0 12 5 A3.5 3.5 0 1 0 12 12 M11 15 Q17 14 19 19 M2 18 H9")?;
    v.line("person.badge.plus","M9 11 A4.4 4.4 0 1 0 9 2.2 A4.4 4.4 0 1 0 9 11 M14 16 Q4 11 1.6 21 H13 M19 13 V21 M15 17 H23")?;
    v.line("gearshape","M10 1.4 H14 L14.8 4 L16.1 4.6 L18.6 3.3 L21.1 6 L20 8.3 L20.5 9.6 L22.8 10.5 V14 L20.2 14.8 L19.7 16.1 L21 18.5 L18.4 21 L16.1 19.8 L14.7 20.3 L13.9 22.7 H10.1 L9.3 20.3 L7.9 19.8 L5.6 21 L3 18.5 L4.3 16.1 L3.8 14.8 L1.2 14 V10.5 L3.6 9.6 L4 8.3 L2.9 6 L5.4 3.3 L7.9 4.6 L9.2 4 Z M12 16 A4 4 0 1 0 12 8 A4 4 0 1 0 12 16")?;
    v.line(
        "at",
        "M17 7 V14 C17 18 22 17 22 12 A10 10 0 1 0 16 21 M17 12 A5 5 0 1 0 7 12 A5 5 0 1 0 17 12",
    )?;
    v.line("lock","M7 10 V7 A5 5 0 0 1 17 7 V10 M6 10 H18 Q20 10 20 12 V20 Q20 22 18 22 H6 Q4 22 4 20 V12 Q4 10 6 10 Z M12 15 V17.5")?;
    v.line("envelope","M4 4 H20 Q22 4 22 6 V18 Q22 20 20 20 H4 Q2 20 2 18 V6 Q2 4 4 4 Z M3 5 L12 13 L21 5 M3 19 L9 12 M21 19 L15 12")?;
    v.line(
        "square.grid.2x2",
        "M2 2 H10 V10 H2 Z M14 2 H22 V10 H14 Z M2 14 H10 V22 H2 Z M14 14 H22 V22 H14 Z",
    )?;
    v.line(
        "chart.bar",
        "M2 12 H6 V21 H2 Z M10 7 H14 V21 H10 Z M18 3 H22 V21 H18 Z",
    )?;
    v.line("iphone apps.iphone","M8 1.6 H16 Q19 1.6 19 4.6 V19.4 Q19 22.4 16 22.4 H8 Q5 22.4 5 19.4 V4.6 Q5 1.6 8 1.6 Z M10 4 H14 M10 19.5 H14")?;
    v.line("desktopcomputer", "M2 4 H22 V17 H2 Z M12 17 V21 M8 21 H16")?;
    v.line("globe",&format!("{CIRCLE} M2 12 H22 M4 6 Q12 9 20 6 M4 18 Q12 15 20 18 M12 2 C6 5 6 19 12 22 C18 19 18 5 12 2 Z"))?;
    v.line("iphone.and.arrow.forward","M7 7 V3 Q7 2 9 2 H18 Q20 2 20 4 V20 Q20 22 18 22 H9 Q7 22 7 20 V17 M1 12 H15 M11 8 L15 12 L11 16")?;
    v.line("rectangle.portrait.and.arrow.right","M17 7 V4 Q17 2 15 2 H5 Q3 2 3 4 V20 Q3 22 5 22 H15 Q17 22 17 20 V17 M10 12 H23 M19 8 L23 12 L19 16")?;
    v.line(
        "crown",
        "M2 6 L7 12 L12 4 L17 12 L22 6 L19 20 H5 Z M5 16 H19",
    )?;
    v.line("star", STAR)?;
    v.solid("star.fill", STAR)?;
    v.line("wifi","M2 8 Q12 -0.5 22 8 M5.4 11.6 Q12 6 18.6 11.6 M8.7 15.2 Q12 12.5 15.3 15.2 M11.6 18.8 H12.4")?;
    v.line("wifi.slash","M2 8 L4 6.5 M9 4.5 Q16 3 22 8 M5.4 11.6 L7 10.5 M14 9 Q17 9.6 18.6 11.6 M8.7 15.2 Q10 14 12 14 M11.6 18.8 H12.4 M2 2 L22 22")?;
    // Compact controls and status badges.
    v.line("circle", CIRCLE)?;
    v.draw("plus", 2.4, "M12 3 V21 M3 12 H21", "")?;
    v.draw("minus", 2.4, "M3 12 H21", "")?;
    v.draw("xmark", 2.7, "M4 4 L20 20 M4 20 L20 4", "")?;
    v.draw("checkmark", 2.6, "M2 12 L9 19 L22 5", "")?;
    for (name, detail) in [
        ("plus.circle", PLUS),
        ("checkmark.circle", CHECK),
        ("nosign", "M5 5 L19 19"),
        ("info.circle", "M11 11 H12 V17 M11 7 H12"),
        (
            "questionmark.circle",
            "M8.8 8.5 C9 4.7 16 4.7 15.4 9.5 Q15.4 11 12 13 V14 M12 17 V17.4",
        ),
        ("exclamationmark.circle", "M12 6 V13 M12 17 V17.4"),
        ("ellipsis.circle", "M7 12 h0.3 M12 12 h0.3 M17 12 h0.3"),
        ("play.circle", "M10 7.5 L17 12 L10 16.5 Z"),
        ("pause.circle", "M9.5 8 V16 M14.5 8 V16"),
        ("clock", "M12 6 V12 L16 15"),
        ("arrow.down.circle", "M12 6 V17 M7 12 L12 17 L17 12"),
    ] {
        v.line(name, &format!("{CIRCLE} {detail}"))?;
    }
    for (name, hole) in [
        ("minus.circle.fill","M6 11 H18 V13 H6 Z"),
        ("xmark.circle.fill","M7 8.4 L8.4 7 L12 10.6 L15.6 7 L17 8.4 L13.4 12 L17 15.6 L15.6 17 L12 13.4 L8.4 17 L7 15.6 L10.6 12 Z"),
        ("arrow.down.circle.fill","M11 6 H13 V14 L16.5 10.5 L18 12 L12 18 L6 12 L7.5 10.5 L11 14 Z"),
        ("arrow.right.circle.fill","M6 11 V13 H14 L10.5 16.5 L12 18 L18 12 L12 6 L10.5 7.5 L14 11 Z"),
        ("checkmark.circle.fill","M5.5 12 L7 10.5 L10.3 14 L17 7 L18.5 8.5 L10.3 17.2 Z")
    ] {v.solid(name,&format!("{CIRCLE} {hole}"))?;}
    v.solid("checkmark.seal.fill","M12 0.6 L15 3 L19 3 L20.4 7 L23 9.5 L21.5 13 L22 17 L18 19 L16 22.4 L12 21 L8 22.4 L6 19 L2 17 L2.5 13 L1 9.5 L3.6 7 L5 3 L9 3 Z M5.5 12 L7 10.5 L10.3 14 L17 7 L18.5 8.5 L10.3 17.2 Z")?;
    v.line(
        "exclamationmark.triangle",
        "M1.5 21 L12 2 L22.5 21 Z M12 9 V14 M12 17 V17.4",
    )?;
    v.line(
        "xmark.shield",
        "M3 5 L12 2 L21 5 V11 Q21 18 12 22 Q3 18 3 11 Z M9 9 L15 15 M9 15 L15 9",
    )?;
    v.line("arrow.up", "M12 22 V2 M4 10 L12 2 L20 10")?;
    v.line("arrow.up.left", "M20 20 L4 4 M17 4 H4 V17")?;
    v.line(
        "arrow.up.arrow.down",
        "M6 21 V3 M1.5 7.5 L6 3 L10.5 7.5 M18 3 V21 M13.5 16.5 L18 21 L22.5 16.5",
    )?;
    v.line(
        "arrow.clockwise",
        "M12 4 A9 9 0 1 0 21 13 M12 4 H16 L13 1 M16 4 L13 7",
    )?;
    v.line(
        "arrow.counterclockwise",
        "M12 4 A9 9 0 1 1 3 13 M12 4 H8 L11 1 M8 4 L11 7",
    )?;
    v.line(
        "arrow.triangle.2.circlepath",
        "M2 11 A10 10 0 0 1 20 6 L20 2 M20 6 H16 M22 13 A10 10 0 0 1 4 18 L4 22 M4 18 H8",
    )?;
    v.line(
        "square.and.arrow.up",
        "M7 9 H3 V22 H21 V9 H17 M12 16 V2 M7 7 L12 2 L17 7",
    )?;
    v.line(
        "square.and.arrow.down",
        "M7 7 H3 V22 H21 V7 H17 M12 2 V16 M7 11 L12 16 L17 11",
    )?;
    v.line("bookmark", "M5 22 V4 Q5 2 7 2 H17 Q19 2 19 4 V22 L12 17 Z")?;
    v.line("folder", FOLDER)?;
    v.solid("folder.fill", FOLDER)?;
    v.line(
        "trash",
        "M3 5 H21 M9 5 V2 H15 V5 M6 6 L7 22 H17 L18 6 M10 9 V18 M14 9 V18",
    )?;
    v.line(
        "paperclip",
        "M18 10 L10 18 C7 21 4 17 7 14 L17 4 C21 0 25 6 21 10 L11 20 C5 26 -3 18 3 12 L13 2",
    )?;
    v.line(
        "doc",
        "M5 2 H14 L20 8 V22 H5 Z M14 2 V8 H20 M9 13 H16 M9 17 H13",
    )?;
    v.line(
        "doc.badge.plus",
        "M11 22 H4 V2 H14 L20 8 V11 M14 2 V8 H20 M18 14 V22 M14 18 H22",
    )?;
    v.line(
        "photo.badge.plus",
        "M12 19 H2 V4 H22 V10 M3 16 L9 10 L14 15 M17 8 H17.5 M19 14 V22 M15 18 H23",
    )?;
    v.line(
        "tray",
        "M2 14 L6 5 H18 L22 14 V20 H2 Z M2 14 H8 Q12 20 16 14 H22",
    )?;
    v.line("rectangle.stack", "M2 9 H22 V21 H2 Z M5 5.5 H19 M8 2 H16")?;
    v.line("sparkles.rectangle.stack","M2 9 H22 V22 H2 Z M5 5.5 H19 M8 2 H16 M12 11 L13 14.5 L17 15.5 L13 16.5 L12 20 L11 16.5 L7 15.5 L11 14.5 Z")?;
    v.line(
        "bubble.left.and.bubble.right",
        "M2 3 H17 V13 H8 L4 17 V13 H2 Z M20 8 H22 V18 H19 V22 L15 18 H10 V16",
    )?;
    v.line(
        "text.append text.badge.plus",
        "M2 5 H22 M2 11 H15 M2 17 H10 M18 14 V22 M14 18 H22",
    )?;
    v.draw(
        "text.line.first.and.arrowtriangle.forward",
        2.,
        "M2 5 H13 M2 12 H22 M2 19 H22",
        "M17 1 L23 5 L17 9 Z",
    )?;
    v.solid(
        "pin.fill",
        "M12 1 L23 12 L19 13 L14 17 L13 21 L9 17 L2 23 L1 22 L7 15 L3 11 L7 10 L11 5 Z",
    )?;
    v.line(
        "moon.zzz",
        "M9 2 A10 10 0 1 0 22 15 A10 10 0 0 1 9 2 Z M14 3 H20 L14 9 H20",
    )?;
    v.line(
        "hourglass",
        "M5 2 H19 V6 L13 12 L19 18 V22 H5 V18 L11 12 L5 6 Z M8 19 H16",
    )?;
    v.line(
        "eye.slash",
        "M2 2 L22 22 M9 5 Q17 3 23 12 L19 16 M5 7 L1 12 Q6 21 16 19 M8 9 A5 5 0 0 0 15 16",
    )?;
    v.line("scope","M3 12 A9 9 0 1 0 21 12 A9 9 0 1 0 3 12 M12 1 V7 M12 17 V23 M1 12 H7 M17 12 H23 M12 12 h0.1")?;
    v.line("paintpalette","M22 11 C22 -2 2 -1 2 12 Q2 21 12 22 Q15 22 14 19 Q11 15 17 15 Q22 16 22 11 Z M7 10 V11 M11 6 V7 M16 7 V8 M7 15 V16")?;
    Ok(())
}
fn main() -> io::Result<()> {
    generate(Path::new(
        &env::args_os().nth(1).expect("drawable directory"),
    ))
}
