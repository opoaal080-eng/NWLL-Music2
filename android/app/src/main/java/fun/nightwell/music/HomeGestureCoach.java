package fun.nightwell.music;

import android.content.Context;
import android.content.res.ColorStateList;
import android.graphics.*;
import android.graphics.drawable.GradientDrawable;
import android.view.*;
import android.widget.*;

/** In-app home gesture coach. Uses actual view coordinates; no separate window
 * or system bar background, and no touches are passed to playback controls. */
final class HomeGestureCoach extends FrameLayout {
    private final View underlying,home,play;
    private final Runnable next,dismiss,disable;
    private final int oldAccessibility;
    private final Paint paint=new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Path mask=new Path(),arrow=new Path();
    private final RectF target=new RectF(),homeRect=new RectF(),playRect=new RectF();
    private final int[] loc=new int[2],base=new int[2];
    private final ScrollView card;
    private final LinearLayout contents;
    private int step,tint;
    private float cardCenterX,cardCenterY;
    private boolean detached;
    private final ViewTreeObserver.OnGlobalLayoutListener anchorLayout=()->{
        if(!detached&&isShown()&&getWidth()>0){
            RectF old=new RectF(target);updateTarget();
            if(!old.equals(target)){requestLayout();invalidate();}
        }
    };
    HomeGestureCoach(Context context,View underlying,View home,View play,int step,Runnable next,Runnable dismiss,Runnable disable){
        super(context);this.underlying=underlying;this.home=home;this.play=play;this.next=next;this.dismiss=dismiss;this.disable=disable;
        oldAccessibility=underlying.getImportantForAccessibility();underlying.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS);
        setWillNotDraw(false);setClickable(true);setFocusable(true);setClipChildren(false);setClipToPadding(false);
        setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_YES);
        card=new ScrollView(context);card.setVerticalScrollBarEnabled(false);card.setFillViewport(false);card.setOverScrollMode(OVER_SCROLL_NEVER);
        contents=new LinearLayout(context);contents.setOrientation(LinearLayout.VERTICAL);
        card.addView(contents,new ScrollView.LayoutParams(-1,-2));addView(card,new FrameLayout.LayoutParams(-2,-2));
        step(step);
    }
    private int dp(float v){return Math.round(v*getResources().getDisplayMetrics().density);}
    private int alpha(int color,int a){return (color&0xffffff)|(a<<24);}
    private GradientDrawable shape(int color,float radius){GradientDrawable d=new GradientDrawable();d.setColor(color);d.setCornerRadius(dp(radius));return d;}
    private TextView label(String value,int sp,int color,boolean bold){
        TextView t=new TextView(getContext());t.setText(value);t.setTextSize(sp);t.setTextColor(color);t.setIncludeFontPadding(false);t.setGravity(Gravity.CENTER_VERTICAL);
        if(bold)t.setTypeface(Typeface.create("sans-serif-medium",Typeface.NORMAL));return t;
    }
    private void gap(LinearLayout parent,int n){parent.addView(new View(getContext()),new LinearLayout.LayoutParams(1,dp(n)));}
    private TextView button(String title,Runnable run,boolean filled){
        TextView t=label(title,14,Color.WHITE,true);t.setGravity(Gravity.CENTER);t.setMinHeight(dp(44));t.setPadding(dp(15),dp(8),dp(15),dp(8));
        if(filled){GradientDrawable bg=shape(0x28ffffff,22);bg.setStroke(Math.max(1,dp(.75f)),0x20ffffff);t.setBackground(bg);}
        t.setOnClickListener(v->run.run());t.setFocusable(true);return t;
    }
    void step(int value){
        step=value;tint="standard".equals(NightwellMaterial.theme(getContext()))?Color.WHITE:NightwellMaterial.progress(getContext());
        int[] colors=NightwellMaterial.sheetColors(getContext());
        GradientDrawable bg=NightwellMaterial.shape(getContext(),new int[]{alpha(colors[0],250),alpha(colors[1],250),alpha(colors[2],250)},28);
        bg.setStroke(Math.max(1,dp(.8f)),alpha(tint,63));card.setBackground(bg);card.setClipToOutline(true);card.setElevation(dp(8));
        contents.removeAllViews();int inset=dp(step==3?18:14);contents.setPadding(inset,inset,inset,inset);
        if(step==3){
            TextView eye=label("◉",29,tint,false);eye.setGravity(Gravity.CENTER);eye.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);contents.addView(eye,new LinearLayout.LayoutParams(-1,dp(34)));gap(contents,12);
            TextView title=label("Больше не показывать?",20,Color.WHITE,true);title.setGravity(Gravity.CENTER);contents.addView(title);gap(contents,12);
            TextView message=label("Можно отключить подсказки при следующих открытиях приложения.",14,0xc7ffffff,false);message.setGravity(Gravity.CENTER);contents.addView(message);gap(contents,12);
            contents.addView(button("Больше не показывать",disable,true),new LinearLayout.LayoutParams(-1,-2));gap(contents,4);
            contents.addView(button("Показывать снова",dismiss,false),new LinearLayout.LayoutParams(-1,-2));
        }else{
            LinearLayout header=new LinearLayout(getContext());header.setGravity(Gravity.CENTER_VERTICAL);
            TextView symbol=label(step==1?"✦":"≡",20,tint,true);symbol.setGravity(Gravity.CENTER);symbol.setBackground(shape(alpha(tint,23),17));symbol.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
            header.addView(symbol,new LinearLayout.LayoutParams(dp(34),dp(34)));
            TextView title=label(step==1?"Новая подборка":"Настройки подборки",17,Color.WHITE,true);title.setMaxLines(2);
            LinearLayout.LayoutParams tp=new LinearLayout.LayoutParams(0,-2,1);tp.leftMargin=dp(10);tp.rightMargin=dp(6);header.addView(title,tp);
            TextView count=label(step+"/2",11,0x85ffffff,true);header.addView(count,new LinearLayout.LayoutParams(-2,-2));contents.addView(header);gap(contents,10);
            TextView message=label(step==1?"Зажми кнопку воспроизведения, чтобы найти новую подборку.":"Свайпни вверх по главной, чтобы открыть настройки подборки.",14,0xcfffffff,false);
            message.setLineSpacing(dp(2),1);contents.addView(message);gap(contents,10);
            LinearLayout footer=new LinearLayout(getContext());footer.setGravity(Gravity.CENTER_VERTICAL);
            for(int i=1;i<=2;i++){View dot=new View(getContext());dot.setBackground(shape(alpha(tint,step==i?224:56),3));LinearLayout.LayoutParams p=new LinearLayout.LayoutParams(dp(step==i?17:5),dp(5));p.rightMargin=dp(6);footer.addView(dot,p);}
            footer.addView(new View(getContext()),new LinearLayout.LayoutParams(0,1,1));
            footer.addView(button(step==1?"Далее  →":"Понятно  →",next,true));contents.addView(footer);
        }
        requestLayout();invalidate();announceForAccessibility(step==1?"Новая подборка":step==2?"Настройки подборки":"Больше не показывать?");
    }
    private void rect(View v,RectF out){v.getLocationInWindow(loc);getLocationInWindow(base);out.set(loc[0]-base[0],loc[1]-base[1],loc[0]-base[0]+v.getWidth(),loc[1]-base[1]+v.getHeight());}
    private void updateTarget(){
        rect(home,homeRect);rect(play,playRect);target.setEmpty();
        if(step==3)return;
        if(step==1){target.set(playRect);target.inset(-dp(8),-dp(8));}
        else{
            RectF safe=new RectF(homeRect);safe.inset(dp(14),dp(8));
            boolean wide=getWidth()>getHeight();
            float w=dp(wide?48:56),h=dp(wide?86:100),right=playRect.right+dp(18),left=playRect.left-w-dp(18);
            float x=right+w<=safe.right?right:left>=safe.left?left:safe.centerX()-w/2;
            float y=Math.min(Math.max(safe.top,playRect.top+dp(8)),Math.max(safe.top,safe.bottom-h));
            target.set(x,y,x+w,y+h);if(!target.intersect(safe))target.setEmpty();
        }
        if(!target.intersect(0,0,getWidth(),getHeight()))target.setEmpty();
    }
    @Override protected void onMeasure(int ws,int hs){
        int w=MeasureSpec.getSize(ws),h=MeasureSpec.getSize(hs);setMeasuredDimension(w,h);
        boolean wide=w>h;int width=Math.max(1,Math.min(dp(wide?275:316),w-dp(36)));
        int maxHeight=Math.max(dp(80),h-underlying.getPaddingTop()-underlying.getPaddingBottom()-dp(24));
        card.measure(MeasureSpec.makeMeasureSpec(width,MeasureSpec.EXACTLY),MeasureSpec.makeMeasureSpec(maxHeight,MeasureSpec.AT_MOST));
    }
    private float clamp(float v,float low,float high){return Math.max(low,Math.min(Math.max(low,high),v));}
    @Override protected void onLayout(boolean changed,int l,int t,int r,int b){
        updateTarget();int w=getWidth(),h=getHeight(),cw=card.getMeasuredWidth(),ch=card.getMeasuredHeight();
        float safeTop=underlying.getPaddingTop()+dp(12),safeBottom=h-underlying.getPaddingBottom()-dp(12);
        float x=(w-cw)/2f,y=(safeTop+safeBottom-ch)/2f;
        if(step<3&&!target.isEmpty()){
            if(w>h){x=target.centerX()>=w/2f?dp(18):w-cw-dp(18);}
            else{
                float below=target.bottom+dp(26),above=target.top-ch-dp(30);
                y=below+ch<=safeBottom?below:above>=safeTop?above:clamp(y,safeTop,safeBottom-ch);
            }
        }
        x=clamp(x,dp(12),w-cw-dp(12));y=clamp(y,safeTop,safeBottom-ch);
        int px=Math.round(x),py=Math.round(y);card.layout(px,py,px+cw,py+ch);cardCenterX=px+cw/2f;cardCenterY=py+ch/2f;
    }
    @Override protected void onDraw(Canvas c){
        super.onDraw(c);float radius=step==1?Math.min(target.width(),target.height())/2:Math.min(dp(27),target.width()/2);
        mask.reset();mask.setFillType(Path.FillType.EVEN_ODD);mask.addRect(0,0,getWidth(),getHeight(),Path.Direction.CW);
        if(step<3&&!target.isEmpty())mask.addRoundRect(target,radius,radius,Path.Direction.CW);
        paint.setStyle(Paint.Style.FILL);paint.setColor(0xb3000000);c.drawPath(mask,paint);
        if(step<3&&!target.isEmpty()){
            boolean motion=android.animation.ValueAnimator.areAnimatorsEnabled();float pulse=motion?(float)((Math.sin(android.os.SystemClock.uptimeMillis()*.0042)+1)/2):.5f;
            paint.setStyle(Paint.Style.STROKE);paint.setColor(alpha(tint,(int)(32+38*pulse)));paint.setStrokeWidth(dp(6));c.drawRoundRect(target,radius,radius,paint);
            paint.setColor(alpha(tint,225));paint.setStrokeWidth(dp(1.4f));c.drawRoundRect(target,radius,radius,paint);
            if(step==1){
                float dx=cardCenterX-target.centerX(),dy=cardCenterY-target.centerY(),length=Math.max(1,(float)Math.hypot(dx,dy)),ux=dx/length,uy=dy/length;
                float ex=target.centerX()+ux*(radius+dp(5)),ey=target.centerY()+uy*(radius+dp(5));
                drawArrow(c,ex+ux*dp(23+pulse*7),ey+uy*dp(23+pulse*7),ex,ey);
            }else drawArrow(c,target.centerX(),target.bottom-dp(18)-dp(9)*pulse,target.centerX(),target.top+dp(22)-dp(9)*pulse);
            paint.setStyle(Paint.Style.FILL);if(motion&&isShown()&&!detached)postInvalidateDelayed(42);
        }
    }
    private void drawArrow(Canvas c,float sx,float sy,float ex,float ey){
        double angle=Math.atan2(ey-sy,ex-sx);float wing=dp(7);arrow.reset();arrow.moveTo(sx,sy);arrow.lineTo(ex,ey);
        arrow.moveTo(ex-wing*(float)Math.cos(angle-Math.PI/5),ey-wing*(float)Math.sin(angle-Math.PI/5));arrow.lineTo(ex,ey);arrow.lineTo(ex-wing*(float)Math.cos(angle+Math.PI/5),ey-wing*(float)Math.sin(angle+Math.PI/5));
        paint.setStrokeWidth(dp(1.8f));paint.setStrokeCap(Paint.Cap.ROUND);paint.setStrokeJoin(Paint.Join.ROUND);c.drawPath(arrow,paint);
    }
    @Override protected void onAttachedToWindow(){super.onAttachedToWindow();getViewTreeObserver().addOnGlobalLayoutListener(anchorLayout);}
    @Override protected void onDetachedFromWindow(){getViewTreeObserver().removeOnGlobalLayoutListener(anchorLayout);underlying.setImportantForAccessibility(oldAccessibility);super.onDetachedFromWindow();}
    void detach(){detached=true;underlying.setImportantForAccessibility(oldAccessibility);if(getParent() instanceof ViewGroup)((ViewGroup)getParent()).removeView(this);}
}
