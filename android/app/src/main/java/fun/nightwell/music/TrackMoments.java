package fun.nightwell.music;
import android.content.Context;
import org.json.*;
/** User and server scoped saved audio excerpts. */
final class TrackMoments{
    private static String key(String origin,String owner,String id){return origin+"|"+(owner==null||owner.isEmpty()?"device":owner)+"|"+id;}
    static JSONArray load(Context c,String origin,String owner,String id){try{return valid(new JSONArray(c.getSharedPreferences("nw-track-moments-v1",0).getString(key(origin,owner,id),"[]")));}catch(Exception e){return new JSONArray();}}
    static JSONArray valid(JSONArray entries){JSONArray result=new JSONArray();for(int i=0;i<entries.length()&&result.length()<50;i++){JSONObject item=entries.optJSONObject(i);if(item==null)continue;double start=item.optDouble("start",Double.NaN),end=item.optDouble("end",Double.NaN);if(Double.isFinite(start)&&Double.isFinite(end)&&start>=0&&end-start>=.999)result.put(item);}return result;}
    static void save(Context c,String origin,String owner,String id,JSONArray entries){c.getSharedPreferences("nw-track-moments-v1",0).edit().putString(key(origin,owner,id),valid(entries).toString()).apply();}
}
