package fun.nightwell.music;
import android.content.Context;
import org.json.*;
import java.util.*;
/** Fail-closed device-local approval list. This does not filter other apps or catalog metadata. */
final class ChildPlaybackPolicy{
    final boolean enabled;final String server,owner;final Set<String> approved;
    ChildPlaybackPolicy(){this(false,"","",Collections.emptySet());}
    ChildPlaybackPolicy(boolean enabled,String server,String owner,Set<String> approved){this.enabled=enabled;this.server=server;this.owner=scope(owner);this.approved=new HashSet<>(approved);}
    private static String scope(String owner){return owner==null||owner.isEmpty()?"device":owner;}
    boolean sameScope(String server,String owner){return this.server.equals(server)&&this.owner.equals(scope(owner));}
    boolean allows(String server,String owner,String id){return !enabled||(sameScope(server,owner)&&approved.contains(id));}
    static ChildPlaybackPolicy read(Context context){String raw=context.getSharedPreferences("nw-child-playback",0).getString("policy",null);if(raw==null)return new ChildPlaybackPolicy();try{JSONObject json=new JSONObject(raw);HashSet<String> ids=new HashSet<>();JSONArray array=json.getJSONArray("approved");for(int i=0;i<array.length();i++)ids.add(array.getString(i));return new ChildPlaybackPolicy(json.getBoolean("enabled"),json.getString("server"),json.getString("owner"),ids);}catch(Exception e){return new ChildPlaybackPolicy(true,"","",Collections.emptySet());}}
    boolean save(Context c){try{return c.getSharedPreferences("nw-child-playback",0).edit().putString("policy",new JSONObject().put("enabled",enabled).put("server",server).put("owner",owner).put("approved",new JSONArray(approved)).toString()).commit();}catch(Exception e){return false;}}
}
