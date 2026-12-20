use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{fs::File, io::{Read, Write}, path::Path};
use reqwest::{blocking::Client, Url};
use tempfile::TempDir;

pub const BUNDLE_ID: &str = "fun.nightwell.music";
pub const MAX_IPA: u64 = 512 * 1024 * 1024;
pub const DEFAULT_MANIFEST: &str = "https://music.nightwell.fun/downloads/ios/stable.json";

#[derive(Deserialize)]
struct Manifest {
    bundle_id: String,
    version: String,
    build: String,
    ipa_url: String,
    sha256: String,
    size: u64,
}
#[derive(Clone)]
pub enum Source { Local(std::path::PathBuf), Online }
pub struct Package { _dir: TempDir, pub path: std::path::PathBuf, pub version: String }
fn url_allowed(raw: &str) -> Result<Url, String> {
    let u = Url::parse(raw).map_err(|_| "Некорректный адрес обновления.")?;
    if u.scheme() != "https" || !matches!(u.host_str(), Some("music.nightwell.fun" | "nightwell.fun"))
        || !u.username().is_empty() || u.password().is_some() || u.port().is_some()
    { return Err("Разрешены только HTTPS-ссылки на домены Nightwell.".into()); }
    Ok(u)
}
fn copy_checked(mut reader: impl Read, out: &Path,
    expected: Option<(u64, &str)>, progress: impl Fn(f32)) -> Result<(), String> {
    let mut dst = File::create(out).map_err(|_| "Не удалось создать временный файл.")?;
    let mut count = 0u64;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64*1024];
    loop {
        let n = reader.read(&mut buf).map_err(|_| "Не удалось прочитать IPA.")?;
        if n == 0 { break; }
        count += n as u64;
        if count > MAX_IPA || expected.is_some_and(|(len, _)| count > len) {
            return Err("IPA превышает ожидаемый размер.".into());
        }
        dst.write_all(&buf[..n]).map_err(|_| "Не удалось сохранить IPA.")?;
        hasher.update(&buf[..n]);
        if let Some((len, _)) = expected { progress(count as f32 / len as f32); }
    }
    if let Some((len, hash)) = expected {
        if count != len || !hex::encode(hasher.finalize()).eq_ignore_ascii_case(hash) {
            return Err("Контрольная сумма или размер IPA не совпадает. Установка остановлена.".into());
        }
    }
    dst.sync_all().map_err(|_| "Не удалось сохранить IPA полностью.")?;
    Ok(())
}
pub fn inspect(path: &Path) -> Result<(String,String), String> {
    let file = File::open(path).map_err(|_| "IPA не найден.")?;
    let mut archive = zip::ZipArchive::new(file).map_err(|_| "Файл не является корректной IPA.")?;
    let roots: Vec<String> = archive.file_names().filter(|n| {
        let p: Vec<_> = n.split('/').collect();
        p.len() == 3 && p[0] == "Payload" && p[1].ends_with(".app") && p[2] == "Info.plist"
    }).map(str::to_owned).collect();
    if roots.len() != 1 { return Err("В IPA должна быть одна основная iOS-программа.".into()); }
    // Reject traversal/symlinks and unreasonably large archives before signing.
    let mut expanded = 0u64;
    for i in 0..archive.len() {
        let e = archive.by_index(i).map_err(|_| "Повреждённая IPA.")?;
        if e.enclosed_name().is_none() || e.name().contains('\\') || e.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000) {
            return Err("Небезопасный путь внутри IPA.".into());
        }
        expanded = expanded.saturating_add(e.size());
        if expanded > 2 * 1024 * 1024 * 1024 { return Err("Слишком большой распакованный архив.".into()); }
    }
    let entry = archive.by_name(&roots[0]).map_err(|_| "Не найден Info.plist.")?;
    if entry.size() > 1024*1024 { return Err("Некорректный Info.plist.".into()); }
    let mut data = Vec::new();
    entry.take(1024*1024+1).read_to_end(&mut data).map_err(|_| "Не читается Info.plist.")?;
    let p = plist::Value::from_reader(std::io::Cursor::new(data)).map_err(|_| "Некорректный Info.plist.")?;
    let d = p.as_dictionary().ok_or("Некорректный Info.plist.")?;
    let get = |key| d.get(key).and_then(|v| v.as_string()).unwrap_or("");
    if get("CFBundleIdentifier") != BUNDLE_ID { return Err("Это не основная IPA Nightwell Music (fun.nightwell.music).".into()); }
    let version = get("CFBundleShortVersionString");
    let build = get("CFBundleVersion");
    if version.is_empty() || build.is_empty() || version.len()>40 || build.len()>40 {
        return Err("Не указана корректная версия Nightwell Music.".into());
    }
    Ok((version.to_owned(),build.to_owned()))
}
pub fn fetch(source: Source, progress: impl Fn(f32)) -> Result<Package,String> {
    let dir = tempfile::tempdir().map_err(|_| "Не удалось создать временную папку.")?;
    let path = dir.path().join("Nightwell-Music.ipa");
    let manifest = match source {
        Source::Local(src) => {
            copy_checked(File::open(src).map_err(|_| "Выбранный IPA-файл недоступен.")?, &path, None, &progress)?;
            None
        }
        Source::Online => {
            let client = Client::builder().connect_timeout(std::time::Duration::from_secs(12))
                .timeout(std::time::Duration::from_secs(180))
                .redirect(reqwest::redirect::Policy::none()).build()
                .map_err(|_| "Не удалось создать HTTPS-клиент.")?;
            let resp = client.get(url_allowed(DEFAULT_MANIFEST)?).send().and_then(|r| r.error_for_status())
                .map_err(|_| "Сервер обновлений недоступен. Выберите локальную IPA.")?;
            let mut raw = Vec::new();
            resp.take(65537).read_to_end(&mut raw).map_err(|_| "Не удалось скачать манифест.")?;
            if raw.len()>65536 { return Err("Манифест слишком большой.".into()); }
            let m: Manifest = serde_json::from_slice(&raw).map_err(|_| "Манифест обновлений не настроен. Выберите локальную IPA.")?;
            if m.bundle_id != BUNDLE_ID || m.size == 0 || m.size > MAX_IPA || m.sha256.len()!=64 || !m.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err("Сервер вернул некорректный манифест Nightwell.".into());
            }
            let r = client.get(url_allowed(&m.ipa_url)?).send().and_then(|r| r.error_for_status())
                .map_err(|_| "Не удалось загрузить IPA с сервера.")?;
            copy_checked(r, &path, Some((m.size, &m.sha256)), &progress)?;
            Some(m)
        }
    };
    let (version,build) = inspect(&path)?;
    if let Some(m) = manifest {
        if m.version != version || m.build != build { return Err("Версия из манифеста не совпала с IPA.".into()); }
    }
    // Extract into an installation-specific private temp directory. Pass the .app directly
    // to the signer instead of having the dependency use a globally named extraction folder.
    let app_dir = dir.path().join("extracted");
    let mut archive=zip::ZipArchive::new(File::open(&path).map_err(|_|"Не удалось открыть IPA для извлечения.")?)
        .map_err(|_|"Не удалось открыть IPA для извлечения.")?;
    archive.extract(&app_dir).map_err(|_|"Не удалось распаковать IPA.")?;
    let payload=app_dir.join("Payload");
    let apps=std::fs::read_dir(payload).map_err(|_|"Не найден Payload в IPA.")?
        .filter_map(Result::ok).map(|e|e.path()).filter(|p|p.is_dir() && p.extension().is_some_and(|s|s == "app")).collect::<Vec<_>>();
    if apps.len()!=1 {return Err("В распакованной IPA должна быть одна основная программа.".into());}
    Ok(Package{_dir: dir, path: apps[0].clone(), version: format!("{version} ({build})")})
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn extraction_is_local_and_preserves_extension() {
        let t=tempfile::tempdir().unwrap();
        let source=t.path().join("test.ipa");
        let mut writer=zip::ZipWriter::new(File::create(&source).unwrap());
        let opts=zip::write::SimpleFileOptions::default();
        writer.start_file("Payload/Music.app/Info.plist",opts).unwrap();
        let mut info=plist::Dictionary::new();
        info.insert("CFBundleIdentifier".into(),BUNDLE_ID.into());
        info.insert("CFBundleShortVersionString".into(),"1.3.12".into());
        info.insert("CFBundleVersion".into(),"158".into());
        plist::to_writer_xml(&mut writer,&info).unwrap();
        writer.start_file("Payload/Music.app/PlugIns/Widget.appex/Info.plist",opts).unwrap();
        writer.write_all(b"widget").unwrap();
        writer.finish().unwrap();
        let a=fetch(Source::Local(source.clone()), |_|{}).unwrap();
        let b=fetch(Source::Local(source), |_|{}).unwrap();
        assert_ne!(a.path,b.path);
        assert_eq!(a.version,"1.3.12 (158)");
        assert!(a.path.join("PlugIns/Widget.appex/Info.plist").is_file());
        let extracted=a.path.clone();
        drop(a);
        assert!(!extracted.exists());
        assert!(b.path.exists());
    }
    #[test] fn hosts() {
        assert!(url_allowed("https://nightwell.fun/a.ipa").is_ok());
        assert!(url_allowed("https://music.nightwell.fun/a.ipa").is_ok());
        for v in ["http://nightwell.fun/a","https://nightwell.fun.evil.test/a","https://x@nightwell.fun/a","https://nightwell.fun:444/a"] { assert!(url_allowed(v).is_err()); }
    }
    #[test] fn bad_hash_rejected() {
        let t=tempfile::tempdir().unwrap();
        assert!(copy_checked(&b"abc"[..],&t.path().join("x"),Some((3,&"0".repeat(64))), |_|{}).is_err());
    }
    #[test] fn valid_hash_accepted() {
        let t=tempfile::tempdir().unwrap();
        let hash=hex::encode(Sha256::digest(b"abc"));
        assert!(copy_checked(&b"abc"[..],&t.path().join("x"),Some((3,&hash)), |_|{}).is_ok());
    }
}
