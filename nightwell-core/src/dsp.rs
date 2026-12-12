
use std::f64::consts::PI;

#[derive(Default)]
struct Equalizer {
    values: [f64;5], rate:f64, channels:usize, active:bool,
    coefficients:[[f64;5];5], z1:[[f64;5];32], z2:[[f64;5];32],
}
impl Equalizer {
    fn prepare(&mut self,values:[f64;5],rate:f64,channels:usize){
        if !rate.is_finite()||rate<=0.0||channels==0||channels>32{return;}
        if self.values==values&&self.rate==rate&&self.channels==channels{return;}
        self.values=values;self.rate=rate;self.channels=channels;self.active=values.iter().any(|v|*v!=0.0);
        for (i,f) in [60.0_f64,250.0,1000.0,4000.0,12000.0].iter().enumerate(){
            let a=10f64.powf(values[i]/40.0);
            let w=2.0*PI*f.min(rate*0.45)/rate;
            let alpha=w.sin()/2.0;let c=w.cos();let d=1.0+alpha/a;
            self.coefficients[i]=[(1.0+alpha*a)/d,-2.0*c/d,(1.0-alpha*a)/d,-2.0*c/d,(1.0-alpha/a)/d];
        }
        self.z1=[[0.0;5];32];self.z2=[[0.0;5];32];
    }
    fn sample(&mut self,input:f64,channel:usize)->f64{
        if !self.active||channel>=self.channels{return input;}
        let mut x=input;
        for i in 0..5{
            let c=self.coefficients[i];let y=c[0]*x+self.z1[channel][i];
            self.z1[channel][i]=c[1]*x-c[3]*y+self.z2[channel][i];
            self.z2[channel][i]=c[2]*x-c[4]*y;x=y;
        }
        if x.is_finite(){x.clamp(-1.0,1.0)}else{0.0}
    }
}
#[derive(Default)]
struct Room {
    delay:Vec<f32>,starts:Vec<usize>,lengths:Vec<usize>,cursor:Vec<usize>,damp:Vec<f32>,channels:usize,wet:f32,
}
impl Room{
    fn configure(&mut self,rate:f64,channels:usize){
        *self=Self::default();
        if !rate.is_finite()||!(8000.0..=192000.0).contains(&rate)||channels==0||channels>8{return;}
        self.channels=channels;let mut total=0;
        for ch in 0..channels{
            for time in [0.071,0.089,0.113,0.139]{
                let len=(((time+(ch%2) as f64*0.009)*rate) as usize).max(1);
                self.starts.push(total);self.lengths.push(len);total+=len;
            }
        }
        self.delay=vec![0.0;total];self.cursor=vec![0;channels*4];self.damp=vec![0.0;channels*4];
    }
    fn active(&self)->bool{self.wet>0.0&&self.channels>0}
    fn sample(&mut self,input:f64,channel:usize)->f64{
        if !self.active()||channel>=self.channels{return input;}
        let dry=if input.is_finite(){input as f32}else{0.0};let mut reflected=0.0;
        for line in channel*4..channel*4+4{
            let at=self.starts[line]+self.cursor[line];let previous=self.delay[at];
            self.damp[line]+=0.35*(previous-self.damp[line]);
            self.delay[at]=dry*0.25+self.damp[line]*0.78;
            self.cursor[line]+=1;if self.cursor[line]==self.lengths[line]{self.cursor[line]=0;}
            reflected+=previous;
        }
        (dry*(1.0-self.wet*0.45)+reflected*self.wet).clamp(-1.0,1.0) as f64
    }
}
type Ptr=*mut std::ffi::c_void;
// The Swift PCM tap serializes all access to each instance. No network,
// locks, allocation or retained borrowed memory in the sample callbacks.
#[no_mangle]pub extern "C" fn nw_eq_new()->Ptr{Box::into_raw(Box::new(Equalizer::default())).cast()}
#[no_mangle]pub unsafe extern "C" fn nw_eq_free(p:Ptr){if !p.is_null(){drop(Box::from_raw(p.cast::<Equalizer>()));}}
#[no_mangle]pub unsafe extern "C" fn nw_eq_prepare(p:Ptr,values:*const f64,count:usize,rate:f64,channels:usize){
    let Some(eq)=p.cast::<Equalizer>().as_mut()else{return;};
    let mut bands=[0.0;5];
    if !values.is_null()&&count==5{for(i,v)in std::slice::from_raw_parts(values,5).iter().enumerate(){bands[i]=if v.is_finite(){v.clamp(-6.0,6.0)}else{0.0};}}
    eq.prepare(bands,rate,channels);
}
#[no_mangle]pub unsafe extern "C" fn nw_eq_active(p:Ptr)->bool{p.cast::<Equalizer>().as_ref().is_some_and(|e|e.active)}
#[no_mangle]pub unsafe extern "C" fn nw_eq_sample(p:Ptr,input:f64,channel:usize)->f64{p.cast::<Equalizer>().as_mut().map_or(input,|e|e.sample(input,channel))}
#[no_mangle]pub extern "C" fn nw_room_new()->Ptr{Box::into_raw(Box::new(Room::default())).cast()}
#[no_mangle]pub unsafe extern "C" fn nw_room_free(p:Ptr){if !p.is_null(){drop(Box::from_raw(p.cast::<Room>()));}}
#[no_mangle]pub unsafe extern "C" fn nw_room_configure(p:Ptr,rate:f64,channels:usize){if let Some(r)=p.cast::<Room>().as_mut(){r.configure(rate,channels);}}
#[no_mangle]pub unsafe extern "C" fn nw_room_wet(p:Ptr,wet:f32){if let Some(r)=p.cast::<Room>().as_mut(){r.wet=if wet.is_finite(){wet.clamp(0.0,0.7)}else{0.0};}}
#[no_mangle]pub unsafe extern "C" fn nw_room_active(p:Ptr)->bool{p.cast::<Room>().as_ref().is_some_and(|r|r.active())}
#[no_mangle]pub unsafe extern "C" fn nw_room_sample(p:Ptr,input:f64,channel:usize)->f64{p.cast::<Room>().as_mut().map_or(input,|r|r.sample(input,channel))}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn equalizer_bypass_and_independent_channels(){
        let mut e=Equalizer::default();
        e.prepare([0.0;5],44100.0,2);assert_eq!(e.sample(0.5,0),0.5);
        e.prepare([6.0,0.0,0.0,0.0,0.0],44100.0,2);
        assert!(e.active);assert!(e.sample(0.4,0).is_finite());
        assert_eq!(e.sample(0.0,1),0.0);
        e.prepare([0.0;5],44100.0,2);assert_eq!(e.sample(0.4,0),0.4);
    }
    #[test]fn room_bypass_and_bounded_tail(){
        let mut r=Room::default();r.configure(8000.0,2);assert_eq!(r.sample(0.5,0),0.5);
        r.wet=0.7;assert!(r.sample(1.0,0).is_finite());
        let mut tail=false;for _ in 0..2000{let x=r.sample(0.0,0);assert!(x.is_finite()&&x.abs()<=1.0);tail|=x!=0.0;assert_eq!(r.sample(0.0,1),0.0);}
        assert!(tail);
    }
}
