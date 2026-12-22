//! Private, seekable playback files. Never publish partial responses to MediaPlayer.
use super::*;
use crate::hls::{self, Plan, MAX_AUDIO, MAX_PLAYLIST};
use jni::errors::Error::NullPtr;
use std::{
    io::Read,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

fn temporary(dir: &Path) -> Result<(Temp, fs::File)> {
    let path = dir.join(format!("listen-{}-{}.tmp", now(), crate::random()));
    let file = fs::File::create_new(&path).map_err(|_| NullPtr("cache file"))?;
    Ok((Temp(path), file))
}

fn checked(temp: Temp, total: u64) -> Result<Temp> {
    let mut header = [0; 8];
    if total < 256
        || fs::File::open(&temp.0)
            .and_then(|mut f| f.read_exact(&mut header))
            .is_err()
        || header.starts_with(b"#EXTM3U")
    {
        return Err(NullPtr("invalid audio"));
    }
    if &header[4..] == b"ftyp" {
        music::offline::inspect(&temp.0, Some(total)).map_err(|_| NullPtr("incomplete m4a"))?;
    }
    Ok(temp)
}

struct Transfer<'a> {
    stop: &'a AtomicBool,
    deadline: Option<Instant>,
}
impl Transfer<'_> {
    fn check(&self) -> Result<()> {
        if self.stop.load(Ordering::Relaxed) || self.deadline.is_some_and(|t| Instant::now() >= t) {
            return Err(NullPtr("cancelled stream"));
        }
        Ok(())
    }

    fn copy(
        &self,
        e: &mut JNIEnv,
        conn: JObject,
        status: i32,
        span: Option<hls::Span>,
        limit: u64,
        out: &mut impl Write,
    ) -> Result<u64> {
        let result = (|| -> Result<u64> {
            self.check()?;
            let len = e
                .call_method(&conn, "getContentLengthLong", "()J", &[])?
                .j()?;
            let expected = match (status, span) {
                (206, Some(range)) => {
                    let actual = response_header(e, &conn, "Content-Range")?;
                    if !hls::matches_range(&actual, range) {
                        return Err(NullPtr("wrong segment"));
                    }
                    Some(range.1 - range.0 + 1)
                }
                (206, None) => Some(
                    streaming::complete_range(&response_header(e, &conn, "Content-Range")?)
                        .ok_or(NullPtr("partial audio"))? as u64,
                ),
                (200, None) => u64::try_from(len).ok(),
                _ => return Err(NullPtr("range ignored")),
            };
            if expected.is_some_and(|n| n == 0 || n > limit || (len >= 0 && len as u64 != n)) {
                return Err(NullPtr("wrong length"));
            }
            let input = e
                .call_method(&conn, "getInputStream", "()Ljava/io/InputStream;", &[])?
                .l()?;
            let arr = e.new_byte_array(65536)?;
            let mut data = vec![0i8; 65536];
            let mut total = 0u64;
            loop {
                self.check()?;
                let count = e.call_method(&input, "read", "([B)I", &[O(&arr)])?.i()?;
                if count < 0 {
                    break;
                }
                total += count as u64;
                if count == 0 || total > limit {
                    return Err(NullPtr("invalid stream size"));
                }
                let buf = &mut data[..count as usize];
                e.get_byte_array_region(&arr, 0, buf)?;
                // JNI jbyte and u8 have identical size and alignment.
                let bytes =
                    unsafe { std::slice::from_raw_parts(buf.as_ptr().cast::<u8>(), buf.len()) };
                out.write_all(bytes).map_err(|_| NullPtr("cache write"))?;
            }
            e.call_method(input, "close", "()V", &[])?;
            if total == 0 || expected.is_some_and(|n| total != n) {
                return Err(NullPtr("short stream"));
            }
            self.check()?;
            Ok(total)
        })();
        clear(e);
        let _ = e.call_method(conn, "disconnect", "()V", &[]);
        clear(e);
        result
    }
}

pub(super) fn stage(
    e: &mut JNIEnv,
    conn: JObject,
    dir: &Path,
    stop: &AtomicBool,
    status: i32,
) -> Result<Temp> {
    let (temp, mut file) = temporary(dir)?;
    let total = Transfer {
        stop,
        deadline: None,
    }
    .copy(e, conn, status, None, MAX_AUDIO, &mut file)?;
    drop(file);
    checked(temp, total)
}

pub(super) fn stage_playlist(
    e: &mut JNIEnv,
    auth: &Session,
    dir: &Path,
    stop: &AtomicBool,
    address: String,
    conn: JObject,
    status: &mut i32,
) -> Result<Temp> {
    let transfer = Transfer {
        stop,
        deadline: Some(Instant::now() + Duration::from_secs(40)),
    };
    let mut manifest = Vec::new();
    transfer.copy(e, conn, *status, None, MAX_PLAYLIST as u64, &mut manifest)?;
    let mut plan = hls::parse(&address, &manifest);
    if let Some(Plan::Variant(url)) = plan {
        transfer.check()?;
        let (base, conn) = resolved(e, auth, url, Mode::Playlist, status)?;
        manifest.clear();
        transfer.copy(e, conn, *status, None, MAX_PLAYLIST as u64, &mut manifest)?;
        plan = hls::parse(&base, &manifest);
    }
    let Some(Plan::Track(parts)) = plan else {
        return Err(NullPtr("unsupported playlist"));
    };
    let (temp, mut file) = temporary(dir)?;
    let mut total = 0u64;
    for part in parts {
        transfer.check()?;
        let mode = part.range.map_or(Mode::Stream, |(a, b)| Mode::Part(a, b));
        // Release all local references for every segment, including redirects.
        total += e.with_local_frame(64, |e| -> Result<u64> {
            let (_, conn) = resolved(e, auth, part.url, mode, status)?;
            transfer.copy(e, conn, *status, part.range, MAX_AUDIO - total, &mut file)
        })?;
    }
    drop(file);
    checked(temp, total)
}
