package fun.nightwell.music;

import java.net.*;
import java.nio.charset.StandardCharsets;
import java.util.*;
import org.json.*;

/** Public artist metadata requested on the phone, without Nightwell cookies or proxy. */
final class DeviceArtistPhotos {
    private DeviceArtistPhotos() {}
    private static String key(String name) {
        return java.text.Normalizer.normalize(name.trim(), java.text.Normalizer.Form.NFD)
                .replaceAll("\\p{M}+", "").toLowerCase(Locale.ROOT);
    }
    private static JSONObject request(String path) {
        HttpURLConnection conn=null;
        try {
            conn=(HttpURLConnection)new URL("https://api.deezer.com"+path).openConnection();
            conn.setInstanceFollowRedirects(false);
            conn.setConnectTimeout(5000);conn.setReadTimeout(6000);
            conn.setRequestProperty("Accept","application/json");
            if(conn.getResponseCode()!=200)return null;
            return new JSONObject(new String(NativeAPI.read(conn.getInputStream(),1024*1024),StandardCharsets.UTF_8));
        }catch(Exception ignored){return null;}finally{if(conn!=null)conn.disconnect();}
    }
    static String photo(JSONObject artist) {
        if(artist==null)return "";
        for(String field:new String[]{"picture_xl","picture_big","picture_medium"}) {
            String raw=artist.optString(field,"");
            try {
                URL url=new URL(raw);String host=url.getHost().toLowerCase(Locale.ROOT);
                if(!"https".equals(url.getProtocol())||url.getUserInfo()!=null||
                   !(host.equals("dzcdn.net")||host.endsWith(".dzcdn.net")))continue;
                if(url.getPath().matches(".*/artist/(?!0{32}/)[0-9a-fA-F]{32}/.*"))return raw;
            }catch(Exception ignored){}
        }
        return "";
    }
    static JSONObject select(JSONArray data,String name) {
        if(data==null)return null;
        ArrayList<JSONObject> matches=new ArrayList<>();HashSet<Long> ids=new HashSet<>();
        for(int i=0;i<data.length();i++){
            JSONObject artist=data.optJSONObject(i);
            if(artist==null||!key(name).equals(key(artist.optString("name"))))continue;
            long id=artist.optLong("id",-1);
            if(id>=0&&!ids.add(id))continue;
            matches.add(artist);
        }
        if(matches.size()==1)return matches.get(0);
        matches.sort((x,y)->Long.compare(y.optLong("nb_fan",0),x.optLong("nb_fan",0)));
        if(matches.size()>1){
            JSONObject first=matches.get(0),second=matches.get(1);
            long fans=first.optLong("nb_fan",0);
            if(fans>=1000&&second.has("nb_fan")&&fans>=5.0*Math.max(1,second.optLong("nb_fan",0)))return first;
        }
        return null;
    }
    static String lookup(String name) {
        if(name.trim().isEmpty())return "";
        try {
            String q="?q="+URLEncoder.encode(name,"UTF-8")+"&limit=40";
            JSONObject result=request("/search/artist"+q);
            JSONObject artist=select(result==null?null:result.optJSONArray("data"),name);
            String photo=photo(artist);
            if(!photo.isEmpty())return photo;
            if(artist!=null&&artist.optLong("id",-1)>0){
                JSONObject details=request("/artist/"+artist.optLong("id"));
                if(details!=null&&key(name).equals(key(details.optString("name")))){
                    photo=photo(details);if(!photo.isEmpty())return photo;
                }
            }
            result=request("/search"+q);
            JSONArray data=result==null?null:result.optJSONArray("data");
            Set<Long> ids=new HashSet<>();
            if(data!=null)for(int i=0;i<data.length();i++){
                JSONObject track=data.optJSONObject(i),candidate=track==null?null:track.optJSONObject("artist");
                if(candidate!=null&&key(name).equals(key(candidate.optString("name")))&&candidate.optLong("id",-1)>0)
                    ids.add(candidate.optLong("id"));
            }
            if(ids.size()==1){
                JSONObject details=request("/artist/"+ids.iterator().next());
                if(details!=null&&key(name).equals(key(details.optString("name"))))return photo(details);
            }
        }catch(Exception ignored){}
        return "";
    }
}
