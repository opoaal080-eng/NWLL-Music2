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
            String theme=shell.getContext().getSharedPreferences("appearance",0).getString("nw-appearance-theme","standard");
            int[] colors="vice".equals(theme)?new int[]{0xff24162f,0xff191020,0xff111019}:"winter".equals(theme)?new int[]{0xff192622,0xff121b18,0xff111613}:new int[]{0xff242428,0xff19191d,0xff121215};
            GradientDrawable material=new GradientDrawable(GradientDrawable.Orientation.TL_BR,colors);
            material.setCornerRadius(corner);shell.setBackground(material);shell.setClipToOutline(true);
            window.setDimAmount(enabled?.30f:.52f);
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
