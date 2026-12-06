package fun.nightwell.music;
import android.content.Context;
import org.json.*;
import java.util.*;

/** Device-local listening ledger. All mutable state is scoped; JSON encoding
 * and disk commits are coalesced on a dedicated worker. */
final class MusicIdentityHistory {
    private static final String PREFS="nw-music-identity-v1";
    private static String scope="",lastSession="";
    private static final LinkedHashMap<String,JSONObject> rows=new LinkedHashMap<>();
    private static final LinkedHashMap<String,List<JSONObject>> pending=new LinkedHashMap<>();
    private static final java.util.concurrent.ExecutorService writer=java.util.concurrent.Executors.newSingleThreadExecutor();
    private static boolean dirty,writing;
    private static long written;
    static long dayStart(long time){Calendar c=Calendar.getInstance();c.setTimeInMillis(time);c.set(Calendar.HOUR_OF_DAY,0);c.set(Calendar.MINUTE,0);c.set(Calendar.SECOND,0);c.set(Calendar.MILLISECOND,0);return c.getTimeInMillis();}
    private static JSONObject copy(JSONObject item)throws JSONException{
        JSONObject value=new JSONObject();Iterator<String> keys=item.keys();
        while(keys.hasNext()){String key=keys.next();value.put(key,item.opt(key));}
        return value;
    }
    private static void select(Context context,String server,String owner){
        String key=server+"|"+(owner==null||owner.isEmpty()?"device":owner);
        if(scope.equals(key))return;flush(context);scope=key;lastSession="";rows.clear();written=0;
        List<JSONObject> queued=pending.get(key);
        if(queued!=null){for(JSONObject item:queued)rows.put(item.optLong("day")+"|"+item.optString("trackID"),item);return;}
        try{JSONArray saved=new JSONArray(context.getSharedPreferences(PREFS,0).getString(key,"[]"));for(int i=0;i<saved.length();i++){JSONObject item=saved.optJSONObject(i);if(item!=null)rows.put(item.optLong("day")+"|"+item.optString("trackID"),item);}}catch(Exception ignored){}
    }
    static synchronized void record(Context context,String server,String owner,String id,String title,String artist,double seconds,String session){
        if(server==null||server.isEmpty()||id==null||id.isEmpty()||!Double.isFinite(seconds)||seconds<=0||seconds>5)return;
        select(context,server,owner);long now=System.currentTimeMillis(),day=dayStart(now);String key=day+"|"+id;
        try{
            JSONObject prior=rows.get(key);JSONObject item=prior==null?new JSONObject().put("day",day).put("trackID",id).put("seconds",0).put("plays",0):copy(prior);
            item.put("title",title).put("artist",artist).put("seconds",item.optDouble("seconds",0)+seconds).put("lastPlayed",now);
            if(!session.equals(lastSession)){item.put("plays",item.optInt("plays")+1);lastSession=session;}
            rows.remove(key);rows.put(key,item);while(rows.size()>12000)rows.remove(rows.keySet().iterator().next());
            dirty=true;if(android.os.SystemClock.elapsedRealtime()-written>=15000)flush(context);
        }catch(JSONException ignored){}
    }
    static synchronized JSONArray snapshot(Context context,String server,String owner){
        select(context,server,owner);JSONArray result=new JSONArray();for(JSONObject item:rows.values())try{result.put(copy(item));}catch(Exception ignored){}return result;
    }
    static synchronized void flush(Context context){
        if(dirty&&!scope.isEmpty()){pending.put(scope,new ArrayList<>(rows.values()));dirty=false;written=android.os.SystemClock.elapsedRealtime();}
        if(writing||pending.isEmpty())return;
        writing=true;Context app=context.getApplicationContext();
        writer.execute(()->{
            while(true){
                final String key;final List<JSONObject> records;
                synchronized(MusicIdentityHistory.class){
                    if(pending.isEmpty()){writing=false;return;}
                    Map.Entry<String,List<JSONObject>> entry=pending.entrySet().iterator().next();key=entry.getKey();records=entry.getValue();
                }
                boolean ok=false;
                try{ok=app.getSharedPreferences(PREFS,0).edit().putString(key,new JSONArray(records).toString()).commit();}
                catch(Exception ignored){}
                synchronized(MusicIdentityHistory.class){
                    if(!ok){writing=false;android.util.Log.w("NightwellMusic","Listening history write failed");return;}
                    if(pending.get(key)==records)pending.remove(key);
                }
            }
        });
    }
}
