package fun.nightwell.music;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.util.LruCache;
import android.widget.ImageView;
import java.io.File;
import java.io.FileOutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.Arrays;
import java.util.Comparator;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/** Bounded, single-flight memory/disk artwork cache shared by mini and full player. */
final class ArtworkCache {
    private final Context context;
    private final LruCache<String, Bitmap> memory = new LruCache<String, Bitmap>(24 * 1024 * 1024) {
        @Override protected int sizeOf(String key, Bitmap bitmap) { return bitmap.getByteCount(); }
    };
    private final java.util.concurrent.ThreadPoolExecutor io=new java.util.concurrent.ThreadPoolExecutor(4,4,0L,java.util.concurrent.TimeUnit.MILLISECONDS,new java.util.concurrent.ArrayBlockingQueue<>(48));
    private static int sizeFor(ImageView view){
        int w=view.getWidth(),h=view.getHeight();
        android.view.ViewGroup.LayoutParams lp=view.getLayoutParams();
        if(w<=0&&lp!=null)w=lp.width;if(h<=0&&lp!=null)h=lp.height;
        int largest=Math.max(w,h);
        return largest<=0?900:largest<=200?200:largest<=480?480:900;
    }
    private CompletableFuture<Bitmap> submit(java.util.function.Supplier<Bitmap> action){
        try{return CompletableFuture.supplyAsync(action,io);}
        catch(java.util.concurrent.RejectedExecutionException rejected){return CompletableFuture.completedFuture(null);}
    }
    void trimMemory(int level){if(level>=android.content.ComponentCallbacks2.TRIM_MEMORY_RUNNING_LOW)memory.trimToSize(8*1024*1024);}
    private final ConcurrentHashMap<String, CompletableFuture<Bitmap>> inFlight = new ConcurrentHashMap<>();
    // A missing provider cover must not be re-downloaded whenever a ListView
    // recycles its row. Use monotonic time so clock changes cannot extend it.
    private final ConcurrentHashMap<String,Long> retryAfter = new ConcurrentHashMap<>();
    private static final long FAILURE_BACKOFF_MS = 8000;
    private final java.util.concurrent.atomic.AtomicInteger savedCount=new java.util.concurrent.atomic.AtomicInteger();
    private volatile boolean closed;
    private final android.os.Handler main=new android.os.Handler(android.os.Looper.getMainLooper());

    private boolean temporarilyUnavailable(String identity) {
        Long until = retryAfter.get(identity);
        if (until == null) return false;
        if (until > android.os.SystemClock.elapsedRealtime()) return true;
        retryAfter.remove(identity,until);
        return false;
    }
    private void markUnavailable(String identity) {
        long now = android.os.SystemClock.elapsedRealtime();
        retryAfter.put(identity,now+FAILURE_BACKOFF_MS);
        if (retryAfter.size()>256) {
            for (java.util.Map.Entry<String,Long> item:retryAfter.entrySet())
                if (item.getValue()<=now) retryAfter.remove(item.getKey(),item.getValue());
            int extra=retryAfter.size()-224;
            if(extra>0)for(String old:retryAfter.keySet()) {
                retryAfter.remove(old);
                if(--extra<=0)break;
            }
        }
    }

    ArtworkCache(Context context) { this.context = context.getApplicationContext(); }
    private boolean valid(String path) { return path != null && path.startsWith("/api/covers/"); }
    private String key(String origin, String path,int size) { return origin + path+"|"+size; }
    void load(ImageView target, String origin, String path) {
        if(closed)return;
        if (!valid(path)) { target.setTag(null); target.setImageDrawable(null); return; }
        int size=sizeFor(target);String identity = key(origin,path,size);
        if(identity.equals(target.getTag())&&target.getDrawable()!=null)return;
        if(!identity.equals(target.getTag()))target.setImageDrawable(null);
        target.setTag(identity);
        Bitmap cached = memory.get(identity);
        if (cached != null) { target.setImageBitmap(cached); return; }
        if (temporarilyUnavailable(identity)) return;
        if(io.getQueue().remainingCapacity()==0){java.lang.ref.WeakReference<ImageView> ref=new java.lang.ref.WeakReference<>(target);main.postDelayed(()->{ImageView view=ref.get();if(!closed&&view!=null&&view.isShown()&&identity.equals(view.getTag())&&view.getDrawable()==null)load(view,origin,path);},400);return;}
        CompletableFuture<Bitmap> job = request(origin,path,size);
        deliver(target,identity,job);
    }
    private void deliver(ImageView target,String identity,CompletableFuture<Bitmap> job){
        java.lang.ref.WeakReference<ImageView> ref=new java.lang.ref.WeakReference<>(target);
        job.thenAccept(bitmap->{if(bitmap==null||closed)return;main.post(()->{ImageView view=ref.get();if(!closed&&view!=null&&identity.equals(view.getTag()))view.setImageBitmap(bitmap);});});
    }
    void loadGlowPalette(String origin,String path,java.util.function.Consumer<ArtworkGlowPalette> callback){
        if(closed||!valid(path)){main.post(()->callback.accept(null));return;}
        String identity=key(origin,path,200);Bitmap cached=memory.get(identity);
        CompletableFuture<Bitmap> job=cached==null?request(origin,path,200):CompletableFuture.completedFuture(cached);
        job.thenApplyAsync(bitmap->bitmap==null?null:ArtworkGlowPalette.extract(bitmap),io).whenComplete((palette,error)->main.post(()->{if(!closed)callback.accept(error==null?palette:null);}));
    }
    void prefetch(String origin, String path) {
        if(closed)return;
        if (io.getQueue().size()<12 && valid(path) && memory.get(key(origin,path,200)) == null) request(origin,path,200);
    }
    private CompletableFuture<Bitmap> request(String origin, String path,int size) {
        String identity = key(origin,path,size);
        if(closed)return CompletableFuture.completedFuture(null);
        if (temporarilyUnavailable(identity)) return CompletableFuture.completedFuture(null);
        CompletableFuture<Bitmap> job = inFlight.computeIfAbsent(identity,
            k -> submit(() -> decodeAndFetch(origin,path,identity,size)));
        job.whenComplete((result,error) -> {
            inFlight.remove(identity,job);
            if (error != null || result == null) {if(io.getQueue().remainingCapacity()>0)markUnavailable(identity);}
            else retryAfter.remove(identity);
        });
        return job;
    }
    private Bitmap decodeAndFetch(String origin, String path, String identity,int size) {
        File folder = new File(context.getCacheDir(),"nightwell-covers-v1");
        File saved = new File(folder,digest(origin+path)+".image");
        try {
            if (saved.isFile() && saved.length() <= 5 * 1024 * 1024 &&
                System.currentTimeMillis()-saved.lastModified() < 45L*24*60*60*1000) {
                Bitmap bitmap = decode(java.nio.file.Files.readAllBytes(saved.toPath()),size);
                if (bitmap != null) { memory.put(identity,bitmap); return bitmap; }
            }
            URL url = new URL(new URL(origin),path);
            if (!ServerAddress.sameOrigin(origin,url.toString())) return null;
            HttpURLConnection c = (HttpURLConnection)url.openConnection();
            c.setInstanceFollowRedirects(false);
            c.setConnectTimeout(8000);c.setReadTimeout(12000);
            c.setRequestProperty("Cookie",NativeAPI.cookie(context,origin));
            byte[] bytes;
            try {
                if (c.getResponseCode()!=200 || c.getContentLengthLong()>5*1024*1024) return null;
                String type=c.getContentType();
                if (type!=null&&!type.toLowerCase(java.util.Locale.ROOT).startsWith("image/"))return null;
                bytes=NativeAPI.read(c.getInputStream(),5*1024*1024);
            } finally { c.disconnect(); }
            Bitmap bitmap=decode(bytes,size);
            if (bitmap==null)return null;
            if(closed)return null;
            memory.put(identity,bitmap);
            if (folder.exists() || folder.mkdirs()) {
                File tmp = new File(folder,digest(origin+path)+"."+java.util.UUID.randomUUID()+".tmp");
                try {try (FileOutputStream out=new FileOutputStream(tmp)) {out.write(bytes);}tmp.renameTo(saved);}finally{tmp.delete();}
                if (savedCount.incrementAndGet()%10==0) prune(folder);
            }
            return bitmap;
        } catch (Exception ignored) {
            try {
                if (saved.isFile()&&saved.length()<=5*1024*1024) {
                    Bitmap bitmap=decode(java.nio.file.Files.readAllBytes(saved.toPath()),size);
                    if(bitmap!=null&&!closed)memory.put(identity,bitmap);
                    return bitmap;
                }
            } catch (Exception ignoredToo) {}
            return null;
        }
    }
    private static Bitmap decode(byte[] data,int size) {
        BitmapFactory.Options options=new BitmapFactory.Options();
        options.inJustDecodeBounds=true;
        BitmapFactory.decodeByteArray(data,0,data.length,options);
        if (options.outWidth<=0||options.outHeight<=0||data.length>5*1024*1024)return null;
        int largest=Math.max(options.outWidth,options.outHeight),sample=1;
        if(largest>32768)return null;
        while(largest/sample>size&&sample<32768)sample*=2;
        options.inJustDecodeBounds=false;
        options.inSampleSize=sample;
        // A malformed or exceptionally large compressed image must not crash the player.
        try{return BitmapFactory.decodeByteArray(data,0,data.length,options);}
        catch(IllegalArgumentException|OutOfMemoryError invalid){return null;}
    }
    private static String digest(String value) {
        try {
            byte[] bytes=MessageDigest.getInstance("SHA-256").digest(value.getBytes(StandardCharsets.UTF_8));
            StringBuilder result=new StringBuilder();
            for (byte b:bytes) result.append(String.format(java.util.Locale.ROOT,"%02x",b&255));
            return result.toString();
        } catch(Exception ignored){return Integer.toHexString(value.hashCode());}
    }
    private static void prune(File folder) {
        File[] files=folder.listFiles((dir,name)->name.endsWith(".image"));
        if(files==null)return;
        long bytes=0;for(File file:files)bytes+=file.length();
        if(files.length<=100&&bytes<=128L*1024*1024)return;
        Arrays.sort(files,Comparator.comparingLong(File::lastModified));
        for(int i=0;i<files.length&&(files.length-i>100||bytes>128L*1024*1024);i++){long length=files[i].length();if(files[i].delete())bytes-=length;}
    }
    private final java.util.concurrent.ThreadPoolExecutor artistIO=new java.util.concurrent.ThreadPoolExecutor(2,2,0L,java.util.concurrent.TimeUnit.MILLISECONDS,new java.util.concurrent.ArrayBlockingQueue<>(16));
    private final java.util.concurrent.atomic.AtomicLong artistGeneration=new java.util.concurrent.atomic.AtomicLong();
    private static final class ArtistURL {
        final String url;final long expires;
        ArtistURL(String url){this.url=url;expires=android.os.SystemClock.elapsedRealtime()+10000;}
    }
    private final ConcurrentHashMap<String,ArtistURL> artistURLs=new ConcurrentHashMap<>();
    void resetArtists(){artistGeneration.incrementAndGet();artistURLs.clear();memory.evictAll();}
    private CompletableFuture<Bitmap> submitArtist(java.util.function.Supplier<Bitmap> work){
        try{return CompletableFuture.supplyAsync(work,artistIO);}
        catch(java.util.concurrent.RejectedExecutionException e){return CompletableFuture.completedFuture(null);}
    }
    /** Server overrides first, separately bounded from audio cover work. */
    void loadArtistByName(ImageView target,String name,String knownUrl,NativeAPI client,String owner) {
        if(closed||name==null||name.trim().isEmpty()||client==null)return;
        int size=sizeFor(target);String origin=client.origin;
        long generation=artistGeneration.get();
        String scope=origin+"|"+owner+"|"+generation+"|"+RecommendationOrder.key(name);
        String identity="artist-name-v4|"+scope+"|"+size;
        if(!identity.equals(target.getTag()))target.setImageDrawable(null);
        target.setTag(identity);
        if(temporarilyUnavailable(identity))return;
        CompletableFuture<Bitmap> job=inFlight.computeIfAbsent(identity,k->submitArtist(()->{
            if(closed||artistGeneration.get()!=generation)return null;
            String candidate=knownUrl;
            ArtistURL found=artistURLs.get(scope);
            if(found!=null&&found.expires>android.os.SystemClock.elapsedRealtime())candidate=found.url;
            else if(!owner.isEmpty()){
                try{
                    org.json.JSONObject response=client.artistAvatar(name);
                    if(response.has("image_url")){
                        candidate=response.isNull("image_url")?"":response.optString("image_url","");
                        if(artistGeneration.get()!=generation)return null;
                        if(artistURLs.size()>=128)artistURLs.clear();
                        artistURLs.put(scope,new ArtistURL(candidate));
                    }
                }catch(Exception ignored){}
            }
            if(closed||artistGeneration.get()!=generation)return null;
            if(candidate!=null&&!candidate.trim().isEmpty()){
                try{
                    URL resolved=new URL(new URL(origin),candidate);
                    String address=resolved.toString();
                    String imageKey="artist-server-v4|"+scope+"|"+address+"|"+size;
                    Bitmap bitmap=memory.get(imageKey);
                    if(bitmap==null)bitmap=fetchArtistImage(address,size,imageKey,origin);
                    if(bitmap!=null)return bitmap;
                }catch(Exception ignored){}
            }
            String fallbackKey="artist-source-v4|"+RecommendationOrder.key(name)+"|"+size;
            Bitmap cached=memory.get(fallbackKey);
            if(cached!=null)return cached;
            File folder=new File(context.getCacheDir(),"nightwell-artist-photos-v4");
            File saved=new File(folder,digest(fallbackKey)+".image");
            try{
                if(saved.isFile()&&saved.length()<=5*1024*1024){
                    Bitmap bitmap=decode(java.nio.file.Files.readAllBytes(saved.toPath()),size);
                    if(bitmap!=null){memory.put(fallbackKey,bitmap);return bitmap;}
                }
            }catch(Exception ignored){}
            if(closed||artistGeneration.get()!=generation)return null;
            String direct=DeviceArtistPhotos.lookup(name);
            Bitmap bitmap=direct.isEmpty()?null:fetchArtistImage(direct,size,fallbackKey);
            if(bitmap!=null&&!closed&&(folder.exists()||folder.mkdirs())){
                File temp=new File(folder,digest(fallbackKey)+"."+java.util.UUID.randomUUID()+".tmp");
                try{try(FileOutputStream out=new FileOutputStream(temp)){bitmap.compress(Bitmap.CompressFormat.JPEG,90,out);}temp.renameTo(saved);}
                catch(Exception ignored){}finally{temp.delete();}
                if(savedCount.incrementAndGet()%10==0)prune(folder);
            }
            return bitmap;
        }));
        java.lang.ref.WeakReference<ImageView> ref=new java.lang.ref.WeakReference<>(target);
        job.whenComplete((bitmap,error)->{
            inFlight.remove(identity,job);
            if(closed||artistGeneration.get()!=generation)return;
            if(bitmap==null||error!=null){markUnavailable(identity);return;}
            retryAfter.remove(identity);
            main.post(()->{ImageView view=ref.get();if(!closed&&artistGeneration.get()==generation&&view!=null&&identity.equals(view.getTag()))view.setImageBitmap(bitmap);});
        });
    }

    /** Load a server-approved HTTPS artist portrait, never track cover art. */
    void loadArtist(ImageView target, String imageUrl) {
        if(closed)return;
        if (imageUrl == null || imageUrl.length() > 2048 || !imageUrl.startsWith("https://")) {
            target.setTag(null);
            target.setImageDrawable(null);
            return;
        }
        int size=sizeFor(target);String identity = "artist|" + imageUrl+"|"+size;
        if(identity.equals(target.getTag())&&target.getDrawable()!=null)return;
        if(!identity.equals(target.getTag()))target.setImageDrawable(null);
        target.setTag(identity);
        Bitmap cached = memory.get(identity);
        if (cached != null) {
            target.setImageBitmap(cached);
            return;
        }
        if (temporarilyUnavailable(identity)) return;
        CompletableFuture<Bitmap> job = inFlight.computeIfAbsent(identity,
            key -> submit(() -> fetchArtistImage(imageUrl,size,identity)));
        job.whenComplete((bitmap, error) -> {
            inFlight.remove(identity, job);
            if (bitmap == null || error != null) {
                markUnavailable(identity);
                return;
            }
            retryAfter.remove(identity);
        });
        deliver(target,identity,job);
    }
    private Bitmap fetchArtistImage(String address,int size,String identity) {
        return fetchArtistImage(address,size,identity,null);
    }
    private Bitmap fetchArtistImage(String address,int size,String identity,String origin) {
        HttpURLConnection connection = null;
        try {
            URL url = new URL(address);
            if (!"https".equalsIgnoreCase(url.getProtocol()) || url.getUserInfo() != null) return null;
            connection = (HttpURLConnection)url.openConnection();
            connection.setInstanceFollowRedirects(false);
            connection.setConnectTimeout(6000);
            connection.setReadTimeout(8000);
            if(origin!=null&&ServerAddress.sameOrigin(origin,address)){
                connection.setUseCaches(false);
                connection.setRequestProperty("Cache-Control","no-cache");
                connection.setRequestProperty("Cookie",NativeAPI.cookie(context,origin));
                connection.setRequestProperty("X-NW-Device-ID",NativeAPI.deviceID(context));
                connection.setRequestProperty("X-NW-Device-Platform","android");
            }
            if (connection.getResponseCode() != 200 ||
                    connection.getContentLengthLong() > 5 * 1024 * 1024) return null;
            String type = connection.getContentType();
            if (type == null || !type.toLowerCase(java.util.Locale.ROOT).startsWith("image/")) return null;
            Bitmap bitmap = decode(NativeAPI.read(connection.getInputStream(), 5 * 1024 * 1024),size);
            if (bitmap != null) memory.put(identity, bitmap);
            return bitmap;
        } catch (Exception ignored) { return null; }
        finally { if (connection != null) connection.disconnect(); }
    }
    void close() { closed=true;main.removeCallbacksAndMessages(null);io.shutdownNow(); artistIO.shutdownNow(); artistURLs.clear(); inFlight.clear(); retryAfter.clear(); memory.evictAll(); }
}
