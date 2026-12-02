package fun.nightwell.music;
import android.content.Context;
import org.json.*;
import java.util.*;

/** Device-local listening ledger; account and server scopes never mix. */
final class MusicIdentityHistory {
    private static String scope="",lastSession="";
    private static final LinkedHashMap<String,JSONObject> rows=new LinkedHashMap<>();
    private static boolean dirty;
    private static long written;
    static long dayStart(long time){Calendar c=Calendar.getInstance();c.setTimeInMillis(time);c.set(Calendar.HOUR_OF_DAY,0);c.set(Calendar.MINUTE,0);c.set(Calendar.SECOND,0);c.set(Calendar.MILLISECOND,0);return c.getTimeInMillis();}
    private static void select(Context context,String server,String owner){
        String key=server+"|"+(owner==null||owner.isEmpty()?"device":owner);
        if(scope.equals(key))return;flush(context);scope=key;lastSession="";rows.clear();written=0;
        try{JSONArray saved=new JSONArray(context.getSharedPreferences("nw-music-identity-v1",0).getString(key,"[]"));for(int i=0;i<saved.length();i++){JSONObject item=saved.optJSONObject(i);if(item!=null)rows.put(item.optLong("day")+"|"+item.optString("trackID"),item);}}catch(Exception ignored){}
    }
    static synchronized void record(Context context,String server,String owner,String id,String title,String artist,double seconds,String session){
        if(server==null||server.isEmpty()||id==null||id.isEmpty()||!Double.isFinite(seconds)||seconds<=0||seconds>5)return;
        select(context,server,owner);long now=System.currentTimeMillis(),day=dayStart(now);String key=day+"|"+id;
        try{JSONObject item=rows.get(key);if(item==null)item=new JSONObject().put("day",day).put("trackID",id).put("seconds",0).put("plays",0);
            item.put("title",title).put("artist",artist).put("seconds",item.optDouble("seconds",0)+seconds).put("lastPlayed",now);
            if(!session.equals(lastSession)){item.put("plays",item.optInt("plays")+1);lastSession=session;}
            rows.remove(key);rows.put(key,item);while(rows.size()>12000)rows.remove(rows.keySet().iterator().next());
            dirty=true;if(now-written>=15000)flush(context);
        }catch(JSONException ignored){}
    }
    static synchronized JSONArray snapshot(Context context,String server,String owner){select(context,server,owner);try{return new JSONArray(new JSONArray(rows.values()).toString());}catch(Exception e){return new JSONArray();}}
    static synchronized void flush(Context context){if(!dirty||scope.isEmpty())return;context.getSharedPreferences("nw-music-identity-v1",0).edit().putString(scope,new JSONArray(rows.values()).toString()).apply();dirty=false;written=System.currentTimeMillis();}
}
