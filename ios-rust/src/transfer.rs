//! Device-local transfer: conservative metadata guards plus the trained v2 MLP.
pub mod model;
pub mod remote;
pub mod persistence;
use crate::{library::Track,search::key,offline::local};
use serde::Deserialize;
use serde_json::{Value,json};
use std::collections::{HashMap,HashSet};
use std::sync::{mpsc::Receiver,Arc,atomic::{AtomicBool,Ordering}};

#[derive(Clone,Copy,Debug,Default,PartialEq,Eq,serde::Serialize,serde::Deserialize)]
pub enum Mode{Safe,#[default] Balanced,Wide}
impl Mode{pub fn label(self)->&'static str{match self{Self::Safe=>"Точный",Self::Balanced=>"Сбалансированный",Self::Wide=>"Расширенный"}}}
#[derive(Clone,Debug)]
pub struct Match{pub source:Track,pub found:Option<Track>,pub method:&'static str,pub ambiguous:bool}
#[derive(Default)]
pub struct Session{
 pub filename:String,pub name:String,pub input:String,pub mode:Mode,pub neural:bool,pub initialized:bool,pub busy:bool,pub serial:u64,pub request_id:String,
 pub results:Vec<Match>,pub progress:usize,pub total:usize,pub worker:Option<Receiver<Update>>,pub cancel:Option<Arc<AtomicBool>>,
 pub message:String,pub commit:Option<Value>,pub saved:Option<String>,
 pub history:Vec<persistence::History>,pub persisted:Vec<u8>,pub remote:Option<remote::Batch>,pub attempted:HashSet<usize>,pub manual:Option<usize>,pub options:Vec<Track>,
}
pub enum Update{Progress(usize,usize),Done(Vec<Match>),Error(String),Remote(usize,Match,bool),FullRequired}
#[derive(Deserialize)]
pub struct Catalog{pub schema:u8,pub revision:String,pub full:bool,pub tracks:Vec<Track>,#[serde(default)]pub removed:Vec<String>}
#[derive(Deserialize)]
pub struct Commit{pub id:String,pub saved:usize,pub track_ids:Vec<String>,pub rejected:Vec<String>}
fn strip(s:&str)->String{
 let mut v=s.trim().to_owned();
 loop{let Some((a,b))=v.rsplit_once('.')else{break;};if !matches!(b.trim().to_lowercase().as_str(),"mp3"|"m4a"|"flac"|"wav"|"ogg"|"opus"|"aac"|"aiff"|"alac"|"wma"|"mp4"){break;}v=a.trim().into();}
 v
}
fn code(v:Option<&str>)->Option<String>{
 let c:String=v?.chars().filter(|c|!c.is_whitespace()&&*c!='-').collect::<String>().to_ascii_uppercase();let b=c.as_bytes();
 (b.len()==12&&b[..2].iter().all(u8::is_ascii_alphabetic)&&b[2..5].iter().all(u8::is_ascii_alphanumeric)&&b[5..].iter().all(u8::is_ascii_digit)).then_some(c)
}
fn isrc(t:&Track)->Option<String>{code(t.metadata.get("isrc").and_then(Value::as_str))}
fn text(v:&Value)->String{v.as_str().or_else(||v["name"].as_str()).unwrap_or("").trim().into()}
fn row(title:String,artist:String,duration:Option<f64>,isrc:Option<String>)->Result<Track,String>{
 let title=strip(&title);let artist=artist.trim().to_owned();
 if title.is_empty()||artist.is_empty()||title.chars().count()>300||artist.chars().count()>300{return Err("Проверь название и исполнителя".into());}
 let mut t=Track{title,artist,duration:duration.filter(|v|v.is_finite()&&*v>0.&&*v<86400.),..Default::default()};
 if let Some(c)=isrc{t.metadata.insert("isrc".into(),json!(c));}Ok(t)
}
fn csv(s:&str,delim:char)->Vec<Vec<String>>{
 let mut rows=Vec::new();let mut row=Vec::new();let mut field=String::new();let mut chars=s.chars().peekable();let mut quoted=false;
 while let Some(c)=chars.next(){match c{
 '"' if quoted&&chars.peek()==Some(&'"')=>{chars.next();field.push('"');},
 '"'=>quoted=!quoted,
 c if c==delim&&!quoted=>row.push(std::mem::take(&mut field)),
 '\n' if !quoted=>{row.push(std::mem::take(&mut field));rows.push(std::mem::take(&mut row));},
 '\r' if !quoted=>{},
 c=>field.push(c),
 }}
 if !field.is_empty()||!row.is_empty(){row.push(field);rows.push(row);}rows
}
pub fn prepare(raw:&str)->Result<Vec<Track>,String>{
 let raw=raw.trim_matches(|c:char|c.is_whitespace()||c=='\u{feff}');
 if raw.len()>1024*1024{return Err("Максимальный размер 1 МБ".into());}
 let mut rows=Vec::new();
 if raw.starts_with(['[','{']){
  let v:Value=serde_json::from_str(raw).map_err(|_|"Неверный JSON".to_owned())?;
  let items=v.as_array().or_else(||v["tracks"].as_array()).or_else(||v["items"].as_array()).or_else(||v["audios"].as_array()).or_else(||v["playlist"]["tracks"].as_array()).or_else(||v["response"]["items"].as_array()).ok_or("В JSON нужен массив треков")?;
  for item in items{
   let t=["track","audio","song"].iter().find_map(|k|item.get(*k).filter(|v|v.is_object())).unwrap_or(item);
   let a=["artist","artists","performer","artist_name","artistName"].iter().find_map(|k|t.get(*k)).unwrap_or(&Value::Null);
   let artist=if let Some(a)=a.as_array(){a.iter().map(text).filter(|s|!s.is_empty()).collect::<Vec<_>>().join(", ")}else{text(a)};
   let mut title=text(t.get("title").or_else(||t.get("name")).unwrap_or(&Value::Null));
   if let Some(version)=t["version"].as_str(){if !key(version).is_empty()&&!key(&title).contains(&key(version)){title.push_str(&format!(" ({version})"));}}
   rows.push(row(title,artist,t["duration"].as_f64().or_else(||t["duration_ms"].as_f64().or_else(||t["durationMs"].as_f64()).map(|x|x/1000.)),code(t["isrc"].as_str().or_else(||t["external_ids"]["isrc"].as_str()).or_else(||t["externalIds"]["isrc"].as_str())))?);
   if rows.len()>1000{return Err("Не более 1000 треков".into());}
  }
 }else{
  let mut table=false;
  for sep in ['\t',';',',']{
   let data=csv(raw,sep);let Some(head)=data.first()else{continue;};
   let keys:Vec<_>=head.iter().map(|s|key(s).replace(' ',"")).collect();
   let Some(ti)=keys.iter().position(|k|matches!(k.as_str(),"title"|"track"|"trackname"|"song"|"songname"|"nazvanie"|"nazvanietreka"|"trek"))else{continue;};
   let Some(ai)=keys.iter().position(|k|matches!(k.as_str(),"artist"|"artists"|"artistname"|"artistnames"|"ispolnitel"|"ispolniteli"))else{continue;};
   let di=keys.iter().position(|k|matches!(k.as_str(),"duration"|"durationms"|"dlitelnost"));let ci=keys.iter().position(|k|k=="isrc");
   for r in data.iter().skip(1).filter(|r|r.iter().any(|s|!s.trim().is_empty())){
    let duration=di.and_then(|i|r.get(i).and_then(|v|v.trim().parse::<f64>().ok()).map(|v|if keys[i]=="durationms"{v/1000.}else{v}));
    rows.push(row(r.get(ti).ok_or("Неполная строка CSV")?.clone(),r.get(ai).ok_or("Неполная строка CSV")?.clone(),duration,code(ci.and_then(|i|r.get(i)).map(String::as_str)))?);
    if rows.len()>1000{return Err("Не более 1000 треков".into());}
   }table=true;break;
  }
  if !table{for line in raw.lines().filter(|s|!s.trim().is_empty()){
    let (a,t)=[" — "," – "," - ","\t"].iter().find_map(|s|line.split_once(*s)).ok_or("Формат: Исполнитель — Название")?;
    rows.push(row(t.into(),a.into(),None,None)?);if rows.len()>1000{return Err("Не более 1000 треков".into());}
  }}
 }
 let mut seen=HashSet::new();rows.retain(|t|seen.insert(isrc(t).map(|s|format!("isrc:{s}")).unwrap_or_else(||format!("{}|{}",key(&t.artist),key(&t.title)))));
 if rows.is_empty(){return Err("В списке нет треков".into());}Ok(rows)
}
fn compact(s:&str)->String{s.replace(' ',"")}
fn similarity(a:&str,b:&str)->f64{
 if a==b{return if a.is_empty(){0.}else{1.};}
 let a:Vec<_>=a.chars().take(180).collect();let b:Vec<_>=b.chars().take(180).collect();
 if a.is_empty()||b.is_empty(){return 0.;}
 let mut prev:Vec<usize>=(0..=b.len()).collect();let mut before=prev.clone();let mut next=vec![0;b.len()+1];
 for i in 1..=a.len(){next[0]=i;for j in 1..=b.len(){next[j]=(next[j-1]+1).min(prev[j]+1).min(prev[j-1]+usize::from(a[i-1]!=b[j-1]));if i>1&&j>1&&a[i-1]==b[j-2]&&a[i-2]==b[j-1]{next[j]=next[j].min(before[j-2]+1);}}std::mem::swap(&mut before,&mut prev);std::mem::swap(&mut prev,&mut next);}
 1.-prev[b.len()] as f64/a.len().max(b.len()) as f64
}
fn token(a:&str,b:&str)->f64{
 let x:Vec<_>=a.split_whitespace().collect();let y:Vec<_>=b.split_whitespace().collect();
 if x.is_empty()||y.is_empty(){return 0.;}
 let recall=|a:&[&str],b:&[&str]|a.iter().map(|w|b.iter().map(|v|similarity(w,v)).fold(0.,f64::max)).sum::<f64>()/a.len() as f64;
 recall(&x,&y).min(recall(&y,&x))
}
fn grams(s:&str)->HashSet<String>{let c:Vec<_>=compact(s).chars().take(96).collect();if c.len()<3{return if c.is_empty(){HashSet::new()}else{HashSet::from([c.iter().collect()])};}c.windows(3).map(|w|w.iter().collect()).collect()}
fn dice(a:&str,b:&str)->f64{let x=grams(a);let y=grams(b);if x.is_empty()||y.is_empty(){0.}else{2.*x.intersection(&y).count() as f64/(x.len()+y.len()) as f64}}
fn phonetic(s:&str)->String{let mut v=s.to_owned();for(a,b)in[("shch","sch"),("kh","h"),("yo","e"),("ye","e"),("iy","i"),("ii","i")]{v=v.replace(a,b);}v}
fn credits(s:&str)->Vec<String>{
 let mut v=key(s);
 for sep in [" featuring "," feat "," ft "," with "," x "," i "," pri uchastii "," pri uch "]{v=v.replace(sep,"|");}
 // Preserve the unsplit artist as full credit; comma/ampersand split is independent.
 let mut out:Vec<_>=s.split([',','&',';','/','+']).map(key).filter(|s|!s.is_empty()).collect();
 if out.len()<=1{out=v.split('|').filter(|v|!v.trim().is_empty()).map(|v|v.trim().to_owned()).collect();}
 out
}
fn version(s:&str)->bool{let k=key(s);k.split_whitespace().any(|w|matches!(w,"remix"|"remiks"|"live"|"concert"|"acoustic"|"instrumental"|"karaoke"|"cover"|"kaver"|"sped"|"speed"|"nightcore"|"slowed"|"reverb"|"remaster"|"remastered"|"extended"|"demo"|"radio"|"clean")||w.starts_with("akust")||w.starts_with("kontsert")||w.starts_with("zamedlen")||w.starts_with("remaster"))}
#[derive(Clone)]
struct Variant{title:String,artist:String,credits:Vec<String>,version:String,embedded:bool}
fn variant(title:&str,artist:&str,embedded:bool)->Option<Variant>{
 let raw=strip(title);let mut base=String::new();let mut rest=raw.as_str();let mut tags=Vec::new();
 while let Some((head,tail))=rest.split_once(['(','[','【']){
  let Some((note,next))=tail.split_once([')',']','】'])else{break;};base.push_str(head);
  let k=key(note);
  if version(note){tags.push(k);}else if !["official","audio","video","lyrics","lyric","visualizer","hq","hd","4k","feat","ft","featuring"].iter().any(|w|k.split_whitespace().any(|x|x==*w)){base.push(' ');base.push_str(note);}
  base.push(' ');rest=next;
 }base.push_str(rest);
 let mut title=key(&base);
 for suffix in [" official music video"," official audio"," official video"," lyrics video"," visualizer"," official"," hd"," hq"," 4k"]{if let Some(s)=title.strip_suffix(suffix){title=s.into();break;}}
 for suffix in [" remix"," remiks"," live"," acoustic"," instrumental"," karaoke"," cover"," sped up"," slowed"," reverb"," remaster"," extended"," demo"]{if let Some(s)=title.strip_suffix(suffix){if !s.is_empty(){tags.push(suffix.trim().into());title=s.into();break;}}}
 let full=key(artist);if title.is_empty()||full.is_empty(){return None;}tags.sort();Some(Variant{title,artist:full,credits:credits(artist),version:tags.join("|"),embedded})
}
struct Meta{track:Track,variants:Vec<Variant>,isrc:Option<String>}
impl Meta{fn new(t:Track)->Self{
 let mut title=strip(&t.title);
 if let Some(v)=t.metadata.get("version").and_then(Value::as_str){if !key(v).is_empty()&&!key(&title).contains(&key(v)){title.push_str(&format!(" ({v})"));}}
 let mut variants=Vec::new();let mut add=|a:&str,b:&str,e:bool|{if let Some(v)=variant(a,b,e){variants.push(v);}};
 add(&title,&t.artist,false);
 for f in ["performer","artist_credit","metadata_artist"]{if let Some(a)=t.metadata.get(f).and_then(Value::as_str){add(&title,a,false);}}
 for (i,c) in title.char_indices().filter(|(_,c)|matches!(c,'-'|'–'|'—'|'‐'|'‑'|'−'|'|'|':')).take(6){let a=title[..i].trim();let b=title[i+c.len_utf8()..].trim();add(a,b,true);add(b,a,true);}
 // Embedded artist hypotheses require exact evidence, never fuzzy matching.
 for (i,c) in title.char_indices().filter(|(_,c)|matches!(c,'('|'['|'【')).take(8){
  let start=i+c.len_utf8();if let Some(end)=title[start..].find([')',']','】']){let end=start+end;let artist=title[start..end].trim();
   if !artist.is_empty()&&!version(artist)&&!key(artist).split_whitespace().any(|w|matches!(w,"feat"|"ft"|"official"|"audio"|"video"|"lyrics"|"prod"|"version"))&&!artist.chars().all(|c|c.is_ascii_digit()){
    let song=format!("{} {}",&title[..i],&title[end+title[end..].chars().next().unwrap().len_utf8()..]);add(&song,artist,true);
   }
  }
 }
 let isrc=isrc(&t);Self{track:t,variants,isrc}
}}
fn pair(a:&Meta,b:&Meta)->Option<([f64;16],f64)>{
 if a.isrc.is_some()&&b.isrc.is_some()&&a.isrc!=b.isrc{return None;}
 let duration=a.track.duration.zip(b.track.duration).filter(|(a,b)|a.is_finite()&&b.is_finite()&&*a>0.&&*b>0.);
 if duration.is_some_and(|(a,b)|(a-b).abs()>15f64.max(a*0.12)){return None;}
 let ds=duration.map_or(0.5,|(a,b)|(1.-(a-b).abs()/12f64.max(a*0.08)).max(0.));
 let mut best:Option<([f64;16],f64)>=None;
 for x in &a.variants{for y in &b.variants{
  if x.version!=y.version{continue;}
  let exact=compact(&x.title)==compact(&y.title);let mut ae=x.artist==y.artist;
  if (x.embedded||y.embedded)&&(!exact||!ae){continue;}
  let co=similarity(&compact(&x.title),&compact(&y.title));let tok=token(&x.title,&y.title);
  let title=similarity(&x.title,&y.title).max(co).max(tok*0.99);
  let at=token(&x.artist,&y.artist);let af=similarity(&x.artist,&y.artist).max(at);let mut artist=af;let mut primary=0.;
  for(i,u)in x.credits.iter().enumerate(){for(j,v)in y.credits.iter().enumerate(){let n=similarity(u,v).max(similarity(&phonetic(u),&phonetic(v))*0.99);if i==0||j==0{artist=artist.max(n);ae|=u==v;}if i==0&&j==0{primary=n;}}}
  let f=[title,co,tok,dice(&x.title,&y.title),artist,af,at,ds,if duration.is_some(){1.}else{0.},if exact{1.}else{0.},if ae{1.}else{0.},primary,1.,if y.embedded{1.}else{0.},if a.isrc.is_some()&&a.isrc==b.isrc{1.}else{0.},(compact(&x.title).chars().count() as f64/16.).min(1.)];
  let h=0.64*title+0.30*artist+0.06*if duration.is_some(){ds}else{0.8};
  if best.as_ref().is_none_or(|(_,s)|h>*s){best=Some((f,h));}
 }}best
}
pub struct Index{rows:Vec<Meta>,title:HashMap<String,Vec<usize>>,artist:HashMap<String,Vec<usize>>,grams:HashMap<String,Vec<usize>>,codes:HashMap<String,Vec<usize>>}
impl Index{
 pub fn new(rows:Vec<Track>,cancel:&AtomicBool)->Self{
  let mut out=Self{rows:Vec::new(),title:HashMap::new(),artist:HashMap::new(),grams:HashMap::new(),codes:HashMap::new()};
  for t in rows{if cancel.load(Ordering::Relaxed){break;}if t.id.is_empty()||local(&t.id){continue;}
   let m=Meta::new(t);let i=out.rows.len();let mut ts=HashSet::new();let mut ar=HashSet::new();let mut gs=HashSet::new();
   for v in &m.variants{ts.insert(v.title.clone());ts.insert(compact(&v.title));ar.extend(v.credits.iter().cloned());gs.extend(grams(&v.title).into_iter().map(|s|format!("t:{s}")));gs.extend(grams(&v.artist).into_iter().map(|s|format!("a:{s}")));}
   for t in ts{out.title.entry(t).or_default().push(i);}for a in ar{out.artist.entry(a).or_default().push(i);}for g in gs{out.grams.entry(g).or_default().push(i);}if let Some(c)=&m.isrc{out.codes.entry(c.clone()).or_default().push(i);}out.rows.push(m);
  }out
 }
 pub fn find(&self,t:Track,mode:Mode,neural:bool,cancel:&AtomicBool)->Match{
  let q=Meta::new(t.clone());let mut result=Match{source:t,found:None,method:"",ambiguous:false};
  let mut exact=HashSet::new();let mut votes:HashMap<usize,f64>=HashMap::new();
  if let Some(c)=&q.isrc{if let Some(ids)=self.codes.get(c){exact.extend(ids.iter().copied());}}
  for v in &q.variants{
   for k in [&v.title,&compact(&v.title)]{if let Some(ids)=self.title.get(k){exact.extend(ids.iter().copied());}}
   for a in &v.credits{if let Some(ids)=self.artist.get(a){for &i in ids{*votes.entry(i).or_default()+=3.;}}}
   for (kind,s,weight) in [("t",&v.title,3.),("a",&v.artist,1.)]{for g in grams(s){if let Some(ids)=self.grams.get(&format!("{kind}:{g}")){let w=weight/(ids.len() as f64+2.).log2();for &i in ids{*votes.entry(i).or_default()+=w;}}}}
  }
  let mut ranked=Vec::new();
  for &i in &exact{if cancel.load(Ordering::Relaxed){return result;}if let Some((f,_))=pair(&q,&self.rows[i]){if f[14]==1.||f[9]==1.&&f[10]==1.{ranked.push((if f[14]==1.{2.}else{1.},i,if f[14]==1.{"isrc"}else{"exact"}));}}}
  if ranked.is_empty(){
   for i in exact{*votes.entry(i).or_default()+=20.;}if self.rows.len()<=500{for i in 0..self.rows.len(){*votes.entry(i).or_default()+=1.;}}
   let mut pool:Vec<_>=votes.into_iter().collect();pool.sort_by(|(i,a),(j,b)|b.total_cmp(a).then(self.rows[*i].track.id.cmp(&self.rows[*j].track.id)));
   let (tl,al,hl,nt,na,np)=match mode{Mode::Safe=>(0.96,0.94,0.96,0.94,0.93,0.985),Mode::Balanced=>(0.90,0.87,0.91,0.79,0.82,0.96),Mode::Wide=>(0.85,0.81,0.87,0.70,0.72,0.92)};
   for(i,_)in pool.into_iter().take(900){if cancel.load(Ordering::Relaxed){return result;}if let Some((f,h))=pair(&q,&self.rows[i]){
    let mut accepted=f[0]>=tl&&f[4]>=al&&h>=hl;let mut score=h;let mut method="metadata";
    if neural{let p=model::predict(&f);if p>=np&&f[0]>=nt&&f[4]>=na&&(f[0]>=0.86||f[8]==1.&&f[7]>=0.65&&f[4]>=0.93)&&(f[15]>=0.32||f[9]==1.){accepted=true;score=h.max(0.55*h+0.45*p);method="neural";}}
    if accepted{ranked.push((score,i,method));}
   }}
  }
  let delta=|i:usize|q.track.duration.zip(self.rows[i].track.duration).map_or(f64::INFINITY,|(a,b)|(a-b).abs());
  ranked.sort_by(|(a,i,_),(b,j,_)|b.total_cmp(a).then(delta(*i).total_cmp(&delta(*j))).then(self.rows[*i].track.id.cmp(&self.rows[*j].track.id)));
  if let Some(&(score,i,method))=ranked.first(){
   let a=&self.rows[i];
   let ambiguous=method!="isrc"&&ranked.iter().skip(1).any(|&(s,j,_)|{
    if score-s>=if mode==Mode::Safe{0.045}else{0.025}{return false;}
    let b=&self.rows[j];
    let same=if a.isrc.is_some()&&b.isrc.is_some(){a.isrc==b.isrc}else{pair(a,b).is_some_and(|(f,_)|f[9]==1.&&f[10]==1.)&&a.track.duration.zip(b.track.duration).is_none_or(|(a,b)|(a-b).abs()<=3f64.max(a.min(b)*0.02))};
    !same&&!q.track.duration.is_some_and(|d|delta(i)<=3f64.max(d*0.02)&&delta(j).is_finite()&&delta(j)-delta(i)>3f64.max(d*0.02))
   });
   result.ambiguous=ambiguous;if !ambiguous{result.found=Some(a.track.clone());result.method=method;}
  }result
 }
}
#[cfg(test)]
mod tests{
 use super::*;
 #[test]fn imports(){let rows=prepare("MORGENSHTERN — Location.mp3\nЕгор Крид — Coco L'Eau").unwrap();assert_eq!(rows.len(),2);assert_eq!(rows[0].title,"Location");assert_eq!(prepare("title;artist\nFBM;Artist").unwrap()[0].title,"FBM");assert_eq!(prepare(r#"[{"name":"Song","artists":[{"name":"Artist"}]}]"#).unwrap()[0].artist,"Artist");}
 #[test]fn matching(){let cancel=AtomicBool::new(false);let t=|id:&str,title:&str,artist:&str|Track{id:id.into(),title:title.into(),artist:artist.into(),..Default::default()};let i=Index::new(vec![t("1","Location (MORGENSHTERN).mp3","Uploader"),t("2","Location (remix)","MORGENSHTERN"),t("3","Location","Other")],&cancel);let m=i.find(t("","Location","MORGENSHTERN"),Mode::Balanced,true,&cancel);assert_eq!(m.found.unwrap().id,"1");}
}
