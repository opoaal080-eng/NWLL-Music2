use super::*;
use unicode_normalization::UnicodeNormalization;
pub(super) fn raw_key(s: &str) -> String {
    s.nfkc()
        .flat_map(char::to_lowercase)
        .map(|c| if c == 'ё' { 'е' } else { c })
        .collect::<String>()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}
pub(super) fn code(s: &str) -> Option<String> {
    let s = s
        .to_ascii_uppercase()
        .replace(|c: char| c == '-' || c.is_whitespace(), "");
    (s.len() == 12
        && s.bytes().enumerate().all(|(i, c)| match i {
            0..=1 => c.is_ascii_uppercase(),
            2..=4 => c.is_ascii_alphanumeric(),
            _ => c.is_ascii_digit(),
        }))
    .then_some(s)
}
fn csv(text: &str, delim: char) -> Vec<Vec<String>> {
    let mut chars = text.chars().peekable();
    let (mut table, mut row, mut field, mut quoted) = (vec![], vec![], String::new(), false);
    while let Some(c) = chars.next() {
        if c == '"' {
            if quoted && chars.next_if_eq(&'"').is_some() {
                field.push('"')
            } else {
                quoted = !quoted
            }
        } else if !quoted && (c == delim || matches!(c, '\r' | '\n')) {
            row.push(std::mem::take(&mut field));
            if c != delim {
                table.push(std::mem::take(&mut row));
                if c == '\r' {
                    chars.next_if_eq(&'\n');
                }
            }
        } else {
            field.push(c)
        }
    }
    if quoted {
        return vec![];
    }
    row.push(field);
    table.push(row);
    table
}
fn named(v: &Value) -> Option<&str> {
    v.as_str().or_else(|| v["name"].as_str())
}
fn first<'a>(v: &'a Value, fields: &[&str]) -> Option<&'a Value> {
    fields
        .iter()
        .find_map(|k| v.get(*k).filter(|x| !x.is_null()))
}
pub fn prepare(text: &str) -> Result<Vec<Track>, &'static str> {
    let text = text.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    if text.len() > 1024 * 1024 {
        return Err("Максимальный размер 1 МБ");
    }
    let mut rows = vec![];
    let mut seen = HashSet::new();
    let mut count = 0;
    let mut add = |title: &str, artist: &str, duration: Option<f64>, isrc: Option<&str>| {
        let (title, artist) = (title.trim(), artist.trim());
        if title.is_empty()
            || artist.is_empty()
            || title.chars().count() > 300
            || artist.chars().count() > 300
        {
            return Err("Проверь название и исполнителя трека");
        }
        count += 1;
        if count > 1000 {
            return Err("Раздели список на части до 1000 треков");
        }
        let mut row = Track {
            title: title.into(),
            artist: artist.into(),
            duration: duration.filter(|s| *s > 0. && *s < 86400.),
            ..Default::default()
        };
        let identity = if let Some(c) = isrc.and_then(code) {
            row.metadata.insert("isrc".into(), c.clone().into());
            format!("isrc:{c}")
        } else {
            format!(
                "{}\n{}",
                raw_key(artist),
                raw_key(crate::credits::song(title))
            )
        };
        if seen.insert(identity) {
            rows.push(row)
        }
        Ok(())
    };
    if text.starts_with(['[', '{']) {
        let doc: Value = serde_json::from_str(text).map_err(|_| "Неверный формат JSON")?;
        let data = [
            &doc,
            &doc["tracks"],
            &doc["items"],
            &doc["audios"],
            &doc["playlist"]["tracks"],
            &doc["response"]["items"],
        ]
        .into_iter()
        .find_map(Value::as_array)
        .ok_or("В JSON нужен массив tracks, items или audios")?;
        for src in data {
            let v = first(src, &["track", "audio", "song"])
                .filter(|v| v.is_object())
                .unwrap_or(src);
            let a = first(
                v,
                &[
                    "artist",
                    "artists",
                    "performer",
                    "artist_name",
                    "artistName",
                ],
            )
            .unwrap_or(&Value::Null);
            let artist = if let Some(list) = a.as_array() {
                list.iter().filter_map(named).collect::<Vec<_>>().join(", ")
            } else {
                named(a).unwrap_or_default().into()
            };
            let duration = v["duration"].as_f64().or_else(|| {
                first(v, &["duration_ms", "durationMs"])?
                    .as_f64()
                    .map(|d| d / 1000.)
            });
            let mut title = first(v, &["title", "name"])
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            if let Some(version) = v["version"]
                .as_str()
                .filter(|s| !raw_key(&title).contains(&raw_key(s)))
            {
                title += &format!(" ({})", version.trim())
            }
            let isrc = [
                &v["isrc"],
                &v["external_ids"]["isrc"],
                &v["externalIds"]["isrc"],
            ]
            .into_iter()
            .find_map(Value::as_str);
            add(&title, &artist, duration, isrc)?
        }
    } else {
        let mut parsed = false;
        for delim in ['\t', ';', ','] {
            let table = csv(text, delim);
            let Some(first) = table.first() else { continue };
            let keys = first
                .iter()
                .map(|s| raw_key(s).replace(' ', ""))
                .collect::<Vec<_>>();
            let column = |names: &[&str]| keys.iter().position(|k| names.contains(&k.as_str()));
            let Some(ti) = column(&[
                "title",
                "track",
                "trackname",
                "song",
                "songname",
                "название",
                "названиетрека",
                "трек",
            ]) else {
                continue;
            };
            let Some(ai) = column(&[
                "artist",
                "artists",
                "artistname",
                "artistnames",
                "исполнитель",
                "исполнители",
            ]) else {
                continue;
            };
            let di = column(&["duration", "durationms", "длительность"]);
            let ci = column(&["isrc"]);
            for r in table
                .iter()
                .skip(1)
                .filter(|r| r.iter().any(|s| !s.trim().is_empty()))
            {
                if r.len() <= ti.max(ai) {
                    return Err("Неполная строка CSV");
                }
                let d = di.and_then(|i| {
                    Some(
                        r.get(i)?.parse::<f64>().ok()?
                            / if keys[i] == "durationms" { 1000. } else { 1. },
                    )
                });
                add(
                    &r[ti],
                    &r[ai],
                    d,
                    ci.and_then(|i| r.get(i).map(String::as_str)),
                )?
            }
            parsed = true;
            break;
        }
        if !parsed {
            for line in text.lines().filter(|l| !l.trim().is_empty()) {
                let (i, sep) = line
                    .match_indices(['—', '–', '-', '\t'])
                    .find(|(i, s)| {
                        *s == "\t"
                            || line[..*i].ends_with(char::is_whitespace)
                                && line[*i + s.len()..].starts_with(char::is_whitespace)
                    })
                    .ok_or("Нужен формат «Исполнитель — Название» или CSV с заголовком")?;
                add(&line[i + sep.len()..], &line[..i], None, None)?
            }
        }
    }
    if rows.is_empty() {
        return Err("В списке нет треков");
    }
    Ok(rows)
}
