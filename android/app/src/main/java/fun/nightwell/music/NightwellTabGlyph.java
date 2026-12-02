package fun.nightwell.music;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Path;
import android.view.View;
import android.widget.TextView;

/** Independently drawn, font-independent counterparts of the iOS tab glyphs. */
final class NightwellTabGlyph extends TextView {
    private final String kind;
    private final Paint ink=new Paint(Paint.ANTI_ALIAS_FLAG);
    NightwellTabGlyph(Context context,String kind){
        super(context);
        this.kind=kind;
        setIncludeFontPadding(false);
        setWillNotDraw(false);
        setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_YES);
    }
    @Override protected void drawableStateChanged(){
        super.drawableStateChanged();
        invalidate();
    }
    @Override protected void onDraw(Canvas c){
        float density=getResources().getDisplayMetrics().density;
        boolean landscape=getResources().getConfiguration().orientation==2;
        float size=(landscape?20f:23f)*density*(isSelected()?1.055f:1f);
        size=Math.min(size,Math.min(getWidth(),getHeight()));
        if(size<=0)return;
        c.save();
        c.translate((getWidth()-size)/2f,(getHeight()-size)/2f+(landscape?2:4)*density);
        c.scale(size/24f,size/24f);
        ink.setColor(getCurrentTextColor());
        ink.setStrokeCap(Paint.Cap.ROUND);
        ink.setStrokeJoin(Paint.Join.ROUND);
        ink.setStrokeWidth(isSelected()?2.0f:1.65f);
        ink.setStyle(Paint.Style.STROKE);
        Path p=new Path();
        switch(kind){
            case "home":
                p.moveTo(2.4f,11.3f);p.lineTo(12,2.7f);p.lineTo(21.6f,11.3f);
                p.moveTo(5.1f,9.5f);p.lineTo(5.1f,20.9f);p.lineTo(10,20.9f);
                p.lineTo(10,14.4f);p.lineTo(14,14.4f);p.lineTo(14,20.9f);
                p.lineTo(18.9f,20.9f);p.lineTo(18.9f,9.5f);
                if(isSelected()){
                    p.reset();p.moveTo(2,11);p.lineTo(12,2);p.lineTo(22,11);
                    p.lineTo(19,11);p.lineTo(19,21);p.lineTo(14,21);p.lineTo(14,14);
                    p.lineTo(10,14);p.lineTo(10,21);p.lineTo(5,21);p.lineTo(5,11);p.close();
                    ink.setStyle(Paint.Style.FILL);
                }
                break;
            case "search":
                c.drawCircle(9.8f,9.8f,6.6f,ink);
                c.drawLine(14.7f,14.7f,21,21,ink);
                break;
            case "library":
                c.drawLine(3,5,10,5,ink);
                c.drawLine(3,10,10,10,ink);
                c.drawLine(3,15,8,15,ink);
                p.moveTo(15,17);p.lineTo(15,5.4f);p.lineTo(21,3.8f);p.lineTo(21,14.5f);
                c.drawPath(p,ink);p.reset();
                ink.setStyle(Paint.Style.FILL);
                c.drawOval(10,15.2f,15.8f,19.5f,ink);
                c.drawOval(16.1f,12.7f,21.8f,17.1f,ink);
                break;
            case "star":
                for(int i=0;i<10;i++){
                    double angle=-Math.PI/2+i*Math.PI/5;
                    float radius=i%2==0?10:4.7f;
                    float x=12+(float)Math.cos(angle)*radius,y=12+(float)Math.sin(angle)*radius;
                    if(i==0)p.moveTo(x,y);else p.lineTo(x,y);
                }
                p.close();break;
        }
        c.drawPath(p,ink);
        c.restore();
    }
}
