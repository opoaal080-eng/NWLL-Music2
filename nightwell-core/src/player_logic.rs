
use std::collections::{HashSet,HashMap};
use std::ffi::c_void;
use std::f64::consts::PI;

#[repr(C)]#[derive(Clone,Copy,Debug,Default)]
pub struct NWShuffleRow{
    pub id:u64,pub offset:usize,pub same_artist:bool,pub recent_artist:bool,pub noise:f64,
}
fn smart_shuffle(rows:&[NWShuffleRow],recent:&[u64])->Option<usize>{
    let last:HashMap<_,_>=recent.iter().enumerate().map(|(i,id)|(*id,i)).collect();
    let mut best=f64::NEG_INFINITY;
    let mut selected=rows.first()?.offset;
    for r in rows{
        let repeated=last.get(&r.id).map_or(0.0,|i|8.0*(*i+1) as f64/recent.len().max(1) as f64);
        let artist=if r.same_artist{3.5}else if r.recent_artist{1.8}else{0.0};
        let score=r.noise-repeated-artist;
        if score>best{best=score;selected=r.offset;}
    }
    Some(selected)
}
#[no_mangle]pub unsafe extern "C" fn nw_smart_shuffle(rows:*const NWShuffleRow,n:usize,recent:*const u64,history:usize)->usize{
    if rows.is_null()||n==0||n>1_000_000||history>1_000_000{return usize::MAX;}
    let recent=if history==0{&[]}else if recent.is_null(){return usize::MAX;}else{std::slice::from_raw_parts(recent,history)};
    smart_shuffle(std::slice::from_raw_parts(rows,n),recent).unwrap_or(usize::MAX)
}

#[repr(C)]#[derive(Clone,Copy,Debug,Default)]
pub struct NWArtistEvidenceRow{pub id:u64,pub isrc:u64,pub duration:f64,pub authoritative:bool}
fn evidence(rows:&[NWArtistEvidenceRow],code:u64,duration:f64)->i64{
    let mut score=0;
    for r in rows{
        if code!=0&&r.isrc!=0&&code!=r.isrc{continue;}
        if code!=0&&code==r.isrc{return 100;}
        let both=duration>0.0&&r.duration>0.0;
        if both&&(duration-r.duration).abs()>8.0_f64.max(duration*0.06){continue;}
        score=score.max(if r.authoritative{80}else if both{50}else{30});
    }
    if score>=30&&rows.iter().map(|r|r.id).collect::<HashSet<_>>().len()>1{score+=12;}
    score
}
#[no_mangle]pub unsafe extern "C" fn nw_artist_evidence(rows:*const NWArtistEvidenceRow,count:usize,code:u64,duration:f64)->i64{
    if rows.is_null()||count==0||count>1_000_000{return 0;}
    evidence(std::slice::from_raw_parts(rows,count),code,duration)
}
#[no_mangle]pub extern "C" fn nw_artist_should_swap(forward:i64,reverse:i64,confirmed:bool,artist_evidence:bool)->bool{
    confirmed||(reverse>=50&&reverse>forward.saturating_add(20))||(forward==0&&artist_evidence)
}
#[no_mangle]pub extern "C" fn nw_payment_confirmed(same_account:bool,premium:bool,expiry:f64,previous:f64,now:f64)->bool{
    same_account&&premium&&expiry.is_finite()&&previous.is_finite()&&now.is_finite()&&expiry>now&&expiry>previous
}

#[repr(C)]#[derive(Clone,Copy,Debug,Default)]
pub struct NWMeterSnapshot{pub level:f64,pub rms:f64,pub voice:f64,pub bass:f64,pub mid:f64,pub treble:f64}
#[derive(Default)]
struct Meter {
    window:usize,frames:usize,low:f64,dc:f64,mid:f64,high:f64,
    low_alpha:f64,dc_alpha:f64,mid_alpha:f64,high_alpha:f64,
    sum:f64,bass_sum:f64,bands:[f64;4],
}
impl Meter{
    fn configure(&mut self,rate:f64){
        *self=Self::default();
        if !rate.is_finite()||rate<=0.0||rate>384000.0{return;}
        self.window=((rate/20.0) as usize).max(1);
        let a=|hz:f64|1.0-(-2.0*PI*hz/rate).exp();
        self.low_alpha=a(220.0);self.dc_alpha=a(30.0);self.mid_alpha=a(1500.0);self.high_alpha=a(4500.0);
    }
    fn frame(&mut self,mono:f64,power:f64)->Option<NWMeterSnapshot>{
        if self.window==0{return None;}
        self.dc+=self.dc_alpha*(mono-self.dc);
        self.low+=self.low_alpha*(mono-self.dc-self.low);
        self.mid+=self.mid_alpha*(mono-self.mid);
        self.high+=self.high_alpha*(mono-self.high);
        let values=[self.mid-self.low*0.5,self.low,self.mid-self.low,mono-self.high];
        for(i,v)in values.iter().enumerate(){self.bands[i]+=v*v;}
        self.sum+=power;self.bass_sum+=self.low*self.low;self.frames+=1;
        if self.frames<self.window{return None;}
        let n=self.frames as f64;
        let rms=(self.sum/n).sqrt();
        let levels=self.bands.map(|s|((s/n).sqrt()*5.0).min(1.0));
        let out=NWMeterSnapshot{level:(rms*0.7+(self.bass_sum/n).sqrt()*3.8).min(1.0),rms,
            voice:levels[0],bass:levels[1],mid:levels[2],treble:levels[3]};
        self.frames=0;self.sum=0.0;self.bass_sum=0.0;self.bands=[0.0;4];Some(out)
    }
}
// The owning Swift PCM lock serializes configure, feed and destruction. No
// allocation or locking in the real-time per-frame calculation.
#[no_mangle]pub extern "C" fn nw_meter_create()->*mut c_void{Box::into_raw(Box::new(Meter::default())).cast()}
#[no_mangle]pub unsafe extern "C" fn nw_meter_destroy(p:*mut c_void){if !p.is_null(){drop(Box::from_raw(p.cast::<Meter>()));}}
#[no_mangle]pub unsafe extern "C" fn nw_meter_configure(p:*mut c_void,rate:f64){if let Some(m)=p.cast::<Meter>().as_mut(){m.configure(rate);}}
#[no_mangle]pub unsafe extern "C" fn nw_meter_frame(p:*mut c_void,mono:f64,power:f64,out:*mut NWMeterSnapshot)->bool{
    if out.is_null(){return false;}
    let Some(m)=p.cast::<Meter>().as_mut()else{return false;};
    let Some(value)=m.frame(mono,power)else{return false;};*out=value;true
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn shuffle_avoids_recent_artist_and_recording(){
        let rows=[NWShuffleRow{id:1,offset:7,noise:1.9,same_artist:true,..Default::default()},NWShuffleRow{id:2,offset:8,noise:0.1,..Default::default()}];
        assert_eq!(smart_shuffle(&rows,&[1]),Some(8));
    }
    #[test]fn attribution_evidence_and_payment(){
        let rows=[NWArtistEvidenceRow{id:1,isrc:1,duration:200.0,authoritative:true},NWArtistEvidenceRow{id:2,isrc:2,duration:200.0,authoritative:false}];
        assert_eq!(evidence(&rows,1,200.0),100);
        assert_eq!(evidence(&rows,0,200.0),92);
        assert_eq!(evidence(&rows,3,200.0),0);
        assert!(!nw_artist_should_swap(80,90,false,false));
        assert!(nw_artist_should_swap(10,80,false,false));
        assert!(!nw_payment_confirmed(false,true,300.0,100.0,200.0));
        assert!(nw_payment_confirmed(true,true,300.0,100.0,200.0));
    }
    #[test]fn live_meter_window(){
        let mut m=Meter::default();m.configure(8000.0);
        for _ in 0..399{assert!(m.frame(0.0,0.25).is_none());}
        let result=m.frame(0.0,0.25).unwrap();
        assert_eq!(result.rms,0.5);
        assert!((result.level-0.35).abs()<0.00001);
        assert_eq!(result.bass,0.0);
        m.configure(f64::NAN);assert!(m.frame(1.0,1.0).is_none());
    }
}
