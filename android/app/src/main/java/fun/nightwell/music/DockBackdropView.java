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
    private View content;private boolean includeContent;
    private final int[] location=new int[2],sceneLocation=new int[2];
    void content(View view){content=view;invalidate();}
    void includeContent(boolean enabled){includeContent=enabled;invalidate();}
    private final Paint ink=new Paint(Paint.ANTI_ALIAS_FLAG|Paint.FILTER_BITMAP_FLAG);
    private final RectF output=new RectF();
    private Bitmap sample,blurred;
    private Canvas capture;
    private int[] pixels,lastSample;
    private final java.util.concurrent.ExecutorService blurIO=java.util.concurrent.Executors.newSingleThreadExecutor();
    private boolean busy;private int revision;
    private long lastCapture;
    private static final long FRAME_MS=125;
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
        capture=new Canvas(sample);pixels=new int[sw*sh];
    }
    private void release(){revision++;sample=null;blurred=null;capture=null;pixels=null;lastSample=null;}
    private static int clamp(int x,int max){return Math.max(0,Math.min(max,x));}
    private static int color(int r,int g,int b,int n){return 0xff000000|((r/n)<<16)|((g/n)<<8)|(b/n);}
    private static void horizontal(int[] pixels,int[] work,int sw,int sh,int radius){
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
    private static void vertical(int[] pixels,int[] work,int sw,int sh,int radius){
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
        output.set(0,-overscan,w,h);if(blurred!=null)canvas.drawBitmap(blurred,null,output,ink);
        long now=android.os.SystemClock.uptimeMillis();
        if(busy||now-lastCapture<FRAME_MS){if(!busy&&isShown()&&hasWindowFocus())postInvalidateDelayed(Math.max(1,FRAME_MS-(now-lastCapture)));return;}
        lastCapture=now;
        scene.getLocationInWindow(sceneLocation);getLocationInWindow(location);
        float startY=location[1]-sceneLocation[1],startX=location[0]-sceneLocation[0];
        capture.drawColor(Color.BLACK);
        int saved=capture.save();
        capture.scale(sw/(float)w,sh/(float)(h+overscan));
        capture.translate(-startX,-startY+overscan);
        Drawable background=scene.getBackground();
        if(background!=null)background.draw(capture);
        for(View layer:sources){
            if(layer==null||layer.getVisibility()!=VISIBLE)continue;
            drawLayer(layer);
        }
        if(includeContent&&content!=null&&content.isShown())drawLayer(content);
        capture.restoreToCount(saved);
        sample.getPixels(pixels,0,sw,0,0,sw,sh);
        if(java.util.Arrays.equals(lastSample,pixels)){scheduleFrame();return;}
        lastSample=pixels.clone();
        final int[] input=pixels.clone();final int[] scratch=new int[input.length];
        final int width=sw,height=sh,ticket=revision,viewHeight=h,extra=overscan;
        final int radius=Math.max(1,Math.round(20*getResources().getDisplayMetrics().density*scale));
        busy=true;
        try{blurIO.execute(()->{
            for(int pass=0;pass<2;pass++){horizontal(input,scratch,width,height,radius);vertical(input,scratch,width,height,radius);}
            for(int y=0;y<height;y++){
                float pos=Math.max(0,Math.min(1,((y+.5f)*(viewHeight+extra)/height-extra)/viewHeight));
                float t=Math.max(0,Math.min(1,(pos-.025f)/.72f));
                int alpha=Math.round(235*t*t*(3-2*t));
                for(int x=0;x<width;x++){int i=y*width+x;input[i]=(input[i]&0xffffff)|(alpha<<24);}
            }
            post(()->{
                busy=false;if(ticket==revision&&blurred!=null&&isAttachedToWindow()){
                    blurred.setPixels(input,0,width,0,0,width,height);invalidate();
                }
                scheduleFrame();
            });
        });}catch(java.util.concurrent.RejectedExecutionException ignored){busy=false;}
    }
    private void drawLayer(View layer){
        int state=capture.save();try{layer.getLocationInWindow(location);capture.translate(location[0]-sceneLocation[0],location[1]-sceneLocation[1]);layer.draw(capture);}catch(RuntimeException unsupported){/* Hardware-only content may not support software sampling. */}finally{capture.restoreToCount(state);}
    }
    private void scheduleFrame(){
        if(isShown()&&getWindowVisibility()==VISIBLE&&hasWindowFocus()&&(includeContent||android.animation.ValueAnimator.areAnimatorsEnabled()))postInvalidateDelayed(FRAME_MS);
    }
    @Override protected void onWindowVisibilityChanged(int visibility){super.onWindowVisibilityChanged(visibility);if(visibility==VISIBLE)invalidate();else release();}
    @Override public void onWindowFocusChanged(boolean focused){super.onWindowFocusChanged(focused);if(focused)invalidate();}
    @Override protected void onDetachedFromWindow(){release();blurIO.shutdownNow();super.onDetachedFromWindow();}
}
