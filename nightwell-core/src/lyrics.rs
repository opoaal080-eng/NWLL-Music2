
fn valid(times:&[f64],start:f64,end:f64)->bool{
    let mut prev=-1.0;
    for &t in times{
        if !t.is_finite()||t<start-0.25||t>=end+0.5||t<prev||!start.is_finite()||!end.is_finite(){return false;}
        prev=t;
    }
    !times.is_empty()
}
fn active(times:&[f64],position:f64)->i64{
    times.iter().rposition(|t|*t<=position).map_or(-1,|i|i as i64)
}
fn estimated(weights:&[f64],start:f64,end:f64,position:f64)->i64{
    if weights.is_empty(){return -1;}
    let sum=weights.iter().sum::<f64>();
    let interval=(end-start).max(0.3);
    let singing=interval.min((weights.len() as f64*1.45).max(1.1));
    let fraction=((position-start)/singing).clamp(0.0,0.99999);
    let mut acc=0.0;
    for (i,w) in weights.iter().enumerate(){acc+=w/sum.max(0.01);if fraction<acc{return i as i64;}}
    weights.len() as i64-1
}
unsafe fn read<'a>(p:*const f64,n:usize)->&'a[f64]{if p.is_null()||n==0||n>100_000{&[]}else{std::slice::from_raw_parts(p,n)}}
#[no_mangle]pub unsafe extern "C" fn nw_lyrics_validate(times:*const f64,n:usize,start:f64,end:f64)->bool{valid(read(times,n),start,end)}
#[no_mangle]pub unsafe extern "C" fn nw_lyrics_active(times:*const f64,n:usize,position:f64)->i64{active(read(times,n),position)}
#[no_mangle]pub unsafe extern "C" fn nw_lyrics_estimated(weights:*const f64,n:usize,start:f64,end:f64,position:f64)->i64{estimated(read(weights,n),start,end,position)}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn timestamp_checks_and_selection(){
        let t=[1.0,1.5,2.0];
        assert!(valid(&t,1.0,3.0));assert!(!valid(&[1.5,1.0],1.0,3.0));
        assert_eq!(active(&t,0.9),-1);assert_eq!(active(&t,1.5),1);
        assert_eq!(estimated(&[1.0,1.0],0.0,3.0,0.0),0);
        assert_eq!(estimated(&[1.0,1.0],0.0,3.0,3.0),1);
    }
}
