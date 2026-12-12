//! Progressive, cancellable authenticated audio buffer. Decoder probing happens off the UI thread.
use std::{io::{self, Read, Seek, SeekFrom},sync::{Arc,Condvar,Mutex,atomic::{AtomicU64,Ordering}},time::Duration};
const MAX:usize=128*1024*1024;
#[derive(Default)]
struct State { bytes:Vec<u8>, eof:bool, error:Option<String>, expected:Option<u64> }
#[derive(Clone)]
pub struct Buffer { shared:Arc<(Mutex<State>,Condvar)>, active:Arc<AtomicU64>, generation:u64 }
impl Buffer {
    pub fn new(expected:Option<u64>,active:Arc<AtomicU64>,generation:u64)->io::Result<Self>{
        if expected.is_some_and(|n|n>MAX as u64){return Err(io::Error::other("Аудиофайл слишком большой"));}
        Ok(Self{shared:Arc::new((Mutex::new(State{expected,..State::default()}),Condvar::new())),active,generation})
    }
    fn cancelled(&self)->bool{self.active.load(Ordering::Acquire)!=self.generation}
    pub fn complete(&self)->bool{let s=self.shared.0.lock().unwrap();s.eof&&s.error.is_none()}
    pub fn reader(&self)->Reader{Reader{buffer:self.clone(),position:0}}
    fn push(&self,bytes:&[u8])->io::Result<()>{
        if self.cancelled(){return Err(io::Error::new(io::ErrorKind::Interrupted,"Отменено"));}
        let (lock,wake)=&*self.shared;let mut s=lock.lock().unwrap();
        if s.bytes.len()+bytes.len()>MAX{return Err(io::Error::other("Аудиофайл слишком большой"));}
        s.bytes.extend_from_slice(bytes);wake.notify_all();Ok(())
    }
    fn finish(&self,result:io::Result<()>){
        let (lock,wake)=&*self.shared;let mut s=lock.lock().unwrap();
        s.error=result.err().map(|e|e.to_string());
        if s.error.is_none()&&s.expected.is_some_and(|n|n!=s.bytes.len() as u64){
            s.error=Some("Аудиопоток оборвался".into());
        }
        s.eof=true;wake.notify_all();
    }
    pub fn fill(&self,mut source:impl Read)->Result<(),String>{
        let result=(||{let mut chunk=[0;32*1024];loop{
            if self.cancelled(){return Err(io::Error::new(io::ErrorKind::Interrupted,"Отменено"));}
            let n=source.read(&mut chunk)?;if n==0{break}self.push(&chunk[..n])?;
        }Ok(())})();
        self.finish(result);
        let s=self.shared.0.lock().unwrap();s.error.clone().map_or(Ok(()),Err)
    }
}
pub struct Reader { buffer:Buffer,position:u64 }
impl Read for Reader {
    fn read(&mut self,out:&mut [u8])->io::Result<usize>{
        if out.is_empty(){return Ok(0)}
        let (lock,wake)=&*self.buffer.shared;let mut s=lock.lock().unwrap();
        loop{
            if self.buffer.cancelled(){return Err(io::Error::new(io::ErrorKind::ConnectionAborted,"Отменено"));}
            if self.position<s.bytes.len() as u64{
                let start=self.position as usize;let n=out.len().min(s.bytes.len()-start);
                out[..n].copy_from_slice(&s.bytes[start..start+n]);self.position+=n as u64;return Ok(n)
            }
            if let Some(e)=&s.error{return Err(io::Error::other(e.clone()))}
            if s.eof{return Ok(0)}
            s=wake.wait_timeout(s,Duration::from_millis(50)).unwrap().0;
        }
    }
}
impl Seek for Reader {
    fn seek(&mut self,from:SeekFrom)->io::Result<u64>{
        let next=match from{
            SeekFrom::Start(n)=>n as i128,
            SeekFrom::Current(n)=>self.position as i128+n as i128,
            SeekFrom::End(n)=>{
                let (lock,wake)=&*self.buffer.shared;let mut s=lock.lock().unwrap();
                loop{
                    if self.buffer.cancelled(){return Err(io::Error::new(io::ErrorKind::ConnectionAborted,"Отменено"))}
                    if let Some(e)=&s.error{return Err(io::Error::other(e.clone()))}
                    if let Some(len)=s.expected{break len as i128+n as i128}
                    if s.eof{break s.bytes.len() as i128+n as i128}
                    s=wake.wait_timeout(s,Duration::from_millis(50)).unwrap().0;
                }
            }
        };
        if !(0..=u64::MAX as i128).contains(&next){return Err(io::Error::new(io::ErrorKind::InvalidInput,"invalid seek"))}
        self.position=next as u64;Ok(self.position)
    }
}
pub struct Audio {pub decoder:rodio::Decoder<Reader>,pub buffer:Buffer}
#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn reads_before_eof_and_seeks(){
        let b=Buffer::new(Some(6),Arc::new(AtomicU64::new(1)),1).unwrap();
        b.push(b"abc").unwrap();let mut r=b.reader();let mut out=[0;3];r.read_exact(&mut out).unwrap();assert_eq!(&out,b"abc");
        assert!(!b.complete());assert_eq!(r.seek(SeekFrom::End(-2)).unwrap(),4);
        b.push(b"def").unwrap();b.finish(Ok(()));let mut end=Vec::new();r.read_to_end(&mut end).unwrap();assert_eq!(end,b"ef");assert!(b.complete());
    }
    #[test] fn cancellation_unblocks_reader(){
        let g=Arc::new(AtomicU64::new(1));let b=Buffer::new(None,g.clone(),1).unwrap();let mut r=b.reader();
        g.store(2,Ordering::Release);assert!(r.read(&mut [0]).is_err());
    }
    #[test] fn truncated_stream_is_not_success(){
        let b=Buffer::new(Some(5),Arc::new(AtomicU64::new(1)),1).unwrap();assert!(b.fill(&b"abc"[..]).is_err());assert!(!b.complete());
    }
}
