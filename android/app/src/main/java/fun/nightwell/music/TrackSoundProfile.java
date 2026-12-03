package fun.nightwell.music;
import android.content.Context;
import org.json.*;

/** Local per-recording profile, independent of global Premium preferences. */
final class TrackSoundProfile {
    boolean enabled;
    double[] bands=new double[5];
    double speed=1,pitch=0,volume=1,acousticMix=0;
    static final double DEFAULT_ACOUSTIC_MIX=45;
    double acousticAmount(){return safe(acousticMix,0,70,0);}
    boolean acousticSelected(){return acousticAmount()>0;}
    void applyAcoustic(){acousticMix=DEFAULT_ACOUSTIC_MIX;enabled=true;}
    static double safe(double v,double low,double high,double fallback){return Double.isFinite(v)?Math.max(low,Math.min(high,v)):fallback;}
    private static String key(String origin,String owner,String id){return origin+"|"+(owner==null||owner.isEmpty()?"device":owner)+"|"+id;}
    static TrackSoundProfile load(Context context,String origin,String owner,String id){
        TrackSoundProfile result=new TrackSoundProfile();
        try{JSONObject json=new JSONObject(context.getSharedPreferences("nw-track-sound-v1",0).getString(key(origin,owner,id),"{}"));
            result.enabled=json.optBoolean("enabled");result.speed=safe(json.optDouble("speed",1),.5,2,1);result.pitch=safe(json.optDouble("pitch",0),-12,12,0);result.volume=safe(json.optDouble("volume",1),0,1,1);result.acousticMix=safe(json.optDouble("acousticMix",0),0,70,0);
            JSONArray bands=json.optJSONArray("bands");if(bands!=null&&bands.length()==5)for(int i=0;i<5;i++)result.bands[i]=safe(bands.optDouble(i,0),-6,6,0);
        }catch(Exception ignored){}return result;
    }
    static void save(Context context,String origin,String owner,String id,TrackSoundProfile profile){
        try{JSONArray bands=new JSONArray();for(double value:profile.bands)bands.put(safe(value,-6,6,0));
            JSONObject json=new JSONObject().put("enabled",profile.enabled).put("speed",safe(profile.speed,.5,2,1)).put("pitch",safe(profile.pitch,-12,12,0)).put("volume",safe(profile.volume,0,1,1)).put("bands",bands).put("acousticMix",profile.acousticAmount());
            context.getSharedPreferences("nw-track-sound-v1",0).edit().putString(key(origin,owner,id),json.toString()).apply();
        }catch(Exception ignored){}
    }
}
