
#[derive(Default,Clone,Copy)]
struct Bucket {weight:f64,r:f64,g:f64,b:f64}
impl Bucket{
    fn add(&mut self,r:f64,g:f64,b:f64,w:f64){self.weight+=w;self.r+=r*w;self.g+=g*w;self.b+=b*w;}
    fn merge(&mut self,other:Self,m:f64){self.weight+=other.weight*m;self.r+=other.r*m;self.g+=other.g*m;self.b+=other.b*m;}
    fn average(self)->[f64;3]{let total=self.weight.max(0.00001);[self.r/total,self.g/total,self.b/total]}
}
fn usable(c:[f64;3])->[f64;3]{
    let peak=c[0].max(c[1].max(c[2]));
    if peak<0.0001{return [0.16;3];}
    let factor=peak.clamp(0.25,0.86)/peak;
    c.map(|v|(v*factor).min(1.0))
}
fn palette(pixels:&[u8],width:usize,height:usize)->Option<[f64;6]>{
    if width==0||height==0||width>1024||height>1024||pixels.len()!=width*height*4{return None;}
    const N:usize=48;
    let mut bins=[Bucket::default();N];let mut neutral=Bucket::default();
    for (i,p) in pixels.chunks_exact(4).enumerate(){
        if p[3] as f64/255.0<=0.70{continue;}
        let(r,g,b)=(p[0] as f64/255.0,p[1] as f64/255.0,p[2] as f64/255.0);
        let high=r.max(g.max(b));let low=r.min(g.min(b));let chroma=high-low;
        let saturation=if high>0.0{chroma/high}else{0.0};
        let dx=(i%width) as f64/width as f64+0.5/width as f64-0.5;
        let dy=(i/width) as f64/height as f64+0.5/height as f64-0.5;
        let centrality=1.12-0.16*(dx.hypot(dy)/0.7072).min(1.0);
        neutral.add(r,g,b,centrality*if high>0.06&&high<0.96{1.0}else{0.3});
        if saturation<=0.13||high<=0.11||high>=0.96||chroma<=0.045{continue;}
        let h=if high==r{(g-b)/chroma}else if high==g{(b-r)/chroma+2.0}else{(r-g)/chroma+4.0};
        let hue=(h/6.0).rem_euclid(1.0);
        let index=((hue*N as f64) as usize).min(N-1);
        let brightness=0.68+0.32*(1.0-(high-0.58).abs());
        bins[index].add(r,g,b,centrality*(0.72+0.55*saturation)*brightness);
    }
    if neutral.weight<=0.0{return None;}
    let mut clusters:Vec<_>=(0..N).map(|i|{
        let mut bucket=Bucket::default();
        for shift in [-1isize,0,1] {
            let neighbor=((i as isize+shift+N as isize)%N as isize) as usize;
            bucket.merge(bins[neighbor],if shift==0{1.0}else{0.82});
        }
        (i,bucket)
    }).collect();
    clusters.sort_by(|a,b|b.1.weight.total_cmp(&a.1.weight));
    let (index,best)=clusters[0];
    let (primary,secondary)=if best.weight<=0.0{
        let p=usable(neutral.average());(p,p.map(|v|v*0.68))
    }else{
        let p=usable(best.average());
        let alt=clusters.iter().find(|(i,b)|{let d=i.abs_diff(index);d.min(N-d)>=5&&b.weight>=best.weight*0.16});
        (p,alt.map_or_else(||p.map(|v|v*0.66),|(_,b)|usable(b.average())))
    };
    Some([primary[0],primary[1],primary[2],secondary[0],secondary[1],secondary[2]])
}
#[no_mangle]pub unsafe extern "C" fn nw_artwork_palette(pixels:*const u8,count:usize,width:usize,height:usize,out:*mut f64,capacity:usize)->bool{
    if pixels.is_null()||out.is_null()||capacity<6||width==0||height==0||width>1024||height>1024||count!=width*height*4{return false;}
    let Some(rgb)=palette(std::slice::from_raw_parts(pixels,count),width,height)else{return false;};
    std::ptr::copy_nonoverlapping(rgb.as_ptr(),out,6);true
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn retains_real_cover_hue(){
        let p=palette(&[128,0,0,255],1,1).unwrap();
        assert!(p[0]>0.49&&p[1]==0.0&&p[2]==0.0&&p[3]>0.0&&p[4]==0.0);
        let gray=palette(&[64,64,64,255],1,1).unwrap();
        assert_eq!(gray[0],gray[1]);assert_eq!(gray[1],gray[2]);
        assert!(palette(&[0,0,0,0],1,1).is_none());
    }
}
