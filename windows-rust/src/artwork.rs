use eframe::egui::{self,Color32,ColorImage,TextureHandle,TextureOptions};
use nightwell_ios::api::{ORIGIN,encode};
use reqwest::{blocking::Client,Url};
use std::{collections::{HashMap,HashSet,VecDeque},io::{Cursor,Read},time::{Duration,Instant}};
pub struct Decoded{pub image:ColorImage,pub palette:[Color32;2]}
struct Cover{texture:TextureHandle,palette:[Color32;2]}
#[derive(Default)]
pub struct Artwork{
    ready:HashMap<String,Cover>, order:VecDeque<String>, pending:HashSet<String>,
    decoded:VecDeque<(String,Decoded)>, failed:HashMap<String,Instant>,
}
impl Artwork{
    pub fn clear(&mut self){*self=Self::default();}
    pub fn request(&mut self,id:&str)->bool{
        if self.ready.contains_key(id)||self.pending.contains(id)||self.pending.len()>=32{return false}
        if self.failed.get(id).is_some_and(|t|t.elapsed()<Duration::from_secs(30)){return false}
        self.failed.remove(id);self.pending.insert(id.to_owned());true
    }
    pub fn receive(&mut self,id:String,r:Result<Decoded,String>){
        match r{Ok(d)=>self.decoded.push_back((id,d)),Err(_)=>{self.pending.remove(&id);self.failed.insert(id,Instant::now());}}
    }
    pub fn upload(&mut self,ctx:&egui::Context){
        for _ in 0..4{
            let Some((id,d))=self.decoded.pop_front()else{break};
            self.pending.remove(&id);
            let texture=ctx.load_texture(format!("cover-{id}"),d.image,TextureOptions::LINEAR);
            self.ready.insert(id.clone(),Cover{texture,palette:d.palette});self.order.push_back(id);
            while self.order.len()>160{if let Some(id)=self.order.pop_front(){self.ready.remove(&id);}}
        }
        if !self.decoded.is_empty(){ctx.request_repaint();}
        if self.failed.len()>1024{self.failed.retain(|_,t|t.elapsed()<Duration::from_secs(30));}
    }
    pub fn texture(&self,id:&str)->Option<&TextureHandle>{self.ready.get(id).map(|c|&c.texture)}
    pub fn palette(&self,id:&str)->Option<[Color32;2]>{self.ready.get(id).map(|c|c.palette)}
}
fn same_origin(url:&Url)->bool{
    url.scheme()=="https"&&url.host_str()==Some("music.nightwell.fun")&&url.port_or_known_default()==Some(443)&&url.username().is_empty()&&url.password().is_none()
}
fn public_cdn(url:&Url)->bool{
    url.scheme()=="https"&&url.port_or_known_default()==Some(443)&&url.username().is_empty()&&url.password().is_none()&&url.host_str().is_some_and(|h|h.ends_with(".sndcdn.com")||h.ends_with(".audius.co"))
}
pub fn fetch(client:Client,device:&str,id:&str,cover:Option<&str>)->Result<Decoded,String>{
    let base=Url::parse(ORIGIN).map_err(|e|e.to_string())?;
    let fallback=base.join(&format!("/api/covers/{}",encode(id))).map_err(|e|e.to_string())?;
    let primary=cover.and_then(|s|base.join(s).ok()).filter(|u|same_origin(u)||public_cdn(u)).unwrap_or_else(||fallback.clone());
    let public=Client::builder().redirect(reqwest::redirect::Policy::none()).timeout(Duration::from_secs(12)).build().map_err(|e|e.to_string())?;
    let load=|mut url:Url|->Result<Decoded,String>{
        for _ in 0..4{
            let mut request=if same_origin(&url){client.get(url.clone()).header("X-NW-Device-Token",device)}else if public_cdn(&url){public.get(url.clone())}else{return Err("Недопустимый адрес обложки".into())};
            request=request.timeout(Duration::from_secs(12));
            let response=request.send().map_err(|e|e.to_string())?;
            if response.status().is_redirection(){
                let location=response.headers().get("location").and_then(|v|v.to_str().ok()).ok_or("Нет адреса перенаправления")?;
                url=url.join(location).map_err(|e|e.to_string())?;continue
            }
            if !response.status().is_success(){return Err(format!("Обложка: HTTP {}",response.status()))}
            if !response.headers().get("content-type").and_then(|v|v.to_str().ok()).is_some_and(|v|v.starts_with("image/")){return Err("Ответ не является изображением".into())}
            const MAX:u64=5*1024*1024;
            if response.content_length().is_some_and(|n|n>MAX){return Err("Обложка слишком большая".into())}
            let mut bytes=Vec::new();response.take(MAX+1).read_to_end(&mut bytes).map_err(|e|e.to_string())?;
            if bytes.len() as u64>MAX{return Err("Обложка слишком большая".into())}
            let mut reader=image::ImageReader::new(Cursor::new(bytes)).with_guessed_format().map_err(|e|e.to_string())?;
            let mut limits=image::Limits::default();limits.max_image_width=Some(8192);limits.max_image_height=Some(8192);limits.max_alloc=Some(96*1024*1024);reader.limits(limits);
            let img=reader.decode().map_err(|e|e.to_string())?;
            let sample=img.thumbnail(32,32).to_rgba8();
            let palette=palette(sample.pixels().map(|p|p.0));
            let img=img.thumbnail(512,512).to_rgba8();
            return Ok(Decoded{image:ColorImage::from_rgba_unmultiplied([img.width() as usize,img.height() as usize],img.as_raw()),palette})
        }
        Err("Слишком много перенаправлений".into())
    };
    load(primary.clone()).or_else(|e|if primary!=fallback{load(fallback)}else{Err(e)})
}
pub fn palette(pixels:impl Iterator<Item=[u8;4]>)->[Color32;2]{
    let mut weight=[0.;12];let mut sum=[[0.;3];12];
    for [r,g,b,a] in pixels{
        if a<128{continue}
        let (r,g,b)=(r as f32/255.,g as f32/255.,b as f32/255.);
        let hi=r.max(g).max(b);let lo=r.min(g).min(b);let c=hi-lo;
        if c<0.10||hi<0.10{continue}
        let hue=if hi==r{(g-b)/c}else if hi==g{2.+(b-r)/c}else{4.+(r-g)/c};
        let k=((hue+6.).rem_euclid(6.)*2.) as usize%12;let w=c*c*(0.4+hi);
        weight[k]+=w;for (i,v) in [r,g,b].into_iter().enumerate(){sum[k][i]+=w*v;}
    }
    let first=(0usize..12).max_by(|&a,&b|weight[a].total_cmp(&weight[b])).unwrap();
    let second=(0usize..12).filter(|&i|{let d=i.abs_diff(first);d.min(12-d)>=2}).max_by(|&a,&b|weight[a].total_cmp(&weight[b])).unwrap();
    let pick=|i:usize|Color32::from_rgb((sum[i][0]/weight[i]*255.) as u8,(sum[i][1]/weight[i]*255.) as u8,(sum[i][2]/weight[i]*255.) as u8);
    if weight[first]<0.25{return [Color32::from_rgb(90,120,165),Color32::from_rgb(75,85,130)]}
    [pick(first),if weight[second]>=0.25{pick(second)}else{pick(first)}]
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn credentials_never_follow_external(){assert!(same_origin(&Url::parse("https://music.nightwell.fun/api/covers/x").unwrap()));assert!(!same_origin(&Url::parse("https://music.nightwell.fun.evil.test/x").unwrap()));assert!(!public_cdn(&Url::parse("https://evil.test/x").unwrap()));}
    #[test]fn dominant_cover_hue(){let a=palette(std::iter::repeat_n([220,30,40,255],100));assert!(a[0].r()>a[0].g());}
}
