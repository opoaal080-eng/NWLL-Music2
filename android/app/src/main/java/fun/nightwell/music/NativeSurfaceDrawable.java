package fun.nightwell.music;
import android.graphics.drawable.GradientDrawable;
import android.view.View;
/** Shared low-contrast glass card with its requested corner geometry. */
final class NativeSurfaceDrawable extends GradientDrawable{
    NativeSurfaceDrawable(View view,float corners){
        super(Orientation.TL_BR,new int[]{0x28ffffff,0x15ffffff,0x0bffffff});
        float density=view.getResources().getDisplayMetrics().density;
        setCornerRadius(Math.max(0,corners)*density);
        setStroke(Math.max(1,Math.round(density)),0x13ffffff);
    }
}
