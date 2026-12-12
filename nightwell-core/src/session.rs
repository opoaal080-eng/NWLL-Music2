
#[no_mangle]pub unsafe extern "C" fn nw_together_code(bytes:*const u8,count:usize)->bool{
    if bytes.is_null()||count!=24{return false;}
    std::slice::from_raw_parts(bytes,count).iter().all(|b|b.is_ascii_alphanumeric()||*b==b'-'||*b==b'_')
}
#[no_mangle]pub extern "C" fn nw_together_position(position:f64,server:f64,updated:f64,playing:bool)->f64{
    let base=if position.is_finite(){position.clamp(0.0,86_400_000.0)}else{0.0};
    let difference=server-updated;
    let elapsed=if playing&&difference.is_finite(){difference.clamp(0.0,86_400_000.0)}else{0.0};
    (base+elapsed).min(86_400_000.0)
}
#[no_mangle]pub extern "C" fn nw_together_seek(local:f64,expected:f64)->bool{(local-expected).abs()>1.5}
#[no_mangle]pub extern "C" fn nw_sleep_duration(minutes:i64)->f64{if (1..=180).contains(&minutes){minutes as f64*60.0}else{0.0}}
#[no_mangle]pub extern "C" fn nw_sleep_remaining(seconds:f64)->i64{if seconds.is_finite(){seconds.ceil().clamp(0.0,10800.0) as i64}else{0}}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn sync_and_timer(){
        assert_eq!(nw_together_position(1000.0,3000.0,2000.0,true),2000.0);
        assert_eq!(nw_together_position(1000.0,3000.0,2000.0,false),1000.0);
        assert_eq!(nw_together_position(f64::NAN,0.0,0.0,true),0.0);
        assert!(!nw_together_seek(1.0,2.5));assert!(nw_together_seek(1.0,2.6));
        assert_eq!(nw_sleep_duration(180),10800.0);assert_eq!(nw_sleep_duration(181),0.0);
        assert_eq!(nw_sleep_remaining(1.1),2);assert_eq!(nw_sleep_remaining(-1.0),0);
    }
}
