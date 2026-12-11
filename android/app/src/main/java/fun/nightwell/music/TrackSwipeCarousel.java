package fun.nightwell.music;
import android.animation.ValueAnimator;
import android.content.Context;
import android.graphics.*;
import android.view.*;
import android.view.animation.DecelerateInterpolator;
import android.widget.FrameLayout;
import org.json.JSONObject;

/** Finger-tracked carousel. The committed target is the exact visible adjacent track. */
final class TrackSwipeCarousel extends FrameLayout{
    interface Source{String active();JSONObject adjacent(int direction);View page(JSONObject track);boolean commit(String from,String to,int direction);void tap();void dismiss();void swipeUp();}
    private final Source source;
    private final View current;
    private final boolean expanded;
    private final float density,gap;
    private final TrackSwipeInteraction interaction=new TrackSwipeInteraction();
    private final Paint mask=new Paint(Paint.ANTI_ALIAS_FLAG);
    private View previous,next;
    private String from="",previousId="",nextId="";
    private float downX,downY,offset;
    private boolean committing,ignore,down;
    private int pointer=-1,generation;
    private VelocityTracker velocity;
    private ValueAnimator animation;
    TrackSwipeCarousel(Context c,View current,Source source,boolean expanded){super(c);this.current=current;this.source=source;this.expanded=expanded;density=getResources().getDisplayMetrics().density;gap=12*density;setClipChildren(true);setClipToPadding(true);setClickable(true);addView(current,new FrameLayout.LayoutParams(-1,-1));}
    boolean isCommitting(){return committing;}
    private void begin(MotionEvent e){if(committing)return;cancelAnimation();clearNeighbors();interaction.reset();ignore=false;down=true;pointer=e.getPointerId(0);downX=e.getX();downY=e.getY();from=source.active();if(velocity!=null)velocity.recycle();velocity=VelocityTracker.obtain();velocity.addMovement(e);}
    private void neighbors(){
        if(previous==null&&previousId.isEmpty()){JSONObject t=source.adjacent(-1);if(t!=null){previousId=t.optString("id");previous=source.page(t);previous.setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS);addView(previous,0,new FrameLayout.LayoutParams(-1,-1));}}
        if(next==null&&nextId.isEmpty()){JSONObject t=source.adjacent(1);if(t!=null){nextId=t.optString("id");next=source.page(t);next.setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS);addView(next,new FrameLayout.LayoutParams(-1,-1));}}
    }
    private void clearNeighbors(){if(previous!=null)removeView(previous);if(next!=null)removeView(next);previous=null;next=null;previousId="";nextId="";setOffset(0);}
    private void setOffset(float x){offset=x;current.setTranslationX(x);float width=Math.max(1,getWidth()),reveal=Math.min(1,Math.abs(x)/Math.max(1,width*.27f));if(previous!=null){previous.setTranslationX(x-width-gap);previous.setAlpha(x>0?reveal:0);}if(next!=null){next.setTranslationX(x+width+gap);next.setAlpha(x<0?reveal:0);}invalidate();}
    private boolean track(MotionEvent event){int index=event.findPointerIndex(pointer);if(index<0||ignore||!from.equals(source.active()))return false;float x=event.getX(index)-downX,y=event.getY(index)-downY;if(!interaction.isTracking()&&(Math.abs(x)<12*density||Math.abs(x)<=Math.abs(y)*1.12))return false;
        neighbors();Double value=interaction.update(x/density,y/density,getWidth()/density,gap/density,previous!=null,next!=null);if(value==null)return false;getParent().requestDisallowInterceptTouchEvent(true);setOffset((float)(value*density));return true;
    }
    @Override public boolean onInterceptTouchEvent(MotionEvent e){
        switch(e.getActionMasked()){
            case MotionEvent.ACTION_DOWN:if(committing)return true;begin(e);return false;
            case MotionEvent.ACTION_MOVE:if(committing)return true;if(velocity!=null)velocity.addMovement(e);return track(e);
            case MotionEvent.ACTION_UP:case MotionEvent.ACTION_CANCEL:if(!interaction.isTracking()){down=false;recycleVelocity();}return false;
            default:return committing;
        }
    }
    @Override public boolean onTouchEvent(MotionEvent e){
        if(committing)return true;
        switch(e.getActionMasked()){
            case MotionEvent.ACTION_DOWN:if(!down)begin(e);return true;
            case MotionEvent.ACTION_MOVE:if(velocity!=null)velocity.addMovement(e);track(e);return true;
            case MotionEvent.ACTION_POINTER_DOWN:
            case MotionEvent.ACTION_POINTER_UP:ignore=true;interaction.reset();settleBack();return true;
            case MotionEvent.ACTION_CANCEL:down=false;interaction.reset();recycleVelocity();settleBack();return true;
            case MotionEvent.ACTION_UP:
                int index=e.findPointerIndex(pointer);float dx=index<0?0:e.getX(index)-downX,dy=index<0?0:e.getY(index)-downY;
                boolean tracked=interaction.isTracking();float vx=0;if(velocity!=null){velocity.addMovement(e);velocity.computeCurrentVelocity(1000);vx=velocity.getXVelocity(pointer);}recycleVelocity();down=false;
                int direction=ignore||!from.equals(source.active())?0:interaction.finish(dx/density,(dx+vx*.18f)/density,getWidth()/density,previous!=null,next!=null);
                if(direction!=0){String target=direction>0?nextId:previousId;committing=true;int token=++generation;animateTo(-direction*(getWidth()+gap),240,()->{if(token!=generation)return;if(!source.commit(from,target,direction)){committing=false;settleBack();return;}postDelayed(()->{if(token==generation&&committing){committing=false;settleBack();}},8000);});}
                else{interaction.reset();settleBack();if(!tracked&&!ignore&&index>=0&&from.equals(source.active())){
                    int vertical=expanded?PlayerSwipeUpAction.vertical(dx/density,dy/density,false):0;
                    if(vertical>0)source.dismiss();else if(vertical<0)source.swipeUp();
                    else if(Math.abs(dx)<12*density&&Math.abs(dy)<12*density)performClick();
                }}return true;
            default:return true;
        }
    }
    @Override public boolean performClick(){super.performClick();source.tap();return true;}
    private void recycleVelocity(){if(velocity!=null){velocity.recycle();velocity=null;}}
    private void cancelAnimation(){if(animation!=null){animation.removeAllListeners();animation.removeAllUpdateListeners();animation.cancel();animation=null;}}
    private void animateTo(float to,long duration,Runnable done){cancelAnimation();if(!ValueAnimator.areAnimatorsEnabled()||Math.abs(offset-to)<.5f){setOffset(to);done.run();return;}
        animation=ValueAnimator.ofFloat(offset,to);animation.setDuration(duration);animation.setInterpolator(new DecelerateInterpolator(1.7f));animation.addUpdateListener(a->setOffset((float)a.getAnimatedValue()));animation.addListener(new android.animation.AnimatorListenerAdapter(){@Override public void onAnimationEnd(android.animation.Animator a){animation=null;done.run();}});animation.start();}
    private void settleBack(){animateTo(0,280,()->clearNeighbors());}
    void resetForTrackChange(){generation++;committing=false;ignore=down;interaction.reset();cancelAnimation();clearNeighbors();}
    @Override protected void onDetachedFromWindow(){generation++;committing=false;down=false;interaction.reset();cancelAnimation();recycleVelocity();super.onDetachedFromWindow();}
    @Override protected void dispatchDraw(Canvas canvas){
        if(Math.abs(offset)<.5f||getWidth()<=0){super.dispatchDraw(canvas);return;}
        float w=getWidth(),h=getHeight(),reveal=Math.min(1,Math.abs(offset)/Math.max(1,w*.22f));int edge=((int)(255*(1-reveal))<<24)|0x00ffffff;
        int layer=canvas.saveLayer(0,0,w,h,null);super.dispatchDraw(canvas);mask.setShader(new LinearGradient(0,0,w,0,new int[]{edge,Color.WHITE,Color.WHITE,edge},new float[]{0,.075f,.925f,1},Shader.TileMode.CLAMP));mask.setXfermode(new PorterDuffXfermode(PorterDuff.Mode.DST_IN));canvas.drawRect(0,0,w,h,mask);mask.setXfermode(null);mask.setShader(null);canvas.restoreToCount(layer);
    }
}
