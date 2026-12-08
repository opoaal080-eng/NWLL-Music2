package fun.nightwell.music;

import android.content.Context;
import android.util.AtomicFile;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.*;

/** Large rebuildable playlists are stored in account-scoped atomic files, not preferences. */
final class PlaylistSnapshotCache {
    private static final long MAX_ITEM=16_000_000L,MAX_TOTAL=128_000_000L;
    private static final int MAX_FILES=64;
    private static File directory(Context context){return new File(context.getFilesDir(),"playlist-snapshots-v2");}
    private static File file(Context context,String key)throws Exception{
        byte[] digest=MessageDigest.getInstance("SHA-256").digest(key.getBytes(StandardCharsets.UTF_8));
        StringBuilder name=new StringBuilder();for(byte b:digest)name.append(String.format(Locale.ROOT,"%02x",b&255));
        return new File(directory(context),name+".json");
    }
    static synchronized String read(Context context,String key,String fallback){
        try{
            File path=file(context,key);AtomicFile atomic=new AtomicFile(path);
            try(FileInputStream in=atomic.openRead()){
                long size=in.getChannel().size();if(size<=0||size>MAX_ITEM)throw new IOException("Invalid snapshot size");
                ByteArrayOutputStream out=new ByteArrayOutputStream((int)size);byte[] block=new byte[32768];
                for(int n;(n=in.read(block))>=0;){if(n==0)continue;if(out.size()+n>MAX_ITEM)throw new IOException("Snapshot size changed");out.write(block,0,n);}
                path.setLastModified(System.currentTimeMillis());return new String(out.toByteArray(),StandardCharsets.UTF_8);
            }
        }catch(Exception ignored){}
        return context.getSharedPreferences("playlist-snapshots",Context.MODE_PRIVATE).getString(key,fallback);
    }
    static synchronized boolean contains(Context context,String key){try{if(file(context,key).isFile())return true;}catch(Exception ignored){}return context.getSharedPreferences("playlist-snapshots",Context.MODE_PRIVATE).contains(key);}
    static synchronized boolean write(Context context,String key,String payload){
        if(payload==null)return false;
        byte[] bytes=payload.getBytes(StandardCharsets.UTF_8);if(bytes.length==0||bytes.length>MAX_ITEM)return false;
        try{
            File dir=directory(context);if(!dir.exists()&&!dir.mkdirs())return false;
            AtomicFile atomic=new AtomicFile(file(context,key));FileOutputStream stream=null;
            try{stream=atomic.startWrite();stream.write(bytes);atomic.finishWrite(stream);stream=null;}
            finally{if(stream!=null)atomic.failWrite(stream);}
            context.getSharedPreferences("playlist-snapshots",Context.MODE_PRIVATE).edit().remove(key).apply();
            prune(dir);return true;
        }catch(Exception failed){android.util.Log.w("NightwellMusic","Playlist snapshot not saved",failed);return false;}
    }
    private static void prune(File dir){
        File[] files=dir.listFiles(f->f.isFile()&&f.getName().endsWith(".json"));if(files==null)return;
        Arrays.sort(files,(a,b)->Long.compare(b.lastModified(),a.lastModified()));
        long total=0;for(int i=0;i<files.length;i++){total+=files[i].length();if(i>=MAX_FILES||total>MAX_TOTAL)new AtomicFile(files[i]).delete();}
    }
    static synchronized void remove(Context context,String key){
        try{new AtomicFile(file(context,key)).delete();}catch(Exception ignored){}
        context.getSharedPreferences("playlist-snapshots",Context.MODE_PRIVATE).edit().remove(key).apply();
    }
}
