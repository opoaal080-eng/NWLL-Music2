
use std::collections::{HashSet,HashMap};
#[repr(C)]
#[derive(Clone,Copy,Debug,Default)]
pub struct NWRhythmRow {
    pub id:u64,pub recording:u64,pub artist:u64,pub provider:u64,
    pub offset:usize,pub excluded:bool,pub same_artist:bool,pub same_album:bool,
    pub overlap:usize,pub taste:f64,
}
fn rank(rows:&[NWRhythmRow],limit:usize)->Vec<usize>{
    let mut rows=rows.to_vec();rows.sort_by_key(|r|(r.provider,r.offset));
    let(mut ids,mut recordings)=(HashSet::new(),HashSet::new());
    let mut ranked:Vec<_>=rows.into_iter().filter_map(|r|{
        if r.excluded{return None;}
        let score=(if r.same_artist{7.0}else{0.0})+(if r.same_album{4.5}else{0.0})+
            (r.overlap as f64*0.65).min(3.0)+(r.taste*0.35).clamp(-1.2,1.0);
        (score>=0.7&&ids.insert(r.id)&&recordings.insert(r.recording)).then_some((r,score))
    }).collect();
    ranked.sort_by(|(a,x),(b,y)|a.provider.cmp(&b.provider).then_with(||y.total_cmp(x)).then_with(||a.offset.cmp(&b.offset)));
    let mut counts=HashMap::<u64,usize>::new();let mut picked=HashSet::new();let mut out=Vec::new();
    for (r,_) in &ranked{
        if out.len()>=limit{break;}
        if r.artist!=0&&counts.get(&r.artist).copied().unwrap_or(0)>=5{continue;}
        if picked.insert(r.id){out.push(*r);*counts.entry(r.artist).or_default()+=1;}
    }
    if out.len()<8.min(limit){for (r,_) in &ranked{if out.len()>=limit{break;}if picked.insert(r.id){out.push(*r);}}}
    out.sort_by_key(|r|r.provider);out.iter().map(|r|r.offset).collect()
}
#[no_mangle]pub unsafe extern "C" fn nw_rhythm_rank(rows:*const NWRhythmRow,count:usize,limit:usize,out:*mut usize,capacity:usize)->usize{
    if count==0||count>1_000_000||rows.is_null()||out.is_null()||capacity<limit.min(count){return 0;}
    let result=rank(std::slice::from_raw_parts(rows,count),limit);
    std::ptr::copy_nonoverlapping(result.as_ptr(),out,result.len());result.len()
}
#[no_mangle]pub extern "C" fn nw_skip_next(count:i64,previous:f64,now:f64,exists:bool)->i64{
    if exists&&now>=previous&&now-previous<604800.0{count.saturating_add(1).min(20)}else{1}
}
#[no_mangle]pub extern "C" fn nw_skip_blocked(count:i64,previous:f64,now:f64)->bool{
    count>=2&&now>=previous&&now-previous<172800.0
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn source_priority_and_filters(){
        let rows=[NWRhythmRow{id:1,recording:1,offset:0,provider:1,same_artist:true,..Default::default()},NWRhythmRow{id:2,recording:2,offset:1,same_album:true,..Default::default()},NWRhythmRow{id:3,recording:3,offset:2,excluded:true,same_artist:true,..Default::default()}];
        assert_eq!(rank(&rows,3),vec![1,0]);
        assert!(nw_skip_blocked(nw_skip_next(1,100.0,200.0,true),200.0,201.0));
        assert!(!nw_skip_blocked(2,200.0,172999.0+1.0));
    }
}
