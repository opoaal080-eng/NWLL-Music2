package fun.nightwell.music;

import android.content.Context;
import android.content.SharedPreferences;
import android.graphics.Color;
import android.graphics.Typeface;
import android.view.View;
import android.view.ViewGroup;
import android.widget.EditText;
import android.widget.TextView;

/** Device-local Terminal palette and effect preferences, matching iOS defaults. */
final class TerminalAppearance {
    static final String ACCENT="nw-terminal-accent", CODE="nw-terminal-code", BINARY="nw-terminal-binary",
        MOTION="nw-terminal-motion", SPEED="nw-terminal-speed", DENSITY="nw-terminal-density";
    static final String DEFAULT_ACCENT="65FFB1", DEFAULT_CODE="42D99A", DEFAULT_BINARY="35CBFF";
    static final int PANEL=0xff05080a;
    private TerminalAppearance(){}
    static SharedPreferences prefs(Context c){return c.getSharedPreferences("appearance",Context.MODE_PRIVATE);}
    static boolean enabled(Context c){return "terminal".equals(NightwellMaterial.theme(c));}
    static String hex(String value,String fallback){
        String s=value==null?"":value.trim().replaceFirst("^#","").toUpperCase(java.util.Locale.ROOT);
        return s.matches("[0-9A-F]{6}")?s:fallback;
    }
    static int color(String value,String fallback){return Color.parseColor("#"+hex(value,fallback));}
    static int color(Context c,String key,String fallback){return color(prefs(c).getString(key,fallback),fallback);}
    static int accent(Context c){
        int v=color(c,ACCENT,DEFAULT_ACCENT);
        double r=Color.red(v)/255.0,g=Color.green(v)/255.0,b=Color.blue(v)/255.0;
        double l=r*.2126+g*.7152+b*.0722,a=Math.max(0,(.53-l)/Math.max(.001,1-l));
        return Color.rgb((int)Math.round(255*(r+(1-r)*a)),(int)Math.round(255*(g+(1-g)*a)),(int)Math.round(255*(b+(1-b)*a)));
    }
    static int alpha(int color,int alpha){return (color&0xffffff)|(Math.max(0,Math.min(255,alpha))<<24);}
    static int mix(int color,double strength){
        return Color.rgb((int)(Color.red(PANEL)+(Color.red(color)-Color.red(PANEL))*strength),
            (int)(Color.green(PANEL)+(Color.green(color)-Color.green(PANEL))*strength),
            (int)(Color.blue(PANEL)+(Color.blue(color)-Color.blue(PANEL))*strength));
    }
    static void typography(View view){
        if(!enabled(view.getContext()))return;
        if(view instanceof TextView && !(view instanceof NativeIconButton) && !(view instanceof NightwellTabGlyph) && !(view instanceof EditText)){
            TextView label=(TextView)view;
            Typeface old=label.getTypeface();
            label.setTypeface(Typeface.MONOSPACE,old==null?Typeface.NORMAL:old.getStyle());
        }
        if(view instanceof ViewGroup){ViewGroup group=(ViewGroup)view;for(int i=0;i<group.getChildCount();i++)typography(group.getChildAt(i));}
    }
}
