package fun.nightwell.music;
import android.util.AtomicFile;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.*;
import org.json.*;
final class TransferCatalogV2 {
    static synchronized JSONArray load(NativeAPI client,String owner)throws Exception {
        if(owner==null||owner.isEmpty())throw new IOException("Войди в аккаунт");
        byte[] digest=MessageDigest.getInstance("SHA-256").digest((client.origin+"|"+owner).getBytes(StandardCharsets.UTF_8));
        StringBuilder key=new StringBuilder();
        for(byte b:digest)key.append(String.format(Locale.ROOT,"%02x",b&255));
        AtomicFile file=new AtomicFile(new File(client.context.getCacheDir(),"transfer-v2-"+key+".json"));
        JSONObject old=null;
        try {old=new JSONObject(new String(NativeAPI.read(file.openRead(),64*1024*1024),StandardCharsets.UTF_8));}
        catch(Exception ignored){}
        String revision=old==null?"":old.optString("revision");
        JSONArray cached=old==null?null:old.optJSONArray("tracks");
        if(cached==null)revision="";
        JSONObject page;
        try{page=client.request("api/v2/transfer/catalog"+(revision.isEmpty()?"":"?since="+java.net.URLEncoder.encode(revision,"UTF-8")));}
        catch(NetworkRetry.HttpFailure e){if(e.status==404)throw new IOException("Установи серверное обновление Local-First Transfer 2.0.");throw e;}
        JSONArray changed=page.optJSONArray("tracks"),removed=page.optJSONArray("removed");
        boolean full=page.optBoolean("full",false);
        String next=page.optString("revision");
        if(page.optInt("schema")!=2||next.isEmpty()||changed==null||removed==null||(!full&&revision.isEmpty()))
            throw new IOException("Некорректная версия каталога");
        LinkedHashMap<String,JSONObject> byId=new LinkedHashMap<>();
        if(!full)for(int i=0;i<cached.length();i++){JSONObject row=cached.optJSONObject(i);if(row!=null&&!row.optString("id").isEmpty())byId.put(row.optString("id"),row);}
        for(int i=0;i<removed.length();i++)byId.remove(removed.optString(i));
        for(int i=0;i<changed.length();i++){JSONObject row=changed.getJSONObject(i);String id=row.getString("id");if(id.isEmpty())throw new IOException("Некорректный трек каталога");byId.put(id,row);}
        JSONArray rows=new JSONArray();
        for(JSONObject row:byId.values())rows.put(row);
        if(full||!next.equals(revision)){
            JSONObject state=new JSONObject().put("revision",next).put("tracks",rows);
            FileOutputStream out=null;
            try{out=file.startWrite();out.write(state.toString().getBytes(StandardCharsets.UTF_8));file.finishWrite(out);}
            catch(Exception ignored){if(out!=null)file.failWrite(out);}
        }
        return rows;
    }
}
