package fun.nightwell.music;

import android.graphics.Bitmap;
import android.graphics.Color;

/** Port of NightwellArtworkPalette.swift: 72x72 sampling, 48 hue buckets, unchanged hue. */
final class ArtworkGlowPalette {
    static final ArtworkGlowPalette FALLBACK=new ArtworkGlowPalette(new double[]{.48,.24,.53},new double[]{.19,.38,.54});
    final double[] primary,secondary;
    ArtworkGlowPalette(double[] p,double[] s){primary=p;secondary=s;}
    static double clamp(double x,double l,double h){return Math.max(l,Math.min(h,x));}
    static double[] mix(double[] a,double[] b,double t){return new double[]{a[0]+(b[0]-a[0])*t,a[1]+(b[1]-a[1])*t,a[2]+(b[2]-a[2])*t};}
    ArtworkGlowPalette mix(ArtworkGlowPalette p,double t){return new ArtworkGlowPalette(mix(primary,p.primary,t),mix(secondary,p.secondary,t));}
    static int color(double[] rgb,double a){return Color.argb((int)Math.round(clamp(a,0,1)*255),(int)Math.round(clamp(rgb[0],0,1)*255),(int)Math.round(clamp(rgb[1],0,1)*255),(int)Math.round(clamp(rgb[2],0,1)*255));}
    private static final class Bucket{
        double weight,r,g,b;
        void add(double R,double G,double B,double w){weight+=w;r+=R*w;g+=G*w;b+=B*w;}
        void merge(Bucket other,double m){weight+=other.weight*m;r+=other.r*m;g+=other.g*m;b+=other.b*m;}
        double[] average(){double w=Math.max(weight,.00001);return new double[]{r/w,g/w,b/w};}
    }
    private static double[] usable(double[] v){double peak=Math.max(v[0],Math.max(v[1],v[2]));if(peak<.0001)return new double[]{.16,.16,.16};return scale(v,clamp(peak,.25,.86)/peak);}
    private static double[] scale(double[] v,double f){return new double[]{Math.min(1,v[0]*f),Math.min(1,v[1]*f),Math.min(1,v[2]*f)};}
    static ArtworkGlowPalette extract(Bitmap original){
        if(original==null||original.isRecycled())return FALLBACK;
        final int side=72,count=48;
        Bitmap tiny=Bitmap.createScaledBitmap(original,side,side,true);
        int[] pixels=new int[side*side];tiny.getPixels(pixels,0,side,0,0,side,side);if(tiny!=original)tiny.recycle();
        Bucket[] bins=new Bucket[count];for(int i=0;i<count;i++)bins[i]=new Bucket();Bucket neutral=new Bucket();
        for(int i=0;i<pixels.length;i++){
            int p=pixels[i];double alpha=Color.alpha(p)/255.0;if(alpha<=.70)continue;
            double r=Color.red(p)/255.0*alpha,g=Color.green(p)/255.0*alpha,b=Color.blue(p)/255.0*alpha;
            double hi=Math.max(r,Math.max(g,b)),lo=Math.min(r,Math.min(g,b)),chroma=hi-lo,sat=hi>0?chroma/hi:0;
            double dx=(i%side+.5)/side-.5,dy=(i/side+.5)/side-.5;
            double centrality=1.12-.16*Math.min(1,Math.hypot(dx,dy)/.7072);
            neutral.add(r,g,b,centrality*(hi>.06&&hi<.96?1:.3));
            if(sat<=.13||hi<=.11||hi>=.96||chroma<=.045)continue;
            double hue=hi==r?(g-b)/chroma:hi==g?(b-r)/chroma+2:(r-g)/chroma+4;
            hue=(hue/6)%1;if(hue<0)hue+=1;
            bins[Math.min(count-1,(int)(hue*count))].add(r,g,b,centrality*(.72+.55*sat)*(.68+.32*(1-Math.abs(hi-.58))));
        }
        if(neutral.weight<=0)return FALLBACK;
        Bucket[] clusters=new Bucket[count];int best=0;
        for(int i=0;i<count;i++){Bucket v=new Bucket();for(int j=-1;j<=1;j++)v.merge(bins[(i+j+count)%count],j==0?1:.82);clusters[i]=v;if(v.weight>clusters[best].weight)best=i;}
        if(clusters[best].weight<=0){double[] p=usable(neutral.average());return new ArtworkGlowPalette(p,scale(p,.68));}
        double[] p=usable(clusters[best].average());int alternate=-1;
        for(int i=0;i<count;i++){int dist=Math.abs(i-best);dist=Math.min(dist,count-dist);if(dist>=5&&clusters[i].weight>=clusters[best].weight*.16&&(alternate<0||clusters[i].weight>clusters[alternate].weight))alternate=i;}
        return new ArtworkGlowPalette(p,alternate<0?scale(p,.66):usable(clusters[alternate].average()));
    }
}
