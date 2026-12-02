package fun.nightwell.music;

import android.graphics.Color;
import android.graphics.drawable.GradientDrawable;
import android.os.Build;
import android.view.View;
import android.view.Window;
import android.view.WindowManager;
import java.util.function.Consumer;

/** Real cross-window blur where Android supports it, readable opaque fallback otherwise. */
final class NightwellGlass {
    private NightwellGlass(){}
    static void install(Window window,View shell,int radius){
        float density=shell.getResources().getDisplayMetrics().density;
        int corner=Math.round(radius*density);
        shell.setBackgroundColor(Color.TRANSPARENT);
        Consumer<Boolean> update=enabled->{
            GradientDrawable material=new GradientDrawable(GradientDrawable.Orientation.TL_BR,enabled?new int[]{0xc02e3036,0xb0191b21,0xc0121318}:new int[]{0xff26282e,0xff1a1b21,0xff14151a});
            material.setCornerRadius(corner);material.setStroke(Math.max(1,Math.round(density)),0x20ffffff);
            window.setBackgroundDrawable(material);window.setDimAmount(enabled?.26f:.42f);
            if(Build.VERSION.SDK_INT>=31)window.setBackgroundBlurRadius(enabled?Math.round(36*density):0);
        };
        if(Build.VERSION.SDK_INT<31){update.accept(false);return;}
        WindowManager manager=shell.getContext().getSystemService(WindowManager.class);
        if(manager==null){update.accept(false);return;}
        update.accept(manager.isCrossWindowBlurEnabled());
        shell.addOnAttachStateChangeListener(new View.OnAttachStateChangeListener(){
            boolean listening;
            @Override public void onViewAttachedToWindow(View v){if(!listening){listening=true;manager.addCrossWindowBlurEnabledListener(update);}}
            @Override public void onViewDetachedFromWindow(View v){if(listening){listening=false;manager.removeCrossWindowBlurEnabledListener(update);}}
        });
        if(shell.isAttachedToWindow()){
            // install normally runs before show; the initial material is valid
            // even if the caller has already attached the view.
            update.accept(manager.isCrossWindowBlurEnabled());
        }
    }
}
