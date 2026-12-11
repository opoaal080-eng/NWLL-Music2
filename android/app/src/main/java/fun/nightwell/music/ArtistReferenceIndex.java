package fun.nightwell.music;

import java.util.*;
import java.util.regex.*;
import org.json.*;

/** Account/response-local evidence; never infer a global name substitution. */
final class ArtistReferenceIndex {
    private static final Pattern PRESENTATION=Pattern.compile("(?iu)\\s*[\\[(]?\\s*(?:(?:8d|9d|10d|16d)\\s*(?:audio|sound)?|(?:360|spatial|binaural)\\s+audio)\\s*[\\])]?\\s*$");
    private static String key(String value){return ArtistAttribution.key(value);}
    private static String[] presentation(String title){
        Matcher m=PRESENTATION.matcher(title);
        if(!m.find())return new String[]{title.trim(),""};
        String core=title.substring(0,m.start()).replaceAll("[\\s\\-–—|]+$","").trim();
        if(core.isEmpty())return new String[]{title.trim(),""};
        return new String[]{core,m.group().replaceAll("^[\\s(\\[]+|[\\s)\\]]+$","").trim()};
    }
    private static String[] artists(String value){return value.split("(?iu)\\s+(?:feat(?:uring)?\\.?|ft\\.?|[&+x×])\\s+|\\s*[,;]\\s*");}
    private static boolean direct(JSONObject row){
        return ArtistAttribution.isKnown(row.optString("metadata_artist"))||ArtistAttribution.isKnown(row.optString("performer"))
            ||ArtistAttribution.isKnown(row.optString("artist_credit"))||!row.optString("metadata_title").trim().isEmpty();
    }
    private static boolean track(JSONObject row){return row!=null&&!row.optString("id").isEmpty()&&row.has("title")&&row.has("artist")&&row.optString("title").length()<=2048&&row.optString("artist").length()<=1024;}
    private static double duration(JSONObject row){double value=row.optDouble("duration",0);if(value<=0)value=row.optDouble("duration_ms",0)/1000;return Double.isFinite(value)&&value>0&&value<86400?value:0;}
    private static String isrc(JSONObject row){return row.optString("isrc","").trim().toUpperCase(Locale.ROOT);}
    private static String pair(String title,String artist){return key(presentation(title)[0])+"|"+key(artist);}
    private static String merged(String first,String[] parts){
        LinkedHashMap<String,String> seen=new LinkedHashMap<>();seen.put(key(first),first.trim());
        for(int i=1;i<parts.length;i++){String k=key(parts[i]);if(!k.isEmpty())seen.putIfAbsent(k,parts[i].trim());}
        return String.join(", ",seen.values());
    }
    private static boolean swap(JSONObject row,String primary,String[] candidate,String[] parts){
        try{
            row.put("title",candidate[1].isEmpty()?primary:primary+" ("+candidate[1]+")");
            row.put("artist",merged(candidate[0],parts));return true;
        }catch(JSONException ignored){return false;}
    }
    static boolean correctConfirmed(JSONObject row){
        if(!track(row)||direct(row))return false;
        String[] parts=artists(row.optString("artist"));if(parts.length<3)return false;
        String[] candidate=presentation(row.optString("title"));
        if(!key(parts[0]).equals("fbm")||!key(candidate[0]).equals("asteria"))return false;
        Set<String> guests=new HashSet<>();for(int i=1;i<parts.length;i++)guests.add(key(parts[i]));
        return guests.contains("6arelyhuman")&&guests.contains("kets4eki")&&swap(row,parts[0],candidate,parts);
    }
    private static int evidence(Map<String,List<JSONObject>> refs,JSONObject row,String title,String artist){
        List<JSONObject> matches=refs.get(pair(title,artist));if(matches==null)return 0;
        int score=0;Set<String> seen=new HashSet<>();double d=duration(row);String code=isrc(row);
        for(JSONObject ref:matches){
            if(row.optString("id").equals(ref.optString("id")))continue;
            String other=isrc(ref);if(!code.isEmpty()&&!other.isEmpty()&&!code.equals(other))continue;
            if(!code.isEmpty()&&code.equals(other))return 100;
            double rd=duration(ref);if(d>0&&rd>0&&Math.abs(d-rd)>Math.max(8,d*.06))continue;
            seen.add(ref.optString("id"));score=Math.max(score,direct(ref)?80:d>0&&rd>0?50:30);
        }
        return score+(score>=30&&seen.size()>1?12:0);
    }
    static void correct(JSONArray rows){
        int count=Math.min(5000,rows.length());if(count<2)return;
        Map<String,List<JSONObject>> refs=new HashMap<>();
        Map<String,Set<String>> artistTitles=new HashMap<>();
        for(int i=0;i<count;i++){
            if((i&63)==0&&Thread.currentThread().isInterrupted())return;
            JSONObject row=rows.optJSONObject(i);if(!track(row))continue;
            String[] parts=artists(row.optString("artist"));if(parts.length==0)continue;
            String artist=parts[0],title=key(presentation(row.optString("title"))[0]),ak=key(artist);
            if(title.isEmpty()||ak.isEmpty()||ak.equals(title)||!ArtistAttribution.isKnown(artist)||ArtistAttribution.version(artist)||!presentation(artist)[1].isEmpty())continue;
            List<JSONObject> list=refs.computeIfAbsent(title+"|"+ak,k->new ArrayList<>());
            if(list.size()<12)list.add(row);
            for(String part:parts){String k=key(part);if(k.isEmpty())continue;Set<String> names=artistTitles.computeIfAbsent(k,x->new HashSet<>());if(names.size()<12)names.add(title);}
        }
        // Score against immutable decisions: apply changes only after every row is checked.
        List<Runnable> decisions=new ArrayList<>();
        for(int i=0;i<count;i++){
            if((i&63)==0&&Thread.currentThread().isInterrupted())return;
            JSONObject row=rows.optJSONObject(i);if(!track(row)||direct(row))continue;
            String title=row.optString("title");String[] parts=artists(row.optString("artist"));if(parts.length==0)continue;
            String primary=parts[0];String[] candidate=presentation(title);
            if(!ArtistAttribution.isKnown(primary)||ArtistAttribution.version(primary)||ArtistAttribution.version(title)
                ||!ArtistAttribution.plausible(candidate[0])||key(primary).equals(key(candidate[0]))
                ||!presentation(primary)[1].isEmpty()||candidate[0].matches(".*[-–—].*"))continue;
            int forward=evidence(refs,row,title,primary),reverse=evidence(refs,row,primary,candidate[0]);
            Set<String> alternative=new HashSet<>(artistTitles.getOrDefault(key(candidate[0]),Collections.emptySet()));
            alternative.remove(key(primary));alternative.remove(key(candidate[0]));
            Set<String> original=new HashSet<>(artistTitles.getOrDefault(key(primary),Collections.emptySet()));
            original.remove(key(candidate[0]));
            boolean artistEvidence=!candidate[1].isEmpty()&&alternative.size()>=2&&original.isEmpty();
            if((reverse>=50&&reverse>forward+20)||(forward==0&&artistEvidence))
                decisions.add(()->swap(row,primary,candidate,parts));
        }
        for(Runnable apply:decisions)apply.run();
    }
    private ArtistReferenceIndex(){}
}
