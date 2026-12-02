package fun.nightwell.music;
import android.content.Context;
import android.graphics.*;
import android.text.*;
import android.view.View;
import org.json.*;
import java.util.*;

/** One renderer for the onscreen story and the original 1080x1920 PNG. */
final class IdentityStoryCard extends View{
    static final String[] TITLES={"Время с музыкой","Твой исполнитель","Твой трек","Твой музыкальный мир"};
    static final class Data{final String[] values;Data(String[] values){this.values=values;}}
    private Data data=new Data(new String[]{"0,0 ч","Пока нет данных","Пока нет данных","0 треков"});
    private int page;private String theme="standard";
    IdentityStoryCard(Context c){super(c);setLayerType(View.LAYER_TYPE_SOFTWARE,null);}
    void setData(Data value,int index,String theme){this.data=value;page=index;this.theme=theme;setContentDescription(TITLES[index]+": "+value.values[index]);invalidate();}
    static Data summarize(JSONArray history,int period){
        Calendar since=Calendar.getInstance();since.setTimeInMillis(MusicIdentityHistory.dayStart(System.currentTimeMillis()));since.add(Calendar.DAY_OF_YEAR,1-period);
        HashMap<String,Double> artists=new HashMap<>(),tracks=new HashMap<>();HashMap<String,String> titles=new HashMap<>();double total=0;
        for(int i=0;i<history.length();i++){JSONObject item=history.optJSONObject(i);if(item==null||item.optLong("day")<since.getTimeInMillis())continue;double seconds=item.optDouble("seconds",0);if(!Double.isFinite(seconds)||seconds<=0)continue;String artist=item.optString("artist"),id=item.optString("trackID");total+=seconds;artists.put(artist,artists.getOrDefault(artist,0d)+seconds);tracks.put(id,tracks.getOrDefault(id,0d)+seconds);titles.put(id,item.optString("title"));}
        String topArtist=best(artists),topTrack=best(tracks);
        return new Data(new String[]{String.format(new Locale("ru","RU"),"%.1f ч",total/3600),topArtist.isEmpty()?"Пока нет данных":topArtist,topTrack.isEmpty()?"Пока нет данных":titles.get(topTrack),tracks.size()+" треков"});
    }
    private static String best(Map<String,Double> values){String best="";double max=-1;for(Map.Entry<String,Double> item:values.entrySet())if(item.getValue()>max){best=item.getKey();max=item.getValue();}return best;}
    @Override protected void onDraw(Canvas c){drawCard(c,getWidth(),getHeight(),data,page,theme);}
    static void drawCard(Canvas c,int w,int h,Data data,int page,String theme){
        if(w<=0||h<=0)return;c.save();c.scale(w/360f,h/640f);Paint paint=new Paint(Paint.ANTI_ALIAS_FLAG);
        int[] tones={0xff7546bd,0xff2358bd,0xffb52b79,0xff4846a5};int color="vice".equals(theme)?0xffa51b83:"winter".equals(theme)?0xff28564b:tones[page];
        paint.setShader(new LinearGradient(0,0,360,640,new int[]{color,0xff090911,Color.BLACK},null,Shader.TileMode.CLAMP));c.drawRoundRect(0,0,360,640,22,22,paint);paint.setShader(new RadialGradient(180,170,220,new int[]{0x44ffffff,0x00ffffff},null,Shader.TileMode.CLAMP));c.drawRoundRect(0,0,360,640,22,22,paint);paint.setShader(null);
        paint.setColor(NightwellThemeView.accent(theme));paint.setStyle(Paint.Style.STROKE);paint.setStrokeWidth(3.2f);paint.setStrokeCap(Paint.Cap.ROUND);paint.setStrokeJoin(Paint.Join.ROUND);
        Path path=new Path();
        if(page==0){for(int i=0;i<7;i++){float x=145+i*12,r=12+(float)(Math.sin((i+1)*1.5)+1)*17;c.drawLine(x,230-r,x,230+r,paint);}}
        else if(page==1){c.drawCircle(180,215,21,paint);c.drawCircle(180,230,49,paint);path.moveTo(143,259);path.cubicTo(144,230,216,230,217,259);c.drawPath(path,paint);}
        else if(page==2){path.moveTo(171,251);path.lineTo(171,195);path.lineTo(215,183);path.lineTo(215,237);path.moveTo(171,209);path.lineTo(215,197);c.drawPath(path,paint);c.drawOval(147,243,173,263,paint);c.drawOval(191,229,217,249,paint);}
        else{path.moveTo(180,180);path.lineTo(191,216);path.lineTo(225,230);path.lineTo(191,242);path.lineTo(180,277);path.lineTo(169,242);path.lineTo(135,230);path.lineTo(169,216);path.close();c.drawPath(path,paint);}
        paint.setStyle(Paint.Style.FILL);paint.setColor(0xffdedce1);paint.setTextAlign(Paint.Align.CENTER);paint.setTypeface(Typeface.create("sans-serif-medium",Typeface.NORMAL));paint.setTextSize(17);c.drawText(TITLES[page],180,314,paint);
        TextPaint text=new TextPaint(Paint.ANTI_ALIAS_FLAG);text.setColor(Color.WHITE);text.setTypeface(Typeface.create("sans-serif",Typeface.BOLD));text.setTextSize(42);
        String value=data.values[page]==null?"":data.values[page];StaticLayout layout=StaticLayout.Builder.obtain(value,0,value.length(),text,310).setAlignment(Layout.Alignment.ALIGN_CENTER).setMaxLines(4).setEllipsize(TextUtils.TruncateAt.END).setIncludePad(false).build();
        while(layout.getHeight()>166&&text.getTextSize()>20){text.setTextSize(text.getTextSize()-2);layout=StaticLayout.Builder.obtain(value,0,value.length(),text,310).setAlignment(Layout.Alignment.ALIGN_CENTER).setMaxLines(4).setEllipsize(TextUtils.TruncateAt.END).setIncludePad(false).build();}
        c.save();c.translate(25,338);layout.draw(c);c.restore();
        paint.setTextSize(13);paint.setTypeface(Typeface.create("sans-serif",Typeface.BOLD));paint.setColor(Color.WHITE);c.drawText("N I G H T W E L L   M U S I C",180,596,paint);c.restore();
    }
}
