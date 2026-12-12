//! Bounded provider search. Only complete searches can accept fuzzy matches.
use super::{Mode,Track,strip,key};
use std::collections::{VecDeque,HashMap,HashSet};
use std::time::{Instant,Duration};
pub fn queries(t:&Track,mode:Mode)->Vec<String>{
 let title=strip(&t.title);
 let primary=t.artist.split([',','&',';','/','+']).next().unwrap_or(&t.artist).trim();
 let clean=title.split_whitespace().collect::<Vec<_>>().join(" ");
 let mut q=vec![format!("{} {}",t.artist,title),format!("{primary} {clean}")];
 if clean.chars().count()>=4{q.push(clean.clone());}
 q.push(key(&format!("{primary} {clean}")));
 if primary.chars().count()>=4{q.push(primary.into());}
 if clean.chars().count()>=4{q.push(key(&clean));}
 let mut seen=HashSet::new();
 q.retain(|v|!v.trim().is_empty()&&seen.insert(v.trim().to_lowercase()));
 q.truncate(match mode{Mode::Safe=>3,Mode::Balanced=>5,Mode::Wide=>7});q
}
pub struct Batch{
 pub remaining:VecDeque<usize>,pub total:usize,pub done:usize,pub current:Option<Search>,pub manual:bool,
}
impl Batch{pub fn new(rows:Vec<usize>,manual:bool)->Self{Self{total:rows.len(),remaining:rows.into(),done:0,current:None,manual}}}
pub struct Search{
 pub row:usize,pub queries:Vec<String>,pub provider:usize,pub query:usize,pub attempts:u8,pub calls:u8,
 pub rows:HashMap<String,Track>,pub complete:bool,pub waiting:bool,pub due:Instant,pub started:Instant,
}
impl Search{
 pub fn new(row:usize,track:&Track,mode:Mode)->Self{Self{row,queries:queries(track,mode),provider:0,query:0,attempts:0,calls:0,rows:HashMap::new(),complete:true,waiting:false,due:Instant::now(),started:Instant::now()}}
 pub fn exhausted(&self)->bool{self.provider>=2||self.queries.is_empty()||self.calls>=24||self.started.elapsed()>=Duration::from_secs(75)}
 pub fn advance(&mut self,complete:bool){self.complete&=complete;self.attempts=0;self.query+=1;if self.query>=self.queries.len(){self.query=0;self.provider+=1;}self.due=Instant::now();}
 pub fn receive(&mut self,rows:Vec<Track>,pending:bool,ok:bool,delay:f64){
  self.waiting=false;
  for t in rows.into_iter().take(1000){if !t.id.is_empty()&&!crate::offline::local(&t.id)&&(self.rows.len()<2000||self.rows.contains_key(&t.id)){self.rows.insert(t.id.clone(),t);}}
  if pending&&self.attempts<4{let wait=if delay.is_finite(){delay.clamp(1.,4.)}else{1.5};self.due=Instant::now()+Duration::from_secs_f64(wait);}
  else if !ok&&self.attempts<2{self.due=Instant::now()+Duration::from_millis(1500);}
  else{self.advance(ok&&!pending);}
 }
}
#[cfg(test)]
mod tests{
 use super::*;
 #[test]fn pending_does_not_finish_query(){let t=Track{title:"Локация.mp3".into(),artist:"MORGENSHTERN".into(),..Default::default()};let mut s=Search::new(0,&t,Mode::Balanced);s.attempts=1;s.receive(vec![],true,true,1.);assert_eq!(s.query,0);assert!(s.complete);s.attempts=4;s.receive(vec![],true,true,1.);assert_eq!(s.query,1);assert!(!s.complete);}
 #[test]fn literal_queries_keep_original_script(){let t=Track{title:"Песня.mp3".into(),artist:"Кино".into(),..Default::default()};let q=queries(&t,Mode::Wide);assert!(q.contains(&"Кино Песня".into()));assert!(q.contains(&"kino pesnya".into()));}
}
