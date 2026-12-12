
use std::ffi::c_void;
use std::f64::consts::PI;
const MAX_LEVELS:usize=54_001;
struct Envelope {
    rate:f64,window:usize,low_alpha:f64,dc_alpha:f64,
    low:f64,dc:f64,sum:f64,bass:f64,frames:usize,
    total_power:f64,total_frames:usize,levels:Vec<f32>,
}
impl Envelope{
    fn new(rate:f64)->Option<Self>{
        if !rate.is_finite()||!(8000.0..=192000.0).contains(&rate){return None;}
        Some(Self{rate,window:(rate/20.0).round() as usize,
            low_alpha:1.0-(-2.0*PI*220.0/rate).exp(),dc_alpha:1.0-(-2.0*PI*30.0/rate).exp(),
            low:0.0,dc:0.0,sum:0.0,bass:0.0,frames:0,total_power:0.0,total_frames:0,levels:Vec::new()})
    }
    fn append(&mut self){
        if self.frames==0{return;}
        self.levels.push(((self.sum/self.frames as f64).sqrt()*0.7+(self.bass/self.frames as f64).sqrt()*3.8).min(1.0) as f32);
        self.sum=0.0;self.bass=0.0;self.frames=0;
    }
    fn feed(&mut self,planes:&[&[f32]],n:usize)->bool{
        if planes.is_empty()||planes.len()>8||n>65536||planes.iter().any(|p|p.len()<n)||
            self.total_frames.saturating_add(n)>(self.rate*1800.0).ceil() as usize+1{return false;}
        for i in 0..n{
            let(mut mono,mut power)=(0.0,0.0);
            for plane in planes {
                let raw=plane[i] as f64;
                let sample=if raw.is_finite(){raw}else{0.0};
                mono+=sample;power+=sample*sample;
            }
            mono/=planes.len() as f64;power/=planes.len() as f64;
            self.dc+=self.dc_alpha*(mono-self.dc);
            self.low+=self.low_alpha*(mono-self.dc-self.low);
            self.sum+=power;self.bass+=self.low*self.low;self.frames+=1;
            self.total_power+=power;self.total_frames+=1;
            if self.frames==self.window {self.append();}
        }
        self.levels.len()<=MAX_LEVELS
    }
}
#[no_mangle]pub extern "C" fn nw_envelope_create(rate:f64)->*mut c_void{
    Envelope::new(rate).map_or(std::ptr::null_mut(),|e|Box::into_raw(Box::new(e)).cast())
}
#[no_mangle]pub unsafe extern "C" fn nw_envelope_destroy(core:*mut c_void){
    if !core.is_null(){drop(Box::from_raw(core.cast::<Envelope>()));}
}
#[no_mangle]pub unsafe extern "C" fn nw_envelope_feed(core:*mut c_void,planes:*const *const f32,channels:usize,frames:usize)->bool{
    let Some(core)=core.cast::<Envelope>().as_mut()else{return false;};
    if planes.is_null()||channels==0||channels>8||frames==0||frames>65536{return false;}
    let ptrs=std::slice::from_raw_parts(planes,channels);
    if ptrs.iter().any(|p|p.is_null()){return false;}
    let mut slices:[&[f32];8]=[&[];8];
    for (i,p) in ptrs.iter().enumerate(){slices[i]=std::slice::from_raw_parts(*p,frames);}
    core.feed(&slices[..channels],frames)
}
#[no_mangle]pub unsafe extern "C" fn nw_envelope_finish(core:*mut c_void,out:*mut f32,capacity:usize,fps:*mut f64,rms:*mut f32)->usize{
    let Some(core)=core.cast::<Envelope>().as_mut()else{return 0;};
    if out.is_null()||fps.is_null()||rms.is_null(){return 0;}
    core.append();
    if core.levels.len()>capacity||core.levels.len()>MAX_LEVELS{return 0;}
    *fps=core.rate/core.window as f64;
    *rms=if core.total_frames>0{(core.total_power/core.total_frames as f64).sqrt() as f32}else{-1.0};
    std::ptr::copy_nonoverlapping(core.levels.as_ptr(),out,core.levels.len());
    core.levels.len()
}
fn level(levels:&[f32],fps:f64,duration:f64,seconds:f64,playing:bool)->f64{
    if !playing||!duration.is_finite()||!seconds.is_finite()||seconds<0.0||seconds>=duration||
       !fps.is_finite()||fps<=0.0||fps>30.0||levels.is_empty(){return 0.0;}
    let pos=(seconds*fps).min((levels.len()-1) as f64);
    if !pos.is_finite()||pos<0.0{return 0.0;}
    let i=pos as usize;
    let j=(i+1).min(levels.len()-1);
    let frac=pos-pos.floor();
    let value=levels[i] as f64*(1.0-frac)+levels[j] as f64*frac;
    if value.is_finite(){value.clamp(0.0,1.0)}else{0.0}
}
#[no_mangle]pub unsafe extern "C" fn nw_envelope_level(values:*const f32,n:usize,fps:f64,duration:f64,seconds:f64,playing:bool)->f64{
    if values.is_null()||n==0||n>MAX_LEVELS{return 0.0;}
    level(std::slice::from_raw_parts(values,n),fps,duration,seconds,playing)
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn silence_and_rms(){
        let mut a=Envelope::new(8000.0).unwrap();
        assert!(a.feed(&[&[0.0;400]],400));
        assert_eq!(a.levels,vec![0.0]);
        let mut b=Envelope::new(8000.0).unwrap();
        assert!(b.feed(&[&[0.5;200],&[-0.5;200]],200));b.append();
        assert_eq!((b.total_power/b.total_frames as f64).sqrt(),0.5);
        assert!((b.levels[0]-0.35).abs()<0.00001);
    }
    #[test]fn interpolate(){assert_eq!(level(&[0.0,1.0],2.0,1.0,0.25,true),0.5);assert_eq!(level(&[0.0,1.0],2.0,1.0,0.25,false),0.0);}
}
