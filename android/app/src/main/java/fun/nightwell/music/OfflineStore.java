package fun.nightwell.music;
import android.content.Context;
import org.json.*;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import android.media.MediaExtractor;
import android.media.MediaFormat;

final class OfflineStore {
    // An artwork/title record must never be mistaken for a playable download.
    private static final java.util.Map<String,String> checked=new java.util.concurrent.ConcurrentHashMap<>();
    private static final Object[] locks=new Object[64];
    static { for(int i=0;i<locks.length;i++)locks[i]=new Object(); }
    private static Object lock(File file){return locks[(file.getAbsolutePath().hashCode()&0x7fffffff)%locks.length];}
    private static boolean playable(File file) {
        if(!file.isFile() || file.length()<=256 || file.length()>STREAM_LIMIT)return false;
        String stamp=file.length()+"|"+file.lastModified(),key=file.getAbsolutePath();
        String cached=checked.get(key);
        if(cached!=null && cached.substring(2).equals(stamp))return cached.startsWith("1|");
        MediaExtractor extractor=new MediaExtractor();
        boolean found=false;
        try{
            extractor.setDataSource(file.getAbsolutePath());
            for(int i=0;i<extractor.getTrackCount();i++){
                MediaFormat format=extractor.getTrackFormat(i);
                String mime=format.getString(MediaFormat.KEY_MIME);
                if(mime!=null&&mime.startsWith("audio/")){found=true;break;}
            }
        }catch(Exception ignored){}finally{extractor.release();}
        if(checked.size()>2500)checked.clear();
        if(file.isFile()&&stamp.equals(file.length()+"|"+file.lastModified()))checked.put(key,(found?"1|":"0|")+stamp);
        return found;
    }
    static void importFile(Context context,String origin,android.net.Uri uri)throws Exception {
        String name="Локальный трек";
        try(android.database.Cursor cursor=context.getContentResolver().query(uri,null,null,null,null)){if(cursor!=null&&cursor.moveToFirst()){int index=cursor.getColumnIndex(android.provider.OpenableColumns.DISPLAY_NAME);if(index>=0)name=cursor.getString(index);}}
        
        String id="local_"+java.util.UUID.randomUUID().toString().replace("-","");
        File root=directory(context,origin,"device");
        String mime=context.getContentResolver().getType(uri);
        JSONObject meta=new JSONObject().put("id",id).put("title",name).put("artist","На этом устройстве").put("_offline",true).put("_offline_account","device").put("_mime",mime==null?"audio/mpeg":mime);
        File audio=new File(root,id+".m4a");
        File temp=File.createTempFile("import-", ".tmp",root);
        try{
            long size=0;
            try(InputStream in=context.getContentResolver().openInputStream(uri);FileOutputStream out=new FileOutputStream(temp)){
                if(in==null)throw new IOException("Unable to open audio");
                byte[] buffer=new byte[32768];int count;
                while((count=in.read(buffer))!=-1){if(Thread.currentThread().isInterrupted())throw new InterruptedIOException();size+=count;if(size>STREAM_LIMIT)throw new IOException("Слишком большой файл");out.write(buffer,0,count);}
                out.getFD().sync();
            }
            if(!playable(temp))throw new IOException("Неподдерживаемый или повреждённый аудиофайл");
            meta.put("offline_bytes",size);
            commitPair(temp,audio,new File(root,id+".json"),meta.toString().getBytes(StandardCharsets.UTF_8));
        }finally{temp.delete();checked.remove(temp.getAbsolutePath());}
    }
    static void saveStream(Context context,String origin,String account,JSONObject track,InputStream input)throws Exception {
        String id=track.getString("id");if(!valid(id))throw new IOException("Invalid track");
        File root=directory(context,origin,account),target=new File(root,id+".m4a"),temp=File.createTempFile("download-", ".tmp",root);
        long size=0;byte[] header=new byte[8];int headerSize=0;
        try{
            try(FileOutputStream out=new FileOutputStream(temp)){
                byte[] buffer=new byte[16384];int n;while((n=input.read(buffer))!=-1){if(Thread.currentThread().isInterrupted())throw new InterruptedIOException();size+=n;if(size>STREAM_LIMIT)throw new IOException("Слишком большой файл");if(headerSize<8){int copy=Math.min(n,8-headerSize);System.arraycopy(buffer,0,header,headerSize,copy);headerSize+=copy;}out.write(buffer,0,n);}out.getFD().sync();
            }
            if(size<=256||headerSize<8||!new String(header,4,4,StandardCharsets.US_ASCII).equals("ftyp")||!playable(temp))throw new IOException("Invalid audio");
            JSONObject meta=new JSONObject(track.toString()).put("_offline",true).put("_offline_account",account).put("offline_bytes",size);
            byte[] bytes=meta.toString().getBytes(StandardCharsets.UTF_8);if(bytes.length>2*1024*1024)throw new IOException("Metadata too large");
            commitPair(temp,target,new File(root,id+".json"),bytes);
        }finally{temp.delete();checked.remove(temp.getAbsolutePath());}
    }
    static final int LIMIT=32*1024*1024;
    private static final int STREAM_LIMIT=256*1024*1024;
    private static boolean valid(String s){return s!=null&&s.matches("[A-Za-z0-9_-]{1,80}");}
    private static File directory(Context context,String origin,String account) throws Exception {
        if(!valid(account))throw new IOException("Invalid account");
        byte[] hash=MessageDigest.getInstance("SHA-256").digest((origin.replaceAll("/+$","")+"|"+account).getBytes(StandardCharsets.UTF_8));
        StringBuilder key=new StringBuilder();for(byte b:hash)key.append(String.format("%02x",b&255));
        String scope=account.matches("local_[a-f0-9]{64}")?account.substring(6):key.toString();
        File root=new File(new File(context.getFilesDir(),"offline"),scope);if(!root.isDirectory()&&!root.mkdirs()&&!root.isDirectory())throw new IOException("Storage unavailable");return root;
    }
    static File audio(Context context,String origin,String account,String id){
        try{if(!valid(id))return null;File root=directory(context,origin,account),file=new File(root,id+".m4a");File meta=new File(root,id+".json");synchronized(lock(file)){if(!meta.isFile()||!playable(file))return null;return file;}}catch(Exception e){return null;}
    }
    static File audioForOwner(Context c,String origin,String owner,String requested,String id){
        String account=owner==null||owner.isEmpty()?"device":owner;
        if(requested==null||requested.isEmpty())requested=account;
        if(requested.equals(account)||requested.equals("device"))return audio(c,origin,requested,id);
        // Old saved playback queues used hashed directory IDs. Accept only the
        // hash of this account or the device-local import directory.
        try{for(String scope:new String[]{account,"device"})if(requested.equals("local_"+directory(c,origin,scope).getName()))return audio(c,origin,scope,id);}catch(Exception ignored){}
        return null;
    }
    private static void move(File from,File to)throws IOException{java.nio.file.Files.move(from.toPath(),to.toPath(),java.nio.file.StandardCopyOption.REPLACE_EXISTING);}
    private static void commitPair(File staged,File audio,File meta,byte[] data)throws IOException{
        File parent=audio.getParentFile();
        File metadata=File.createTempFile("metadata-", ".tmp",parent);
        String suffix=".backup-"+java.util.UUID.randomUUID();
        File oldAudio=new File(parent,audio.getName()+suffix),oldMeta=new File(parent,meta.getName()+suffix);
        try{
            try(FileOutputStream out=new FileOutputStream(metadata)){out.write(data);out.getFD().sync();}
            synchronized(lock(audio)){
                boolean installedAudio=false,installedMeta=false,success=false;
                try{
                    if(audio.exists())move(audio,oldAudio);
                    if(meta.exists())move(meta,oldMeta);
                    move(staged,audio);installedAudio=true;move(metadata,meta);installedMeta=true;
                    checked.put(audio.getAbsolutePath(),"1|"+audio.length()+"|"+audio.lastModified());success=true;
                }catch(IOException failure){
                    checked.remove(audio.getAbsolutePath());
                    if(installedAudio)audio.delete();if(installedMeta)meta.delete();
                    try{if(oldAudio.exists())move(oldAudio,audio);}catch(IOException rollback){failure.addSuppressed(rollback);}
                    try{if(oldMeta.exists())move(oldMeta,meta);}catch(IOException rollback){failure.addSuppressed(rollback);}
                    throw failure;
                }finally{if(success){oldAudio.delete();oldMeta.delete();}}
            }
        }finally{metadata.delete();}
    }
    private static void atomic(File file,byte[] data) throws IOException {
        File temp=File.createTempFile("metadata-", ".tmp",file.getParentFile());
        try{
            try(FileOutputStream out=new FileOutputStream(temp)){out.write(data);out.getFD().sync();}
            if(!temp.renameTo(file))throw new IOException("Unable to save");
        }finally{temp.delete();}
    }
    static String operation(Context context,String origin,String raw){
        try{
            JSONObject body=new JSONObject(raw);String op=body.getString("op");
            if(op.equals("listAll")){
                String owner=body.optString("account","device");
                JSONArray tracks=new JSONArray(),damaged=new JSONArray();
                for(String scope:new java.util.LinkedHashSet<>(java.util.Arrays.asList(owner,"device"))){
                    File dir=directory(context,origin,scope);File[] files=dir.listFiles();if(files==null)continue;
                    for(File f:files)if(f.getName().endsWith(".json")&&f.length()<=2*1024*1024){
                        try{byte[] data=new byte[(int)f.length()];try(DataInputStream in=new DataInputStream(new FileInputStream(f))){in.readFully(data);}
                            JSONObject t=new JSONObject(new String(data,StandardCharsets.UTF_8));String id=t.optString("id");
                            if(valid(id)){
                                File audio=new File(dir,id+".m4a");long expected=t.optLong("offline_bytes",0);
                                t.put("_offline_account",scope);
                                if(playable(audio)&&(expected<=0||expected==audio.length()))tracks.put(t.put("_offline",true));
                                else damaged.put(t);
                            }
                        }catch(Exception failure){android.util.Log.w("NightwellMusic","Invalid offline metadata");}
                    }
                }
                return new JSONObject().put("tracks",tracks).put("damaged",damaged).toString();
            }
            String account=body.optString("account","device");File root=directory(context,origin,account);
            if(op.equals("list")){
                JSONArray tracks=new JSONArray();File[] files=root.listFiles();if(files!=null)for(File f:files)if(f.getName().endsWith(".json")&&f.length()<2*1024*1024){
                    try{byte[] data=new byte[(int)f.length()];try(DataInputStream in=new DataInputStream(new FileInputStream(f))){in.readFully(data);}JSONObject t=new JSONObject(new String(data,StandardCharsets.UTF_8));if(audio(context,origin,account,t.optString("id"))!=null)tracks.put(t);}catch(Exception ignored){}
                }return new JSONObject().put("tracks",tracks).toString();
            }
            String id=body.getString("id");if(!valid(id))throw new IOException("Invalid track");File audio=new File(root,id+".m4a"),meta=new File(root,id+".json");
            if(op.equals("remove")){synchronized(lock(audio)){if(audio.exists()&&!audio.delete())throw new IOException("Audio delete failed");if(meta.exists()&&!meta.delete())throw new IOException("Metadata delete failed");checked.remove(audio.getAbsolutePath());}return "{\"ok\":true}";}
            String encoded=body.optString("audio");if(!op.equals("save")||encoded.length()>LIMIT*4/3+4)throw new IOException("Invalid audio");
            byte[] bytes=android.util.Base64.decode(encoded,android.util.Base64.DEFAULT);if(bytes.length<=256||bytes.length>LIMIT||!new String(bytes,4,4,StandardCharsets.US_ASCII).equals("ftyp"))throw new IOException("Invalid audio");
            JSONObject track=body.getJSONObject("track");if(!track.optString("id").equals(id))throw new IOException("Invalid metadata");track.put("_offline",true).put("_offline_account",account).put("offline_bytes",bytes.length);
            byte[] metadata=track.toString().getBytes(StandardCharsets.UTF_8);if(metadata.length>2*1024*1024)throw new IOException("Metadata too large");
            File staging=new File(root,id+"."+java.util.UUID.randomUUID()+".m4a");
            try{
                atomic(staging,bytes);
                if(!playable(staging))throw new IOException("Invalid audio");
                commitPair(staging,audio,meta,metadata);
            }finally{staging.delete();checked.remove(staging.getAbsolutePath());}
            return new JSONObject().put("ok",true).put("size",bytes.length).toString();
        }catch(Exception e){android.util.Log.w("NightwellMusic","Offline operation failed",e);return "{\"error\":\"Не удалось выполнить операцию с офлайн-треком\"}";}
    }
}

