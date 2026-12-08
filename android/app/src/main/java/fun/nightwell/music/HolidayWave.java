package fun.nightwell.music;
import android.content.Context;
import android.net.ConnectivityManager;
import android.net.NetworkCapabilities;
import org.json.*;
import java.util.*;
import java.text.Normalizer;
import java.net.URLEncoder;
import java.util.function.BooleanSupplier;

/** Same conservative title/artist rules as iOS HolidayWave. Never falls back to general radio. */
final class HolidayWave {
    private static final String[] QUERIES={"новогодние песни","christmas songs","новый год","jingle bells","happy new year","рождественские песни","last christmas","all i want for christmas is you","в лесу родилась елочка","новогодняя дискотека","let it snow","winter wonderland"};
    private static final String[] WORDS={"christmas","xmas","christmastime","noel","navidad","weihnachten"};
    private static final String[] PHRASES={"новый год","новым годом","нового года","новому году","new year","new years","jingle bells","jingle bell rock","let it snow","winter wonderland","santa claus","santa baby","silent night","holy night","deck the halls","sleigh ride","little drummer boy","carol of the bells","auld lang syne","снегурочка","дед мороз","деда мороза","в лесу родилась елочка","маленькой елочке холодно зимой","елочка гори","елки шарики хлопушки","кабы не было зимы","три белых коня","снежинка песенка","have yourself a merry little christmas","we wish you a merry christmas","rockin around the christmas tree","do they know its christmas","feliz navidad","rudolph the red nosed reindeer","frosty the snowman","santa tell me","звенит январская вьюга","новый год к нам мчится","расскажи снегурочка"};
    static String normalized(String value){return Normalizer.normalize(value.toLowerCase(Locale.ROOT),Normalizer.Form.NFD).replaceAll("\\p{M}","").replace('ё','е').replaceAll("[^\\p{L}\\p{N}]+"," ").trim();}
    static boolean matches(String title,String artist){
        String name=normalized(title),performer=normalized(artist),padded=" "+name+" ";
        for(String word:name.split(" "))if(word.startsWith("новогод")||word.startsWith("рождеств")||Arrays.asList(WORDS).contains(word))return true;
        for(String phrase:PHRASES)if(padded.contains(" "+normalized(phrase)+" "))return true;
        return name.startsWith(normalized("пять минут"))&&performer.contains(normalized("гурченко"))||name.startsWith(normalized("расскажи снегурочка"));
    }
    static boolean matches(JSONObject item){return item!=null&&matches(item.optString("title"),item.optString("artist"));}
    static boolean online(Context c){ConnectivityManager m=(ConnectivityManager)c.getSystemService(Context.CONNECTIVITY_SERVICE);if(m==null)return false;NetworkCapabilities cap=m.getNetworkCapabilities(m.getActiveNetwork());return cap!=null&&cap.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)&&cap.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED);}
    static JSONArray downloaded(Context c,String origin,String account){
        JSONArray result=new JSONArray();
        for(String scope:new LinkedHashSet<>(Arrays.asList(account,"device"))){
            if(scope==null||scope.isEmpty())continue;
            try{JSONArray list=new JSONObject(OfflineStore.operation(c,origin,new JSONObject().put("op","list").put("account",scope).toString())).optJSONArray("tracks");
                if(list!=null)for(int i=0;i<list.length();i++){JSONObject t=list.optJSONObject(i);if(matches(t))result.put(t.put("_offline",true).put("_offline_account",scope));}
            }catch(Exception ignored){}
        }return result;
    }
    private static void collect(Map<String,JSONObject> out,JSONArray rows,Set<String> excluded,Set<String> blocked){
        if(rows==null)return;
        for(int i=0;i<rows.length()&&out.size()<80;i++){
            JSONObject t=rows.optJSONObject(i);if(!matches(t))continue;
            String id=t.optString("id");if(id.isEmpty()||excluded.contains(id)||blocked.contains(RecommendationOrder.key(t.optString("artist"))))continue;
            out.putIfAbsent(id,t);
        }
    }
    static JSONArray candidates(Context c,String origin,String account,NativeAPI client,JSONArray local,Set<String> excluded,Set<String> blocked,BooleanSupplier active)throws Exception{
        LinkedHashMap<String,JSONObject> found=new LinkedHashMap<>();
        boolean online=online(c);
        collect(found,downloaded(c,origin,account),excluded,blocked);
        if(online)collect(found,local,excluded,blocked);
        if(online&&found.size()<8){
            long deadline=android.os.SystemClock.elapsedRealtime()+8000;
            int offset=java.util.concurrent.ThreadLocalRandom.current().nextInt(QUERIES.length);
            for(int i=0;i<QUERIES.length&&active.getAsBoolean()&&found.size()<8;i++){
                long left=deadline-android.os.SystemClock.elapsedRealtime();if(left<500)break;
                int index=(offset+i)%QUERIES.length;
                try{JSONObject value=client.seasonalSearch("api/tracks?q="+URLEncoder.encode(QUERIES[index],"UTF-8")+"&provider="+(index==3?"audius":"soundcloud"),(int)Math.min(2500,left));collect(found,value.optJSONArray("tracks"),excluded,blocked);}
                catch(Exception unavailable){if(!active.getAsBoolean())break;android.util.Log.d("NightwellMusic","Seasonal provider unavailable");}
            }
        }
        if(!active.getAsBoolean())throw new java.io.InterruptedIOException("Подборка отменена");
        ArrayList<JSONObject> shuffled=new ArrayList<>(found.values());Collections.shuffle(shuffled);
        JSONArray result=new JSONArray();for(JSONObject t:shuffled)result.put(t);return result;
    }
}
