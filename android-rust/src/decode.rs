//! Last resort for SoundCloud files rejected by a device's native extractor.
//! Decode on the audio worker, never holding the whole track in memory.
use std::{
    fs::File,
    io::{self, Seek, Write},
    sync::atomic::{AtomicBool, Ordering},
};
use symphonia::core::{audio::SampleBuffer, errors::Error, io::MediaSourceStream, probe::Hint};

fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}

fn header(rate: u32, channels: u16, bytes: u32) -> [u8; 44] {
    let mut h = *b"RIFF....WAVEfmt \x10\0\0\0\x01\0..............data....";
    h[4..8].copy_from_slice(&(bytes + 36).to_le_bytes());
    h[22..24].copy_from_slice(&channels.to_le_bytes());
    h[24..28].copy_from_slice(&rate.to_le_bytes());
    h[28..32].copy_from_slice(&(rate * 2 * channels as u32).to_le_bytes());
    h[32..34].copy_from_slice(&(2 * channels).to_le_bytes());
    h[34..36].copy_from_slice(&16u16.to_le_bytes());
    h[40..44].copy_from_slice(&bytes.to_le_bytes());
    h
}

pub fn pcm(input: File, output: impl Write + Seek, stop: &AtomicBool) -> io::Result<()> {
    let mut out = io::BufWriter::with_capacity(65536, output);
    let src = MediaSourceStream::new(Box::new(input), Default::default());
    let mut file = symphonia::default::get_probe()
        .format(&Hint::new(), src, &Default::default(), &Default::default())
        .map_err(|_| invalid())?
        .format;
    let track = file.default_track().ok_or_else(invalid)?;
    let id = track.id;
    let mut codec = symphonia::default::get_codecs()
        .make(&track.codec_params, &Default::default())
        .map_err(|_| invalid())?;
    let mut spec = None;
    let mut samples = None::<SampleBuffer<i16>>;
    let mut data = Vec::new();
    let mut size = 0u32;
    out.write_all(&[0; 44])?;
    while !stop.load(Ordering::Relaxed) {
        let packet = match file.next_packet() {
            Ok(p) => p,
            Err(Error::IoError(err)) if err.kind() == io::ErrorKind::UnexpectedEof => break,
            _ => return Err(invalid()),
        };
        if packet.track_id() != id {
            continue;
        }
        let audio = codec.decode(&packet).map_err(|_| invalid())?;
        let format = *audio.spec();
        let channels = format.channels.count();
        if !(1..=2).contains(&channels)
            || !(8000..=96000).contains(&format.rate)
            || format != *spec.get_or_insert(format)
            || audio.capacity() > 262144
        {
            return Err(invalid());
        }
        if samples
            .as_ref()
            .is_none_or(|s| s.capacity() < audio.capacity() * channels)
        {
            samples = Some(SampleBuffer::new(audio.capacity() as u64, format));
        }
        let buf = samples.as_mut().unwrap();
        buf.copy_interleaved_ref(audio);
        data.clear();
        data.extend(buf.samples().iter().flat_map(|v| v.to_le_bytes()));
        size += data.len() as u32;
        if size > 192 * 1024 * 1024 {
            return Err(invalid());
        }
        out.write_all(&data)?;
    }
    let spec = spec.ok_or_else(invalid)?;
    if stop.load(Ordering::Relaxed) || size == 0 {
        return Err(invalid());
    }
    out.rewind()?;
    out.write_all(&header(spec.rate, spec.channels.count() as u16, size))?;
    out.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fallback_writes_seekable_pcm_and_honours_cancel() {
        let root = std::env::temp_dir().join(format!("nw-codec-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let wav = root.join("tone.wav");
        let mut bytes = header(44100, 1, 88200).to_vec();
        for i in 0..44100 {
            bytes.extend_from_slice(&(((i as f64 * 0.06).sin() * 15000.) as i16).to_le_bytes());
        }
        std::fs::write(&wav, &bytes).unwrap();
        let decode = |path: &std::path::Path, cancel| {
            let mut out = io::Cursor::new(Vec::new());
            pcm(File::open(path)?, &mut out, &AtomicBool::new(cancel))?;
            Ok::<_, io::Error>(out.into_inner())
        };
        assert_eq!(decode(&wav, false).unwrap(), bytes);
        assert!(decode(&wav, true).is_err());
        if std::process::Command::new("ffmpeg")
            .arg("-version")
            .output()
            .is_ok()
        {
            for ext in ["mp3", "m4a", "aac"] {
                let file = root.join(format!("tone.{ext}"));
                assert!(std::process::Command::new("ffmpeg")
                    .args(["-y", "-loglevel", "error", "-i"])
                    .arg(&wav)
                    .arg(&file)
                    .status()
                    .unwrap()
                    .success());
                let pcm = decode(&file, false).unwrap();
                assert!((85000..96000).contains(&pcm.len()), "{ext} {}", pcm.len());
                assert!(pcm[44..].iter().any(|b| *b != 0));
            }
        }
        std::fs::write(&wav, b"#EXTM3U\n").unwrap();
        assert!(decode(&wav, false).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
}
