package fun.nightwell.music;
import android.content.Context;
import android.view.MotionEvent;
import android.widget.FrameLayout;
final class NightwellHomeStage extends FrameLayout{
    private final Runnable configure;private float startX,startY;private boolean captured;
    NightwellHomeStage(Context context,Runnable configure){super(context);this.configure=configure;setClickable(true);}
    private boolean upward(MotionEvent e){float dx=e.getX()-startX,dy=e.getY()-startY;return dy < -24*getResources().getDisplayMetrics().density && -dy>Math.abs(dx)*1.5f;}
    @Override public boolean onInterceptTouchEvent(MotionEvent e){
        if(e.getActionMasked()==MotionEvent.ACTION_DOWN){startX=e.getX();startY=e.getY();captured=false;}
        if(e.getActionMasked()==MotionEvent.ACTION_MOVE&&upward(e)){captured=true;return true;}return super.onInterceptTouchEvent(e);
    }
    @Override public boolean onTouchEvent(MotionEvent e){
        switch(e.getActionMasked()){
            case MotionEvent.ACTION_DOWN:startX=e.getX();startY=e.getY();captured=false;return true;
            case MotionEvent.ACTION_MOVE:if(upward(e))captured=true;return true;
            case MotionEvent.ACTION_UP:if(captured&&startY-e.getY()>65*getResources().getDisplayMetrics().density)configure.run();captured=false;return true;
            case MotionEvent.ACTION_CANCEL:captured=false;return true;default:return true;
        }
    }
}
