
use crate::neural_weights::*;
fn layer<const N:usize,const M:usize>(input:&[f64;N],weights:&[[f64;N];M],bias:&[f64;M],hidden:bool)->[f64;M]{
    std::array::from_fn(|r|{
        let mut v=bias[r];
        for i in 0..N{v+=weights[r][i]*input[i];}
        if hidden{v.tanh()}else{1.0/(1.0+(-v.clamp(-30.0,30.0)).exp())}
    })
}
fn predict(features:&[f64;16])->f64{
    if !features.iter().all(|v|v.is_finite()){return 0.0;}
    let a=layer(features,&W0,&B0,true);
    let b=layer(&a,&W1,&B1,true);
    layer(&b,&W2,&B2,false)[0]
}
#[no_mangle]pub unsafe extern "C" fn nw_transfer_predict(features:*const f64,count:usize)->f64{
    if features.is_null()||count!=16{return 0.0;}
    predict(&*(features.cast::<[f64;16]>()))
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn finite_probability(){let p=predict(&[0.0;16]);assert!(p>0.0&&p<1.0);assert_eq!(predict(&[f64::NAN;16]),0.0);}
}
