package fun.nightwell.music;

import java.text.Normalizer;
import java.util.*;
import java.util.function.Function;

/** Preserves server relevance while reducing repeat recordings and artist streaks. */
final class RecommendationOrder {
    static String key(String value) {
        if (value == null) return "";
        return Normalizer.normalize(value.toLowerCase(Locale.ROOT), Normalizer.Form.NFD)
            .replaceAll("\\p{M}", "").replaceAll("[^\\p{L}\\p{N}]", "");
    }
    private static final String[] ALTERNATIVE_VERSIONS = {
        "remix", "live", "cover", "slowed", "spedup", "nightcore",
        "karaoke", "instrumental", "acoustic", "radioedit",
        "ремикс", "лайв", "кавер", "концерт", "караоке", "акустика",
        "минус", "инструментал", "замедленная", "ускоренная"
    };
    static String searchText(String value){
        if(value==null)return "";
        return Normalizer.normalize(value.toLowerCase(Locale.ROOT),Normalizer.Form.NFKC)
            .replace('ё','е').replaceAll("[^\\p{L}\\p{N}]+"," ").trim();
    }
    static String searchKey(String value){return searchText(value).replace(" ","");}
    static boolean cyrillic(String value){return value!=null&&value.codePoints().anyMatch(x->x>=0x0400&&x<=0x052f);}
    static String relaxed(String value){return searchKey(value).replace('э','е');}
    static String layout(String value){
        String en="qwertyuiop[]asdfghjkl;'zxcvbnm,.",ru="йцукенгшщзхъфывапролджэячсмитьбю";
        String s=value.toLowerCase(Locale.ROOT),from=cyrillic(s)?ru:en,to=cyrillic(s)?en:ru;
        StringBuilder out=new StringBuilder();
        for(char ch:s.toCharArray()){int i=from.indexOf(ch);out.append(i<0?ch:to.charAt(i));}
        return out.toString();
    }
    static String latinText(String value){
        String ru="абвгдежзийклмнопрстуфхцчшщъыьэюя";
        String[] latin={"a","b","v","g","d","e","zh","z","i","y","k","l","m","n","o","p","r","s","t","u","f","kh","ts","ch","sh","shch","","y","","e","yu","ya"};
        StringBuilder out=new StringBuilder();
        for(char ch:searchText(value).toCharArray()){int index=ru.indexOf(ch);out.append(index<0?String.valueOf(ch):latin[index]);}
        return Normalizer.normalize(out.toString(),Normalizer.Form.NFD).replaceAll("\\p{M}","")
            .replace("j","y").replace("yy","y").replace("iy","y");
    }
    static String latinKey(String value){return searchKey(latinText(value));}
    static List<String> searchQueries(String query){
        LinkedHashSet<String> variants=new LinkedHashSet<>();
        variants.add(query.trim());
        String plain=searchText(query);
        variants.add(plain.replace('э','е'));
        if(cyrillic(plain))variants.add(latinText(plain));
        if(query.length()>=4)variants.add(layout(query));
        variants.add(plain);
        ArrayList<String> result=new ArrayList<>();HashSet<String> seen=new HashSet<>();
        for(String v:variants)if(v.length()>=2&&seen.add(v.toLowerCase(Locale.ROOT))&&result.size()<4)result.add(v);
        return result;
    }
    private static double similarity(String a,String b){
        if(a.isEmpty()||b.isEmpty()||Math.max(a.length(),b.length())>160)return 0;
        if(Math.abs(a.length()-b.length())>Math.max(a.length(),b.length())*.27)return 0;
        int[] row=new int[b.length()+1];for(int j=0;j<row.length;j++)row[j]=j;
        for(int i=1;i<=a.length();i++){int last=row[0];row[0]=i;for(int j=1;j<=b.length();j++){int prev=row[j];row[j]=Math.min(Math.min(row[j]+1,row[j-1]+1),last+(a.charAt(i-1)==b.charAt(j-1)?0:1));last=prev;}}
        return 1-row[b.length()]/(double)Math.max(a.length(),b.length());
    }
    private static boolean completeWords(String query, String title, String artist) {
        String[] wanted=searchText(query).split(" ");
        if(wanted.length==0 || wanted[0].isEmpty())return false;
        Set<String> fields=new HashSet<>(Arrays.asList((searchText(title)+" "+searchText(artist)).trim().split(" ")));
        boolean complete=true;
        for(int i=0;i<wanted.length;i++){
            if(fields.contains(wanted[i]))continue;
            if(i==wanted.length-1 && wanted[i].length()>=2){
                boolean prefix=false;
                for(String field:fields)if(field.startsWith(wanted[i])){prefix=true;break;}
                if(prefix)continue;
            }
            complete=false;break;
        }
        return complete;
    }
    static int searchScore(String query, String title, String artist) {
        String wanted=searchKey(query),name=searchKey(title),performer=searchKey(artist);
        if(wanted.isEmpty())return 0;
        String corrected=searchKey(layout(query));
        boolean layoutExact=wanted.length()>=4&&(corrected.equals(name)||corrected.equals(performer)||corrected.equals(name+performer)||corrected.equals(performer+name));
        if(!completeWords(query,title,artist)&&!completeWords(latinText(query),latinText(title),latinText(artist))&&!layoutExact)return 0;
        if(wanted.equals(name)||wanted.equals(performer+name)||wanted.equals(name+performer))return 10000;
        int penalty=0;
        String queryWords=" "+searchText(query)+" ",titleWords=" "+searchText(title)+" ";
        for(String variant:ALTERNATIVE_VERSIONS){
            if(titleWords.contains(" "+variant+" ")!=queryWords.contains(" "+variant+" ")){penalty=2200;break;}
        }
        if(relaxed(query).equals(relaxed(title)))return 9600-penalty;
        if(wanted.equals(performer))return 8500;
        if(cyrillic(query)!=cyrillic(title)&&wanted.length()>=4){
            String q=latinKey(query),t=latinKey(title),a=latinKey(artist);
            if(q.equals(t)||q.equals(a+t)||q.equals(t+a))return 9400-penalty;
        }
        if(wanted.length()>=4&&searchKey(layout(query)).equals(name))return 9200-penalty;
        String core=searchKey(title.replaceAll("(?i)\\s*[\\[(](official audio|official video|lyrics|audio|video|remastered|remaster)[^\\])]*[\\])]",""));
        if(!core.isEmpty()&&(wanted.equals(core)||wanted.equals(performer+core)||wanted.equals(core+performer)))return 10000-penalty;
        String combined=name+performer;
        boolean all=true;for(String term:searchText(query).split(" "))if(!combined.contains(searchKey(term)))all=false;
        if(all)return Math.max(0,7500-penalty);
        if(name.startsWith(wanted))return Math.max(0,6800-penalty);
        if(name.contains(wanted)||performer.contains(wanted))return Math.max(0,6000-penalty);
        return Math.max(1,6200-penalty);
    }
    static <T> List<T> rankSearch(List<T> input, String query, Function<T,String> title, Function<T,String> artist) {
        List<T> ranked = new ArrayList<>(input);
        ranked.removeIf(item->searchScore(query,title.apply(item),artist.apply(item))<=0);
        Map<T,Integer> indexes = new IdentityHashMap<>();
        for (int i = 0; i < input.size(); i++) indexes.put(input.get(i), i);
        ranked.sort((a,b) -> {
            int aScore = searchScore(query,title.apply(a),artist.apply(a));
            int bScore = searchScore(query,title.apply(b),artist.apply(b));
            return aScore == bScore ? Integer.compare(indexes.get(a),indexes.get(b)) : Integer.compare(bScore,aScore);
        });
        return ranked;
    }
    static <T> List<T> arrange(List<T> input, Set<String> recent, String current,
        Function<T,String> id, Function<T,String> title, Function<T,String> artist) {
        return arrange(input, recent, Collections.emptySet(), current, id, title, artist);
    }
    static <T> List<T> arrange(List<T> input, Set<String> recent, Set<String> hidden, String current,
        Function<T,String> id, Function<T,String> title, Function<T,String> artist) {
        return arrange(input,recent,hidden,Collections.emptySet(),current,id,title,artist);
    }
    static <T> List<T> arrange(List<T> input, Set<String> recent, Set<String> hidden,
        Set<String> hiddenArtists, String current,
        Function<T,String> id, Function<T,String> title, Function<T,String> artist) {
        List<T> pool = new ArrayList<>(), result = new ArrayList<>();
        Map<T,Integer> rank = new IdentityHashMap<>();
        Set<String> ids = new HashSet<>(), recordings = new HashSet<>();
        Map<String,Integer> counts = new HashMap<>();
        String previous = "";
        for (int i = 0; i < Math.min(200,input.size()); i++) {
            T item = input.get(i);
            String identity = id.apply(item), name = key(title.apply(item)), performer = key(artist.apply(item));
            if (identity.equals(current) || hidden.contains(identity) || hiddenArtists.contains(performer) || !ids.add(identity)
                || (!name.isEmpty() && !performer.isEmpty() && !recordings.add(performer + ":" + name))) continue;
            pool.add(item); rank.put(item,i);
        }
        while (!pool.isEmpty()) {
            int best = 0; double maximum = -Double.MAX_VALUE;
            for (int i = 0; i < pool.size(); i++) {
                T item = pool.get(i);
                String performer = key(artist.apply(item));
                double score = 1.0/(1+rank.get(item)*.12) + Math.min(.95,Math.max(-.85,ArtistTaste.weight(performer)*.29)) - (recent.contains(id.apply(item))?2.5:0)
                    - (performer.isEmpty()?0:counts.getOrDefault(performer,0)*.19
                    + (performer.equals(previous)?.85:0));
                if (score > maximum) { maximum = score; best = i; }
            }
            T item = pool.remove(best);
            String performer = key(artist.apply(item));
            result.add(item);
            if (!performer.isEmpty()) counts.put(performer,counts.getOrDefault(performer,0)+1);
            previous = performer;
        }
        return result;
    }
}
