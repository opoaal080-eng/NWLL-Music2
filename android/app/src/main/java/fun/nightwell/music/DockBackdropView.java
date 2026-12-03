package fun.nightwell.music;

import android.content.Context;
import android.graphics.*;
import android.graphics.drawable.Drawable;
import android.view.View;
import android.view.ViewGroup;

/** A low-resolution, real scenery sample, blurred before applying a vertical
 * alpha ramp. No independent cover crop or opaque color band. Only decorative
 * pixels are sampled; interactive views stay in the sharp foreground. */
final class DockBackdropView extends View {
    private final ViewGroup scene;
    private final View[] sources;
    private final Paint ink=new Paint(Paint.ANTI_ALIAS_FLAG|Paint.FILTER_BITMAP_FLAG);
    private final RectF output=new RectF();
    private Bitmap sample,blurred;
    private Canvas capture;
    private int[] pixels,work;
    private int sw,sh;
    private final int overscan;
    private final float scale;
    DockBackdropView(Context c,ViewGroup scene,View... sources){
        super(c);this.scene=scene;this.sources=sources;
        float density=getResources().getDisplayMetrics().density;
        scale=1f/Math.max(4f,density*4f);overscan=Math.round(36*density);
        setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO);
        setClickable(false);setFocusable(false);
    }
    private void allocate(int w,int h){
        int nw=Math.max(1,(int)Math.ceil(w*scale)),nh=Math.max(1,(int)Math.ceil((h+overscan)*scale));
        if(sample!=null&&nw==sw&&nh==sh)return;
        release();sw=nw;sh=nh;
        sample=Bitmap.createBitmap(sw,sh,Bitmap.Config.ARGB_8888);
        blurred=Bitmap.createBitmap(sw,sh,Bitmap.Config.ARGB_8888);
        capture=new Canvas(sample);pixels=new int[sw*sh];work=new int[pixels.length];
    }
    private void release(){sample=null;blurred=null;capture=null;pixels=null;work=null;}
    private static int clamp(int x,int max){return Math.max(0,Math.min(max,x));}
    private static int color(int r,int g,int b,int n){return 0xff000000|((r/n)<<16)|((g/n)<<8)|(b/n);}
    private void horizontal(int radius){
        int span=radius*2+1;
        for(int y=0;y<sh;y++){
            int row=y*sw,r=0,g=0,b=0;
            for(int k=-radius;k<=radius;k++){int c=pixels[row+clamp(k,sw-1)];r+=(c>>16)&255;g+=(c>>8)&255;b+=c&255;}
            for(int x=0;x<sw;x++){
                work[row+x]=color(r,g,b,span);
                int remove=pixels[row+clamp(x-radius,sw-1)],add=pixels[row+clamp(x+radius+1,sw-1)];
                r+=((add>>16)&255)-((remove>>16)&255);g+=((add>>8)&255)-((remove>>8)&255);b+=(add&255)-(remove&255);
            }
        }
    }
    private void vertical(int radius){
        int span=radius*2+1;
        for(int x=0;x<sw;x++){
            int r=0,g=0,b=0;
            for(int k=-radius;k<=radius;k++){int c=work[clamp(k,sh-1)*sw+x];r+=(c>>16)&255;g+=(c>>8)&255;b+=c&255;}
            for(int y=0;y<sh;y++){
                pixels[y*sw+x]=color(r,g,b,span);
                int remove=work[clamp(y-radius,sh-1)*sw+x],add=work[clamp(y+radius+1,sh-1)*sw+x];
                r+=((add>>16)&255)-((remove>>16)&255);g+=((add>>8)&255)-((remove>>8)&255);b+=(add&255)-(remove&255);
            }
        }
    }
    @Override protected void onDraw(Canvas canvas){
        super.onDraw(canvas);
        int w=getWidth(),h=getHeight();if(w<=0||h<=0||scene.getHeight()==0)return;
        allocate(w,h);
        float startY=0;View current=this;
        while(current!=scene&&current.getParent() instanceof View){
            startY+=current.getTop();current=(View)current.getParent();
        }
        capture.drawColor(Color.BLACK);
        int saved=capture.save();
        capture.scale(sw/(float)w,sh/(float)(h+overscan));
        capture.translate(0,-startY+overscan);
        Drawable background=scene.getBackground();
        if(background!=null)background.draw(capture);
        for(View layer:sources){
            if(layer==null||layer.getVisibility()!=VISIBLE)continue;
            int layerState=capture.save();capture.translate(layer.getLeft(),layer.getTop());layer.draw(capture);capture.restoreToCount(layerState);
        }
        capture.restoreToCount(saved);
        sample.getPixels(pixels,0,sw,0,0,sw,sh);
        // Two separable passes at ~4 samples per dp of downsampling.
        int radius=Math.max(1,Math.round(20*getResources().getDisplayMetrics().density*scale));
        for(int pass=0;pass<2;pass++){horizontal(radius);vertical(radius);}
        // Apply the alpha mask AFTER blur. No colored overlay and no top edge.
        for(int y=0;y<sh;y++){
            float pos=Math.max(0,Math.min(1,((y+.5f)*(h+overscan)/sh-overscan)/h));
            float t=Math.max(0,Math.min(1,(pos-.025f)/.72f));
            float smooth=t*t*(3-2*t);
            int alpha=Math.round(235*smooth);
            for(int x=0;x<sw;x++){int i=y*sw+x;pixels[i]=(pixels[i]&0xffffff)|(alpha<<24);}
        }
        blurred.setPixels(pixels,0,sw,0,0,sw,sh);output.set(0,-overscan,w,h);
        canvas.drawBitmap(blurred,null,output,ink);
        // Blur is intentionally sampled at a low rate; it must not compete
        // with playback, scrolling or the live artwork glow.
        if(isShown()&&getWindowVisibility()==VISIBLE&&hasWindowFocus()&&android.animation.ValueAnimator.areAnimatorsEnabled())postInvalidateDelayed(125);
    }
    @Override protected void onWindowVisibilityChanged(int visibility){super.onWindowVisibilityChanged(visibility);if(visibility==VISIBLE)invalidate();else release();}
    @Override public void onWindowFocusChanged(boolean focused){super.onWindowFocusChanged(focused);if(focused)invalidate();}
    @Override protected void onDetachedFromWindow(){release();super.onDetachedFromWindow();}
}
