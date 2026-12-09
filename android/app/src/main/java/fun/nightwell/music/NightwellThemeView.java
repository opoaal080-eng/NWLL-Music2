package fun.nightwell.music;
import android.content.Context;
import android.graphics.*;
import android.os.SystemClock;
import android.view.View;

/** iOS palette and snowfall translated to a single Android canvas. */
final class NightwellThemeView extends View {
    private String theme;
    private final boolean animated;
    private boolean player;
    private int terminalAccent,terminalCode,terminalBinary;
    private boolean terminalMotion;
    private float terminalSpeed,terminalDensity;
    private static final String[] CODE={"001  import Nightwell.Audio","002  let stream = audio.buffer()","003  await catalog.sync()","004  if signal.ready { play() }","005  func decode(frame: PCM) {","006    output.enqueue(frame)","007    guard clock.isValid else { return }","008    return spectrum.map(normalize)","009  }","010  struct Track { let id: UUID }","011  let rate = 48000","012  queue.next()?.prepare()","013  cache[track.id] = metadata","014  while connected { await receive() }","015  render.pipeline.commit()","016  let phase = clock.position","017  signal.filter(.adaptive)","018  session.state = .active","019  0x4E 0x57 0x4C 0x4C"};
    void refreshTerminal(){
        android.content.SharedPreferences p=TerminalAppearance.prefs(getContext());
        terminalAccent=TerminalAppearance.accent(getContext());
        terminalCode=TerminalAppearance.color(getContext(),TerminalAppearance.CODE,TerminalAppearance.DEFAULT_CODE);
        terminalBinary=TerminalAppearance.color(getContext(),TerminalAppearance.BINARY,TerminalAppearance.DEFAULT_BINARY);
        terminalMotion=p.getBoolean(TerminalAppearance.MOTION,true);
        terminalSpeed=Math.max(.25f,Math.min(2f,p.getFloat(TerminalAppearance.SPEED,.8f)));
        terminalDensity=Math.max(.2f,Math.min(1f,p.getFloat(TerminalAppearance.DENSITY,.7f)));
        invalidate();
    }
    private final Path palm=new Path();
    void setPlayer(boolean value){if(player!=value){player=value;rebuild(getWidth(),getHeight());invalidate();}}
    private final Paint ink=new Paint(Paint.ANTI_ALIAS_FLAG);
    private Shader[] shaders=new Shader[0];
    NightwellThemeView(Context context,String theme,boolean animated){super(context);this.theme=theme;this.animated=animated;refreshTerminal();setClickable(false);setFocusable(false);setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO);}
    static int accent(String theme){return "terminal".equals(theme)?0xff65ffb1:"vice".equals(theme)?0xffff30a8:"winter".equals(theme)?0xffe6c997:Color.WHITE;}
    static int accent(Context c,String theme){return "terminal".equals(theme)?TerminalAppearance.accent(c):accent(theme);}
    static int primary(Context c,String theme){return "terminal".equals(theme)?TerminalAppearance.accent(c):primary(theme);}
    static int progress(Context c,String theme){return "terminal".equals(theme)?TerminalAppearance.accent(c):progress(theme);}
    static int progress(String theme){return "vice".equals(theme)?0xff24f2ff:accent(theme);}
    static int primary(String theme){return "vice".equals(theme)?0xffffc457:accent(theme);}
    void setTheme(String value){theme=value;refreshTerminal();rebuild(getWidth(),getHeight());invalidate();}
    @Override protected void onSizeChanged(int w,int h,int ow,int oh){rebuild(w,h);}
    private void rebuild(int w,int h){
        if(w<=0||h<=0)return;float e=Math.max(w,h);
        if("terminal".equals(theme)){shaders=new Shader[]{new LinearGradient(0,0,w,h,new int[]{0xff040608,Color.BLACK,TerminalAppearance.PANEL},null,Shader.TileMode.CLAMP)};}else if("vice".equals(theme)&&!player){shaders=new Shader[]{
            new LinearGradient(0,0,0,h,new int[]{0xff24103f,0xff60317a,0xffd66a9a,0xfffca279,0xff572952,0xff110c25},new float[]{0,.25f,.48f,.65f,.82f,1},Shader.TileMode.CLAMP),
            new RadialGradient(w*.50f,h*.62f,e*.47f,new int[]{0x9affd1a5,0x33ff8aaf,0x00ff8aaf},null,Shader.TileMode.CLAMP)};
        }else if("vice".equals(theme)){shaders=new Shader[]{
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
        ink.setShader(null);if(getWidth()<=0||getHeight()<=0)return;
        if("terminal".equals(theme)){drawTerminal(c);return;}
        if("vice".equals(theme)&&!player){drawVice(c);return;}
        if(!"winter".equals(theme))return;
        float d=getResources().getDisplayMetrics().density;boolean move=animated&&android.animation.ValueAnimator.areAnimatorsEnabled()&&isShown()&&getWindowVisibility()==VISIBLE;
        double time=move?SystemClock.uptimeMillis()/1000.0:0;int count=getHeight()/d>350?52:18;
        for(int i=0;i<count;i++){double seed=i+1,x=fraction(seed*.61803398875+Math.sin(time*.28+seed*1.7)*9*d/getWidth()),y=fraction(seed*.41421356237+time*(9+i%7*2.6)*d/getHeight());ink.setColor(Color.argb((int)(255*(.12+i%6*.045)),255,255,255));c.drawCircle((float)(x*getWidth()),(float)(y*getHeight()),(float)((.48+i%5*.24)*d),ink);}
        if(move)postInvalidateDelayed(42);
    }
    private void drawTerminal(Canvas c){
        float d=getResources().getDisplayMetrics().density,w=getWidth()/d,h=getHeight()/d;
        android.os.PowerManager pm=(android.os.PowerManager)getContext().getSystemService(Context.POWER_SERVICE);
        boolean move=animated&&terminalMotion&&android.animation.ValueAnimator.areAnimatorsEnabled()&&isShown()&&getWindowVisibility()==VISIBLE&&hasWindowFocus()&&(pm==null||!pm.isPowerSaveMode());
        double t=move?SystemClock.uptimeMillis()/1000.0:0,v=terminalSpeed,den=terminalDensity;
        int saved=c.save();c.scale(d,d);
        ink.setStyle(Paint.Style.FILL);ink.setShader(null);ink.setStrokeWidth(.5f);ink.setColor(TerminalAppearance.alpha(terminalAccent,14));
        for(float x=0;x<w;x+=34)c.drawLine(x,0,x,h,ink);
        for(float y=0;y<h;y+=34)c.drawLine(0,y,w,y,ink);
        ink.setTypeface(Typeface.MONOSPACE);ink.setTextSize(10);
        double phase=t*12*v/19;float offset=(float)(fraction(phase)*19);
        int start=(int)(Math.floor(phase)%CODE.length),rows=Math.min(50,(int)(h/19)+3);
        for(int i=0;i<rows;i++){
            ink.setColor(TerminalAppearance.alpha(terminalCode,(int)(255*(i%5==0?.28:.14)*den)));
            c.drawText(CODE[(start+i)%CODE.length],12,i*19-offset+10,ink);
        }
        ink.setTextSize(11);int columns=Math.min(18,Math.max(3,(int)(w/23*den)));
        for(int col=0;col<columns;col++){
            double seed=col+1,head=fraction((seed*117+t*(22+col%5*7)*v)/(h+135))*(h+135)-40;
            float x=(float)((seed-.5)*w/columns);
            for(int j=0;j<8;j++){float y=(float)(head-j*15);if(y<0||y>h)continue;
                ink.setColor(TerminalAppearance.alpha(terminalBinary,(int)(255*(j==0?.48:.2*(1-j/8.0))*den)));
                c.drawText(((long)Math.floor(t*2*v)+(long)seed*13+j*7)%2==0?"0":"1",x,y,ink);
            }
        }
        ink.setColor(TerminalAppearance.alpha(terminalAccent,23));float scan=(float)(fraction(t*28*v/(h+60))*(h+60)-30);c.drawRect(0,scan,w,scan+1,ink);
        c.restoreToCount(saved);if(move)postInvalidateDelayed(50);
    }
    @Override public void onWindowFocusChanged(boolean focused){super.onWindowFocusChanged(focused);if(focused)invalidate();}
    private void drawVice(Canvas c){
        float w=getWidth(),h=getHeight();boolean move=animated&&android.animation.ValueAnimator.areAnimatorsEnabled()&&isShown()&&getWindowVisibility()==VISIBLE;
        double time=move?SystemClock.uptimeMillis()/1000.0:0;
        ink.setColor(0x30ffe7bf);c.drawCircle(w*.53f,h*.59f,Math.min(w,h)*.24f,ink);
        drawPalm(c,w*.04f,h*1.03f,Math.min(w*.90f,h*.60f),-1,time,0);
        drawPalm(c,w*.18f,h*1.06f,Math.min(w*.63f,h*.42f),1,time,1);
        drawPalm(c,w*.99f,h*1.02f,Math.min(w*.91f,h*.68f),1,time,2);
        drawPalm(c,w*.84f,h*1.04f,Math.min(w*.55f,h*.39f),-1,time,3);
        if(move)postInvalidateDelayed(42);
    }
    private void drawPalm(Canvas c,float x,float y,float height,int lean,double time,int index){
        float sway=(float)Math.sin(time*.49+index*1.3)*.035f;float topX=x+height*(lean*.13f+sway),topY=y-height;
        ink.setColor(0xee100c23);ink.setStyle(Paint.Style.FILL);palm.reset();palm.moveTo(x-height*.017f,y);palm.cubicTo(x+height*.09f*lean,y-height*.42f,topX-height*.027f,topY+height*.12f,topX-height*.012f,topY);palm.lineTo(topX+height*.013f,topY);palm.cubicTo(topX+height*.026f,topY+height*.17f,x+height*.10f*lean,y-height*.43f,x+height*.024f,y);palm.close();c.drawPath(palm,ink);
        for(int i=0;i<8;i++){double angle=-Math.PI*.98+i*Math.PI/7;float dx=(float)Math.cos(angle),dy=(float)Math.sin(angle),length=height*(.18f+(i%3)*.035f);float tx=topX+dx*length,ty=topY+dy*length+height*.06f;float bend=sway*height*(i%2==0?1:-1);
            palm.reset();palm.moveTo(topX,topY);palm.quadTo(topX+dx*length*.52f,topY+dy*length*.82f-height*.026f,tx+bend,ty);palm.quadTo(topX+dx*length*.57f,topY+dy*length*.38f+height*.025f,topX,topY);palm.close();c.drawPath(palm,ink);
            for(int j=1;j<=6;j++){float f=j/7f,px=topX+(tx-topX)*f,py=topY+(ty-topY)*f-height*.04f*(float)Math.sin(f*Math.PI);float blade=height*.06f*(1-f);palm.reset();palm.moveTo(px,py);palm.lineTo(px+dx*blade*.6f+dy*blade,py+blade*.8f);palm.lineTo(px+dx*blade*.35f,py-height*.006f);palm.close();c.drawPath(palm,ink);}
        }
    }
    @Override protected void onWindowVisibilityChanged(int visibility){super.onWindowVisibilityChanged(visibility);if(visibility==VISIBLE)invalidate();}
}
