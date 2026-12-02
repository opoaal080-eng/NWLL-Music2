package fun.nightwell.music;
import android.content.Context;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.StateListDrawable;
final class PlayerGlassSurface extends StateListDrawable{
    PlayerGlassSurface(Context c,int radius){addState(new int[]{android.R.attr.state_pressed},shape(c,radius,true));addState(new int[]{},shape(c,radius,false));}
    private static GradientDrawable shape(Context c,int r,boolean pressed){GradientDrawable d=NightwellMaterial.shape(c,NightwellMaterial.controlColors(c,pressed),r);if("vice".equals(NightwellMaterial.theme(c)))d.setStroke(Math.max(1,Math.round(c.getResources().getDisplayMetrics().density)),0xd9ff30a8);return d;}
}
