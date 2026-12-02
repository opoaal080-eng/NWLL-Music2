package fun.nightwell.music;
import android.content.Context;
import android.graphics.Color;
import android.graphics.drawable.GradientDrawable;
import android.view.*;
import android.widget.*;

/** Retains Spinner selection semantics, but draws its own collapsed label and app-owned picker. */
final class NightwellPicker extends Spinner {
    private NightwellDialog picker;
    NightwellPicker(Context context){super(context,Spinner.MODE_DIALOG);setPadding(dp(14),dp(10),dp(14),dp(10));setMinimumHeight(dp(48));setBackground(surface());}
    private int dp(float v){return Math.round(v*getResources().getDisplayMetrics().density);}
    private GradientDrawable surface(){GradientDrawable d=new GradientDrawable();d.setColor(0x20ffffff);d.setCornerRadius(dp(18));d.setStroke(dp(1),0x18ffffff);return d;}
    @Override public boolean performClick(){
        SpinnerAdapter adapter=getAdapter();if(adapter==null||adapter.getCount()==0)return false;if(picker!=null&&picker.isShowing())return true;
        String[] options=new String[adapter.getCount()];for(int i=0;i<options.length;i++)options[i]=(i==getSelectedItemPosition()?"✓  ":"")+String.valueOf(adapter.getItem(i));
        picker=new NightwellDialog.Builder(getContext()).setTitle("Выбрать").setItems(options,(dialog,index)->setSelection(index)).setNegativeButton("Отмена",null).create();picker.show();return true;
    }
    @Override protected void onDetachedFromWindow(){if(picker!=null){picker.dismiss();picker=null;}super.onDetachedFromWindow();}
}
