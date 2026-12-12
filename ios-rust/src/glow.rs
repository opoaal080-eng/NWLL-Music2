//! Color-only artwork lighting, ported from NightwellArtworkPalette.swift.
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Rgb(pub f64,pub f64,pub f64);
impl Rgb{
 fn scale(self,v:f64)->Self{Self(self.0*v,self.1*v,self.2*v)}
 fn usable(self)->Self{
  let peak=self.0.max(self.1).max(self.2);
  if peak<0.0001{Self(0.16,0.16,0.16)}else{self.scale(peak.clamp(0.25,0.86)/peak)}
 }
 pub fn rgba(self,opacity:f64)->u32{
  let u=|v:f64|(v.clamp(0.,1.)*255.).round() as u8;
  u32::from_be_bytes([u(self.0),u(self.1),u(self.2),u(opacity)])
 }
 pub fn mix(self,b:Self,t:f64)->Self{Self(self.0+(b.0-self.0)*t,self.1+(b.1-self.1)*t,self.2+(b.2-self.2)*t)}
}
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Palette{pub primary:Rgb,pub secondary:Rgb}
impl Palette{pub fn mix(self,b:Self,t:f64)->Self{Self{primary:self.primary.mix(b.primary,t),secondary:self.secondary.mix(b.secondary,t)}}}
#[derive(Clone,Copy,Default)]
struct Bucket{weight:f64,r:f64,g:f64,b:f64}
impl Bucket{
 fn add(&mut self,c:Rgb,w:f64){self.weight+=w;self.r+=c.0*w;self.g+=c.1*w;self.b+=c.2*w;}
 fn merge(&mut self,b:Self,w:f64){self.weight+=b.weight*w;self.r+=b.r*w;self.g+=b.g*w;self.b+=b.b*w;}
 fn average(self)->Rgb{let w=self.weight.max(0.00001);Rgb(self.r/w,self.g/w,self.b/w)}
}
pub fn extract(pixels:&[u8],side:usize)->Option<Palette>{
 if side==0||side>256||pixels.len()!=side*side*4{return None;}
 let mut bins=[Bucket::default();48];let mut neutral=Bucket::default();
 for (i,p) in pixels.chunks_exact(4).enumerate(){
  if p[3] as f64/255.<=0.70{continue;}
  let c=Rgb(p[0] as f64/255.,p[1] as f64/255.,p[2] as f64/255.);
  let Rgb(r,g,b)=c;let high=r.max(g).max(b);let low=r.min(g).min(b);let chroma=high-low;
  let saturation=if high>0.{chroma/high}else{0.};
  let dx=(i%side) as f64/side as f64+0.5/side as f64-0.5;
  let dy=(i/side) as f64/side as f64+0.5/side as f64-0.5;
  let central=1.12-0.16*(dx.hypot(dy)/0.7072).min(1.);
  neutral.add(c,central*if high>0.06&&high<0.96{1.}else{0.3});
  if saturation<=0.13||high<=0.11||high>=0.96||chroma<=0.045{continue;}
  let hue=if high==r{(g-b)/chroma}else if high==g{(b-r)/chroma+2.}else{(r-g)/chroma+4.};
  let index=((hue/6.).rem_euclid(1.)*48.) as usize;
  let brightness=0.68+0.32*(1.-(high-0.58).abs());
  bins[index.min(47)].add(c,central*(0.72+0.55*saturation)*brightness);
 }
 if neutral.weight<=0.{return None;}
 let mut clusters:Vec<_>=(0..48).map(|i|{
  let mut b=Bucket::default();for (j,w) in [((i+47)%48,0.82),(i,1.),((i+1)%48,0.82)]{b.merge(bins[j],w);} (i,b)
 }).collect();
 clusters.sort_by(|a,b|b.1.weight.total_cmp(&a.1.weight));
 let (i,b)=clusters[0];
 if b.weight<=0.{let p=neutral.average().usable();return Some(Palette{primary:p,secondary:p.scale(0.68)});}
 let primary=b.average().usable();
 let secondary=clusters.iter().find(|(j,v)|{let d=i.abs_diff(*j);d.min(48-d)>=5&&v.weight>=b.weight*0.16}).map(|(_,b)|b.average().usable()).unwrap_or_else(||primary.scale(0.66));
 Some(Palette{primary,secondary})
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Placement{FullScreen,Top,Bottom}
#[derive(Clone,Copy,Debug)]
pub struct Light{pub x:f64,pub y:f64,pub radius:f64,pub alternate:bool,pub opacity:f64}
pub const STOPS:[(f64,f64);5]=[(0.,1.),(0.24,0.62),(0.60,0.19),(0.86,0.025),(1.,0.)];
pub fn lights(place:Placement,w:f64,h:f64,phase:f64,strength:f64,reduced:bool)->Vec<Light>{
 let short=w.min(h);let mut out=Vec::new();
 let mut push=|x,y,radius,alternate,opacity|out.push(Light{x,y,radius,alternate,opacity});
 if place==Placement::FullScreen{
  // Broad overlapping color fields throughout the viewport, including the
  // center behind "Твой ритм". Normalized centers scale with orientation.
  let a=phase*std::f64::consts::TAU;
  let fields=[
   (0.18,0.12,0.86,false,0.37),
   (0.78,0.23,0.86,true,0.30),
   (0.40,0.43,0.92,false,0.34),
   (0.77,0.58,0.82,true,0.27),
   (0.20,0.78,0.86,true,0.29),
   (0.68,0.90,0.78,false,0.30),
   (0.50,0.50,1.10,false,0.13),
   (0.48,0.70,0.92,true,0.12),
  ];
  for (i,(x,y,r,alternate,opacity)) in fields.into_iter().enumerate(){
   let p=a+i as f64*1.17;
   let dx=if reduced{0.}else{p.sin()*0.10};
   let dy=if reduced{0.}else{p.cos()*0.065};
   push((x+dx).clamp(0.05,0.95)*w,(y+dy).clamp(0.05,0.95)*h,(short*r).max(h.max(w)*0.43),alternate,(opacity*strength).min(0.65));
  }
 }else{
  let upper=place==Placement::Top;let y=if upper{0.}else{h};let inner=h*if upper{0.12}else{0.88};let dir=if upper{1.}else{-1.};
  let a=phase*std::f64::consts::TAU;let wave=if reduced{0.}else{a.sin()};let drift=if reduced{0.}else{a.cos()};let second=if reduced{0.}else{(a+std::f64::consts::PI*0.67).sin()};
  push(w*(0.5+0.25*wave),y,w.max(h)*0.55,false,(0.30*strength).min(0.5));
  push(short*0.12*(1.+drift),inner+dir*short*0.055*wave,short*0.72,false,(0.57*strength).min(0.75));
  push(w-short*0.12*(1.-drift),inner-dir*short*0.055*wave,short*0.72,true,(0.48*strength).min(0.65));
  push(w*(0.5-0.25*second),y+dir*short*0.04*drift,short*0.64,false,(0.42*strength).min(0.65));
 }
 out
}
/// Procedural RGBA light field: explicit source-over compositing, independent of
/// platform gradient-layer behavior. Opaque background is not part of the field.
pub fn raster(p:Palette,place:Placement,w:f64,h:f64,phase:f64,strength:f64,reduced:bool,nx:usize,ny:usize)->Vec<u8>{
 let lights=lights(place,w,h,phase,strength,reduced);
 let mut out=vec![0;nx*ny*4];
 for y in 0..ny{for x in 0..nx{
  let px=(x as f64+0.5)*w/nx as f64;let py=(y as f64+0.5)*h/ny as f64;
  let(mut r,mut g,mut b,mut a)=(0.,0.,0.,0.);
  for l in &lights{
   let d=(px-l.x).hypot(py-l.y)/l.radius;
   if d>=1.{continue;}
   let mut fall=0.;
   for seg in STOPS.windows(2){let(x0,y0)=seg[0];let(x1,y1)=seg[1];if d>=x0&&d<=x1{fall=y0+(y1-y0)*(d-x0)/(x1-x0);break;}}
   let alpha=(fall*l.opacity).clamp(0.,1.);let c=if l.alternate{p.secondary}else{p.primary};
   r=c.0*alpha+r*(1.-alpha);g=c.1*alpha+g*(1.-alpha);b=c.2*alpha+b*(1.-alpha);a=alpha+a*(1.-alpha);
  }
  let i=(y*nx+x)*4;
  for(j,v)in [r,g,b,a].into_iter().enumerate(){out[i+j]=(v.clamp(0.,1.)*255.).round() as u8;}
 }}
 out
}
#[cfg(test)]
mod tests{
 #[test]fn procedural_field_is_visible_and_color_accurate(){
  let p=Palette{primary:Rgb(0.9,0.07,0.04),secondary:Rgb(0.6,0.04,0.02)};
  let v=raster(p,Placement::FullScreen,390.,844.,0.,1.8,true,40,86);
  assert!(v.chunks_exact(4).all(|c|c[3]>8&&c[0]>c[2]));
  assert!(v.chunks_exact(4).any(|c|c[0]>80));
 }
 use super::*;
 #[test]fn cover_colors_not_fixed(){
  for p in [[200,30,20,255],[20,30,200,255],[120,120,120,255]]{
   let c=extract(&p.repeat(16),4).unwrap();assert!((c.primary.0/c.primary.2-p[0] as f64/p[2] as f64).abs()<1e-8);
   assert!((c.secondary.0/c.secondary.2-c.primary.0/c.primary.2).abs()<1e-8);
  }
  assert!(extract(&[0;16],2).is_none());
 }
 #[test]fn swift_positions(){
  let top=lights(Placement::Top,390.,844.,0.,1.,true);let bottom=lights(Placement::Bottom,390.,844.,0.,1.,true);
  assert_eq!(top.len(),4);assert_eq!(top[0].y,0.);assert_eq!(bottom[0].y,844.);
  for (a,b) in top.iter().zip(bottom){assert!((a.y+b.y-844.).abs()<1e-8);}
  for (w,h) in [(390.,844.),(844.,390.),(700.,1000.)]{
   let p=lights(Placement::FullScreen,w,h,0.,1.,true);assert_eq!(p.len(),8);
   assert!(p.iter().all(|l|l.x>0.&&l.x<w&&l.y>0.&&l.y<h));
   for x in [0.1,0.5,0.9]{for y in [0.1,0.3,0.5,0.7,0.9]{
    assert!(p.iter().any(|l|((l.x-w*x).hypot(l.y-h*y))/l.radius<0.6),"unlit region {x},{y}");
   }}
  }
 }
}
