
use std::collections::{HashMap,HashSet};
#[repr(C)]#[derive(Clone,Copy,Debug,Default)]
pub struct NWFavoriteSource{pub id:u64,pub offset:usize,pub has_cover:bool}
#[repr(C)]#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub struct NWFavoriteChoice{pub primary:usize,pub cover:usize}
fn select(rows:&[NWFavoriteSource],preferred:&[u64],allowed:&[u64])->Vec<NWFavoriteChoice>{
    let members:HashSet<_>=allowed.iter().copied().collect();
    let mut choices=HashMap::<u64,(NWFavoriteChoice,bool)>::new();
    for row in rows{
        if !members.contains(&row.id){continue;}
        let entry=choices.entry(row.id).or_insert((NWFavoriteChoice{primary:row.offset,cover:row.offset},row.has_cover));
        if !entry.1&&row.has_cover{entry.0.cover=row.offset;entry.1=true;}
    }
    let mut seen=HashSet::new();
    preferred.iter().chain(allowed).filter(|id|seen.insert(**id)).filter_map(|id|choices.get(id).map(|v|v.0)).collect()
}
unsafe fn slice<'a,T>(p:*const T,n:usize)->Option<&'a[T]>{
    if n==0{Some(&[])}else if p.is_null()||n>2_000_000{None}else{Some(std::slice::from_raw_parts(p,n))}
}
#[no_mangle]pub unsafe extern "C" fn nw_favorite_sources(rows:*const NWFavoriteSource,n:usize,preferred:*const u64,pn:usize,allowed:*const u64,an:usize,out:*mut NWFavoriteChoice,capacity:usize)->usize{
    let(Some(rows),Some(preferred),Some(allowed))=(slice(rows,n),slice(preferred,pn),slice(allowed,an))else{return 0;};
    if out.is_null()||capacity==0{return 0;}
    let choices=select(rows,preferred,allowed);
    if choices.len()>capacity{return 0;}
    std::ptr::copy_nonoverlapping(choices.as_ptr(),out,choices.len());choices.len()
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn original_metadata_and_first_available_cover(){
        let rows=[NWFavoriteSource{id:1,offset:0,has_cover:false},NWFavoriteSource{id:2,offset:1,has_cover:true},NWFavoriteSource{id:1,offset:2,has_cover:true},NWFavoriteSource{id:1,offset:3,has_cover:true}];
        assert_eq!(select(&rows,&[2,2,99],&[1,2]),vec![NWFavoriteChoice{primary:1,cover:1},NWFavoriteChoice{primary:0,cover:2}]);
        assert_eq!(select(&rows,&[],&[2]),vec![NWFavoriteChoice{primary:1,cover:1}]);
    }
}
