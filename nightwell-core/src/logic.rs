
use std::collections::{HashSet, HashMap};

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct NWQueueRow {
    pub id: u64,
    pub manual: u64,
    pub offset: usize,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct NWRecommendationRow {
    pub id: u64,
    pub recording: u64,
    pub performer: u64,
    pub provider: u64,
    pub rank: usize,
    pub excluded: u64,
    pub recent: u64,
    pub taste: f64,
}
fn queue_edit(rows: &[NWQueueRow], current: usize, requested: u64, next: bool, limit: usize) -> Option<(Vec<NWQueueRow>,usize)> {
    if current >= rows.len() || requested == 0 || rows[current].id == requested { return None; }
    if rows.len() >= limit && !rows.iter().any(|r| r.id == requested) { return None; }
    let index = current - rows[..current].iter().filter(|r| r.id == requested).count();
    let remaining: Vec<_> = rows.iter().copied().filter(|r| r.id != requested).collect();
    let mut result = remaining[..=index].to_vec();
    let future = &remaining[index+1..];
    let mut manual: Vec<_> = future.iter().copied().filter(|r| r.manual != 0).collect();
    let row = NWQueueRow { id: requested, manual: 1, offset: rows.len() };
    if next { manual.insert(0,row); } else { manual.push(row); }
    result.extend(manual);
    result.extend(future.iter().copied().filter(|r| r.manual == 0));
    Some((result,index))
}
/// Borrowed arrays, with output capacity at least count+1. Returns zero on rejection.
#[no_mangle]
pub unsafe extern "C" fn nw_queue_insert(rows: *const NWQueueRow, count: usize, current: usize, requested: u64, next: bool, limit: usize, output: *mut NWQueueRow, capacity: usize, new_index: *mut usize) -> usize {
    if rows.is_null() || output.is_null() || new_index.is_null() || count == 0 || count > 100_000 || capacity < count.saturating_add(1) { return 0; }
    let Some((result,index)) = queue_edit(std::slice::from_raw_parts(rows,count),current,requested,next,limit) else {return 0;};
    std::ptr::copy_nonoverlapping(result.as_ptr(),output,result.len());
    *new_index = index;
    result.len()
}
#[no_mangle]
pub unsafe extern "C" fn nw_queue_next_manual(rows: *const NWQueueRow, count: usize, current: usize) -> usize {
    if rows.is_null() || count > 100_000 || current >= count {return usize::MAX;}
    std::slice::from_raw_parts(rows,count).iter().enumerate().skip(current+1).find(|(_,r)|r.manual != 0).map(|(i,_)|i).unwrap_or(usize::MAX)
}
#[no_mangle]
pub unsafe extern "C" fn nw_queue_remove(rows: *const NWQueueRow, count: usize, current: usize, removed: *const u64, removed_count: usize, output: *mut NWQueueRow, capacity: usize) -> usize {
    if rows.is_null() || removed.is_null() || output.is_null() || count > 100_000 || removed_count > 100_000 || removed_count == 0 || current >= count || capacity < count {return 0;}
    let rows = std::slice::from_raw_parts(rows,count);
    let ids: HashSet<_> = std::slice::from_raw_parts(removed,removed_count).iter().copied().collect();
    let kept: Vec<_> = rows.iter().copied().enumerate().filter(|(i,r)|*i<=current || !ids.contains(&r.id)).map(|(_,r)|r).collect();
    if kept.len()==count {return 0;}
    std::ptr::copy_nonoverlapping(kept.as_ptr(),output,kept.len());
    kept.len()
}
fn collection(op: u32,a:&[u64],b:&[u64],c:&[u64],x:u64,y:u64,front:bool)->Vec<u64>{
    let mut seen=HashSet::new();
    match op {
        0 => { // replace, preserving position
            if x==y || !a.contains(&x) {return a.to_vec();}
            a.iter().copied().filter(|id|*id!=y).map(|id|if id==x {y}else{id}).filter(|id|seen.insert(*id)).collect()
        }
        1 => { // canonical/preferred merge
            if b.is_empty(){return a.to_vec();}
            let membership:HashSet<_>=a.iter().copied().collect();
            let retained:Vec<_>=b.iter().copied().filter(|id|membership.contains(id)&&seen.insert(*id)).collect();
            let added:Vec<_>=a.iter().copied().filter(|id|seen.insert(*id)).collect();
            if front {added.into_iter().chain(retained).collect()}else{retained.into_iter().chain(added).collect()}
        }
        2 => { // membership: b=add, c=remove
            let mut ids:HashSet<_>=a.iter().copied().collect();
            ids.extend(b.iter().copied());
            for id in c {ids.remove(id);}
            let mut out:Vec<_>=ids.into_iter().collect();out.sort_unstable();out
        }
        3 => { // server, membership, local; tokens encode lexical order
            let members:HashSet<_>=b.iter().copied().collect();
            let server:HashSet<_>=a.iter().copied().collect();
            let mut out:Vec<_>=c.iter().copied().filter(|id|members.contains(id)&&!server.contains(id)&&seen.insert(*id)).collect();
            out.extend(a.iter().copied().filter(|id|members.contains(id)&&seen.insert(*id)));
            let mut rest:Vec<_>=members.into_iter().filter(|id|!seen.contains(id)).collect();rest.sort_unstable();out.extend(rest);out
        }
        4 => {
            let removed:HashSet<_>=c.iter().copied().collect();
            let retained:Vec<_>=a.iter().copied().filter(|id|!removed.contains(id)).collect();
            seen.extend(retained.iter().copied());
            let mut added:Vec<_>=b.iter().rev().copied().filter(|id|seen.insert(*id)).collect();
            added.reverse();
            added.extend(retained);
            added
        }
        5 => {
            let mut out:Vec<_>=b.iter().chain(a).copied().filter(|id|seen.insert(*id)).collect();
            if seen.contains(&x){out.retain(|id|*id!=x);out.insert(0,x);}
            out
        }
        6 => a.iter().copied().filter(|id|*id!=x&&seen.insert(*id)).take(200).collect(),
        _=>vec![]
    }
}
unsafe fn read_ids<'a>(p:*const u64,n:usize)->Option<&'a[u64]>{
    if n==0 {Some(&[])}else if p.is_null()||n>1_000_000{None}else{Some(std::slice::from_raw_parts(p,n))}
}
#[no_mangle]
pub unsafe extern "C" fn nw_collection_edit(op:u32,a:*const u64,na:usize,b:*const u64,nb:usize,c:*const u64,nc:usize,x:u64,y:u64,front:bool,output:*mut u64,capacity:usize)->usize{
    let (Some(a),Some(b),Some(c))=(read_ids(a,na),read_ids(b,nb),read_ids(c,nc)) else{return usize::MAX;};
    let out=collection(op,a,b,c,x,y,front);
    if out.len()>capacity || (!out.is_empty()&&output.is_null()){return usize::MAX;}
    if !out.is_empty(){std::ptr::copy_nonoverlapping(out.as_ptr(),output,out.len());}
    out.len()
}
fn arrange(rows:&[NWRecommendationRow])->Vec<usize>{
    let mut pool:Vec<_>=rows.iter().take(200).copied().collect();
    pool.sort_by_key(|r|(r.provider,r.rank));
    let(mut ids,mut recordings)=(HashSet::new(),HashSet::new());
    pool.retain(|r|r.excluded==0 && ids.insert(r.id) && (r.recording==0 || recordings.insert(r.recording)));
    let mut counts:HashMap<u64,usize>=HashMap::new();let mut previous=0;let mut result=Vec::with_capacity(pool.len());
    while !pool.is_empty(){
        let score=|r:&NWRecommendationRow| {
            1.0/(1.0+r.rank as f64*0.12)+(r.taste*0.29).clamp(-0.85,0.95)
            -if r.recent!=0 {2.5}else{0.0}
            -if r.performer==0 {0.0}else{*counts.get(&r.performer).unwrap_or(&0) as f64*0.19+if r.performer==previous {0.85}else{0.0}}
        };
        let mut best=0;
        for i in 1..pool.len(){if pool[i].provider<pool[best].provider || pool[i].provider==pool[best].provider&&score(&pool[i])>score(&pool[best]) {best=i;}}
        let row=pool.remove(best);result.push(row.rank);
        if row.performer!=0 {*counts.entry(row.performer).or_default()+=1;}
        previous=row.performer;
    }
    result
}
#[no_mangle]
pub unsafe extern "C" fn nw_recommendation_order(rows:*const NWRecommendationRow,count:usize,out:*mut usize,capacity:usize)->usize{
    if count==0{return 0;}
    if rows.is_null()||out.is_null()||count>200||capacity<count{return 0;}
    let result=arrange(std::slice::from_raw_parts(rows,count));
    std::ptr::copy_nonoverlapping(result.as_ptr(),out,result.len());result.len()
}
#[no_mangle]
pub extern "C" fn nw_taste_increment(seconds:f64,skipped:bool)->f64{
    if !seconds.is_finite(){0.0}else if skipped&&seconds<30.0{-0.95}else if seconds>=60.0{0.45}else if seconds>=30.0{0.24}else{0.0}
}
#[no_mangle]
pub extern "C" fn nw_taste_weight(old:f64,increment:f64)->f64{(old*0.995+increment).clamp(-2.0,3.0)}
#[no_mangle]
pub extern "C" fn nw_offline_delay(attempt:i64,retry_after:f64,preparing:bool)->f64{
    let exponent=attempt.saturating_sub(1).clamp(0,5) as i32;
    let base:f64=if preparing{3.0}else{5.0};
    let backoff=(base*2f64.powi(exponent)).min(60.0);
    let server=if retry_after.is_finite(){retry_after.clamp(0.0,300.0)}else{0.0};
    backoff.max(server)
}
#[no_mangle]
pub extern "C" fn nw_http_transient(status:i64)->bool{matches!(status,408|500|502|503|504)}
#[no_mangle]
pub extern "C" fn nw_network_transient(code:i64,playback:bool)->bool{
    matches!(code,-1001|-1003|-1004|-1005|-1006)||(playback&&matches!(code,-1009|-1018|-1020))
}
#[no_mangle]
pub extern "C" fn nw_should_retry(read_only:bool,attempt:i64,transient:bool)->bool{read_only&&attempt<2&&transient}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn queue_preserves_current_and_manual_order(){
        let rows=[NWQueueRow{id:1,manual:0,offset:0},NWQueueRow{id:2,manual:0,offset:1},NWQueueRow{id:3,manual:1,offset:2},NWQueueRow{id:4,manual:0,offset:3}];
        let(out,i)=queue_edit(&rows,1,1,true,1000).unwrap();
        assert_eq!(i,0);assert_eq!(out.iter().map(|r|r.id).collect::<Vec<_>>(),vec![2,1,3,4]);
        assert!(queue_edit(&rows,1,2,true,1000).is_none());
    }
    #[test]fn collection_rules(){
        assert_eq!(collection(0,&[1,2,3],&[],&[],1,3,false),vec![3,2]);
        assert_eq!(collection(1,&[1,2,3],&[3,1],&[],0,0,true),vec![2,3,1]);
        assert_eq!(collection(2,&[1,2],&[3],&[2],0,0,false),vec![1,3]);
        assert_eq!(collection(3,&[1,2],&[1,3,4],&[3],0,0,false),vec![3,1,4]);
    }
    #[test]fn recommendations_keep_provider_priority_and_unique_recordings(){
        let rows=[NWRecommendationRow{id:1,recording:1,provider:1,rank:0,..Default::default()},NWRecommendationRow{id:2,recording:1,rank:1,..Default::default()},NWRecommendationRow{id:3,rank:2,..Default::default()}];
        assert_eq!(arrange(&rows),vec![1,2]);
    }
    #[test]fn retry_policy(){
        assert_eq!(nw_offline_delay(1,0.0,false),5.0);
        assert_eq!(nw_offline_delay(8,100.0,true),100.0);
        assert!(nw_network_transient(-1009,true));assert!(!nw_network_transient(-1009,false));
        assert!(nw_should_retry(true,1,true));assert!(!nw_should_retry(false,1,true));
    }
}
