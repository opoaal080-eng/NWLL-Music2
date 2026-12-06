package fun.nightwell.music;
import android.graphics.drawable.GradientDrawable;
import android.view.View;
final class NativeSurfaceDrawable extends GradientDrawable{
    NativeSurfaceDrawable(View view,float corners){super(Orientation.TL_BR,NightwellMaterial.cardColors(view.getContext()));setCornerRadius(Math.max(0,corners)*view.getResources().getDisplayMetrics().density);}
}
