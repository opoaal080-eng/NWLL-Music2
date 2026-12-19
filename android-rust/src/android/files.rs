use super::*;
use music::offline::{self, Imported, Staging};
use std::io::Write;
pub enum Document {
    List(String, Vec<music::library::Track>),
    Audio(Imported),
    Avatar(String),
    Attachment(music::support::Upload),
    Saved,
}
pub enum Operation {
    Read(Pick),
    Write(Vec<u8>),
}
pub struct Pending {
    code: i32,
    epoch: u64,
    page: Page,
    op: Operation,
}
fn invalid() -> jni::errors::Error {
    jni::errors::Error::NullPtr("document")
}
fn read(
    e: &mut JNIEnv,
    input: &JObject,
    limit: usize,
    mut write: impl FnMut(&[u8]) -> Result<()>,
) -> Result<()> {
    let mut total = 0;
    let arr = e.new_byte_array(32768)?;
    let mut buf = vec![0i8; 32768];
    loop {
        let n = e.call_method(input, "read", "([B)I", &[O(&arr)])?.i()?;
        if n < 0 {
            break;
        }
        if n == 0 || total + n as usize > limit {
            return Err(invalid());
        }
        total += n as usize;
        e.get_byte_array_region(&arr, 0, &mut buf[..n as usize])?;
        write(unsafe { std::slice::from_raw_parts(buf.as_ptr().cast::<u8>(), n as usize) })?;
    }
    if total == 0 {
        return Err(invalid());
    }
    Ok(())
}
fn display_name(e: &mut JNIEnv, res: &JObject, uri: &JObject) -> Result<String> {
    let null = JObject::null();
    let cursor=e.call_method(res,"query","(Landroid/net/Uri;[Ljava/lang/String;Ljava/lang/String;[Ljava/lang/String;Ljava/lang/String;)Landroid/database/Cursor;",&[O(uri),O(&null),O(&null),O(&null),O(&null)])?.l()?;
    if cursor.is_null() {
        return Err(invalid());
    }
    let result = (|| {
        if !e.call_method(&cursor, "moveToFirst", "()Z", &[])?.z()? {
            return Err(invalid());
        }
        let key = e.new_string("_display_name")?;
        let i = e
            .call_method(
                &cursor,
                "getColumnIndex",
                "(Ljava/lang/String;)I",
                &[O(&key)],
            )?
            .i()?;
        if i < 0 {
            return Err(invalid());
        }
        let value = e
            .call_method(&cursor, "getString", "(I)Ljava/lang/String;", &[I(i)])?
            .l()?;
        Ok(music::support::safe_name(&text(e, value)?))
    })();
    clear(e);
    e.call_method(cursor, "close", "()V", &[])?;
    result
}
pub fn encode_bitmap(e: &mut JNIEnv, b: &JObject, format: &str) -> Result<Vec<u8>> {
    let out = e.new_object("java/io/ByteArrayOutputStream", "()V", &[])?;
    let fmt = e
        .get_static_field(
            "android/graphics/Bitmap$CompressFormat",
            format,
            "Landroid/graphics/Bitmap$CompressFormat;",
        )?
        .l()?;
    if !e
        .call_method(
            b,
            "compress",
            "(Landroid/graphics/Bitmap$CompressFormat;ILjava/io/OutputStream;)Z",
            &[O(&fmt), I(84), O(&out)],
        )?
        .z()?
    {
        return Err(invalid());
    }
    let data = e.call_method(out, "toByteArray", "()[B", &[])?.l()?;
    e.convert_byte_array(jni::objects::JByteArray::from(data))
}
fn avatar(e: &mut JNIEnv, bytes: &[u8]) -> Result<Document> {
    let bitmap = io::decode(e, bytes, 512)?;
    let jpeg = encode_bitmap(e, &bitmap, "JPEG")?;
    if jpeg.len() > 768 * 1024 {
        return Err(invalid());
    }
    let data = e.byte_array_from_slice(&jpeg)?;
    let value = e
        .call_static_method(
            "android/util/Base64",
            "encodeToString",
            "([BI)Ljava/lang/String;",
            &[O(&data), I(2)],
        )?
        .l()?;
    Ok(Document::Avatar(text(e, value)?))
}
fn audio(e: &mut JNIEnv, input: &JObject, dir: &std::path::Path, name: &str) -> Result<Document> {
    let output = Staging(dir.join(format!("import-{}-{}.tmp", now(), crate::random())));
    let mut f = fs::File::create_new(&output.0).map_err(|_| invalid())?;
    read(e, input, 512 * 1024 * 1024, |b| {
        f.write_all(b).map_err(|_| invalid())
    })?;
    drop(f);
    let id = offline::fingerprint(&output.0).map_err(|_| invalid())?;
    let reader = e.new_object("android/media/MediaMetadataRetriever", "()V", &[])?;
    let result = (|| {
        let path = e.new_string(output.0.to_string_lossy())?;
        e.call_method(
            &reader,
            "setDataSource",
            "(Ljava/lang/String;)V",
            &[O(&path)],
        )?;
        let mut meta = |k| -> Result<String> {
            let v = e
                .call_method(&reader, "extractMetadata", "(I)Ljava/lang/String;", &[I(k)])?
                .l()?;
            if v.is_null() {
                Ok(String::new())
            } else {
                text(e, v)
            }
        };
        let duration = meta(9)?.parse::<u64>().unwrap_or_default() as f64 / 1000.;
        if duration <= 0. || meta(16)? != "yes" || meta(17)? == "yes" {
            return Err(invalid());
        }
        let track = offline::imported_track(
            std::path::Path::new(name),
            id,
            duration,
            &meta(7)?,
            &meta(2)?,
            &meta(1)?,
        );
        let art = e
            .call_method(&reader, "getEmbeddedPicture", "()[B", &[])?
            .l()?;
        let artwork = if art.is_null() {
            None
        } else {
            let a = jni::objects::JByteArray::from(art);
            if e.get_array_length(&a)? <= 5 * 1024 * 1024 {
                Some(e.convert_byte_array(a)?)
            } else {
                None
            }
        };
        Ok(Document::Audio(Imported {
            track,
            output,
            artwork,
        }))
    })();
    clear(e);
    e.call_method(reader, "release", "()V", &[])?;
    result
}
pub fn process(
    e: &mut JNIEnv,
    dir: &std::path::Path,
    res: GlobalRef,
    uri: GlobalRef,
    op: Operation,
) -> Result<Document> {
    let scheme = e
        .call_method(&uri, "getScheme", "()Ljava/lang/String;", &[])?
        .l()?;
    if text(e, scheme)? != "content" {
        return Err(invalid());
    }
    let kind = match op {
        Operation::Write(bytes) => {
            let out = e
                .call_method(
                    &res,
                    "openOutputStream",
                    "(Landroid/net/Uri;)Ljava/io/OutputStream;",
                    &[O(&uri)],
                )?
                .l()?;
            let arr = e.byte_array_from_slice(&bytes)?;
            let result = e.call_method(&out, "write", "([B)V", &[O(&arr)]);
            clear(e);
            e.call_method(out, "close", "()V", &[])?;
            result?;
            return Ok(Document::Saved);
        }
        Operation::Read(p) => p,
    };
    let name = display_name(e, &res, &uri).unwrap_or_else(|_| "Nightwell".into());
    clear(e);
    let input = e
        .call_method(
            &res,
            "openInputStream",
            "(Landroid/net/Uri;)Ljava/io/InputStream;",
            &[O(&uri)],
        )?
        .l()?;
    let result = (|| {
        let limit = match kind {
            Pick::List => 1024 * 1024,
            Pick::Avatar => 16 * 1024 * 1024,
            Pick::Attachment => music::support::LIMIT,
            Pick::Audio => return audio(e, &input, dir, &name),
        };
        let mut data = vec![];
        read(e, &input, limit, |b| {
            data.extend_from_slice(b);
            Ok(())
        })?;
        match kind {
            Pick::List => {
                let s = std::str::from_utf8(&data).map_err(|_| invalid())?;
                Ok(Document::List(
                    name,
                    music::transfer::prepare(s).map_err(|_| invalid())?,
                ))
            }
            Pick::Avatar => avatar(e, &data),
            Pick::Attachment => Ok(Document::Attachment(
                music::support::Upload::new(&name, data).ok_or_else(invalid)?,
            )),
            _ => Err(invalid()),
        }
    })();
    clear(e);
    e.call_method(input, "close", "()V", &[])?;
    result
}
impl Native {
    pub fn picker(&mut self, e: &mut JNIEnv, op: Operation, name: &str, mime: &str) -> Result<()> {
        if self.app.preview {
            return self.toast(e, "Файлы доступны после входа");
        }
        let create = matches!(op, Operation::Write(_));
        let action = e.new_string(if create {
            "android.intent.action.CREATE_DOCUMENT"
        } else {
            "android.intent.action.OPEN_DOCUMENT"
        })?;
        let i = e.new_object(
            "android/content/Intent",
            "(Ljava/lang/String;)V",
            &[O(&action)],
        )?;
        let category = e.new_string("android.intent.category.OPENABLE")?;
        e.call_method(
            &i,
            "addCategory",
            "(Ljava/lang/String;)Landroid/content/Intent;",
            &[O(&category)],
        )?;
        let mime = e.new_string(mime)?;
        e.call_method(
            &i,
            "setType",
            "(Ljava/lang/String;)Landroid/content/Intent;",
            &[O(&mime)],
        )?;
        if create {
            let key = e.new_string("android.intent.extra.TITLE")?;
            let title = e.new_string(name)?;
            e.call_method(
                &i,
                "putExtra",
                "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;",
                &[O(&key), O(&title)],
            )?;
        }
        let code = 100 + (crate::random() % 30000) as i32;
        e.call_method(
            &self.activity,
            "startActivityForResult",
            "(Landroid/content/Intent;I)V",
            &[O(&i), I(code)],
        )?;
        self.picker = Some(Pending {
            code,
            epoch: self.app.epoch,
            page: self.app.page.clone(),
            op,
        });
        Ok(())
    }
    pub fn picked(&mut self, e: &mut JNIEnv, code: i32, uri: Option<GlobalRef>) -> Result<()> {
        let Some(p) = self.picker.take() else {
            return Ok(());
        };
        let Some(uri) =
            uri.filter(|_| p.code == code && p.epoch == self.app.epoch && p.page == self.app.page)
        else {
            return Ok(());
        };
        let res = e
            .call_method(
                &self.activity,
                "getContentResolver",
                "()Landroid/content/ContentResolver;",
                &[],
            )?
            .l()?;
        self.task(Work::File(e.new_global_ref(res)?, uri, p.op, p.page));
        Ok(())
    }
    pub fn document(
        &mut self,
        e: &mut JNIEnv,
        page: Page,
        document: Option<Document>,
    ) -> Result<()> {
        match document {
            Some(Document::Saved) => self.toast(e, "Файл сохранён")?,
            Some(Document::Audio(item)) => {
                let id = item.track.id.clone();
                let msg = match self.app.db.install_import(&self.app.dir, item) {
                    Ok(true) => {
                        self.art.invalidate(&id);
                        self.app.save = true;
                        "Добавлено в «Офлайн»"
                    }
                    Ok(false) => "Этот трек уже добавлен",
                    Err(_) => "Не удалось сохранить аудио",
                };
                self.toast(e, msg)?
            }
            _ if self.app.page != page => (),
            Some(Document::List(name, rows)) => {
                let d = &mut self.app.db.transfer;
                if d.name.trim().is_empty() {
                    d.name = name
                        .rsplit_once('.')
                        .map_or(name.as_str(), |v| v.0)
                        .chars()
                        .take(80)
                        .collect()
                }
                let p = &mut self.app.db.session.services.import;
                p.rows = rows;
                p.file = name;
                p.progress.clear();
                self.app.fields.clear()
            }
            Some(Document::Avatar(value)) => self.app.send(
                Job::UploadAvatar,
                json!({"mime":"image/jpeg","avatar_base64":value}),
            ),
            Some(Document::Attachment(item)) => self.app.db.session.support.upload = Some(item),
            None => self.toast(
                e,
                if page == Page::TransferList {
                    "Нужен список UTF-8 до 1 МБ с исполнителями и названиями"
                } else {
                    "Не удалось обработать файл. Проверь размер и формат"
                },
            )?,
        }
        Ok(())
    }
}
