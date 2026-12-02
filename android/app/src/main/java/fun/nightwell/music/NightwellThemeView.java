package fun.nightwell.music;
import android.content.Context;
import android.graphics.*;
import android.os.SystemClock;
import android.view.View;

/** iOS palette and snowfall translated to a single Android canvas. */
final class NightwellThemeView extends View {
    private String theme;
    private final boolean animated;
    private final Paint ink=new Paint(Paint.ANTI_ALIAS_FLAG);
    private Shader[] shaders=new Shader[0];
    NightwellThemeView(Context context,String theme,boolean animated){super(context);this.theme=theme;this.animated=animated;setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO);}
    static int accent(String theme){return "vice".equals(theme)?0xffff30a8:"winter".equals(theme)?0xffe6c997:Color.WHITE;}
    static int progress(String theme){return "vice".equals(theme)?0xff24f2ff:accent(theme);}
    static int primary(String theme){return "vice".equals(theme)?0xffffc457:accent(theme);}
    void setTheme(String value){theme=value;rebuild(getWidth(),getHeight());invalidate();}
    @Override protected void onSizeChanged(int w,int h,int ow,int oh){rebuild(w,h);}
    private void rebuild(int w,int h){
        if(w<=0||h<=0)return;float e=Math.max(w,h);
        if("vice".equals(theme)){shaders=new Shader[]{
            new LinearGradient(0,0,w,h,new int[]{0xff160634,0xff390c60,0xff581168,0xff250c46,0xff09081d},new float[]{0,.30f,.54f,.80f,1},Shader.TileMode.CLAMP),
            new RadialGradient(w*.93f,h*.36f,e*.76f,new int[]{0x85ff388c,0x45cf268a,0x00cf268a},null,Shader.TileMode.CLAMP),
            new RadialGradient(w*.08f,h*.43f,e*.52f,new int[]{0x52ffa14a,0x26ff476e,0x00ff476e},null,Shader.TileMode.CLAMP),
            new RadialGradient(w*.12f,h*.86f,e*.61f,new int[]{0x6b149efa,0x3b244dd6,0x00244dd6},null,Shader.TileMode.CLAMP),
            new RadialGradient(w*.92f,h*.95f,e*.38f,0x2e2ef0ff,0x002ef0ff,Shader.TileMode.CLAMP)};
        }else if("winter".equals(theme)){shaders=new Shader[]{
            new LinearGradient(0,0,w,h,new int[]{0xff0b1b18,0xff050c0b,0xff020404},null,Shader.TileMode.CLAMP),
            new RadialGradient(0,0,e*.68f,0x5733614d,0x0033614d,Shader.TileMode.CLAMP),
            new RadialGradient(w,h,e*.48f,0x29e6c997,0x00e6c997,Shader.TileMode.CLAMP)};
        }else shaders=animated?new Shader[0]:new Shader[]{new LinearGradient(0,0,w,h,new int[]{0xff2e2e2e,0xff0a0a0a,Color.BLACK},null,Shader.TileMode.CLAMP)};
    }
    private double fraction(double x){return x-Math.floor(x);}
    @Override protected void onDraw(Canvas c){
        for(Shader shader:shaders){ink.setColor(Color.WHITE);ink.setShader(shader);c.drawRect(0,0,getWidth(),getHeight(),ink);}
        ink.setShader(null);if(!"winter".equals(theme)||getWidth()<=0||getHeight()<=0)return;
        float d=getResources().getDisplayMetrics().density;boolean move=animated&&android.animation.ValueAnimator.areAnimatorsEnabled()&&isShown()&&getWindowVisibility()==VISIBLE;
        double time=move?SystemClock.uptimeMillis()/1000.0:0;int count=getHeight()/d>350?52:18;
        for(int i=0;i<count;i++){double seed=i+1,x=fraction(seed*.61803398875+Math.sin(time*.28+seed*1.7)*9*d/getWidth()),y=fraction(seed*.41421356237+time*(9+i%7*2.6)*d/getHeight());ink.setColor(Color.argb((int)(255*(.12+i%6*.045)),255,255,255));c.drawCircle((float)(x*getWidth()),(float)(y*getHeight()),(float)((.48+i%5*.24)*d),ink);}
        if(move)postInvalidateDelayed(42);
    }
    @Override protected void onWindowVisibilityChanged(int visibility){super.onWindowVisibilityChanged(visibility);if(visibility==VISIBLE)invalidate();}
}
