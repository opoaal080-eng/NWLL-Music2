package fun.nightwell.music;

import android.content.Context;
import android.content.SharedPreferences;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.RadialGradient;
import android.graphics.Shader;
import android.os.SystemClock;
import android.view.View;
import java.util.function.DoubleSupplier;

/** One full-window Canvas; exact radial stops and placement/transition constants from iOS. */
final class ArtworkEdgeGlow extends View {
    static final int PERIMETER=0,TOP=1,BOTTOM=2;
    private static final float[] STOPS={0,.24f,.60f,.86f,1};
    private final Paint paint=new Paint(Paint.ANTI_ALIAS_FLAG);
    private final RadialGradient[] glowShaders=new RadialGradient[16];
    private final int[][] glowColors=new int[16][5];
    private int lightSlot;
    private final SharedPreferences storage;
    private ArtworkGlowPalette target,previous;
    private long colorBegan,placementBegan,phaseTime;
    private int placement=PERIMETER;
    private double[] previousWeights={1,0,0};
    private double phase;
    private boolean running=true,playing;
    private DoubleSupplier energy=()->0;
    private String requested="",theme="standard";
    private double speed=1,intensity=1;
    ArtworkEdgeGlow(Context c){super(c);storage=c.getSharedPreferences("nw-last-artwork-palette-v1",0);target=read();previous=target;setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO);setClickable(false);setFocusable(false);}
    private ArtworkGlowPalette read(){try{String[] a=storage.getString("rgb","").split(",");if(a.length==6){double[] v=new double[6];for(int i=0;i<6;i++){v[i]=Double.parseDouble(a[i]);if(!Double.isFinite(v[i]))return ArtworkGlowPalette.FALLBACK;}return new ArtworkGlowPalette(new double[]{v[0],v[1],v[2]},new double[]{v[3],v[4],v[5]});}}catch(Exception ignored){}return ArtworkGlowPalette.FALLBACK;}
    private double ease(long start,long duration,long now){if(start==0)return 1;double t=ArtworkGlowPalette.clamp((now-start)/(double)duration,0,1);return t*t*(3-2*t);}
    private ArtworkGlowPalette at(long now){double t=ease(colorBegan,1250,now);return t>=1?target:previous.mix(target,t);}
    private double[] weights(long now){double t=ease(placementBegan,650,now);return ArtworkGlowPalette.mix(previousWeights,new double[]{placement==0?1:0,placement==1?1:0,placement==2?1:0},t);}
    void placement(int p){if(p!=placement){long now=SystemClock.uptimeMillis();previousWeights=weights(now);placement=p;placementBegan=now;invalidate();}}
    void running(boolean v){running=v;phaseTime=0;invalidate();}
    void playing(boolean v){if(playing!=v){playing=v;invalidate();}}
    void configure(String t,double s,double i){theme=t;speed=Double.isFinite(s)?ArtworkGlowPalette.clamp(s,.5,1.5):1;intensity=Double.isFinite(i)?ArtworkGlowPalette.clamp(i,.5,1.5):1;invalidate();}
    void energy(DoubleSupplier source){energy=source;}
    void refresh(ArtworkCache cache,String origin,String trackId,String path){
        if(cache==null||trackId.isEmpty()||path.isEmpty())return;
        String key=origin+"|"+trackId+"|"+path;if(key.equals(requested))return;
        requested=key;fetch(cache,origin,path,key,0);
    }
    private void fetch(ArtworkCache cache,String origin,String path,String key,int attempt){
        cache.loadGlowPalette(origin,path,colors->{if(!key.equals(requested))return;if(colors==null){if(attempt<2)postDelayed(()->{if(key.equals(requested))fetch(cache,origin,path,key,attempt+1);},attempt==0?1750:3500);else requested="";return;}
            long now=SystemClock.uptimeMillis();previous=at(now);target=colors;colorBegan=now;
            double[] p=colors.primary,s=colors.secondary;storage.edit().putString("rgb",p[0]+","+p[1]+","+p[2]+","+s[0]+","+s[1]+","+s[2]).apply();invalidate();
        });
    }
    @Override protected void onWindowVisibilityChanged(int v){super.onWindowVisibilityChanged(v);phaseTime=0;invalidate();}
    @Override public void onWindowFocusChanged(boolean f){super.onWindowFocusChanged(f);phaseTime=0;invalidate();}
    @Override protected void onDraw(Canvas c){
        super.onDraw(c);lightSlot=0;float w=getWidth(),h=getHeight(),shortSide=Math.min(w,h);if(shortSide<2)return;
        long now=SystemClock.uptimeMillis();boolean animate=android.animation.ValueAnimator.areAnimatorsEnabled();
        boolean flow=animate&&running&&getWindowVisibility()==VISIBLE&&isShown()&&(playing||getContext().getSharedPreferences("appearance",0).getBoolean("nw-ambient-animate-when-paused",true));
        if(flow&&phaseTime>0)phase=(phase+Math.max(0,now-phaseTime)*.000085*speed)%1;phaseTime=flow?now:0;
        ArtworkGlowPalette colors=animate?at(now):target;double[] weights=animate?weights(now):new double[]{placement==0?1:0,placement==1?1:0,placement==2?1:0};
        double strength=intensity*("winter".equals(theme)?.67:1);
        if(weights[0]>.001){double a=weights[0]*strength,e=playing&&flow?ArtworkGlowPalette.clamp(energy.getAsDouble(),0,1):0;float r=shortSide*.96f;for(int i=0;i<6;i++){double distance=((phase+i/6.0)%1)*2*(w+h);float x,y;if(distance<w){x=(float)distance;y=0;}else if((distance-=w)<h){x=w;y=(float)distance;}else if((distance-=h)<w){x=w-(float)distance;y=h;}else{x=0;y=h-(float)(distance-w);}light(c,i%2==0?colors.primary:colors.secondary,x,y,r,Math.min(.72,(.46+e*.12)*a));}light(c,colors.primary,0,h*.5f,shortSide*.78f,Math.min(.32,.19*a));light(c,colors.primary,w,h*.5f,shortSide*.78f,Math.min(.32,.19*a));}
        if(weights[1]>.001)end(c,colors,w,h,true,weights[1]*strength);
        if(weights[2]>.001)end(c,colors,w,h,false,weights[2]*strength);
        if(animate&&running&&isShown()&&(flow||(colorBegan>0&&now-colorBegan<1350)||(placementBegan>0&&now-placementBegan<720)))postInvalidateDelayed(playing?33:67);
    }
    private void end(Canvas c,ArtworkGlowPalette p,float w,float h,boolean upper,double a){
        float y=upper?0:h,inner=h*(upper?.12f:.88f),shortSide=Math.min(w,h);
        boolean animate=android.animation.ValueAnimator.areAnimatorsEnabled();
        double angle=phase*2*Math.PI;
        double wave=animate?Math.sin(angle):0,drift=animate?Math.cos(angle):0;
        double secondaryWave=animate?Math.sin(angle+Math.PI*.67):0;
        float direction=upper?1:-1;
        light(c,p.primary,(float)(w*(.5+.25*wave)),y,Math.max(w,h)*.55f,Math.min(.5,.30*a));
        light(c,p.primary,(float)(shortSide*.12*(1+drift)),(float)(inner+direction*shortSide*.055*wave),shortSide*.72f,Math.min(.75,.57*a));
        light(c,p.secondary,(float)(w-shortSide*.12*(1-drift)),(float)(inner-direction*shortSide*.055*wave),shortSide*.72f,Math.min(.65,.48*a));
        light(c,p.primary,(float)(w*(.5-.25*secondaryWave)),(float)(y+direction*shortSide*.04*drift),shortSide*.64f,Math.min(.65,.42*a));
    }
    private void light(Canvas c,double[] rgb,float x,float y,float radius,double a){
        if(radius<=0||a<=0)return;
        int slot=lightSlot++ % glowShaders.length;
        int[] colors=glowColors[slot];
        int c0=ArtworkGlowPalette.color(rgb,a),c1=ArtworkGlowPalette.color(rgb,a*.62),c2=ArtworkGlowPalette.color(rgb,a*.19),c3=ArtworkGlowPalette.color(rgb,a*.025),c4=ArtworkGlowPalette.color(rgb,0);
        if(glowShaders[slot]==null||colors[0]!=c0||colors[1]!=c1||colors[2]!=c2||colors[3]!=c3||colors[4]!=c4){
            colors[0]=c0;colors[1]=c1;colors[2]=c2;colors[3]=c3;colors[4]=c4;
            glowShaders[slot]=new RadialGradient(0,0,1,colors,STOPS,Shader.TileMode.CLAMP);
        }
        paint.setShader(glowShaders[slot]);int save=c.save();
        c.translate(x,y);c.scale(radius,radius);
        c.drawRect(-x/radius,-y/radius,(getWidth()-x)/radius,(getHeight()-y)/radius,paint);
        c.restoreToCount(save);paint.setShader(null);
    }
}
