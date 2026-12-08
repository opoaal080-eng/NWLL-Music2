package fun.nightwell.music;
import org.json.*;
import java.util.*;
final class ReplacementOrder{
    static String normalized(String text){String s=java.text.Normalizer.normalize(text,java.text.Normalizer.Form.NFKD).replaceAll("\\p{M}","").toLowerCase(Locale.ROOT);return s.replaceAll("[^\\p{L}\\p{N}]+"," ").trim();}
    static String title(String text){return normalized(text.replaceAll("(?i)\\s*[\\[(](official audio|official video|lyrics|audio|video|remastered|remaster)[^\\])]*[\\])]",""));}
    static int score(JSONObject a,JSONObject b){
        if(a.optString("id").equals(b.optString("id"))||b.optString("id").isEmpty())return 0;
        String code=a.optString("isrc").replaceAll("[^A-Za-z0-9]","").toUpperCase(Locale.ROOT);String other=b.optString("isrc").replaceAll("[^A-Za-z0-9]","").toUpperCase(Locale.ROOT);
        if(code.length()==12&&code.equals(other))return 100;
        String name=title(a.optString("title")),artist=normalized(a.optString("artist"));if(name.isEmpty()||artist.isEmpty()||!name.equals(title(b.optString("title")))||!artist.equals(normalized(b.optString("artist"))))return 0;
        double x=a.optDouble("duration",0),y=b.optDouble("duration",0);return x>0&&y>0?(Math.abs(x-y)<=Math.max(5,x*.035)?90:0):65;
    }
    static boolean has(JSONArray ids,String id){for(int i=0;i<ids.length();i++)if(id.equals(ids.optString(i)))return true;return false;}
    static JSONArray ids(JSONArray tracks){JSONArray ids=new JSONArray();for(int i=0;i<tracks.length();i++){JSONObject t=tracks.optJSONObject(i);if(t!=null)ids.put(t.optString("id"));}return ids;}
    static JSONArray replace(JSONArray ids,String old,String next){if(old.equals(next)||!has(ids,old))return ids;JSONArray out=new JSONArray();HashSet<String> seen=new HashSet<>();for(int i=0;i<ids.length();i++){String id=ids.optString(i);if(id.equals(next))continue;if(id.equals(old))id=next;if(seen.add(id))out.put(id);}return out;}
    static JSONArray merge(JSONArray canonical,JSONArray preferred,boolean front){HashSet<String> membership=new HashSet<>(),seen=new HashSet<>();for(int i=0;i<canonical.length();i++)membership.add(canonical.optString(i));JSONArray retained=new JSONArray(),added=new JSONArray(),out=new JSONArray();for(int i=0;i<preferred.length();i++){String id=preferred.optString(i);if(membership.contains(id)&&seen.add(id))retained.put(id);}for(int i=0;i<canonical.length();i++){String id=canonical.optString(i);if(seen.add(id))added.put(id);}for(JSONArray part:front?new JSONArray[]{added,retained}:new JSONArray[]{retained,added})for(int i=0;i<part.length();i++)out.put(part.optString(i));return out;}
    static JSONArray mergeTracks(JSONArray canonical,JSONArray preferred){return mergeTracks(canonical,preferred,false);}
    static JSONArray mergeTracks(JSONArray canonical,JSONArray preferred,boolean front){HashMap<String,JSONObject> map=new HashMap<>();for(int i=0;i<canonical.length();i++){JSONObject item=canonical.optJSONObject(i);if(item!=null)map.put(item.optString("id"),item);}JSONArray order=merge(ids(canonical),preferred,front),result=new JSONArray();for(int i=0;i<order.length();i++){JSONObject item=map.get(order.optString(i));if(item!=null)result.put(item);}return result;}
}
