package fun.nightwell.music;
import android.graphics.drawable.GradientDrawable;
import android.view.View;
final class NativeSurfaceDrawable extends GradientDrawable{
    NativeSurfaceDrawable(View view,float corners){super(Orientation.TL_BR,NightwellMaterial.cardColors(view.getContext()));float d=view.getResources().getDisplayMetrics().density;boolean terminal=TerminalAppearance.enabled(view.getContext());setCornerRadius(Math.max(0,terminal?Math.min(3,corners):corners)*d);if(terminal)setStroke(Math.max(1,Math.round(d)),TerminalAppearance.alpha(TerminalAppearance.accent(view.getContext()),80));}
}
