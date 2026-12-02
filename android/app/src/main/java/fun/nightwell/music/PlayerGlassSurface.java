package fun.nightwell.music;
import android.content.Context;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.StateListDrawable;
/** Clear circular material for primary playback; unlike field surfaces, retains the requested highlight. */
final class PlayerGlassSurface extends StateListDrawable{
    PlayerGlassSurface(Context c,int radius){int r=Math.round(radius*c.getResources().getDisplayMetrics().density);addState(new int[]{android.R.attr.state_pressed},shape(r,true));addState(new int[]{},shape(r,false));}
    private static GradientDrawable shape(int r,boolean pressed){GradientDrawable d=new GradientDrawable(GradientDrawable.Orientation.TL_BR,pressed?new int[]{0x80ffffff,0x33ffffff}:new int[]{0x45ffffff,0x1dffffff});d.setCornerRadius(r);d.setStroke(1,0x42ffffff);return d;}
}
