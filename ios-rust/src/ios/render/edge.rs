//! Artwork-derived light field, rendered from the actual displayed UIImage.
use super::*;
use crate::glow::{self,Palette,Placement};
use std::collections::HashMap;
use std::ffi::c_void;
#[link(name="CoreGraphics",kind="framework")]
extern "C"{
 fn CGColorSpaceCreateDeviceRGB()->*mut c_void;
 fn CGColorSpaceRelease(space:*mut c_void);
 fn CGBitmapContextCreate(data:*mut c_void,width:usize,height:usize,bits:usize,row:usize,space:*mut c_void,info:u32)->*mut c_void;
 fn CGContextDrawImage(context:*mut c_void,rect:NSRect,image:*const c_void);
 fn CGBitmapContextCreateImage(context:*mut c_void)->*mut c_void;
 fn CGImageRelease(image:*mut c_void);
 fn CGContextRelease(context:*mut c_void);
 fn CGContextSetInterpolationQuality(context:*mut c_void,quality:i32);
}
unsafe fn context(pixels:&mut [u8],w:usize,h:usize)->*mut c_void{
 let space=CGColorSpaceCreateDeviceRGB();if space.is_null(){return null_mut();}
 let ctx=CGBitmapContextCreate(pixels.as_mut_ptr().cast(),w,h,8,w*4,space,1|0x4000);
 CGColorSpaceRelease(space);ctx
}
unsafe fn sample(image:Obj)->Option<Palette>{
 if image.is_null(){return None;}
 let cgimage:*const c_void=msg_send![image,CGImage];
 if cgimage.is_null(){return None;}
 let mut pixels=[0u8;72*72*4];
 let ctx=context(&mut pixels,72,72);if ctx.is_null(){return None;}
 CGContextSetInterpolationQuality(ctx,3);
 CGContextDrawImage(ctx,rect([0.,0.,72.,72.]),cgimage);
 CGContextRelease(ctx);
 glow::extract(&pixels,72)
}
pub(crate) struct Edge{
 host:Option<Owned>,place:Placement,size:(f64,f64),strength:f64,
 cache:HashMap<String,Palette>,track:Option<String>,target:Option<Palette>,shown:Option<Palette>,from:Option<Palette>,began:Instant,
 phase:f64,last:Instant,checked:Option<(String,Instant)>,painted:Instant,
}
impl Default for Edge{
 fn default()->Self{Self{host:None,place:Placement::Top,size:(0.,0.),strength:1.,cache:HashMap::new(),track:None,target:None,shown:None,from:None,began:Instant::now(),phase:0.,last:Instant::now(),checked:None,painted:Instant::now()}}
}
impl Edge{
 pub(super) unsafe fn attach(&mut self,parent:Obj,f:Frame,place:Placement,strength:f64){
  self.host=None;self.place=place;self.size=(f[2],f[3]);self.strength=strength;
  let host:Owned=msg_send![class!(UIImageView),new];
  let _:()=msg_send![&*host,setFrame:rect(f)];
  let _:()=msg_send![&*host,setUserInteractionEnabled:false];
  let _:()=msg_send![&*host,setContentMode:0isize];
  let _:()=msg_send![&*host,setClipsToBounds:true];
  let _:()=msg_send![parent,addSubview:&*host];
  self.host=Some(host);self.paint();
 }
 pub(super) fn detach(&mut self){self.host=None;}
 pub(super) unsafe fn ingest(&mut self,id:&str,image:Obj){
  if self.cache.contains_key(id){return;}
  if let Some(p)=sample(image){
   if self.cache.len()>=64{self.cache.clear();}
   self.cache.insert(id.into(),p);
   self.checked=None;
  }
 }
 unsafe fn paint(&mut self){
  let Some(p)=self.shown else{return;};let Some(host)=self.host.as_ref()else{return;};
  let (w,h)=self.size;if w<=0.||h<=0.{return;}
  let nx=(w/w.max(h)*160.).round().max(48.) as usize;
  let ny=(h/w.max(h)*160.).round().max(48.) as usize;
  let reduced=UIAccessibilityIsReduceMotionEnabled().as_bool();
  let mut pixels=glow::raster(p,self.place,w,h,self.phase,self.strength,reduced,nx,ny);
  let ctx=context(&mut pixels,nx,ny);if ctx.is_null(){return;}
  let image=CGBitmapContextCreateImage(ctx);
  if !image.is_null(){
   let ui:Obj=msg_send![class!(UIImage),imageWithCGImage:image];
   if !ui.is_null(){let _:()=msg_send![&**host,setImage:ui];}
   CGImageRelease(image);
  }
  CGContextRelease(ctx);self.painted=Instant::now();
 }
 pub(super) unsafe fn update(&mut self,id:Option<&str>,dir:&Path){
  let now=Instant::now();
  let elapsed=now.duration_since(self.last).as_secs_f64().min(0.5);self.last=now;
  let reduced=UIAccessibilityIsReduceMotionEnabled().as_bool();
  if !reduced{self.phase=(self.phase+elapsed*0.085).rem_euclid(1.);}
  if self.host.is_none(){return;}
  let Some(id)=id else{self.target=None;self.shown=None;self.track=None;if let Some(h)=&self.host{let _:()=msg_send![&**h,setImage:null_mut::<AnyObject>()];}return;};
  if self.track.as_deref()!=Some(id){self.track=Some(id.to_owned());self.checked=None;}
  let mut next=self.cache.get(id).copied();
  if next.is_none()&&self.checked.as_ref().is_none_or(|(key,t)|key!=id||t.elapsed().as_secs_f64()>=1.){
   self.checked=Some((id.into(),now));
   let file=cover(dir,id);
   if file.is_file(){
    let image:Obj=msg_send![class!(UIImage),imageWithContentsOfFile:&*ns(&file.to_string_lossy())];
    self.ingest(id,image);next=self.cache.get(id).copied();
   }
  }
  let mut changed=false;
  if let Some(p)=next{
   if self.target!=Some(p){
    self.from=self.shown;self.target=Some(p);self.began=now;changed=true;
    if self.shown.is_none()||reduced{self.shown=Some(p);}
   }
  }
  if let Some(p)=self.target{
   let t=if reduced{1.}else{self.began.elapsed().as_secs_f64().clamp(0.,1.)};
   self.shown=Some(self.from.unwrap_or(p).mix(p,t*t*(3.-2.*t)));
  }
  if changed||(!reduced&&self.painted.elapsed().as_millis()>=100){self.paint();}
 }
}
impl App{
 pub(crate) unsafe fn update_edge_glow(&mut self){
  let app:Obj=msg_send![class!(UIApplication),sharedApplication];let state:isize=msg_send![app,applicationState];if state!=0{return;}
  let id=self.db.queue.current().map(str::to_owned);
  if let Some(id)=id.as_deref(){if let Some(image)=self.art.displayed_image(id){self.edge.ingest(id,image);}}
  self.edge.update(id.as_deref(),&self.dir);
 }
}
