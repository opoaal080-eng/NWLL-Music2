
use std::collections::HashSet;
#[repr(C)]#[derive(Clone,Copy,Debug,Default)]
pub struct NWTogetherRow{pub id:u64,pub artist:u64,pub offset:usize,pub invalid:bool}
fn diverse(rows:&[NWTogetherRow],excluded:&[u64],limit:usize)->Vec<usize>{
    let mut seen:HashSet<_>=excluded.iter().copied().collect();
    let mut artists=HashSet::new();let mut first=Vec::new();let mut rest=Vec::new();
    for row in rows{
        if row.invalid||!seen.insert(row.id){continue;}
        if row.artist!=0&&artists.insert(row.artist){first.push(row.offset);}else{rest.push(row.offset);}
    }
    first.into_iter().chain(rest).take(limit).collect()
}
#[no_mangle]pub unsafe extern "C" fn nw_together_diverse(rows:*const NWTogetherRow,count:usize,skip:*const u64,skip_count:usize,out:*mut usize,capacity:usize)->usize{
    if count==0||count>1_000_000||skip_count>1_000_000||rows.is_null()||out.is_null()||capacity==0{return 0;}
    let skip=if skip_count==0{&[]}else if skip.is_null(){return 0;}else{std::slice::from_raw_parts(skip,skip_count)};
    let result=diverse(std::slice::from_raw_parts(rows,count),skip,capacity);
    std::ptr::copy_nonoverlapping(result.as_ptr(),out,result.len());result.len()
}
#[no_mangle]pub unsafe extern "C" fn nw_together_seeds(ids:*const u64,count:usize,out:*mut usize,capacity:usize)->usize{
    if ids.is_null()||out.is_null()||count>1_000_000{return 0;}
    let mut seen=HashSet::new();
    let mut n=0;
    for(i,&id)in std::slice::from_raw_parts(ids,count).iter().enumerate(){
        if n>=capacity.min(5){break;}
        if id!=0&&seen.insert(id){*out.add(n)=i;n+=1;}
    }
    n
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn priority_and_exclusions(){
        let rows=[NWTogetherRow{id:1,artist:10,offset:0,invalid:false},NWTogetherRow{id:2,artist:10,offset:1,invalid:false},NWTogetherRow{id:3,artist:11,offset:2,invalid:false},NWTogetherRow{id:4,artist:12,offset:3,invalid:true}];
        assert_eq!(diverse(&rows,&[],3),vec![0,2,1]);
        assert_eq!(diverse(&rows,&[1],3),vec![1,2]);
        let ids=[1,1,0,2,3];let mut out=[0usize;5];
        let n=unsafe{nw_together_seeds(ids.as_ptr(),5,out.as_mut_ptr(),5)};
        assert_eq!(&out[..n],&[0,3,4]);
    }
}
