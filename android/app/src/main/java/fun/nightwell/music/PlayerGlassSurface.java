package fun.nightwell.music;
import android.content.Context;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.StateListDrawable;

/** Translucent player chrome. The underlying artwork remains visible, like iOS glass. */
final class PlayerGlassSurface extends StateListDrawable{
    PlayerGlassSurface(Context c,int radius){addState(new int[]{android.R.attr.state_pressed},shape(c,radius,true));addState(new int[]{},shape(c,radius,false));}
    private static GradientDrawable shape(Context c,int r,boolean pressed){
        String theme=NightwellMaterial.theme(c);
        int[] colors;
        if("terminal".equals(theme))colors=NightwellMaterial.controlColors(c,pressed);
        else if("vice".equals(theme))colors=pressed?new int[]{0x99483368,0x77312049}:new int[]{0x55483368,0x33231a38};
        else if("winter".equals(theme))colors=pressed?new int[]{0x99505f52,0x77314038}:new int[]{0x55485c4b,0x33314038};
        else colors=pressed?new int[]{0x70ffffff,0x33ffffff}:new int[]{0x30ffffff,0x12ffffff};
        GradientDrawable d=NightwellMaterial.shape(c,colors,r);
        if("vice".equals(theme))d.setStroke(Math.max(1,Math.round(c.getResources().getDisplayMetrics().density)),0xaaff30a8);
        return d;
    }
}
