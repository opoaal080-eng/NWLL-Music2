//! Retained Core Animation radial layers, independent of scrolling and player UI.
use super::*;
use crate::glow::{self,Palette,Placement,Rgb,Light};
use std::collections::HashMap;
use std::ffi::c_void;
#[link(name="CoreGraphics",kind="framework")]
extern "C"{
 fn CGColorSpaceCreateDeviceRGB()->*mut c_void;
 fn CGColorSpaceRelease(space:*mut c_void);
 fn CGBitmapContextCreate(data:*mut c_void,width:usize,height:usize,bits:usize,row:usize,space:*mut c_void,info:u32)->*mut c_void;
 fn CGContextDrawImage(context:*mut c_void,rect:NSRect,image:*const c_void);
 fn CGContextRelease(context:*mut c_void);
 fn CGContextSetInterpolationQuality(context:*mut c_void,quality:i32);
}
unsafe fn sample(path:&Path)->Option<Palette>{
 let image:Obj=msg_send![class!(UIImage),imageWithContentsOfFile:&*ns(&path.to_string_lossy())];
 if image.is_null(){return None;}
 let thumb:Option<Owned>=msg_send![image,imageByPreparingThumbnailOfSize:NSSize::new(72.,72.)];
 let thumb=thumb?;
 let cgimage:*const c_void=msg_send![&*thumb,CGImage];
 if cgimage.is_null(){return None;}
 let mut pixels=[0u8;72*72*4];
 let space=CGColorSpaceCreateDeviceRGB();if space.is_null(){return None;}
 // premultipliedLast + byteOrder32Big, identical to the Swift sampler.
 let ctx=CGBitmapContextCreate(pixels.as_mut_ptr().cast(),72,72,8,72*4,space,1|0x4000);
 CGColorSpaceRelease(space);if ctx.is_null(){return None;}
 CGContextSetInterpolationQuality(ctx,3);
 CGContextDrawImage(ctx,rect([0.,0.,72.,72.]),cgimage);
 CGContextRelease(ctx);
 glow::extract(&pixels,72)
}
pub(crate) struct Edge{
 host:Option<Owned>,layers:Vec<Owned>,place:Placement,size:(f64,f64),strength:f64,
 cache:HashMap<String,Palette>,track:Option<String>,target:Option<Palette>,shown:Option<Palette>,from:Option<Palette>,began:Instant,
 phase:f64,last:Instant,checked:Option<(String,Instant)>,
}
impl Default for Edge{
 fn default()->Self{Self{host:None,layers:vec![],place:Placement::Top,size:(0.,0.),strength:1.,cache:HashMap::new(),track:None,target:None,shown:None,from:None,began:Instant::now(),phase:0.,last:Instant::now(),checked:None}}
}
impl Edge{
 pub(super) unsafe fn attach(&mut self,parent:Obj,f:Frame,place:Placement,strength:f64){
  self.host=None;self.layers.clear();self.place=place;self.size=(f[2],f[3]);self.strength=strength;
  let host:Owned=msg_send![class!(UIView),new];
  let _:()=msg_send![&*host,setFrame:rect(f)];
  let _:()=msg_send![&*host,setUserInteractionEnabled:false];
  let _:()=msg_send![&*host,setClipsToBounds:true];
  let _:()=msg_send![parent,addSubview:&*host];
  let l=layer(Retained::as_ptr(&host) as Obj);
  for _ in 0..if place==Placement::FullScreen{8}else{4}{
   let g:Owned=msg_send![class!(CAGradientLayer),new];
   let _:()=msg_send![&*g,setType:&*ns("radial")];
   let _:()=msg_send![&*g,setStartPoint:NSPoint::new(0.5,0.5)];
   let _:()=msg_send![&*g,setEndPoint:NSPoint::new(1.,0.5)];
   let loc:Obj=msg_send![class!(NSMutableArray),array];
   for (at,_) in glow::STOPS{let n:Obj=msg_send![class!(NSNumber),numberWithDouble:at];let _:()=msg_send![loc,addObject:n];}
   let _:()=msg_send![&*g,setLocations:loc];
   let _:()=msg_send![l,addSublayer:&*g];self.layers.push(g);
  }
  self.host=Some(host);self.paint(false);
 }
 pub(super) fn detach(&mut self){self.host=None;self.layers.clear();}
 unsafe fn paint(&mut self,animated:bool){
  let Some(p)=self.shown else{return;};if self.host.is_none(){return;}
  let reduced=UIAccessibilityIsReduceMotionEnabled().as_bool();
  let lights=glow::lights(self.place,self.size.0,self.size.1,self.phase,self.strength,reduced);
  let _:()=msg_send![class!(CATransaction),begin];
  let _:()=msg_send![class!(CATransaction),setDisableActions:!animated||reduced];
  let _:()=msg_send![class!(CATransaction),setAnimationDuration:0.35f64];
  for(g,Light{x,y,radius,alternate,opacity})in self.layers.iter().zip(lights){
   let c:Rgb=if alternate{p.secondary}else{p.primary};
   let colors:Obj=msg_send![class!(NSMutableArray),array];
   for (_,a) in glow::STOPS{let _:()=msg_send![colors,addObject:cg(c.rgba(opacity*a))];}
   let _:()=msg_send![&**g,setColors:colors];
   let _:()=msg_send![&**g,setFrame:rect([x-radius,y-radius,radius*2.,radius*2.])];
  }
  let _:()=msg_send![class!(CATransaction),commit];
 }
 pub(super) unsafe fn update(&mut self,id:Option<&str>,dir:&Path){
  let now=Instant::now();
  let elapsed=now.duration_since(self.last).as_secs_f64().min(0.5);self.last=now;
  let reduced=UIAccessibilityIsReduceMotionEnabled().as_bool();
  if !reduced{self.phase=(self.phase+elapsed*0.085).rem_euclid(1.);}
  if self.host.is_none(){return;}
  let Some(id)=id else{return;};
  if self.track.as_deref()!=Some(id){self.track=Some(id.to_owned());self.checked=None;}
  let mut next=self.cache.get(id).copied();
  if next.is_none()&&self.checked.as_ref().is_none_or(|(key,t)|key!=id||t.elapsed().as_secs_f64()>=2.){
   self.checked=Some((id.into(),now));
   let file=cover(dir,id);
   if file.is_file(){next=sample(&file);}
   if let Some(p)=next{if self.cache.len()>=64{self.cache.clear();}self.cache.insert(id.into(),p);}
  }
  if let Some(p)=next{
   if self.target!=Some(p){
    self.from=self.shown;self.target=Some(p);self.began=now;
    if self.shown.is_none()||reduced{self.shown=Some(p);}
   }
  }
  if let Some(p)=self.target{
   let t=if reduced{1.}else{self.began.elapsed().as_secs_f64().clamp(0.,1.)};
   self.shown=Some(self.from.unwrap_or(p).mix(p,t*t*(3.-2.*t)));
  }
  self.paint(true);
 }
}
impl App{
 pub(crate) unsafe fn update_edge_glow(&mut self){
  let app:Obj=msg_send![class!(UIApplication),sharedApplication];let state:isize=msg_send![app,applicationState];if state!=0{return;}
  self.edge.update(self.db.queue.current(),&self.dir);
 }
}
