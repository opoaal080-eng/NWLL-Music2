package fun.nightwell.music;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.LinearGradient;
import android.graphics.Shader;
import android.os.SystemClock;
import android.widget.SeekBar;

/** iOS GlassSlider counterpart: custom drawing with Android seek semantics retained. */
final class PreparingSeekBar extends SeekBar {
    private final Paint ink=new Paint(Paint.ANTI_ALIAS_FLAG);
    private boolean preparing,playerKnob;
    void setPlayerKnob(boolean value){playerKnob=value;invalidate();}
    private float prepared;

    PreparingSeekBar(Context context) {
        super(context);
        int inset=Math.round(11*getResources().getDisplayMetrics().density);
        setPadding(inset,0,inset,0);
        setSplitTrack(false);
        setWillNotDraw(false);
    }
    void setPreparation(boolean active, double fraction) {
        preparing = active;
        prepared = Double.isFinite(fraction)
            ? (float) Math.max(0, Math.min(1, fraction)) : 0f;
        setContentDescription(preparing
            ? "Подготовка следующего трека, " + Math.round(prepared * 100) + "%"
            : "Прогресс воспроизведения");
        invalidate();
    }
    @Override protected synchronized void onDraw(Canvas c) {
        float d=getResources().getDisplayMetrics().density;
        float left=getPaddingLeft(),right=getWidth()-getPaddingRight(),width=right-left;
        if(width<=0)return;
        float y=getHeight()/2f,h=(isPressed()?6:4)*d/2f;
        float position=Math.max(0f,Math.min(1f,getProgress()/(float)Math.max(1,getMax())));
        float buffered=Math.max(0f,Math.min(1f,getSecondaryProgress()/(float)Math.max(1,getMax())));
        ink.setShader(null);ink.setColor(0x21ffffff);c.drawRoundRect(left,y-h,right,y+h,h,h,ink);
        if(buffered>0){
            ink.setColor(0x5cffffff);c.drawRoundRect(left,y-h,left+width*buffered,y+h,h,h,ink);
        }else if(preparing&&isShown()&&android.animation.ValueAnimator.areAnimatorsEnabled()){
            c.save();c.clipRect(left,y-h,right,y+h);
            float stripe=Math.min(94*d,width*.38f);
            float x=left-stripe+(width+2*stripe)*(SystemClock.uptimeMillis()%1450)/1450f;
            ink.setShader(new LinearGradient(x,y,x+stripe,y,new int[]{0x00ffffff,0x7affffff,0x00ffffff},null,Shader.TileMode.CLAMP));
            c.drawRect(x,y-h,x+stripe,y+h,ink);ink.setShader(null);c.restore();
            postInvalidateDelayed(66);
        }
        if(position>0){
            int tint=NightwellMaterial.progress(getContext());ink.setShader(new LinearGradient(left,y,left+width*position,y,(tint&0x00ffffff)|0xa6000000,tint,Shader.TileMode.CLAMP));
            c.drawRoundRect(left,y-h,left+width*position,y+h,h,h,ink);ink.setShader(null);
        }
        ink.setColor(NightwellMaterial.progress(getContext()));
        c.drawCircle(left+position*width,y,(playerKnob?(isPressed()?4.6f:4f):(isPressed()?5.75f:5f))*d,ink);
    }
}
