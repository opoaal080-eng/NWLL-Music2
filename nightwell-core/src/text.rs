
use std::collections::HashSet;
use std::ffi::{CStr,c_char};

fn similarity(a:&[u64],b:&[u64])->f64{
    if a.is_empty()||b.is_empty(){return 0.0;}
    let mut before:Vec<_>=(0..=b.len()).collect();
    let mut previous=before.clone();
    let mut row=vec![0;b.len()+1];
    for i in 1..=a.len(){
        row[0]=i;
        for j in 1..=b.len(){
            row[j]=(row[j-1]+1).min(previous[j]+1).min(previous[j-1]+usize::from(a[i-1]!=b[j-1]));
            if i>1&&j>1&&a[i-1]==b[j-2]&&a[i-2]==b[j-1]{row[j]=row[j].min(before[j-2]+1);}
        }
        std::mem::swap(&mut before,&mut previous);
        std::mem::swap(&mut previous,&mut row);
    }
    (1.0-previous[b.len()] as f64/a.len().max(b.len()) as f64).max(0.0)
}
fn grams(a:&[u64])->HashSet<&[u64]>{
    if a.is_empty(){HashSet::new()}else if a.len()<3{[a].into_iter().collect()}else{a.windows(3).collect()}
}
fn dice(a:&[u64],b:&[u64])->f64{
    let x=grams(a);let y=grams(b);
    if x.is_empty()||y.is_empty(){0.0}else{2.0*x.intersection(&y).count() as f64/(x.len()+y.len()) as f64}
}
#[no_mangle]pub unsafe extern "C" fn nw_text_compare(mode:u32,a:*const u64,na:usize,b:*const u64,nb:usize)->f64{
    if a.is_null()||b.is_null()||na==0||nb==0||na>180||nb>180{return 0.0;}
    let a=std::slice::from_raw_parts(a,na);let b=std::slice::from_raw_parts(b,nb);
    if mode==0{similarity(a,b)}else{dice(a,b)}
}
fn complete_words(query:&str,fields:&str)->bool{
    let q:Vec<_>=query.split(' ').filter(|s|!s.is_empty()).collect();
    let fields:HashSet<_>=fields.split(' ').filter(|s|!s.is_empty()).collect();
    let Some(last)=q.last()else{return false;};
    if fields.is_empty(){return false;}
    if q.iter().all(|word|fields.contains(word)){return true;}
    last.chars().count()>=2&&q[..q.len()-1].iter().all(|word|fields.contains(word))&&fields.iter().any(|word|word.starts_with(*last))
}
#[no_mangle]pub unsafe extern "C" fn nw_search_complete_words(query:*const c_char,fields:*const c_char)->bool{
    if query.is_null()||fields.is_null(){return false;}
    let(Ok(q),Ok(f))=(CStr::from_ptr(query).to_str(),CStr::from_ptr(fields).to_str())else{return false;};
    complete_words(q,f)
}
#[no_mangle]pub extern "C" fn nw_search_score(core:bool,layout:bool,artist:bool,all_words:bool,prefix:bool,contains:bool,translit:bool,version:bool,detail:bool)->i64{
    let penalty=(if version{2200}else{0})+(if detail{1200}else{0});
    if core{10000-penalty}else if layout{9200-penalty}else if artist{8500}
    else if all_words{7500-penalty}else if prefix{6800-penalty}else if contains{6000-penalty}
    else if translit{9400-penalty}else{(6200-penalty).max(1)}
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn distances_and_search(){
        assert_eq!(similarity(&[1,2,3],&[1,3,2]),1.0-1.0/3.0);
        assert_eq!(dice(&[1,2,3],&[1,2,3]),1.0);
        assert!(complete_words("location morg","location morgenshtern"));
        assert!(!complete_words("location morgenshtern","other morgenshtern"));
        assert_eq!(nw_search_score(true,false,false,true,false,false,false,true,true),6600);
    }
}
