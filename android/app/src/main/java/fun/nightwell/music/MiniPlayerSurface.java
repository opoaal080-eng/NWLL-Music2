package fun.nightwell.music;

import android.content.Context;
import android.graphics.*;
import android.graphics.drawable.Drawable;

/** MiniPlayer's independent, low-opacity glass and iOS-style gradient outline. */
final class MiniPlayerSurface extends Drawable {
    private final Context context;
    private final Paint ink=new Paint(Paint.ANTI_ALIAS_FLAG);
    private final RectF rect=new RectF();
    private String theme="";
    private Shader border;
    private int terminalAccent;
    private final float density;
    MiniPlayerSurface(Context c){context=c;density=c.getResources().getDisplayMetrics().density;}
    @Override protected void onBoundsChange(Rect bounds){super.onBoundsChange(bounds);border=null;}
    private void update(){
        String selected=NightwellMaterial.theme(context);
        int accent=TerminalAppearance.accent(context);if(border!=null&&selected.equals(theme)&&(!"terminal".equals(selected)||terminalAccent==accent))return;theme=selected;terminalAccent=accent;
        Rect b=getBounds();float half=.55f*density;
        rect.set(b.left+half,b.top+half,b.right-half,b.bottom-half);
        int[] colors="terminal".equals(theme)?new int[]{TerminalAppearance.alpha(terminalAccent,160),TerminalAppearance.alpha(terminalAccent,80),TerminalAppearance.alpha(terminalAccent,40)}:"vice".equals(theme)?new int[]{0xbfff30a8,0x6b24f2ff,0x29ff30a8}:new int[]{0x57ffffff,0x57ffffff,0x24ffffff};
        border=new LinearGradient(rect.left,rect.top,Math.max(rect.left+1,rect.right),Math.max(rect.top+1,rect.bottom),colors,new float[]{0,.5f,1},Shader.TileMode.CLAMP);
    }
    @Override public void draw(Canvas canvas){
        if(getBounds().isEmpty())return;update();
        boolean terminal="terminal".equals(theme);float radius=Math.min((terminal?3:34)*density,rect.height()/2);
        ink.setShader(null);ink.setStyle(Paint.Style.FILL);ink.setColor(terminal?0xf205080a:0x12ffffff);
        canvas.drawRoundRect(rect,radius,radius,ink);
        ink.setStyle(Paint.Style.STROKE);ink.setStrokeWidth(1.1f*density);ink.setShader(border);
        canvas.drawRoundRect(rect,radius,radius,ink);ink.setShader(null);
    }
    @Override public void getOutline(Outline outline){Rect b=getBounds();outline.setRoundRect(b,Math.min((TerminalAppearance.enabled(context)?3:34)*density,b.height()/2f));}
    @Override public void setAlpha(int alpha){}
    @Override public void setColorFilter(ColorFilter filter){}
    @Override public int getOpacity(){return PixelFormat.TRANSLUCENT;}
}
