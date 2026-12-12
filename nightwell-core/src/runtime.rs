
use std::ffi::{c_void,c_char,CStr};
type Ptr=*mut c_void;
#[derive(Default)]
struct PlayerState { values:[i64;9] }
impl PlayerState{
    fn new(saved:i64)->Self{
        let mut s=Self::default();s.values[4]=i64::from(saved!=0);s.values[7]=saved.clamp(0,2);s
    }
    fn flag(&self,i:usize)->bool{self.values[i]!=0}
    fn forward(&self,count:usize,wave:bool)->i64{
        let end=self.values[0].saturating_add(1)>=count as i64;
        if count==0{return 0;}
        if wave&&end{1}else if !wave&&!self.flag(4)&&self.values[3]==0&&end{0}else{2}
    }
    fn finish(&self,count:usize,wave:bool,same_repeat:bool,resume:bool)->i64{
        if count==0{return 0;}
        if same_repeat&&self.values[8]>0&&!resume{1}
        else if self.values[3]==2&&!resume{2}
        else if wave&&self.values[0].saturating_add(1)>=count as i64{3}
        else if self.flag(4)||self.values[0].saturating_add(1)<count as i64||self.values[3]==1{4}
        else{0}
    }
}
#[no_mangle]pub extern "C" fn nw_player_state_new(saved:i64)->Ptr{Box::into_raw(Box::new(PlayerState::new(saved))).cast()}
#[no_mangle]pub unsafe extern "C" fn nw_player_state_free(p:Ptr){if !p.is_null(){drop(Box::from_raw(p.cast::<PlayerState>()));}}
#[no_mangle]pub unsafe extern "C" fn nw_player_state_get(p:Ptr,field:u32)->i64{p.cast::<PlayerState>().as_ref().and_then(|s|s.values.get(field as usize)).copied().unwrap_or(0)}
#[no_mangle]pub unsafe extern "C" fn nw_player_state_set(p:Ptr,field:u32,value:i64){if let Some(v)=p.cast::<PlayerState>().as_mut().and_then(|s|s.values.get_mut(field as usize)){*v=value;}}
#[no_mangle]pub unsafe extern "C" fn nw_player_forward(p:Ptr,count:usize,wave:bool)->i64{p.cast::<PlayerState>().as_ref().map_or(0,|s|s.forward(count,wave))}
#[no_mangle]pub unsafe extern "C" fn nw_player_finish(p:Ptr,count:usize,wave:bool,same_repeat:bool,resume:bool)->i64{
    p.cast::<PlayerState>().as_ref().map_or(0,|s|s.finish(count,wave,same_repeat,resume))
}
#[no_mangle]pub extern "C" fn nw_player_restart_previous(direction:i64,restart:bool,repeated:bool,pos:f64)->bool{direction<0&&restart&&!repeated&&pos.is_finite()&&pos>3.0}
#[no_mangle]pub extern "C" fn nw_player_step_index(index:i64,step:i64,count:i64)->i64{
    if count<=0{return 0;}
    ((index as i128+step as i128).rem_euclid(count as i128)) as i64
}

struct Live {revision:i64,owner:bool,busy:bool,last_write:f64}
#[no_mangle]pub extern "C" fn nw_live_new(last_write:f64)->Ptr{Box::into_raw(Box::new(Live{revision:0,owner:false,busy:false,last_write})).cast()}
#[no_mangle]pub unsafe extern "C" fn nw_live_free(p:Ptr){if !p.is_null(){drop(Box::from_raw(p.cast::<Live>()));}}
#[no_mangle]pub unsafe extern "C" fn nw_live_revision(p:Ptr)->i64{p.cast::<Live>().as_ref().map_or(0,|s|s.revision)}
#[no_mangle]pub unsafe extern "C" fn nw_live_set_revision(p:Ptr,revision:i64){if let Some(s)=p.cast::<Live>().as_mut(){s.revision=revision;}}
#[no_mangle]pub unsafe extern "C" fn nw_live_flag(p:Ptr,field:u32)->bool{p.cast::<Live>().as_ref().is_some_and(|s|match field{0=>s.owner,1=>s.busy,_=>false})}
#[no_mangle]pub unsafe extern "C" fn nw_live_set_flag(p:Ptr,field:u32,value:bool){if let Some(s)=p.cast::<Live>().as_mut(){match field{0=>s.owner=value,1=>s.busy=value,_=>{}}}}
#[no_mangle]pub unsafe extern "C" fn nw_live_last_write(p:Ptr)->f64{p.cast::<Live>().as_ref().map_or(0.0,|s|s.last_write)}
#[no_mangle]pub unsafe extern "C" fn nw_live_set_last_write(p:Ptr,value:f64){if let Some(s)=p.cast::<Live>().as_mut(){s.last_write=value;}}
#[no_mangle]pub unsafe extern "C" fn nw_live_should_publish(p:Ptr,active:bool,now:f64)->bool{p.cast::<Live>().as_ref().is_some_and(|s|s.owner&&active&&now-s.last_write>5.0)}
#[no_mangle]pub unsafe extern "C" fn nw_live_accept(p:Ptr,revision:i64,mine:bool,has_track:bool,playing:bool)->u32{
    let Some(s)=p.cast::<Live>().as_mut()else{return 0;};
    let pause=s.owner&&!mine&&playing;s.revision=revision;s.owner=mine;
    u32::from(pause)|u32::from(!mine&&has_track)*2
}
#[no_mangle]pub extern "C" fn nw_live_position(raw:f64)->f64{if raw.is_finite(){raw.clamp(0.0,86400.0)}else{0.0}}
#[no_mangle]pub extern "C" fn nw_auth_result(challenge:bool,user:bool)->i64{if challenge{1}else if user{2}else{0}}

fn sanitize(v:&mut[f64]){
    fn clamp(x:f64,min:f64,max:f64,default:f64)->f64{if x.is_finite(){x.clamp(min,max)}else{default}}
    for b in &mut v[..5]{*b=clamp(*b,-6.0,6.0,0.0);}
    v[5]=clamp(v[5],0.5,2.0,1.0);v[6]=clamp(v[6],-12.0,12.0,0.0);
    v[7]=clamp(v[7],0.0,1.0,1.0);v[8]=clamp(v[8],0.0,70.0,0.0);
}
#[no_mangle]pub unsafe extern "C" fn nw_sound_sanitize(values:*mut f64,count:usize){if !values.is_null()&&count==9{sanitize(std::slice::from_raw_parts_mut(values,count));}}
fn container(b:&[u8])->i64{
    let tag=|start:usize,t:&[u8]|b.get(start..start+t.len())==Some(t);
    if tag(4,b"ftyp"){1}else if tag(0,b"RIFF")&&tag(8,b"WAVE"){2}
    else if tag(0,b"FORM")&&(tag(8,b"AIFF")||tag(8,b"AIFC")){3}
    else if tag(0,b"caff"){4}else if tag(0,b"fLaC"){5}
    else if tag(0,b"ID3"){6}else if b.len()>=2&&b[0]==0xff {
        if b[1]&0xf6==0xf0{7}else if b[1]&0xe0==0xe0&&b[1]&0x06!=0{6}else{0}
    }else{0}
}
#[no_mangle]pub unsafe extern "C" fn nw_audio_container(data:*const u8,n:usize)->i64{if data.is_null()||n==0{0}else{container(std::slice::from_raw_parts(data,n.min(12)))}}
#[no_mangle]pub unsafe extern "C" fn nw_artwork_response(status:i64,count:usize,mime:*const c_char)->bool{
    status==200&&count>0&&count<=5*1024*1024&&!mime.is_null()&&CStr::from_ptr(mime).to_bytes().starts_with(b"image/")
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn playback_transitions(){
        let mut s=PlayerState::new(0);
        s.values[0]=4;assert_eq!(s.forward(5,false),0);assert_eq!(s.forward(5,true),1);
        assert_eq!(s.finish(5,false,false,false),0);
        s.values[3]=2;assert_eq!(s.finish(5,false,false,false),2);assert_eq!(s.finish(5,false,false,true),0);
        s.values[8]=2;assert_eq!(s.finish(5,true,true,false),1);
        assert_eq!(s.finish(5,true,true,true),3);
        assert_eq!(nw_player_step_index(0,-1,5),4);
    }
    #[test]fn live_auth_and_settings(){
        unsafe{
            let s=nw_live_new(0.0);
            nw_live_set_flag(s,0,true);assert!(nw_live_should_publish(s,true,6.0));
            assert_eq!(nw_live_accept(s,7,false,true,true),3);
            assert_eq!(nw_live_revision(s),7);assert!(!nw_live_flag(s,0));nw_live_free(s);
        }
        assert_eq!(nw_auth_result(true,true),1);assert_eq!(nw_auth_result(false,true),2);
        let mut v=[9.0,0.0,0.0,0.0,0.0,f64::NAN,-18.0,2.0,80.0];sanitize(&mut v);
        assert_eq!(v,[6.0,0.0,0.0,0.0,0.0,1.0,-12.0,1.0,70.0]);
        assert_eq!(container(b"xxxxftyp"),1);assert_eq!(container(b"ID3"),6);assert_eq!(container(b"{}"),0);
    }
}
