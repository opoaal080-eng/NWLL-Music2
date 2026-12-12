
use std::collections::HashMap;
#[repr(C)]
#[derive(Clone,Copy,Debug,Default)]
pub struct NWListeningRow{
    pub track:u64,pub id:u64,pub day:f64,pub latest:f64,pub seconds:f64,pub plays:i64,pub offset:usize,
}
fn rank(rows:&[NWListeningRow],start:Option<f64>,now:f64)->Vec<NWListeningRow>{
    let mut rows:Vec<_>=rows.iter().copied().filter(|r|r.seconds.is_finite()&&r.seconds>0.0&&r.day<=now&&start.is_none_or(|s|r.day>=s)).collect();
    rows.sort_by(|a,b|b.latest.total_cmp(&a.latest).then_with(||a.id.cmp(&b.id)));
    let mut groups=HashMap::<u64,NWListeningRow>::new();
    for row in rows{
        groups.entry(row.track).and_modify(|g|{g.seconds+=row.seconds;g.plays=g.plays.saturating_add(row.plays);}).or_insert(row);
    }
    let mut result:Vec<_>=groups.into_values().collect();
    result.sort_by(|a,b|b.seconds.total_cmp(&a.seconds).then_with(||b.plays.cmp(&a.plays)).then_with(||a.track.cmp(&b.track)));
    result
}
#[no_mangle]pub unsafe extern "C" fn nw_listening_rank(rows:*const NWListeningRow,count:usize,start:f64,has_start:bool,now:f64,out:*mut NWListeningRow,capacity:usize)->usize{
    if count==0||count>1_000_000||rows.is_null()||out.is_null()||capacity<count{return 0;}
    let result=rank(std::slice::from_raw_parts(rows,count),has_start.then_some(start),now);
    std::ptr::copy_nonoverlapping(result.as_ptr(),out,result.len());result.len()
}
#[no_mangle]pub extern "C" fn nw_moment_valid(start:f64,end:f64)->bool{start.is_finite()&&end.is_finite()&&start>=0.0&&end-start>=1.0}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn aggregate_and_retain_latest_metadata(){
        let rows=[NWListeningRow{track:1,id:1,day:1.0,latest:1.0,seconds:10.0,plays:1,offset:0},NWListeningRow{track:1,id:2,day:2.0,latest:2.0,seconds:20.0,plays:2,offset:1},NWListeningRow{track:2,id:3,day:2.0,latest:2.0,seconds:25.0,plays:1,offset:2},NWListeningRow{track:3,id:4,day:4.0,latest:4.0,seconds:100.0,plays:1,offset:3}];
        let out=rank(&rows,None,3.0);assert_eq!(out.len(),2);assert_eq!(out[0].offset,1);assert_eq!(out[0].seconds,30.0);assert_eq!(out[0].plays,3);
        assert_eq!(rank(&rows,Some(2.0),3.0)[0].track,2);
        assert!(nw_moment_valid(0.0,1.0));assert!(!nw_moment_valid(0.0,0.5));
    }
}
