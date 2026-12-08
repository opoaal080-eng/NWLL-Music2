package fun.nightwell.music;
import android.content.Context;
import android.graphics.*;
import android.widget.TextView;

/** Vector controls keep the same shape on every Android font and display scale. */
final class NativeIconButton extends TextView {
    private final Paint ink=new Paint(Paint.ANTI_ALIAS_FLAG);
    NativeIconButton(Context c){super(c);setSingleLine(true);setHorizontallyScrolling(false);setIncludeFontPadding(false);setWillNotDraw(false);}
    static boolean isIcon(String s){return s.matches("[▶Ⅱ⌕☰⋯♡♥⇄↻⌄×‹›⚙⊖⇅]|\\|‹|›\\|")||s.equals("⇄✦")||s.equals("↻1")||s.equals("⊖1");}
    @Override protected void onDraw(Canvas canvas){
        String symbol=getText().toString();if(!isIcon(symbol)){super.onDraw(canvas);return;}
        float size=Math.min(Math.min(getWidth(),getHeight())*.78f,getTextSize());
        canvas.save();canvas.translate(getScrollX(),getScrollY());canvas.translate((getWidth()-size)/2,(getHeight()-size)/2);canvas.scale(size/24,size/24);
        ink.setColor(getCurrentTextColor());ink.setStrokeWidth(1.8f);ink.setStrokeCap(Paint.Cap.ROUND);ink.setStrokeJoin(Paint.Join.ROUND);ink.setStyle(Paint.Style.STROKE);
        Path p=new Path();
        switch(symbol){
            case "▶":p.moveTo(6,3);p.quadTo(6,1.8f,7.5f,2.7f);p.lineTo(21,10.8f);p.quadTo(23,12,21,13.2f);p.lineTo(7.5f,21.3f);p.quadTo(6,22.2f,6,21);p.close();ink.setStyle(Paint.Style.FILL);canvas.drawPath(p,ink);break;
            case "Ⅱ":canvas.drawLine(8,4,8,20,ink);canvas.drawLine(16,4,16,20,ink);break;
            case "⌕":canvas.drawCircle(10,10,7,ink);canvas.drawLine(15,15,22,22,ink);break;
            case "☰":for(int y=5;y<=19;y+=7)canvas.drawLine(3,y,21,y,ink);break;
            case "⋯":ink.setStyle(Paint.Style.FILL);for(int x=4;x<=20;x+=8)canvas.drawCircle(x,12,1.8f,ink);break;
            case "⇅":canvas.drawLine(7,21,7,3,ink);canvas.drawLine(3,7,7,3,ink);canvas.drawLine(7,3,11,7,ink);canvas.drawLine(17,3,17,21,ink);canvas.drawLine(13,17,17,21,ink);canvas.drawLine(17,21,21,17,ink);break;
            case "‹":canvas.drawLine(15,4,7,12,ink);canvas.drawLine(7,12,15,20,ink);break;
            case "›":canvas.drawLine(9,4,17,12,ink);canvas.drawLine(17,12,9,20,ink);break;
            case "⚙":canvas.drawCircle(12,12,3,ink);for(int i=0;i<8;i++){double angle=i*Math.PI/4;float x=(float)Math.cos(angle),y=(float)Math.sin(angle);canvas.drawLine(12+x*7,12+y*7,12+x*10,12+y*10,ink);}canvas.drawCircle(12,12,7,ink);break;
            case "⊖1":case "⊖":p.moveTo(6,4);p.lineTo(3,4);p.lineTo(3,14);p.lineTo(6,14);p.close();p.moveTo(6,5);p.lineTo(16,3);p.quadTo(19,3,19,6);p.lineTo(21,12);p.quadTo(21,15,18,15);p.lineTo(13,15);p.lineTo(14,19);p.quadTo(14,23,11,21);p.lineTo(6,14);p.close();if(symbol.equals("⊖1"))ink.setStyle(Paint.Style.FILL);canvas.drawPath(p,ink);break;
            case "⌄":canvas.drawLine(4,8,12,16,ink);canvas.drawLine(12,16,20,8,ink);break;
            case "×":canvas.drawLine(5,5,19,19,ink);canvas.drawLine(5,19,19,5,ink);break;
            case "♡":case "♥":p.moveTo(12,21);p.cubicTo(-8,9,6,-4,12,6);p.cubicTo(18,-4,32,9,12,21);if(symbol.equals("♥"))ink.setStyle(Paint.Style.FILL);canvas.drawPath(p,ink);break;
            case "|‹":canvas.drawLine(4,4,4,20,ink);p.moveTo(20,4);p.lineTo(6,12);p.lineTo(20,20);p.close();canvas.drawPath(p,ink);break;
            case "›|":canvas.drawLine(20,4,20,20,ink);p.moveTo(4,4);p.lineTo(18,12);p.lineTo(4,20);p.close();canvas.drawPath(p,ink);break;
            case "↻1":ink.setStyle(Paint.Style.FILL);ink.setTextSize(9);ink.setTextAlign(Paint.Align.CENTER);canvas.drawText("1",12,15,ink);ink.setStyle(Paint.Style.STROKE);
            case "↻":p.moveTo(4,8);p.cubicTo(7,1,19,1,21,10);p.lineTo(21,4);p.moveTo(21,10);p.lineTo(15,10);p.moveTo(20,16);p.cubicTo(17,23,5,23,3,14);p.lineTo(3,20);p.moveTo(3,14);p.lineTo(9,14);canvas.drawPath(p,ink);break;
            case "⇄✦":case "⇄":
                boolean smart=symbol.equals("⇄✦");
                if(smart){canvas.save();canvas.scale(.83f,.83f,0,24);}
                p.moveTo(3,5);p.cubicTo(12,5,12,19,21,19);p.moveTo(17,15);p.lineTo(21,19);p.lineTo(17,23);
                p.moveTo(3,19);p.cubicTo(7,19,9,16,10.5f,14);p.moveTo(13.5f,10);p.cubicTo(16,6,18,5,21,5);p.moveTo(17,1);p.lineTo(21,5);p.lineTo(17,9);canvas.drawPath(p,ink);
                if(smart){canvas.restore();ink.setStyle(Paint.Style.FILL);Path star=new Path();star.moveTo(20,0);star.quadTo(20.8f,3.8f,24,4);star.quadTo(20.8f,4.2f,20,8);star.quadTo(19.2f,4.2f,16,4);star.quadTo(19.2f,3.8f,20,0);star.close();canvas.drawPath(star,ink);}
                break;
        }
        canvas.restore();
    }
}
