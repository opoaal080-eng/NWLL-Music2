package fun.nightwell.music;

import java.net.URL;
import java.text.Normalizer;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.Locale;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/** Metadata display only. Do not change recording IDs or remove recording variants. */
final class ArtistAttribution {
    static final String UNKNOWN="Исполнитель не указан";
    private static final String FEATURE="(?:feat(?:uring)?\\.?|ft\\.?|при\\s+уч(?:астии|аст)?\\.?)";
    private static final Pattern FILE=Pattern.compile("(?i)(?:\\s*\\.\\s*(?:mp3|m4a|flac|wav|ogg|opus|aac|aiff|alac|wma|mp4))+\\s*$");
    private static final Pattern SEPARATOR=Pattern.compile("\\s+[-‐‑–—−|:]\\s+|[-‐‑–—−]");
    private static final Pattern VERSION=Pattern.compile("(?iu)^(?:[\\[(]\\s*)?(?:remix|ремикс|live|лайв|concert|концерт|acoustic|акустика|instrumental|инструментал|karaoke|караоке|cover|кавер|sped\\s*up|speed\\s*up|nightcore|slowed|reverb|remaster\\w*|radio\\s+edit|extended|demo|official|audio|video|lyrics?|visuali[sz]er|hq|hd|4k|feat\\.?|ft\\.?|featuring|prod\\.?|produced\\s+by|edit|version|версия)(?:\\b|$)");
    private static final Pattern BRACKET=Pattern.compile("\\(([^()\\[\\]【】]+)\\)|\\[([^()\\[\\]【】]+)\\]|【([^()\\[\\]【】]+)】");
    private static final Pattern LABEL=Pattern.compile("(?iu)^\\s*(?:original\\s+artist|original\\s+performer|artist|performer|оригинальный\\s+исполнитель|исполнитель|артист)\\s*[:=]\\s*");
    private static final Pattern[] GUESTS={Pattern.compile("(?iu)[(\\[]\\s*"+FEATURE+"\\s+([^\\])]+)[\\])]"),Pattern.compile("(?iu)\\s+"+FEATURE+"\\s+([^()\\[\\]]+)(?=\\s*[\\[(]|$)")};
    static final class Result {
        final String title,artist,uploader;final boolean attributed;
        Result(String t,String a,String u,boolean ok){title=t;artist=a;uploader=u;attributed=ok;}
    }
    private static String clean(String s){return s==null?"":s.trim();}
    private static String songName(String s){return FILE.matcher(clean(s)).replaceAll("").trim();}
    static String key(String s){
        String value=Normalizer.normalize(clean(s),Normalizer.Form.NFKC).toLowerCase(Locale.ROOT);
        StringBuilder out=new StringBuilder(value.length());
        for(int i=0;i<value.length();){int cp=value.codePointAt(i);i+=Character.charCount(cp);
            int type=Character.getType(cp);
            if(Character.isLetter(cp)||type==Character.DECIMAL_DIGIT_NUMBER||type==Character.LETTER_NUMBER||type==Character.OTHER_NUMBER)
                out.appendCodePoint(cp==0x451?0x435:cp);
        }
        return out.toString();
    }
    private static boolean same(String a,String b){String k=key(a);return !k.isEmpty()&&k.equals(key(b));}
    static boolean isKnown(String s){return !clean(s).isEmpty()&&!UNKNOWN.equals(clean(s));}
    static boolean version(String s){return VERSION.matcher(clean(s)).find()||clean(s).matches("(?iu).*\\b(?:remix|ремикс|remaster\\w*|slowed|reverb|instrumental|karaoke|cover|кавер)\\s*[\\])]?$");}
    static boolean plausible(String s){return s.length()>0&&s.length()<=160&&s.codePoints().anyMatch(Character::isLetter)&&!version(s)&&!s.matches("(?iu)^(?:(?:8d|9d|10d|16d)\\s*(?:audio|sound)?|(?:360|spatial|binaural)\\s+audio)$");}
    static boolean isRemote(String source,String sourceUrl,boolean remote){
        if(remote)return true;
        String provider=clean(source).toLowerCase(Locale.ROOT);
        if(provider.contains("soundcloud")||provider.equals("cloud")||provider.equals("sc"))return true;
        try{String h=new URL(sourceUrl).getHost().toLowerCase(Locale.ROOT);return h.equals("soundcloud.com")||h.endsWith(".soundcloud.com")||h.endsWith(".sndcdn.com");}
        catch(Exception ignored){return false;}
    }
    private static final class Split{
        String left,right;boolean strong;
        Split(String a,String b,boolean s){left=a;right=b;strong=s;}
    }
    private static ArrayList<Split> splits(String value){
        ArrayList<Split> rows=new ArrayList<>();Matcher m=SEPARATOR.matcher(value);
        for(int n=0;n<6&&m.find();n++){
            String a=value.substring(0,m.start()).trim(),b=value.substring(m.end()).trim(),sep=m.group();
            if(a.isEmpty()||b.isEmpty()||b.length()>250)continue;
            rows.add(new Split(a,b,(Character.isWhitespace(sep.charAt(0))&&Character.isWhitespace(sep.charAt(sep.length()-1)))||sep.contains("–")||sep.contains("—")||a.matches("(?iu)^[\\p{L}]{1,5}\\d{1,5}$")));
        }return rows;
    }
    static String[] titleCredit(String title){
        ArrayList<Split> rows=splits(songName(title));
        if(rows.isEmpty())return null;Split s=rows.get(0);
        return s.strong&&plausible(s.left)&&!version(s.right)?new String[]{s.left,s.right}:null;
    }
    private static ArrayList<String[]> brackets(String title){
        ArrayList<String[]> result=new ArrayList<>();Matcher m=BRACKET.matcher(title);
        for(int n=0;n<8&&m.find();n++){
            String raw=m.group(1)!=null?m.group(1):m.group(2)!=null?m.group(2):m.group(3);
            raw=clean(raw);String a=LABEL.matcher(raw).replaceFirst("").trim();
            String song=(title.substring(0,m.start())+" "+title.substring(m.end())).replaceAll("\\s+"," ").trim();
            if(plausible(a)&&!song.isEmpty())result.add(new String[]{a,song,a.equals(raw)?"":"label"});
        }return result;
    }
    private static void addCredits(LinkedHashMap<String,String> names,String credit){
        for(String name:credit.split("(?iu)\\s+"+FEATURE+"\\s+|\\s+[&+x×]\\s+|\\s*[,;]\\s*")){
            String k=key(name);if(!k.isEmpty())names.putIfAbsent(k,name.trim());
        }
    }
    private static Result result(String title,String artist,String raw,String uploader,boolean remote){
        String song=songName(title),base=isKnown(artist)?artist:UNKNOWN;
        LinkedHashMap<String,String> guests=new LinkedHashMap<>();
        for(Pattern p:GUESTS){
            // Iterate a bounded number of explicitly labelled features only.
            for(int i=0;i<8;i++){
                Matcher m=p.matcher(song);if(!m.find())break;
                String name=clean(m.group(1)),remaining=(song.substring(0,m.start())+" "+song.substring(m.end())).replaceAll("\\s+"," ").trim();
                if(name.isEmpty()||name.length()>200||version(name)||remaining.isEmpty())break;
                addCredits(guests,name);song=remaining;
            }
        }
        String finalArtist=base;
        LinkedHashMap<String,String> names=new LinkedHashMap<>();
        if(isKnown(base))addCredits(names,base);
        boolean supplied=names.containsKey(key(raw))||same(raw,base);
        if(!guests.isEmpty()){boolean had=!names.isEmpty();guests.forEach(names::putIfAbsent);finalArtist=(had?"":"feat. ")+String.join(", ",names.values());}
        String posting=!uploader.isEmpty()&&!same(uploader,base)?uploader:remote&&isKnown(raw)&&!supplied&&!same(raw,song)&&!same(raw,title)?raw:null;
        return new Result(song,finalArtist,posting,isKnown(finalArtist));
    }
    static Result resolve(String title,String artist,String source,String sourceUrl,boolean remote,String performer,String artistCredit){
        return resolve(title,artist,source,sourceUrl,remote,performer,artistCredit,"","","");
    }
    static Result resolve(String title,String artist,String source,String sourceUrl,boolean remote,String performer,String artistCredit,String metadataArtist,String metadataTitle,String uploader){
        title=songName(title);String raw=clean(artist),upload=clean(uploader),explicitTitle=songName(metadataTitle);
        String direct=isKnown(metadataArtist)?clean(metadataArtist):isKnown(performer)?clean(performer):isKnown(artistCredit)?clean(artistCredit):"";
        boolean external=isRemote(source,sourceUrl,remote),knownUploader=!upload.isEmpty()&&same(raw,upload);
        if(isKnown(direct)){
            if(!explicitTitle.isEmpty())return result(explicitTitle,direct,raw,upload,external);
            if(same(title,direct)&&isKnown(raw)&&!same(raw,direct)&&!knownUploader)return result(raw,direct,raw,upload,external);
            for(Split s:splits(title)){
                if(same(s.left,direct)&&!version(s.right))return result(s.right,direct,raw,upload,external);
                if(same(s.right,direct)&&!version(s.left))return result(s.left,direct,raw,upload,external);
            }
            for(String[] b:brackets(title))if(same(b[0],direct))return result(b[1],direct,raw,upload,external);
            return result(title,direct,raw,upload,external);
        }
        if(!explicitTitle.isEmpty()){
            if(same(raw,explicitTitle)&&plausible(title)&&!same(title,explicitTitle))return result(explicitTitle,title,raw,upload,external);
            if(isKnown(raw)&&!knownUploader)return result(explicitTitle,raw,raw,upload,external);
        }
        if(isKnown(raw))for(Split s:splits(raw)){
            if(same(s.right,title)&&plausible(s.left))return result(title,s.left,raw,upload,external);
            if(same(s.left,title)&&plausible(s.right))return result(title,s.right,raw,upload,external);
        }
        if(external||knownUploader){
            if(isKnown(raw)&&!knownUploader){
                for(Split s:splits(title)){
                    if(same(s.left,raw)&&!version(s.right))return result(s.right,raw,raw,upload,external);
                    if(same(s.right,raw)&&!version(s.left))return result(s.left,raw,raw,upload,external);
                }
                for(String[] b:brackets(title))if(same(b[0],raw))return result(b[1],raw,raw,upload,external);
            }
            ArrayList<String[]> groups=brackets(title);
            for(String[] b:groups)if(!b[2].isEmpty())return result(b[1],b[0],raw,upload,external);
            if(knownUploader&&groups.size()==1)return result(groups.get(0)[1],groups.get(0)[0],raw,upload,external);
            String[] split=titleCredit(title);if(split!=null)return result(split[1],split[0],raw,upload,external);
        }
        return result(explicitTitle.isEmpty()?title:explicitTitle,raw,raw,upload,external);
    }
    private ArtistAttribution(){}
}
