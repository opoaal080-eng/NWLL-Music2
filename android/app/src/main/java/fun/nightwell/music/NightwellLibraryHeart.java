package fun.nightwell.music;
import android.content.Context;
import android.graphics.*;
import android.view.View;
final class NightwellLibraryHeart extends View{
    private final Paint ink=new Paint(Paint.ANTI_ALIAS_FLAG);
    NightwellLibraryHeart(Context context){super(context);setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO);}
    @Override protected void onDraw(Canvas c){
        float size=Math.min(getWidth(),getHeight())*.87f;if(size<=0)return;c.save();c.translate((getWidth()-size)/2f,(getHeight()-size)/2f);c.scale(size/24,size/24);c.rotate(-8,12,12);
        Path p=new Path();p.moveTo(12,21);p.cubicTo(10,19,1,13,1,7.8f);p.cubicTo(1,1,8.5f,.5f,12,6);p.cubicTo(15.5f,.5f,23,1,23,7.8f);p.cubicTo(23,13,14,19,12,21);p.close();
        ink.setShader(new LinearGradient(2,2,22,22,new int[]{0xffebcaff,0xffba7af5,0xff6b45bf},null,Shader.TileMode.CLAMP));c.drawPath(p,ink);ink.setShader(null);c.restore();
    }
}
