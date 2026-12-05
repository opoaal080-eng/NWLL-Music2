package fun.nightwell.music;
import android.content.Context;
import android.graphics.*;
import android.view.View;

/** Small outline icons for the iPhone-style navigation panel. */
final class NavigationMenuIcon extends View {
    private final String kind;
    private final int color;
    private final Paint paint=new Paint(Paint.ANTI_ALIAS_FLAG);
    NavigationMenuIcon(Context context,String kind,int color){super(context);this.kind=kind;this.color=color;setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO);}
    @Override protected void onDraw(Canvas c){
        super.onDraw(c);c.save();float size=Math.min(getWidth(),getHeight());c.translate((getWidth()-size)/2,(getHeight()-size)/2);c.scale(size/24,size/24);
        paint.setColor(color);paint.setStyle(Paint.Style.STROKE);paint.setStrokeWidth(1.6f);paint.setStrokeCap(Paint.Cap.ROUND);paint.setStrokeJoin(Paint.Join.ROUND);Path p=new Path();
        switch(kind){
            case "home":p.moveTo(3,11);p.lineTo(12,3);p.lineTo(21,11);p.moveTo(5,10);p.lineTo(5,21);p.lineTo(10,21);p.lineTo(10,15);p.lineTo(14,15);p.lineTo(14,21);p.lineTo(19,21);p.lineTo(19,10);break;
            case "search":c.drawCircle(10,10,6,paint);c.drawLine(15,15,21,21,paint);break;
            case "heart":p.moveTo(12,21);p.cubicTo(-5,10,5,-3,12,6);p.cubicTo(19,-3,29,10,12,21);break;
            case "list":for(int y=6;y<=18;y+=6){c.drawCircle(4,y,.7f,paint);c.drawLine(9,y,21,y,paint);}break;
            case "wave":p.moveTo(2,12);p.lineTo(5,12);p.lineTo(8,5);p.lineTo(12,19);p.lineTo(15,8);p.lineTo(18,12);p.lineTo(22,12);break;
            case "history":c.drawArc(3,3,21,21,-45,305,false,paint);p.moveTo(3,4);p.lineTo(3,10);p.lineTo(9,10);p.moveTo(12,6);p.lineTo(12,12);p.lineTo(16,14);break;
            case "download":p.moveTo(12,3);p.lineTo(12,15);p.moveTo(8,11);p.lineTo(12,15);p.lineTo(16,11);p.moveTo(4,15);p.lineTo(4,21);p.lineTo(20,21);p.lineTo(20,15);break;
            case "sparkles":p.moveTo(10,3);p.lineTo(12,9);p.lineTo(18,11);p.lineTo(12,13);p.lineTo(10,19);p.lineTo(8,13);p.lineTo(2,11);p.lineTo(8,9);p.close();c.drawLine(19,3,19,7,paint);c.drawLine(17,5,21,5,paint);break;
            case "stats":c.drawRoundRect(3,13,7,21,1,1,paint);c.drawRoundRect(10,7,14,21,1,1,paint);c.drawRoundRect(17,3,21,21,1,1,paint);break;
            case "star":for(int i=0;i<10;i++){double a=-Math.PI/2+i*Math.PI/5;float r=i%2==0?10:4.5f;float x=12+(float)Math.cos(a)*r,y=12+(float)Math.sin(a)*r;if(i==0)p.moveTo(x,y);else p.lineTo(x,y);}p.close();break;
            case "settings":c.drawCircle(12,12,6.5f,paint);c.drawCircle(12,12,2.5f,paint);for(int i=0;i<8;i++){double a=i*Math.PI/4;c.drawLine(12+(float)Math.cos(a)*7,12+(float)Math.sin(a)*7,12+(float)Math.cos(a)*9.5f,12+(float)Math.sin(a)*9.5f,paint);}break;
            case "lyrics":c.drawRoundRect(3,3,21,17,4,4,paint);p.moveTo(6,17);p.lineTo(6,21);p.lineTo(11,17);c.drawLine(7,8,17,8,paint);c.drawLine(7,12,15,12,paint);break;
            case "queue":for(int y=6;y<=18;y+=6){c.drawCircle(4,y,.8f,paint);c.drawLine(8,y,21,y,paint);}break;
            case "shield":p.moveTo(12,2);p.lineTo(21,6);p.lineTo(20,14);p.quadTo(18,19,12,22);p.quadTo(6,19,4,14);p.lineTo(3,6);p.close();c.drawRoundRect(9,10,15,16,1,1,paint);c.drawArc(10,6,14,12,180,180,false,paint);break;
            case "palette":c.drawOval(3,3,21,21,paint);c.drawCircle(8,8,1,paint);c.drawCircle(15,7,1,paint);c.drawCircle(17,12,1,paint);p.moveTo(7,17);p.cubicTo(7,13,13,14,12,20);break;
            case "info":c.drawCircle(12,12,9,paint);paint.setStyle(Paint.Style.FILL);c.drawCircle(12,7.4f,1.15f,paint);paint.setStyle(Paint.Style.STROKE);c.drawLine(12,10.7f,12,17,paint);break;
            case "sound":for(int i=0;i<3;i++){float x=5+i*7,y=i==1?8:15;c.drawLine(x,3,x,y-2,paint);c.drawLine(x,y+2,x,21,paint);c.drawCircle(x,y,2,paint);}break;
            case "sliders":for(int i=0;i<3;i++){float y=5+i*7,x=i==1?15:8;c.drawLine(3,y,x-2,y,paint);c.drawLine(x+2,y,21,y,paint);c.drawCircle(x,y,2,paint);}break;
            case "chat":c.drawRoundRect(2,3,17,14,4,4,paint);p.moveTo(6,14);p.lineTo(6,18);p.lineTo(10,14);c.drawArc(8,7,22,20,-90,190,false,paint);p.moveTo(18,19);p.lineTo(21,22);p.lineTo(21,15);break;
            case "check":c.drawCircle(12,12,9,paint);p.moveTo(7,12);p.lineTo(10.5f,15.5f);p.lineTo(17,8);break;
            case "lock":c.drawRoundRect(5,10,19,21,3,3,paint);c.drawArc(8,2,16,15,180,180,false,paint);c.drawCircle(12,15,1,paint);break;
            case "clock":c.drawCircle(12,12,9,paint);p.moveTo(12,6);p.lineTo(12,12);p.lineTo(16,14);break;
            case "file":p.moveTo(6,2);p.lineTo(14,2);p.lineTo(20,8);p.lineTo(20,22);p.lineTo(6,22);p.close();p.moveTo(14,2);p.lineTo(14,8);p.lineTo(20,8);break;
            case "mail":c.drawRoundRect(3,5,21,19,2,2,paint);p.moveTo(3,6);p.lineTo(12,13);p.lineTo(21,6);break;
            default:c.drawCircle(12,7,4,paint);p.moveTo(4,21);p.cubicTo(4,11,20,11,20,21);break;
        }
        c.drawPath(p,paint);c.restore();
    }
}
