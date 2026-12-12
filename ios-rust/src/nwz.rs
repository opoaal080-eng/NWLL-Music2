//! Bounded legacy NWZ1 reader. New offline files are plain M4A.
use sha2::{Digest, Sha256};
use std::io::{self, Read, Seek, SeekFrom};
const BLOCK: usize = 256 * 1024;
const INVALID: io::ErrorKind = io::ErrorKind::InvalidData;
struct Entry {
    offset: u64,
    size: usize,
    codec: u32,
    digest: [u8; 32],
}
pub struct Reader<R> {
    input: R,
    length: usize,
    index: Vec<Entry>,
    cache: Vec<(usize, Vec<u8>)>,
}
fn number(b: &[u8]) -> u32 {
    u32::from_le_bytes(b[..4].try_into().unwrap())
}
impl<R: Read + Seek> Reader<R> {
    pub fn open(mut input: R) -> io::Result<Self> {
        let total = input.seek(SeekFrom::End(0))?;
        input.rewind()?;
        let mut header = [0; 12];
        input.read_exact(&mut header)?;
        let length = number(&header[4..]) as usize;
        let count = number(&header[8..]) as usize;
        if &header[..4] != b"NWZ1"
            || !(257..=128 * 1024 * 1024).contains(&length)
            || count != length.div_ceil(BLOCK)
        {
            return Err(INVALID.into());
        }
        let mut offset = (12 + 40 * count) as u64;
        let mut index = Vec::new();
        for i in 0..count {
            let mut entry = [0; 40];
            input.read_exact(&mut entry)?;
            let size = number(&entry) as usize;
            let codec = number(&entry[4..]);
            let plain = BLOCK.min(length - i * BLOCK);
            if size == 0 || codec > 3 || !(codec == 0 && size == plain || codec > 0 && size < plain)
            {
                return Err(INVALID.into());
            }
            index.push(Entry {
                offset,
                size,
                codec,
                digest: entry[8..].try_into().unwrap(),
            });
            offset += size as u64;
        }
        if offset != total {
            return Err(INVALID.into());
        }
        Ok(Self {
            input,
            length,
            index,
            cache: vec![],
        })
    }
    pub fn length(&self) -> usize {
        self.length
    }
    fn chunk(&mut self, i: usize) -> io::Result<&[u8]> {
        if let Some(hit) = self.cache.iter().position(|x| x.0 == i) {
            let item = self.cache.remove(hit);
            self.cache.push(item);
        } else {
            let e = self.index.get(i).ok_or(INVALID)?;
            self.input.seek(SeekFrom::Start(e.offset))?;
            let mut bytes = vec![0; e.size];
            self.input.read_exact(&mut bytes)?;
            if e.codec != 0 {
                bytes = decode(&bytes, e.codec, BLOCK.min(self.length - i * BLOCK))?;
            }
            if Sha256::digest(&bytes)[..] != e.digest {
                return Err(INVALID.into());
            }
            if self.cache.len() == 4 {
                self.cache.remove(0);
            }
            self.cache.push((i, bytes));
        }
        Ok(&self.cache.last().unwrap().1)
    }
    pub fn range(&mut self, mut offset: usize, count: usize) -> io::Result<Vec<u8>> {
        let end = offset
            .checked_add(count)
            .filter(|n| *n <= self.length)
            .ok_or(INVALID)?;
        let mut data = Vec::with_capacity(count);
        while offset < end {
            let chunk = self.chunk(offset / BLOCK)?;
            let start = offset % BLOCK;
            let n = (end - offset).min(chunk.len() - start);
            data.extend_from_slice(&chunk[start..start + n]);
            offset += n;
        }
        Ok(data)
    }
}
#[cfg(not(target_os = "ios"))]
fn decode(_: &[u8], _: u32, _: usize) -> io::Result<Vec<u8>> {
    Err(io::ErrorKind::Unsupported.into())
}
#[cfg(target_os = "ios")]
fn decode(src: &[u8], code: u32, len: usize) -> io::Result<Vec<u8>> {
    #[link(name = "compression")]
    extern "C" {
        fn compression_decode_buffer(
            dst: *mut u8,
            cap: usize,
            src: *const u8,
            n: usize,
            scratch: *mut u8,
            algorithm: u32,
        ) -> usize;
    }
    let algorithm = match code {
        1 => 0x801,
        2 => 0x205,
        3 => 0x306,
        _ => return Err(INVALID.into()),
    };
    let mut buf = vec![0; len + 1];
    let n = unsafe {
        compression_decode_buffer(
            buf.as_mut_ptr(),
            buf.len(),
            src.as_ptr(),
            src.len(),
            std::ptr::null_mut(),
            algorithm,
        )
    };
    if n != len {
        return Err(INVALID.into());
    }
    buf.truncate(n);
    Ok(buf)
}
