package fun.nightwell.music;
import android.graphics.Color;
import android.graphics.drawable.GradientDrawable;
import android.os.Build;
import android.view.View;
import android.view.Window;
import android.view.WindowManager;
import java.util.function.Consumer;
/** A single rounded, contrast-safe sheet, with blur behind the whole window when available. */
final class NightwellGlass {
    private NightwellGlass(){}
    static void install(Window window,View shell,int radius){
        float density=shell.getResources().getDisplayMetrics().density;
        int corner=Math.round(radius*density);
        window.setBackgroundDrawableResource(android.R.color.transparent);
        Consumer<Boolean> update=enabled->{
            shell.setBackground(NightwellMaterial.sheet(shell.getContext(),radius));shell.setClipToOutline(true);
            window.setDimAmount(enabled?.52f:.62f);
            if(Build.VERSION.SDK_INT>=31){WindowManager.LayoutParams attrs=window.getAttributes();if(enabled){attrs.flags|=WindowManager.LayoutParams.FLAG_BLUR_BEHIND;attrs.setBlurBehindRadius(Math.round(24*density));}else{attrs.flags&=~WindowManager.LayoutParams.FLAG_BLUR_BEHIND;attrs.setBlurBehindRadius(0);}window.setAttributes(attrs);}
        };
        if(Build.VERSION.SDK_INT<31){update.accept(false);return;}
        WindowManager manager=shell.getContext().getSystemService(WindowManager.class);if(manager==null){update.accept(false);return;}
        update.accept(manager.isCrossWindowBlurEnabled());
        shell.addOnAttachStateChangeListener(new View.OnAttachStateChangeListener(){
            boolean listening;
            @Override public void onViewAttachedToWindow(View v){if(!listening){listening=true;manager.addCrossWindowBlurEnabledListener(update);}}
            @Override public void onViewDetachedFromWindow(View v){if(listening){listening=false;manager.removeCrossWindowBlurEnabledListener(update);}}
        });
    }
}
