//! Bounded legacy NWZ1 reader. New offline files are plain M4A.
use std::ffi::{c_char,c_void,CStr};
use std::fs::File;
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
            if !verified(&bytes, &e.digest) {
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
#[cfg(not(target_vendor = "apple"))]
fn decode(_: &[u8], _: u32, _: usize) -> io::Result<Vec<u8>> {
    Err(io::ErrorKind::Unsupported.into())
}
#[cfg(target_vendor = "apple")]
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

#[cfg(target_vendor="apple")]
fn verified(bytes:&[u8],expected:&[u8;32])->bool{
    extern "C" {fn CC_SHA256(data:*const c_void,len:u32,md:*mut u8)->*mut u8;}
    let mut digest=[0u8;32];
    let result=unsafe{CC_SHA256(bytes.as_ptr().cast(),bytes.len() as u32,digest.as_mut_ptr())};
    !result.is_null()&&digest==*expected
}
#[cfg(not(target_vendor="apple"))]
fn verified(_bytes:&[u8],_expected:&[u8;32])->bool{false}

type Ptr=*mut c_void;
#[no_mangle]pub unsafe extern "C" fn nw_nwz_open(path:*const c_char,length:*mut usize)->Ptr{
    if path.is_null()||length.is_null(){return std::ptr::null_mut();}
    *length=0;
    let Ok(path)=CStr::from_ptr(path).to_str()else{return std::ptr::null_mut();};
    let Ok(file)=File::open(path)else{return std::ptr::null_mut();};
    let Ok(reader)=Reader::open(file)else{return std::ptr::null_mut();};
    *length=reader.length();
    Box::into_raw(Box::new(reader)).cast()
}
#[no_mangle]pub unsafe extern "C" fn nw_nwz_close(reader:Ptr){
    if !reader.is_null(){drop(Box::from_raw(reader.cast::<Reader<File>>()));}
}
#[no_mangle]pub unsafe extern "C" fn nw_nwz_range(reader:Ptr,offset:usize,count:usize,out:*mut u8)->bool{
    let Some(reader)=reader.cast::<Reader<File>>().as_mut()else{return false;};
    if offset>reader.length()||count>reader.length()-offset{return false;}
    if count==0{return true;}
    if out.is_null(){return false;}
    let Ok(data)=reader.range(offset,count)else{return false;};
    std::ptr::copy_nonoverlapping(data.as_ptr(),out,data.len());true
}
#[cfg(test)]
mod tests{
    use super::*;
    use std::io::Cursor;
    fn raw_archive()->Vec<u8>{
        let mut bytes=b"NWZ1".to_vec();
        bytes.extend(300u32.to_le_bytes());bytes.extend(1u32.to_le_bytes());
        bytes.extend(300u32.to_le_bytes());bytes.extend(0u32.to_le_bytes());
        bytes.extend([0;32]);bytes.extend([0;300]);bytes
    }
    #[test]fn validates_archive_index(){
        let bytes=raw_archive();
        let mut reader=Reader::open(Cursor::new(bytes.clone())).unwrap();
        assert_eq!(reader.length(),300);
        assert!(reader.range(299,2).is_err());
        assert!(reader.range(0,300).is_err()); // invalid digest
        let mut truncated=bytes;truncated.pop();
        assert!(Reader::open(Cursor::new(truncated)).is_err());
    }
    #[cfg(target_vendor="apple")]
    #[test]fn known_sha256(){
        let expected=[0xba,0x78,0x16,0xbf,0x8f,0x01,0xcf,0xea,0x41,0x41,0x40,0xde,0x5d,0xae,0x22,0x23,0xb0,0x03,0x61,0xa3,0x96,0x17,0x7a,0x9c,0xb4,0x10,0xff,0x61,0xf2,0x00,0x15,0xad];
        assert!(verified(b"abc",&expected));
    }
}
