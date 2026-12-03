package fun.nightwell.music;

import android.content.Context;
import android.graphics.Color;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.StateListDrawable;

/** Shared material tokens: predictable contrast across all three appearance themes. */
final class NightwellMaterial {
    private NightwellMaterial(){}
    static String theme(Context c){return c.getSharedPreferences("appearance",0).getString("nw-appearance-theme","standard");}
    static int accent(Context c){return NightwellThemeView.accent(theme(c));}
    static int progress(Context c){return NightwellThemeView.progress(theme(c));}
    static int primary(Context c){return NightwellThemeView.primary(theme(c));}
    static int foreground(Context c){return "vice".equals(theme(c))?0xffffebf8:Color.WHITE;}
    static int secondary(Context c){return "vice".equals(theme(c))?0xffd9b8de:"winter".equals(theme(c))?0xffd2cbb7:0xffc1c1c8;}
    static int[] sheetColors(Context c){switch(theme(c)){case "vice":return new int[]{0xff2b183b,0xff21142e,0xff151321};case "winter":return new int[]{0xff1d2b24,0xff14201c,0xff101714};default:return new int[]{0xff29292d,0xff202024,0xff17171b};}}
    static int[] cardColors(Context c){switch(theme(c)){case "vice":return new int[]{0xff43274e,0xff30213e};case "winter":return new int[]{0xff32433a,0xff26372e};default:return new int[]{0xff37373c,0xff2c2c31};}}
    static int[] controlColors(Context c,boolean pressed){switch(theme(c)){case "vice":return pressed?new int[]{0xff80518a,0xff59436d}:new int[]{0xff54335f,0xff3a2a4d};case "winter":return pressed?new int[]{0xff6d7862,0xff4d6051}:new int[]{0xff48594b,0xff34453b};default:return pressed?new int[]{0xff626268,0xff48484e}:new int[]{0xff44444a,0xff343439};}}
    static GradientDrawable shape(Context c,int[] colors,float radius){GradientDrawable d=new GradientDrawable(GradientDrawable.Orientation.TL_BR,colors);d.setCornerRadius(radius*c.getResources().getDisplayMetrics().density);return d;}
    static GradientDrawable sheet(Context c,float radius){return shape(c,sheetColors(c),radius);}
    static GradientDrawable card(Context c,float radius){return shape(c,cardColors(c),radius);}
    static GradientDrawable field(Context c,int requested,float radius){
        if(Color.alpha(requested)==0)return shape(c,new int[]{0,0},radius);
        if(Color.alpha(requested)>=210&&Color.red(requested)>208&&Color.green(requested)>208&&Color.blue(requested)>208){int primary=primary(c);return shape(c,new int[]{primary,primary},radius);}
        return shape(c,Color.alpha(requested)<100?cardColors(c):controlColors(c,false),radius);
    }
    static GradientDrawable trackRow(Context c,boolean active){
        boolean vice="vice".equals(theme(c));int fill=vice?(active?0x21ff30a8:0xc72e1347):(active?0x11ffffff:0x09ffffff);
        GradientDrawable d=shape(c,new int[]{fill,fill},18);
        if(active)d.setStroke(Math.max(1,Math.round(c.getResources().getDisplayMetrics().density)),(progress(c)&0x00ffffff)|0x55000000);
        return d;
    }
    static GradientDrawable searchPill(Context c){
        boolean vice="vice".equals(theme(c));int[] fill=vice?new int[]{0x322e1347,0x211c1030}:new int[]{0x22ffffff,0x10ffffff};
        GradientDrawable d=shape(c,fill,28);
        d.setStroke(Math.max(1,Math.round(c.getResources().getDisplayMetrics().density)),vice?0x73ff30a8:0x38ffffff);
        return d;
    }
    static StateListDrawable touch(Context c,int requested,float radius){StateListDrawable state=new StateListDrawable();state.addState(new int[]{android.R.attr.state_pressed},shape(c,controlColors(c,true),radius));state.addState(new int[]{},field(c,requested,radius));return state;}
}
