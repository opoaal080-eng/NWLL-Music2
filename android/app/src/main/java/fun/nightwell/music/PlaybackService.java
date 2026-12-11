package fun.nightwell.music;

import android.app.PendingIntent;
import android.content.Intent;
import android.os.Binder;
import android.os.IBinder;
import androidx.media3.common.AudioAttributes;
import androidx.media3.common.C;
import androidx.media3.common.MediaItem;
import androidx.media3.common.MediaMetadata;
import androidx.media3.common.Player;
import androidx.media3.datasource.DefaultHttpDataSource;
import androidx.media3.datasource.DataSource;
import androidx.media3.datasource.DataSpec;
import androidx.media3.datasource.ResolvingDataSource;
import androidx.media3.datasource.cache.CacheDataSource;
import androidx.media3.datasource.cache.SimpleCache;
import androidx.media3.datasource.cache.LeastRecentlyUsedCacheEvictor;
import androidx.media3.database.StandaloneDatabaseProvider;
import androidx.media3.exoplayer.ExoPlayer;
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory;
import androidx.media3.exoplayer.source.MediaSource;
import androidx.media3.exoplayer.hls.HlsMediaSource;
import androidx.media3.exoplayer.hls.HlsDataSourceFactory;
import androidx.media3.session.MediaSession;
import androidx.media3.session.MediaSessionService;
import org.json.JSONArray;
import org.json.JSONObject;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.ArrayDeque;
import java.util.concurrent.Executors;
import java.util.concurrent.ExecutorService;
import java.net.URLEncoder;
import android.os.Handler;
import android.os.Looper;
import android.net.Uri;
import android.os.Bundle;
import androidx.media3.common.MimeTypes;

@androidx.annotation.OptIn(markerClass = androidx.media3.common.util.UnstableApi.class)
public final class PlaybackService extends MediaSessionService {
    private final Binder binder = new LocalBinder();
    ExoPlayer player;
    final PremiumEqualizer premiumEqualizer = new PremiumEqualizer();
    private final AcousticProcessor acoustic = new AcousticProcessor();
    private final LocalAudioMeter audioMeter = new LocalAudioMeter();
    private MediaSession session;
    private SimpleCache audioCache;
    private DefaultMediaSourceFactory fileSources;
    private HlsMediaSource.Factory hlsSources;
    private CacheDataSource.Factory cachedSources;
    private final ExecutorService audioPrefetchIO = Executors.newSingleThreadExecutor();
    private volatile int audioPrefetchGeneration = 0;
    private long queueRevision;
    long queueRevision(){return queueRevision;}
    private long cachedQueueRevision=-1;
    private volatile JSONObject catalogDisplayMetadata=new JSONObject();
    private volatile String catalogMetadataScope="";
    void applyCatalogMetadata(String base,String owner,JSONObject records){
        catalogMetadataScope=CatalogSyncCache.scope(base,owner);
        catalogDisplayMetadata=records==null?new JSONObject():records;queueRevision++;
    }
    private JSONObject catalogMetadataFor(String base,String owner){
        String scope=CatalogSyncCache.scope(base,owner);
        if(scope.equals(catalogMetadataScope))return catalogDisplayMetadata;
        JSONObject records=CatalogSyncCache.load(this,scope).optJSONObject("records");
        return records==null?new JSONObject():records;
    }
    private JSONArray cachedQueueTracks=new JSONArray(),cachedQueueIds=new JSONArray();
    private int bufferChoiceSeconds = 0; // 0: automatic time/size-based buffering
    private boolean unmeteredConnection() {
        try {
            android.net.ConnectivityManager cm = (android.net.ConnectivityManager)
                getSystemService(android.content.Context.CONNECTIVITY_SERVICE);
            return cm != null && !cm.isActiveNetworkMetered();
        } catch (RuntimeException ignored) { return false; }
    }
    private long preferredPreloadUs() {
        // Keep native Media3 preloading, not an additional download/decoder.
        // On metered or unknown networks use the smaller existing budget.
        return unmeteredConnection() ? 15_000_000L : 8_000_000L;
    }

    // Share the actual prepared media source with the sole audible ExoPlayer.
    // No silent second decoder, repeated HLS manifest or throwaway playback buffer.
    private androidx.media3.exoplayer.source.preload.DefaultPreloadManager nextPreloader;
    private androidx.media3.exoplayer.source.preload.PreloadManagerListener preloadListener;
    private MediaItem pendingNextItem,handedOffItem;
    private boolean nextPreparing = false, pendingWaveNext = false;
    private int pendingNextGeneration = 0;
    private int pendingNextIndex = C.INDEX_UNSET;
    private String pendingNextId = "";
    private Runnable pendingNextTimeout;
    private static final long NEXT_PREPARE_TIMEOUT=12000;
    private final FailedNextSkipPolicy failedNext=new FailedNextSkipPolicy();
    private long waveNextDeadline;
    private final Runnable waveNextTimeout=()->{if(pendingWaveNext){cancelWaveRequest();error="Не удалось загрузить следующий трек. Повтори переход.";}};

    private String activeMediaId(){
        MediaItem item=player==null?null:player.getCurrentMediaItem();
        return item==null?"":item.mediaId;
    }

    private void reportNextLoadFailure(String activeId,String unavailableId){
        if(activeId.isEmpty()||unavailableId.isEmpty())return;
        error=FailedNextSkipPolicy.FAILURE_MESSAGE+
            ". Нажми «Далее» ещё раз, чтобы пропустить его. Текущий трек продолжает играть.";
        failedNext.reportFailed(activeId,unavailableId,error);
    }
    private boolean keepCurrentUntilReady() {
        return getSharedPreferences("playback",MODE_PRIVATE)
            .getBoolean("nw-keep-current-until-ready",true);
    }
    // Manual queue selections must use a stable media ID, not the artwork
    // deck's index which may have moved while recommendations were appended.
    void selectTrack(String id) {
        cancelQueueBuild();
        if(player==null||id==null||id.isEmpty()||!ChildPlaybackPolicy.read(this).allows(origin,offlineAccount,id))return;
        failedNext.clear();
        for(int i=0;i<player.getMediaItemCount();i++) {
            if(id.equals(player.getMediaItemAt(i).mediaId)) {
                if(i==player.getCurrentMediaItemIndex()){
                    if(!player.getPlayWhenReady())player.play();
                    return;
                }
                if(keepCurrentUntilReady()&&player.getPlayWhenReady()
                   &&player.getPlaybackState()!=Player.STATE_ENDED) {
                    prepareSelectedIndex(i);
                } else {
                    cancelPreparedNext();
                    player.seekTo(i,0);
                    if(player.getPlaybackState()==Player.STATE_IDLE)player.prepare();
                    player.play();
                }
                return;
            }
        }
    }
    void settingKeepCurrentUntilReady(boolean enabled) {
        getSharedPreferences("playback",MODE_PRIVATE).edit()
            .putBoolean("nw-keep-current-until-ready",enabled).apply();
        if(!enabled&&!nextPreparing)cancelPreparedNext();
        if(!enabled&&nextPreparing&&pendingNextIndex!=C.INDEX_UNSET) {
            int target=pendingNextIndex;
            cancelPreparedNext();
            player.seekTo(target,0);
            if(player.getPlaybackState()==Player.STATE_IDLE)player.prepare();
            player.play();
        }
    }
    private void cancelPreparedNext() {
        pendingNextGeneration++;
        nextPreparing = false; pendingWaveNext = false;waveNextDeadline=0;waveHandler.removeCallbacks(waveNextTimeout);
        pendingNextIndex = C.INDEX_UNSET; pendingNextId = "";
        if(pendingNextTimeout != null) {
            waveHandler.removeCallbacks(pendingNextTimeout);
            pendingNextTimeout = null;
        }
        if(nextPreloader!=null){
            if(preloadListener!=null){nextPreloader.removeListener(preloadListener);preloadListener=null;}
            if(pendingNextItem!=null){nextPreloader.remove(pendingNextItem);pendingNextItem=null;nextPreloader.invalidate();}
        }
        if(player!=null&&handedOffItem==null)refreshAutomaticPreload();
    }
    void requestPrevious(boolean restart){
        cancelQueueBuild();
        if(player==null||player.getCurrentMediaItem()==null)return;
        cancelPreparedNext();failedNext.clear();clearMoment(momentID);clearSmartRepeat();error="";
        int previous=player.getPreviousMediaItemIndex();
        if(restart||previous==C.INDEX_UNSET){seek(0);return;}
        player.seekTo(previous,0);
        if(player.getPlaybackState()==Player.STATE_IDLE)player.prepare();
    }
    private void requestWaveNext(){
        if(!waveActive||ChildPlaybackPolicy.read(this).enabled){pendingWaveNext=false;error="Подборка недоступна.";return;}
        pendingWaveNext=true;waveRetryAt=0;waveNextDeadline=android.os.SystemClock.elapsedRealtime()+15000;
        waveHandler.removeCallbacks(waveNextTimeout);waveHandler.postDelayed(waveNextTimeout,15000);
        refillWave();
    }
    void requestPreparedNext() {
        cancelQueueBuild();
        // The first Next always attempts normal preparation. Extra presses
        // during preparation are ignored, not interpreted as skip requests.
        if(player==null||nextPreparing)return;
        if(pendingWaveNext&&android.os.SystemClock.elapsedRealtime()<waveNextDeadline)return;
        if(pendingWaveNext){pendingWaveNext=false;waveHandler.removeCallbacks(waveNextTimeout);}
        clearMoment(momentID);clearSmartRepeat();
        int destination=player.getNextMediaItemIndex();
        final String currentId=activeMediaId();
        if(destination!=C.INDEX_UNSET&&failedNext.maySkip(currentId,error)){
            androidx.media3.common.Timeline timeline=player.getCurrentTimeline();
            int attempts=0;
            while(destination!=C.INDEX_UNSET&&attempts++<player.getMediaItemCount()&&
                failedNext.wasFailed(currentId,player.getMediaItemAt(destination).mediaId)){
                destination=timeline.getNextWindowIndex(destination,
                    Player.REPEAT_MODE_OFF,player.getShuffleModeEnabled());
            }
            if(destination==C.INDEX_UNSET||destination==player.getCurrentMediaItemIndex()){
                error=FailedNextSkipPolicy.FAILURE_MESSAGE+
                    ". Других треков для пропуска пока нет.";
                if(waveActive)requestWaveNext();
                return;
            }
        }
        if(destination == C.INDEX_UNSET) {
            if(waveActive)requestWaveNext();
            else error="В очереди нет следующего трека.";
            return;
        }
        if(!keepCurrentUntilReady()||!player.getPlayWhenReady()||player.getPlaybackState()==Player.STATE_ENDED) {
            cancelPreparedNext();failedNext.clear();error="";
            player.seekTo(destination,0);
            if(player.getPlaybackState()==Player.STATE_IDLE)player.prepare();
            player.play();
            return;
        }
        prepareSelectedIndex(destination);
    }
    private void prepareSelectedIndex(int destination){prepareSelectedIndex(destination,false);}
    void debugPreloadLocal(int destination){if(BuildConfig.DEBUG)prepareSelectedIndex(destination,true);}
    private void prepareSelectedIndex(int destination,boolean forceLocalTest) {
        prepareSelectedIndex(destination,forceLocalTest,null);
    }
    private void prepareSelectedIndex(int destination,boolean forceLocalTest,MediaItem alternate) {
        if(player==null||destination<0||destination>=player.getMediaItemCount())return;
        MediaItem candidate=alternate==null?primaryItem(player.getMediaItemAt(destination)):alternate;
        if(pendingNextItem!=null&&candidate.equals(pendingNextItem))return;
        // Already prepared playlist periods and local files can be used directly.
        long duration=player.getDuration(),position=player.getCurrentPosition();
        boolean adjacent=destination==player.getNextMediaItemIndex()||destination==player.getPreviousMediaItemIndex();
        boolean buffered=duration!=C.TIME_UNSET&&duration>position&&player.getTotalBufferedDuration()>duration-position+750;
        if(alternate==null&&!forceLocalTest&&candidate.equals(player.getMediaItemAt(destination))&&(!keepCurrentUntilReady()||candidate.localConfiguration!=null&&"file".equals(candidate.localConfiguration.uri.getScheme())||adjacent&&buffered)){
            cancelPreparedNext();failedNext.clear();error="";player.seekTo(destination,0);if(player.getPlaybackState()==Player.STATE_IDLE)player.prepare();player.play();return;
        }
        cancelPreparedNext();releaseHandedOff();
        if(candidate.localConfiguration==null){reportNextLoadFailure(activeMediaId(),candidate.mediaId);return;}
        nextPreparing=true;pendingNextIndex=destination;pendingNextId=candidate.mediaId;error="";
        int ticket=++pendingNextGeneration;
        try{
            player.setPreloadConfiguration(ExoPlayer.PreloadConfiguration.DEFAULT);configuredAutoPreloadUs=Long.MIN_VALUE;
            MediaSource source=mediaSource(candidate);pendingNextItem=source.getMediaItem();
            final MediaItem requested=pendingNextItem;
            preloadListener=new androidx.media3.exoplayer.source.preload.PreloadManagerListener(){
                @Override public void onCompleted(MediaItem item){if(ticket==pendingNextGeneration&&requested.equals(item))commitPreparedNext(ticket);}
                @Override public void onError(androidx.media3.exoplayer.source.preload.PreloadException failure){
                    if(ticket!=pendingNextGeneration||!requested.equals(failure.mediaItem))return;
                    failPreload(ticket);
                }
            };
            nextPreloader.addListener(preloadListener);
            nextPreloader.add(source,0);nextPreloader.setCurrentPlayingIndex(0);
            pendingNextTimeout=()->failPreload(ticket);waveHandler.postDelayed(pendingNextTimeout,NEXT_PREPARE_TIMEOUT);
            nextPreloader.invalidate();
        }catch(Exception failure){failPreload(ticket);}
    }
    private void failPreload(int ticket){
        if(ticket!=pendingNextGeneration||!nextPreparing)return;
        String missed=pendingNextId,active=activeMediaId();
        int destination=pendingNextIndex;
        MediaItem alternate=nextRoute(pendingNextItem);
        cancelPreparedNext();
        if(alternate!=null&&networkValidated()&&player.getPlayWhenReady()&&destination>=0&&destination<player.getMediaItemCount()&&missed.equals(player.getMediaItemAt(destination).mediaId)){
            prepareSelectedIndex(destination,false,alternate);return;
        }
        reportNextLoadFailure(active,missed);
    }
    private void releaseHandedOff(){
        if(handedOffItem!=null&&nextPreloader!=null){nextPreloader.remove(handedOffItem);handedOffItem=null;nextPreloader.invalidate();}
        if(player!=null&&pendingNextItem==null)refreshAutomaticPreload();
    }
    private void commitPreparedNext(int ticket){
        if(!nextPreparing||ticket!=pendingNextGeneration||pendingNextItem==null)return;
        int position=C.INDEX_UNSET;
        if(pendingNextIndex>=0&&pendingNextIndex<player.getMediaItemCount()&&pendingNextId.equals(player.getMediaItemAt(pendingNextIndex).mediaId))position=pendingNextIndex;
        else for(int i=0;i<player.getMediaItemCount();i++)if(pendingNextId.equals(player.getMediaItemAt(i).mediaId)){position=i;break;}
        MediaSource prepared=nextPreloader.getMediaSource(pendingNextItem);
        if(position==C.INDEX_UNSET||prepared==null||position==player.getCurrentMediaItemIndex()){cancelPreparedNext();return;}
        if(!ChildPlaybackPolicy.read(this).allows(origin,offlineAccount,pendingNextId)){cancelPreparedNext();return;}
        // Transfer the exact prepared source. Keep manager ownership until READY
        // so the preloaded media period cannot be cleared before the player uses it.
        handedOffItem=pendingNextItem;pendingNextItem=null;cancelPreparedNext();
        try{
            player.addMediaSource(position,prepared);
            player.removeMediaItem(position+1);
            failedNext.clear();error="";
            player.seekTo(position,0);if(player.getPlaybackState()==Player.STATE_IDLE)player.prepare();player.play();
            if(BuildConfig.DEBUG&&prepared.getMediaItem().mediaId.startsWith("soak_"))android.util.Log.i("NightwellSoak","HANDOFF "+prepared.getMediaItem().mediaId);
        }catch(RuntimeException failure){
            releaseHandedOff();error="Не удалось переключить трек. Повтори переход.";
            android.util.Log.w("NightwellMusic","Preloaded source handoff failed",failure);
        }
    }

    // ExoPlayer may remain BUFFERING indefinitely without delivering
    // onPlayerError. After a bounded wait restart the same track at the
    // buffered playhead, never silently skip to another media item.
    private Runnable bufferingWatchdog;
    private int bufferingRecoveries;
    private String bufferingTrack="";
    private void cancelBufferingWatchdog(){
        if(bufferingWatchdog!=null){
            waveHandler.removeCallbacks(bufferingWatchdog);
            bufferingWatchdog=null;
        }
    }
    private void watchBuffering(){
        cancelBufferingWatchdog();
        if(player==null||player.getPlaybackState()!=Player.STATE_BUFFERING||
           !player.getPlayWhenReady())return;
        final String id=activeMediaId();
        if(!id.equals(bufferingTrack)){
            bufferingTrack=id;
            bufferingRecoveries=0;
        }
        bufferingWatchdog=()->{
            bufferingWatchdog=null;
            if(player==null||!id.equals(activeMediaId())||
               player.getPlaybackState()!=Player.STATE_BUFFERING||
               !player.getPlayWhenReady())return;
            if(waitForNetwork())return;
            if(bufferingRecoveries>=2){
                if(advanceCurrentRoute())return;
                player.pause();error="Соединение нестабильно. Нажми воспроизведение, чтобы повторить загрузку.";
                return;
            }
            bufferingRecoveries++;
            long position=Math.max(0,player.getCurrentPosition());
            error="Долгая буферизация. Повторяем загрузку…";
            player.seekTo(player.getCurrentMediaItemIndex(),position);
            player.prepare();
            player.play();
            watchBuffering();
        };
        waveHandler.postDelayed(bufferingWatchdog,12000);
    }
    private long startupAt = 0, readyAfterMs = -1, audibleAfterMs = -1;
    private int bufferingStalls = 0;
    private String measuredTrack = "";
    private String positionTrack = "";
    private long lastGoodPositionMs = 0, pausedPositionMs = -1;
    String playbackDiagnostics() {
        String prepared = readyAfterMs < 0 ? "…" : String.format(java.util.Locale.ROOT, "%.2f с", readyAfterMs / 1000.0);
        String sounded = audibleAfterMs < 0 ? "…" : String.format(java.util.Locale.ROOT, "%.2f с", audibleAfterMs / 1000.0);
        return "Подготовка: " + prepared + " · Звук: " + sounded + " · Остановки: " + bufferingStalls;
    }
    private void beginTrackTiming(MediaItem track) {
        String id = track == null ? "" : track.mediaId;
        measuredTrack = id;
        startupAt = android.os.SystemClock.elapsedRealtime();
        readyAfterMs = -1; audibleAfterMs = -1; bufferingStalls = 0;
        positionTrack = id; lastGoodPositionMs = 0; pausedPositionMs = -1;
        audioPrefetchGeneration++;
    }
    private void capturePausePosition() {
        MediaItem track = player.getCurrentMediaItem();
        if (track == null) { pausedPositionMs = -1; return; }
        if (!track.mediaId.equals(positionTrack)) {
            positionTrack = track.mediaId; lastGoodPositionMs = 0;
        }
        long current = Math.max(0, player.getCurrentPosition());
        // ExoPlayer can report an earlier sample during the pause handoff.
        // Capture the newest known playhead before stopping the decoder.
        lastGoodPositionMs = Math.max(lastGoodPositionMs,current);
        pausedPositionMs = lastGoodPositionMs;
    }
    // Real audio bytes are cached under the same account/URL key used by Media3.
    // The current track always gets priority; only one bounded worker runs.
    private volatile boolean audioPrefetchActive;
    private boolean pausedBufferRequested;
    private long audioPrefetchRetryAt;
    private String audioPrefetchKey="";
    private static final int PREFETCH_BLOCK=128*1024;
    private boolean filePrefetchable(MediaItem item){
        if(item==null||item.localConfiguration==null||MimeTypes.APPLICATION_M3U8.equals(item.localConfiguration.mimeType))return false;
        Uri uri=item.localConfiguration.uri;
        return "https".equals(uri.getScheme())&&ServerAddress.sameOrigin(origin,uri.toString())&&uri.getPath()!=null&&uri.getPath().startsWith("/api/stream/");
    }
    private long configuredAutoPreloadUs=Long.MIN_VALUE;
    private void refreshAutomaticPreload(){
        if(player==null||pendingNextItem!=null||handedOffItem!=null)return;
        int next=player.getNextMediaItemIndex();
        long us=next==C.INDEX_UNSET||filePrefetchable(player.getMediaItemAt(next))?0:preferredPreloadUs();
        if(configuredAutoPreloadUs==us)return;
        player.setPreloadConfiguration(us==0?ExoPlayer.PreloadConfiguration.DEFAULT:new ExoPlayer.PreloadConfiguration(us));
        configuredAutoPreloadUs=us;
    }
    private void scheduleNextFilePrefetch() {
        refreshAutomaticPreload();
        if(player==null||nextPreparing||cachedSources==null||audioCache==null||
            player.getCurrentMediaItem()==null||!HolidayWave.online(this))return;
        boolean paused=pausedBufferRequested&&!player.getPlayWhenReady();
        if(!paused&&!player.isPlaying())return;
        long remaining=player.getDuration()==C.TIME_UNSET?Long.MAX_VALUE:
            Math.max(0,player.getDuration()-player.getCurrentPosition());
        if(!paused&&player.getTotalBufferedDuration()<Math.min(8000,remaining))return;
        final String scope=cacheScope;
        final boolean unmetered=unmeteredConnection();
        final java.util.LinkedHashMap<Uri,Long> candidates=new java.util.LinkedHashMap<>();
        MediaItem current=player.getCurrentMediaItem();
        if(paused&&filePrefetchable(current))candidates.put(current.localConfiguration.uri,unmetered?12L*1024*1024:4L*1024*1024);
        int next=player.getNextMediaItemIndex();
        androidx.media3.common.Timeline timeline=player.getCurrentTimeline();
        int repeat=player.getRepeatMode()==Player.REPEAT_MODE_ONE?Player.REPEAT_MODE_OFF:player.getRepeatMode();
        java.util.HashSet<Integer> seen=new java.util.HashSet<>();
        seen.add(player.getCurrentMediaItemIndex());
        for(int i=0;i<(paused?3:1)&&next!=C.INDEX_UNSET&&seen.add(next);i++){
            MediaItem item=player.getMediaItemAt(next);
            if(filePrefetchable(item)&&ChildPlaybackPolicy.read(this).allows(origin,offlineAccount,item.mediaId))
                candidates.put(item.localConfiguration.uri,paused?(unmetered?3L*1024*1024:1024L*1024):(unmetered?768L*1024:256L*1024));
            next=timeline.getNextWindowIndex(next,repeat,player.getShuffleModeEnabled());
        }
        String fingerprint=scope+"|"+paused+"|"+activeMediaId()+"|"+candidates.keySet();
        if(!fingerprint.equals(audioPrefetchKey)){
            audioPrefetchGeneration++;audioPrefetchKey=fingerprint;audioPrefetchRetryAt=0;
        }
        if(candidates.isEmpty()||audioPrefetchActive||android.os.SystemClock.elapsedRealtime()<audioPrefetchRetryAt)return;
        final int generation=audioPrefetchGeneration;
        final SimpleCache cache=audioCache;
        final CacheDataSource.Factory factory=cachedSources;
        audioPrefetchActive=true;
        audioPrefetchRetryAt=android.os.SystemClock.elapsedRealtime()+(paused?3500:8000);
        audioPrefetchIO.execute(()->{
            try{
                for(java.util.Map.Entry<Uri,Long> entry:candidates.entrySet()){
                    if(generation!=audioPrefetchGeneration||!scope.equals(cacheScope))return;
                    Uri uri=entry.getKey();String key=scope+"|"+uri;
                    long total=androidx.media3.datasource.cache.ContentMetadata.getContentLength(cache.getContentMetadata(key));
                    long limit=total>=0?Math.min(entry.getValue(),total):entry.getValue();
                    long allowance=paused?1024L*1024:entry.getValue();
                    for(long pos=0;pos<limit&&allowance>0&&generation==audioPrefetchGeneration&&scope.equals(cacheScope);){
                        long length=cache.getCachedLength(key,pos,limit-pos);
                        if(length>0){pos+=length;continue;}
                        long block=Math.min(Math.min(PREFETCH_BLOCK,limit-pos),allowance);
                        if(length<0)block=Math.min(block,-length);
                        DataSource reader=factory.createDataSource();
                        try{
                            reader.open(new DataSpec.Builder().setUri(uri).setKey(key).setPosition(pos).setLength(block).build());
                            byte[] bytes=new byte[16384];long got=0;
                            while(got<block&&generation==audioPrefetchGeneration&&scope.equals(cacheScope)){
                                int n=reader.read(bytes,0,(int)Math.min(bytes.length,block-got));
                                if(n<=0)break;got+=n;
                            }
                            if(got==0)break;
                            pos+=got;allowance-=got;
                            if(got<block)break;
                        }catch(Exception failed){
                            android.util.Log.d("NightwellMusic","Audio cache prefetch stopped: "+failed.getClass().getSimpleName());break;
                        }finally{try{reader.close();}catch(Exception ignored){}}
                    }
                }
            }catch(RuntimeException failed){android.util.Log.d("NightwellMusic","Audio prefetch cache unavailable",failed);}
            finally{audioPrefetchActive=false;}
        });
    }
    private float baseVolume=1f;
    private float trackVolume=1f;
    void refreshTrackSound(String id){if(player==null||!id.equals(activeMediaId()))return;TrackSoundProfile profile=TrackSoundProfile.load(this,origin,offlineAccount,id);trackVolume=profile.enabled?(float)profile.volume:1f;premiumEqualizer.setIndividual(profile.enabled?profile.bands:null);acoustic.set(origin+"|"+offlineAccount+"|"+id,profile.enabled?profile.acousticAmount():0);float speed=profile.enabled?(float)profile.speed:1f;float pitch=profile.enabled?(float)Math.pow(2,profile.pitch/12):1f;player.setPlaybackParameters(new androidx.media3.common.PlaybackParameters(speed,pitch));updateFade();}
    private boolean fadeInActive=false;
    private double transitionSeconds=.8;
    private int volumeLevelingStrength;
    private double loudnessAverage=0, loudnessGain=1;
    private volatile String cacheScope="guest";
    private String offlineAccount="";
    private volatile String origin = "";
    private String error = "";
    private String retriedTrackId = "";
    private int streamRetryCount = 0;
    private Runnable pendingStreamRetry;
    private boolean waveActive, waveLoading;
    int shuffleMode = 0; // 0 off, 1 random, 2 smart
    private WaveSettings waveSettings=new WaveSettings(new JSONObject());
    private boolean holidayWave;
    private String waveSeedArtists="";
    private int waveGeneration;
    private final LatestRequest waveRequest = new LatestRequest();
    private long waveRetryAt;
    private final ArrayDeque<String> waveSeen = new ArrayDeque<>();
    private final ExecutorService waveIO = Executors.newSingleThreadExecutor();
    private final ExecutorService listeningIO = new java.util.concurrent.ThreadPoolExecutor(1,1,0L,java.util.concurrent.TimeUnit.MILLISECONDS,new java.util.concurrent.ArrayBlockingQueue<>(64),new java.util.concurrent.ThreadPoolExecutor.DiscardOldestPolicy());
    private final com.google.common.util.concurrent.ListeningExecutorService artworkIO = com.google.common.util.concurrent.MoreExecutors.listeningDecorator(Executors.newSingleThreadExecutor());
    private final Handler waveHandler = new Handler(Looper.getMainLooper());
    private final Runnable waveTick = new Runnable() { public void run() {
        tickListening();persistPlayback(false);refillWave();scheduleNextFilePrefetch();waveHandler.postDelayed(this,2500);
    }};
    private final Runnable fadeTick = new Runnable() { public void run() {
        if(player==null || !player.isPlaying())return;
        updateFade();
        long remaining=player.getDuration()-player.getCurrentPosition();
        boolean nearTransition=fadeInActive || (transitionSeconds>0 &&
                player.getDuration()>0 && player.getDuration()!=C.TIME_UNSET &&
                remaining<=Math.max(1500,(long)(transitionSeconds*1000)+500));
        // Avoid 25 volume updates a second while playing the middle of a song.
        waveHandler.postDelayed(this,nearTransition?50:500);
    }};
    private String momentID="";
    private long momentStart,momentEnd;
    private boolean momentLoop;
    private final Runnable momentTick=new Runnable(){public void run(){
        if(player==null||momentID.isEmpty())return;
        if(!momentID.equals(activeMediaId())){clearMoment(momentID);return;}
        if(player.getPlayWhenReady()&&player.getCurrentPosition()>=momentEnd-25){finishMoment();}
        if(!momentID.isEmpty())waveHandler.postDelayed(this,35);
    }};
    boolean playMoment(String id,double start,double end,boolean loop){
        if(player==null||id.isEmpty()||!id.equals(activeMediaId())||!Double.isFinite(start)||!Double.isFinite(end)||start<0||end-start<.999)return false;
        long duration=player.getDuration();if(duration>0&&duration!=C.TIME_UNSET)end=Math.min(end,duration/1000.0);
        if(end-start<.999)return false;
        clearMoment(momentID);clearSmartRepeat();player.setRepeatMode(Player.REPEAT_MODE_OFF);cancelPreparedNext();
        momentID=id;momentStart=(long)(start*1000);momentEnd=(long)(end*1000);momentLoop=loop;
        player.setPauseAtEndOfMediaItems(true);seek(start);play();waveHandler.removeCallbacks(momentTick);waveHandler.post(momentTick);return true;
    }
    void clearMoment(String id){if(momentID.isEmpty()||!momentID.equals(id))return;momentID="";waveHandler.removeCallbacks(momentTick);if(player!=null)player.setPauseAtEndOfMediaItems(false);}
    private void finishMoment(){
        if(momentID.isEmpty()||!momentID.equals(activeMediaId()))return;
        if(momentLoop){seek(momentStart/1000.0);if(player.getPlaybackState()==Player.STATE_ENDED)player.prepare();player.play();}
        else{pause();clearMoment(momentID);}
    }
    private void updateFade() {
        if(player==null)return;
        if(player.isPlaying() && volumeLevelingStrength>0){
            double rms=audioMeter.loudnessRMS();
            if(Double.isFinite(rms)&&rms>0.018){
                loudnessAverage=loudnessAverage==0?rms:loudnessAverage*.92+rms*.08;
                double attenuation=Math.max(.48,Math.min(1,.105/Math.max(.025,loudnessAverage)));
                double target=1-(1-attenuation)*volumeLevelingStrength/100.0;
                loudnessGain+=(target-loudnessGain)*.12;
            }
        } else if(volumeLevelingStrength==0) loudnessGain=1;
        float leveled=(float)(baseVolume*loudnessGain*trackVolume);
        if(transitionSeconds<=0){fadeInActive=false;player.setVolume(leveled);return;}
        long duration=player.getDuration(),position=Math.max(0,player.getCurrentPosition());
        boolean known=duration>200 && duration!=C.TIME_UNSET;
        double span=known?Math.min(transitionSeconds*1000,duration/4.0):transitionSeconds*1000;
        if(fadeInActive && position>=span)fadeInActive=false;
        boolean next=waveActive || player.hasNextMediaItem() || player.getRepeatMode()!=Player.REPEAT_MODE_OFF;
        double entry=fadeInActive?Math.max(0,Math.min(1,position/span)):1;
        double exit=known&&next?Math.max(0,Math.min(1,(duration-position)/span)):1;
        player.setVolume(leveled*(float)Math.min(entry,exit));
    }
    public final class LocalBinder extends Binder { PlaybackService getService() { return PlaybackService.this; } }

    @Override public void onCreate() {
        super.onCreate();
        ArtistTaste.load(this);
        transitionSeconds=getSharedPreferences("playback",MODE_PRIVATE).getFloat("nw-transition-seconds",.8f);
        volumeLevelingStrength=Math.max(0,Math.min(100,getSharedPreferences("playback",MODE_PRIVATE).getInt("nw-equal-volume",0)));
        shuffleMode=Math.max(0,Math.min(2,getSharedPreferences("playback",MODE_PRIVATE).getInt("nw-shuffle-mode",0)));
        bufferChoiceSeconds=getSharedPreferences("playback",MODE_PRIVATE).getInt("nw-stream-buffer-seconds",0);
        if(bufferChoiceSeconds!=0 && bufferChoiceSeconds!=4 && bufferChoiceSeconds!=8 && bufferChoiceSeconds!=12) bufferChoiceSeconds=0;
        DefaultHttpDataSource.Factory http = new DefaultHttpDataSource.Factory().setUserAgent("NightwellMusic/0.5").setConnectTimeoutMs(10000).setReadTimeoutMs(20000);
        ResolvingDataSource.Factory source = new ResolvingDataSource.Factory(http, data -> {
            Uri current = data.uri;
            if(data.key!=null&&data.key.matches("[a-f0-9]{64}\\|.*")&&!data.key.startsWith(cacheScope+"|"))throw new java.io.IOException("Audio cache account changed");
            String hostname = current.getHost()==null?"":current.getHost().toLowerCase(java.util.Locale.ROOT);
            boolean own=ServerAddress.sameOrigin(origin,current.toString());
            boolean soundcloudCDN="https".equals(current.getScheme()) &&
                ("playback.media-streaming.soundcloud.cloud".equals(hostname) ||
                 hostname.endsWith(".media-streaming.soundcloud.cloud") ||
                 "cf-hls-media.sndcdn.com".equals(hostname) ||
                 hostname.endsWith(".sndcdn.com"));
            if(!own&&!soundcloudCDN)
                throw new java.io.IOException("Недопустимый аудиоисточник");
            HashMap<String,String> headers = new HashMap<>(data.httpRequestHeaders);
            if(own){
                String cookie=NativeAPI.cookie(this,origin);
                if(cookie!=null)headers.put("Cookie",cookie);
                headers.put("X-NW-Device-ID",NativeAPI.deviceID(this));
                headers.put("X-NW-Device-Platform","android");
            }else{
                // Session cookies never accompany SoundCloud CDN segments.
                headers.remove("Cookie");
                headers.remove("Authorization");
                headers.remove("X-NW-Device-ID");
                headers.remove("X-NW-Device-Platform");
            }
            return data.buildUpon().setHttpRequestHeaders(headers).build();
        });
        audioCache=new SimpleCache(new java.io.File(getFilesDir(),"audio-cache"),
                new LeastRecentlyUsedCacheEvictor(512L*1024*1024),new StandaloneDatabaseProvider(this));
        CacheDataSource.Factory cached=new CacheDataSource.Factory().setCache(audioCache).setUpstreamDataSourceFactory(source)
                .setFlags(CacheDataSource.FLAG_IGNORE_CACHE_ON_ERROR).setCacheKeyFactory(data->data.key!=null&&data.key.matches("[a-f0-9]{64}\\|.*")?data.key:cacheScope+"|"+data.uri.toString());
        cachedSources=cached;
        fileSources=new DefaultMediaSourceFactory(cached);
        // Signed HLS manifests must be fetched fresh; only media bytes are reusable.
        hlsSources=new HlsMediaSource.Factory((HlsDataSourceFactory) type ->
                type==C.DATA_TYPE_MANIFEST ? source.createDataSource() : cached.createDataSource());
        androidx.media3.exoplayer.DefaultRenderersFactory renderers = new androidx.media3.exoplayer.DefaultRenderersFactory(this) {
            @Override protected androidx.media3.exoplayer.audio.AudioSink buildAudioSink(android.content.Context context,boolean floats,boolean params) {
                // Each renderer/sink owns its processor buffers and filter history. The preload builder
                // can create additional renderer instances; only immutable settings are shared.
                // PCM processors require the PCM path, including for HLS/AAC playback.
                return new androidx.media3.exoplayer.audio.DefaultAudioSink.Builder(context)
                    .setEnableFloatOutput(false).setEnableAudioTrackPlaybackParams(params)
                    .setAudioProcessors(new androidx.media3.common.audio.AudioProcessor[]{new PremiumEqualizer(premiumEqualizer),new AcousticProcessor(acoustic),new androidx.media3.exoplayer.audio.TeeAudioProcessor(audioMeter)}).build();
            }
        };
        // Small (350/1000 ms) restart buffers caused repeated audible stalls
        // on bursty HLS streams. Keep a larger safety margin after rebuffers.
        // Auto balances startup time against buffered bytes. Manual choices prioritize time.
        int playbackBufferMs = bufferChoiceSeconds == 0 ? (unmeteredConnection() ? 1000 : 1500) : bufferChoiceSeconds * 1000;
        androidx.media3.exoplayer.DefaultLoadControl buffering = new androidx.media3.exoplayer.DefaultLoadControl.Builder()
            .setBufferDurationsMs(20000,60000,playbackBufferMs,Math.max(3000,playbackBufferMs))
            .setPrioritizeTimeOverSizeThresholds(bufferChoiceSeconds!=0).build();
        androidx.media3.exoplayer.source.preload.DefaultPreloadManager.Builder preloadBuilder=
            new androidx.media3.exoplayer.source.preload.DefaultPreloadManager.Builder(this,index->
                new androidx.media3.exoplayer.source.preload.DefaultPreloadManager.Status(
                    androidx.media3.exoplayer.source.preload.DefaultPreloadManager.Status.STAGE_LOADED_FOR_DURATION_MS,
                    Math.max(1000,bufferChoiceSeconds*1000L)))
                .setMediaSourceFactory(fileSources).setLoadControl(buffering).setRenderersFactory(renderers);
        nextPreloader=preloadBuilder.build();
        player=preloadBuilder.buildExoPlayer();
        refreshAutomaticPreload();
        player.setAudioAttributes(new AudioAttributes.Builder().setUsage(C.USAGE_MEDIA)
                .setContentType(C.AUDIO_CONTENT_TYPE_MUSIC).build(),true);
        player.setHandleAudioBecomingNoisy(true);
        player.setWakeMode(C.WAKE_MODE_NETWORK);
        player.addListener(new Player.Listener() {
            @Override public void onTimelineChanged(androidx.media3.common.Timeline timeline,int reason){if(reason==Player.TIMELINE_CHANGE_REASON_PLAYLIST_CHANGED)queueRevision++;}
            @Override public void onMediaItemTransition(MediaItem item,int reason) {
                if(item!=null&&!ChildPlaybackPolicy.read(PlaybackService.this).allows(origin,offlineAccount,item.mediaId)){player.pause();error="Трек не одобрен в детском режиме.";return;}
                if(!momentID.isEmpty()&&(item==null||!momentID.equals(item.mediaId)))clearMoment(momentID);
                if(smartRepeat.active()){
                    String id=item==null?"":item.mediaId;
                    if(!smartRepeat.matches(id))clearSmartRepeat();
                    else if(reason==Player.MEDIA_ITEM_TRANSITION_REASON_REPEAT){
                        smartRepeat.replayed(id);
                        if(smartRepeatCount()<=1)player.setRepeatMode(Player.REPEAT_MODE_OFF);
                        lastGoodPositionMs=0;pausedPositionMs=-1;
                    }
                }
                networkResume.cancel();cancelPreparedNext();
                if(handedOffItem!=null&&(item==null||!handedOffItem.mediaId.equals(item.mediaId)))releaseHandedOff();
                failedNext.clear();
                cancelBufferingWatchdog();
                bufferingTrack="";
                bufferingRecoveries=0;
                loudnessAverage=0; loudnessGain=1;
                if(item!=null&&!measuredTrack.isEmpty()&&!measuredTrack.equals(item.mediaId))
                    restorePreviousRoute(measuredTrack);
                beginTrackTiming(item);
                cancelStreamRetry();
                retriedTrackId = "";
                streamRetryCount = 0;
                manualTransition=reason==Player.MEDIA_ITEM_TRANSITION_REASON_SEEK;tickListening();
                fadeInActive=transitionSeconds>0 && (reason==Player.MEDIA_ITEM_TRANSITION_REASON_AUTO || reason==Player.MEDIA_ITEM_TRANSITION_REASON_REPEAT);
                refreshTrackSound(item==null?"":item.mediaId);
                player.setVolume(fadeInActive?0:baseVolume*trackVolume);
                if(waveActive && item!=null){waveSeen.addLast(item.mediaId);while(waveSeen.size()>120)waveSeen.removeFirst();}
                if(item!=null && !item.mediaId.isEmpty())rememberPlayed(item.mediaId);
                refillWave();
            }
            @Override public void onIsPlayingChanged(boolean playing) {
                tickListening();
                if(playing) {
                    if(audibleAfterMs < 0 && startupAt > 0)
                        audibleAfterMs = Math.max(0,android.os.SystemClock.elapsedRealtime()-startupAt);
                    // Refresh the native preload budget on resume or after a network stall.
                    // Do not interfere with an explicit prepared-source handoff.
                    if(pendingNextItem==null&&handedOffItem==null)
                        refreshAutomaticPreload();
                    scheduleNextFilePrefetch();
                }
                waveHandler.removeCallbacks(fadeTick);if(playing)waveHandler.post(fadeTick);
            }
            @Override public void onPositionDiscontinuity(Player.PositionInfo oldPosition,
                    Player.PositionInfo newPosition,int reason) {
                if(reason==Player.DISCONTINUITY_REASON_SEEK) {
                    long updated = Math.max(0,newPosition.positionMs);
                    lastGoodPositionMs=updated;
                    if(!player.getPlayWhenReady()) pausedPositionMs=updated;
                }
            }
            @Override public void onPlayWhenReadyChanged(boolean ready,int reason) {
                if(!ready){
                    if(reason==Player.PLAY_WHEN_READY_CHANGE_REASON_USER_REQUEST&&player.getCurrentMediaItem()!=null)pausedBufferRequested=true;
                    audioPrefetchGeneration++;
                    networkResume.cancel();cancelPreparedNext();
                    cancelBufferingWatchdog();
                    capturePausePosition();
                    if(reason==Player.PLAY_WHEN_READY_CHANGE_REASON_USER_REQUEST)cancelStreamRetry();
                    cancelWaveRequest();
                }else { pausedBufferRequested=false;audioPrefetchGeneration++;pausedPositionMs=-1; refillWave();watchBuffering(); }
            }
            @Override public void onPlaybackStateChanged(int state) {
                if(state==Player.STATE_ENDED){if(!momentID.isEmpty()){finishMoment();return;}clearSmartRepeat();}
                if(state==Player.STATE_READY && readyAfterMs < 0 && startupAt > 0)
                    readyAfterMs=Math.max(0,android.os.SystemClock.elapsedRealtime()-startupAt);
                if(state==Player.STATE_BUFFERING && audibleAfterMs>=0 && player.getPlayWhenReady())
                    bufferingStalls++;
                if(state==Player.STATE_BUFFERING){if(player.getPlayWhenReady())audioPrefetchGeneration++;if(!nextPreparing)cancelPreparedNext();watchBuffering();}
                else {
                    cancelBufferingWatchdog();
                    if(state==Player.STATE_READY){
                        if(handedOffItem!=null&&handedOffItem.mediaId.equals(activeMediaId()))releaseHandedOff();
                        networkResume.cancel();if(error.startsWith("Нет интернета"))error="";bufferingRecoveries=0;
                        if(error.startsWith("Долгая буферизация")||
                           error.startsWith("Соединение нестабильно"))
                            error="";
                    }
                }
                if(state==Player.STATE_ENDED)refillWave();
            }
            @Override public void onPlayerError(androidx.media3.common.PlaybackException ex) {
                android.util.Log.e("NightwellMusic","Playback failed: "+ex.getErrorCodeName(),ex);
                cancelBufferingWatchdog();releaseHandedOff();
                if(waitForNetwork())return;
                if(ex instanceof androidx.media3.exoplayer.ExoPlaybackException &&
                   ((androidx.media3.exoplayer.ExoPlaybackException)ex).type==androidx.media3.exoplayer.ExoPlaybackException.TYPE_SOURCE &&
                   !authenticationFailure(ex) && advanceCurrentRoute())return;
                if (scheduleStreamRetry(ex)) return;
                player.pause();
                String detail=ex.getErrorCodeName();
                for(Throwable cause=ex;cause!=null;cause=cause.getCause())
                    if(cause instanceof androidx.media3.datasource.HttpDataSource.InvalidResponseCodeException)
                        detail="HTTP "+((androidx.media3.datasource.HttpDataSource.InvalidResponseCodeException)cause).responseCode;
                error = "Не удалось запустить трек ("+detail+"). Нажми воспроизведение для повторной попытки.";
            }
        });
        PendingIntent open = PendingIntent.getActivity(this,0,new Intent(this,MainActivity.class),
                PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        // Apply the same one-shot Next behavior to notification, headset and car controls.
        androidx.media3.common.ForwardingPlayer remotePlayer =
            new androidx.media3.common.ForwardingPlayer(player) {
                @Override public void play(){PlaybackService.this.play();}
                @Override public void seekToNextMediaItem() { requestPreparedNext(); }
                @Override public void seekToNext() { requestPreparedNext(); }
            };
        session = new MediaSession.Builder(this,remotePlayer).setSessionActivity(open)
                .setBitmapLoader(new androidx.media3.datasource.DataSourceBitmapLoader(
                        artworkIO,source))
                .setCallback(new MediaSession.Callback() {
                    @Override public MediaSession.ConnectionResult onConnect(MediaSession session,MediaSession.ControllerInfo controller) {
                        return new MediaSession.ConnectionResult.AcceptedResultBuilder(session)
                                .setAvailablePlayerCommands(MediaSession.ConnectionResult.DEFAULT_PLAYER_COMMANDS.buildUpon()
                                        .remove(Player.COMMAND_SEEK_BACK).remove(Player.COMMAND_SEEK_FORWARD).remove(Player.COMMAND_CHANGE_MEDIA_ITEMS).remove(Player.COMMAND_SET_MEDIA_ITEM).build()).build();
                    }
                }).build();
        addSession(session);
        registerConnectivity();waveHandler.post(waveTick);
    }
    @Override public IBinder onBind(Intent intent) {
        return "nightwell.local".equals(intent.getAction()) ? binder : super.onBind(intent);
    }
    @Override public MediaSession onGetSession(MediaSession.ControllerInfo info) { return session; }

    private final NetworkResumePolicy networkResume=new NetworkResumePolicy();
    private android.net.ConnectivityManager connectivity;
    private android.net.ConnectivityManager.NetworkCallback connectivityCallback;
    private boolean networkValidated(){
        try{android.net.NetworkCapabilities c=connectivity==null?null:connectivity.getNetworkCapabilities(connectivity.getActiveNetwork());return c!=null&&c.hasCapability(android.net.NetworkCapabilities.NET_CAPABILITY_INTERNET)&&c.hasCapability(android.net.NetworkCapabilities.NET_CAPABILITY_VALIDATED);}catch(Exception unavailable){return true;}
    }
    private boolean remoteCurrent(){MediaItem item=player==null?null:player.getCurrentMediaItem();return item!=null&&item.localConfiguration!=null&&!"file".equals(item.localConfiguration.uri.getScheme());}
    private void registerConnectivity(){
        connectivity=(android.net.ConnectivityManager)getSystemService(CONNECTIVITY_SERVICE);if(connectivity==null)return;
        connectivityCallback=new android.net.ConnectivityManager.NetworkCallback(){
            @Override public void onAvailable(android.net.Network n){waveHandler.post(PlaybackService.this::networkChanged);}
            @Override public void onLost(android.net.Network n){waveHandler.post(PlaybackService.this::networkChanged);}
            @Override public void onCapabilitiesChanged(android.net.Network n,android.net.NetworkCapabilities c){waveHandler.post(PlaybackService.this::networkChanged);}
        };try{connectivity.registerDefaultNetworkCallback(connectivityCallback);}catch(RuntimeException e){connectivityCallback=null;}
    }
    private boolean waitForNetwork(){
        if(player==null||!player.getPlayWhenReady()||!remoteCurrent()||networkValidated())return false;
        networkResume.waitFor(activeMediaId(),Math.max(player.getCurrentPosition(),lastGoodPositionMs));cancelStreamRetry();cancelBufferingWatchdog();
        error="Нет интернета. Продолжим после восстановления сети.";return true;
    }
    private void networkChanged(){
        if(player==null)return;
        if(!networkValidated()){if(player.getPlaybackState()==Player.STATE_BUFFERING||player.getPlaybackState()==Player.STATE_IDLE)waitForNetwork();return;}
        String id=activeMediaId();long resume=networkResume.take(id,player.getPlayWhenReady());
        if(resume>=0){cancelStreamRetry();bufferingRecoveries=0;streamRetryCount=0;error="";int index=player.getCurrentMediaItemIndex();player.stop();player.seekTo(index,resume);player.prepare();player.play();}
        if(waveActive&&player.getPlayWhenReady()){waveRetryAt=0;refillWave();}
    }
    private void cancelStreamRetry() {
        if (pendingStreamRetry != null) {
            waveHandler.removeCallbacks(pendingStreamRetry);
            pendingStreamRetry = null;
        }
    }
    private boolean scheduleStreamRetry(androidx.media3.common.PlaybackException failure) {
        MediaItem item = player.getCurrentMediaItem();
        if (item == null) return false;
        if (!item.mediaId.equals(retriedTrackId)) streamRetryCount = 0;
        if (streamRetryCount >= 3) return waitForNetwork();
        boolean temporary = false;
        for (Throwable cause = failure; cause != null; cause = cause.getCause()) {
            if (cause instanceof java.net.SocketTimeoutException ||
                    cause instanceof java.net.ConnectException ||
                    cause instanceof java.net.SocketException ||
                    cause instanceof java.net.UnknownHostException ||
                    cause instanceof java.io.EOFException) temporary = true;
            if (cause instanceof androidx.media3.datasource.HttpDataSource.InvalidResponseCodeException) {
                int code = ((androidx.media3.datasource.HttpDataSource.InvalidResponseCodeException) cause).responseCode;
                temporary = code == 408 || code == 429 || code >= 500 && code <= 599;
                break;
            }
        }
        if (!temporary) return false;
        if(waitForNetwork())return true;
        if(!player.getPlayWhenReady())return false;
        cancelStreamRetry();
        retriedTrackId = item.mediaId;
        streamRetryCount++;
        final int attempt = streamRetryCount;
        final String id = item.mediaId;
        error = "Соединение прервалось. Повторяем загрузку…";
        final int retryIndex = player.getCurrentMediaItemIndex();
        final long retryPosition = Math.max(0, player.getCurrentPosition());
        pendingStreamRetry = () -> {
            pendingStreamRetry = null;
            if (player.getCurrentMediaItem() == null || !id.equals(player.getCurrentMediaItem().mediaId) ||
                    player.getCurrentMediaItemIndex() != retryIndex||!player.getPlayWhenReady()) return;
            if(waitForNetwork())return;
            error = "";
            player.seekTo(retryIndex, retryPosition);
            player.prepare();
            player.play();
        };
        waveHandler.postDelayed(pendingStreamRetry, attempt == 1 ? 1200 : attempt == 2 ? 3000 : 6000);
        return true;
    }
    // Keep the active decoder and seek position intact while changing
    // the order of future media items. Abort any staged handoff first.
    boolean previewReplacement(JSONObject track){
        if(player==null)return false;String id=track.optString("id");
        try{for(int i=0;i<player.getMediaItemCount();i++)if(id.equals(player.getMediaItemAt(i).mediaId)){selectTrack(id);return true;}
            MediaSource source=mediaSource(mediaItem(track,origin));int index=Math.max(0,player.getCurrentMediaItemIndex()+1);player.addMediaSource(index,source);selectTrack(id);persistPlayback(true);return true;
        }catch(Exception e){return false;}
    }
    boolean replaceQueueRecording(String old,JSONObject track){
        if(player==null)return false;String next=track.optString("id");if(old.equals(next))return false;
        int original=-1,duplicate=-1;for(int i=0;i<player.getMediaItemCount();i++){String id=player.getMediaItemAt(i).mediaId;if(id.equals(old)&&original<0)original=i;if(id.equals(next)&&duplicate<0)duplicate=i;}
        if(original<0)return false;
        try{
            MediaSource source=mediaSource(mediaItem(track,origin));boolean wasCurrent=original==player.getCurrentMediaItemIndex(),playing=player.getPlayWhenReady();
            cancelPreparedNext();failedNext.clear();
            if(duplicate>=0){if(duplicate==player.getCurrentMediaItemIndex()&&!wasCurrent){player.moveMediaItem(duplicate,original);int shifted=duplicate<original?original-1:original+1;player.removeMediaItem(shifted);queueArtists=new java.util.ArrayList<>();for(int k=0;k<player.getMediaItemCount();k++)queueArtists.add(String.valueOf(player.getMediaItemAt(k).mediaMetadata.artist).toLowerCase(java.util.Locale.ROOT));persistPlayback(true);return true;}player.removeMediaItem(duplicate);if(duplicate<original)original--;}
            player.addMediaSource(original,source);if(wasCurrent){clearMoment(momentID);clearSmartRepeat();player.seekTo(original,0);}player.removeMediaItem(original+1);
            if(wasCurrent){if(player.getPlaybackState()==Player.STATE_IDLE)player.prepare();player.setPlayWhenReady(playing);}
            queueArtists=new java.util.ArrayList<>();for(int i=0;i<player.getMediaItemCount();i++)queueArtists.add(String.valueOf(player.getMediaItemAt(i).mediaMetadata.artist).toLowerCase(java.util.Locale.ROOT));persistPlayback(true);return true;
        }catch(Exception e){return false;}
    }
    void moveUpcomingTrack(int from,int to) {
        if(player==null)return;
        int current=player.getCurrentMediaItemIndex();
        int count=player.getMediaItemCount();
        if(from<=current||to<=current||from<0||to<0||
           from>=count||to>=count||from==to)return;
        cancelPreparedNext();
        failedNext.clear();
        player.moveMediaItem(from,to);
        persistPlayback(true);
    }
    private static final class PreparedQueue{
        final JSONObject data;final String origin,account,id;final boolean holiday;
        final ArrayList<MediaItem> items;final ArrayList<String> artists;final int selected;
        PreparedQueue(JSONObject d,String o,String a,String id,boolean h,ArrayList<MediaItem> i,ArrayList<String> ar,int selected){data=d;origin=o;account=a;this.id=id;holiday=h;items=i;artists=ar;this.selected=selected;}
    }
    private final java.util.concurrent.ThreadPoolExecutor queueIO=new java.util.concurrent.ThreadPoolExecutor(1,1,0L,java.util.concurrent.TimeUnit.MILLISECONDS,new java.util.concurrent.LinkedBlockingQueue<>());
    private int queueBuildGeneration;
    private java.util.concurrent.Future<?> queueBuild;
    private java.util.function.Consumer<String> queueCompletion;
    private void cancelQueueBuild(){
        queueBuildGeneration++;
        if(queueBuild!=null){queueBuild.cancel(true);queueBuild=null;queueIO.purge();}
        if(queueCompletion!=null){java.util.function.Consumer<String> callback=queueCompletion;queueCompletion=null;callback.accept(null);}
    }
    private PreparedQueue buildQueue(String json)throws Exception{
        JSONObject data=new JSONObject(json);
        String nextOrigin=ServerAddress.normalize(data.getString("origin"));
        if(nextOrigin==null)throw new java.io.IOException("Недопустимый сервер");
        String nextAccount=data.optString("account","device");
        ChildPlaybackPolicy policy=ChildPlaybackPolicy.read(this);
        boolean holiday=data.optBoolean("wave",false)&&data.optBoolean("holiday_wave",data.optBoolean("holidayWave",false));
        JSONArray tracks=CatalogSyncCache.merge(data.getJSONArray("queue"),catalogMetadataFor(nextOrigin,nextAccount));String id=data.getString("id");
        ArrayList<MediaItem> items=new ArrayList<>();ArrayList<String> artists=new ArrayList<>();int selected=-1;
        for(int i=0;i<tracks.length();i++){
            if(Thread.currentThread().isInterrupted())throw new java.io.InterruptedIOException();
            JSONObject track=tracks.optJSONObject(i);if(track==null)continue;String trackId=track.optString("id");
            if(!trackId.matches("[A-Za-z0-9_-]{1,80}")||!policy.allows(nextOrigin,nextAccount,trackId)||(holiday&&!HolidayWave.matches(track)))continue;
            try{
                MediaItem item=mediaItem(track,nextOrigin,nextAccount,policy);
                if(selected<0&&trackId.equals(id))selected=items.size();
                items.add(item);artists.add(track.optString("artist","").toLowerCase(java.util.Locale.ROOT));
            }catch(Exception invalid){if(trackId.equals(id))android.util.Log.w("NightwellMusic","Selected track unavailable");}
        }
        if(selected<0)throw new java.io.IOException(policy.enabled?"Трек не одобрен в детском режиме.":"Этот аудиофайл недоступен.");
        return new PreparedQueue(data,nextOrigin,nextAccount,id,holiday,items,artists,selected);
    }
    void prepareAsync(String json,java.util.function.Consumer<String> completion){
        cancelQueueBuild();cancelPreparedNext();cancelWaveRequest();error="";
        final int generation=queueBuildGeneration;queueCompletion=completion;
        queueBuild=queueIO.submit(()->{
            PreparedQueue result=null;String failure="";
            try{result=buildQueue(json);}catch(Exception ex){failure=ex.getMessage()==null?"Не удалось подготовить очередь.":ex.getMessage();}
            final PreparedQueue prepared=result;final String message=failure;
            waveHandler.post(()->{
                if(generation!=queueBuildGeneration)return;
                queueBuild=null;java.util.function.Consumer<String> callback=queueCompletion;queueCompletion=null;
                if(prepared==null){error=message;if(callback!=null)callback.accept(message);return;}
                try{
                    String active=getSharedPreferences("native-api",MODE_PRIVATE).getString("account","");if(active.isEmpty())active="device";
                    if(!active.equals(prepared.account)){if(callback!=null)callback.accept(null);return;}
                    applyQueue(prepared);play();if(callback!=null)callback.accept("");
                }
                catch(Exception ex){error="Не удалось загрузить очередь.";android.util.Log.w("NightwellMusic","Queue apply failed",ex);if(callback!=null)callback.accept(error);}
            });
        });
    }
    void prepare(String json){
        cancelQueueBuild();
        try{applyQueue(buildQueue(json));}catch(Exception ex){error="Не удалось загрузить очередь.";android.util.Log.w("NightwellMusic","Queue preparation failed",ex);}
    }
    private void applyQueue(PreparedQueue prepared)throws Exception{
        JSONObject data=prepared.data;String nextOrigin=prepared.origin,nextAccount=prepared.account,id=prepared.id;boolean nextHoliday=prepared.holiday;
        ChildPlaybackPolicy policy=ChildPlaybackPolicy.read(this);
        ArrayList<MediaSource> items=new ArrayList<>();
        for(MediaItem item:prepared.items){
            if(!policy.allows(nextOrigin,nextAccount,item.mediaId))throw new SecurityException("Queue permissions changed");
            items.add(mediaSource(item));
        }
        clearMoment(momentID);clearSmartRepeat();cancelPreparedNext();failedNext.clear();cancelStreamRetry();retriedTrackId="";streamRetryCount=0;
            waveActive=false;cancelWaveRequest();
            pausedBufferRequested=false;player.stop();player.setPlayWhenReady(false);
            offlineAccount=nextAccount;
            applyCatalogMetadata(nextOrigin,nextAccount,catalogMetadataFor(nextOrigin,nextAccount));
            String account=data.optString("account","");
            if(!account.matches("[A-Za-z0-9_-]{1,80}"))account=String.valueOf(NativeAPI.cookie(this,nextOrigin));
            byte[] digest=java.security.MessageDigest.getInstance("SHA-256").digest((nextOrigin+"|"+account).getBytes(java.nio.charset.StandardCharsets.UTF_8));
            StringBuilder scope=new StringBuilder();for(byte value:digest)scope.append(String.format("%02x",value&255));
            audioPrefetchGeneration++;cacheScope=scope.toString();origin=nextOrigin;error="";
            boolean nextWave=data.optBoolean("wave",false)&&!ChildPlaybackPolicy.read(this).enabled;
            waveSettings=new WaveSettings(data.optJSONObject("wave_preferences")==null?new JSONObject():data.optJSONObject("wave_preferences"));
            JSONArray seedArtists=data.optJSONArray("wave_seed_artists");
            java.util.List<String> seeds=new java.util.ArrayList<>();
            if(seedArtists!=null)for(int i=0;i<Math.min(5,seedArtists.length());i++){
                String artist=seedArtists.optString(i,"").trim();
                if(!artist.isEmpty()&&artist.length()<100)seeds.add(artist);
            }
            waveSeedArtists=android.text.TextUtils.join(",",seeds);
            waveSeen.clear();
            waveOriginalOrder.clear();holidayWave=nextWave&&nextHoliday;waveActive=nextWave;waveGeneration++;waveLoading=false;waveRetryAt=0;
            if(waveActive){player.setRepeatMode(Player.REPEAT_MODE_OFF);player.setShuffleModeEnabled(false);shuffleMode=0;}
            queueArtists=prepared.artists;
            player.setMediaSources(items,prepared.selected,Math.max(0,data.optLong("position",0)));
            refreshTrackSound(id);
            player.prepare();
    }
    void play() {
        if(!ChildPlaybackPolicy.read(this).allows(origin,offlineAccount,activeMediaId())){player.pause();error="Трек не одобрен в детском режиме.";return;}
        pausedBufferRequested=false;audioPrefetchGeneration++;
        cancelStreamRetry(); retriedTrackId = ""; streamRetryCount = 0; error="";
        if(player.getCurrentMediaItem()!=null && !player.getPlayWhenReady()) {
            startupAt=android.os.SystemClock.elapsedRealtime();
            readyAfterMs=player.getPlaybackState()==Player.STATE_READY ? 0 : -1;
            audibleAfterMs=-1;
        }
        bufferingRecoveries=0;
        if(player.getPlaybackState()==Player.STATE_IDLE&&player.getMediaItemCount()>0)player.prepare();
        player.play();refillWave();
    }
    private long sleepTimerDeadline;
    private final Runnable sleepTimerStop=()->{
        if(sleepTimerDeadline==0)return;
        long remaining=sleepTimerRemainingMs();
        if(remaining>0){scheduleSleepTimerCheck(remaining);return;}
        finishSleepTimer();
    };
    private void scheduleSleepTimerCheck(long remaining){waveHandler.postDelayed(sleepTimerStop,remaining);}
    private void finishSleepTimer(){
        if(sleepTimerDeadline==0)return;
        sleepTimerDeadline=0;
        if(player!=null)pause();
    }
    long sleepTimerRemainingMs(){return Math.max(0,sleepTimerDeadline-android.os.SystemClock.elapsedRealtime());}
    void setSleepTimerMinutes(int minutes){
        waveHandler.removeCallbacks(sleepTimerStop);
        sleepTimerDeadline=0;
        if(minutes<=0)return;
        long duration=Math.min(180,minutes)*60000L;
        sleepTimerDeadline=android.os.SystemClock.elapsedRealtime()+duration;
        waveHandler.postDelayed(sleepTimerStop,duration);
    }
    void pause() { pausedBufferRequested=true;networkResume.cancel();cancelQueueBuild();cancelPreparedNext(); cancelStreamRetry(); capturePausePosition(); player.pause();scheduleNextFilePrefetch(); }
    void stop() { setSleepTimerMinutes(0);pausedBufferRequested=false;networkResume.cancel();cancelQueueBuild();clearMoment(momentID);clearSmartRepeat();cancelBufferingWatchdog(); cancelPreparedNext(); audioPrefetchGeneration++; pausedPositionMs=-1; lastGoodPositionMs=0; cancelStreamRetry(); retriedTrackId = ""; streamRetryCount = 0; waveActive=false;cancelWaveRequest();waveSeen.clear();player.stop();player.clearMediaItems();
        // The account-scoped LRU cache remains available for fast replay.
    }
    void seek(double seconds) {
        if(Double.isFinite(seconds)){
            long position=Math.max(0,(long)(seconds*1000));
            lastGoodPositionMs=position;
            if(!player.getPlayWhenReady())pausedPositionMs=position;
            fadeInActive=false;player.setVolume(baseVolume*trackVolume);player.seekTo(position);
        }
    }
    void transitionDuration(double value) { if(Double.isFinite(value)){transitionSeconds=Math.max(0,Math.min(5,value));getSharedPreferences("playback",MODE_PRIVATE).edit().putFloat("nw-transition-seconds",(float)transitionSeconds).apply();updateFade();} }
    void volume(double value) { if(Double.isFinite(value)){baseVolume=(float)Math.max(0,Math.min(1,value));updateFade();} }
    void setEqualVolume(int percent){
        volumeLevelingStrength=Math.max(0,Math.min(100,percent));
        getSharedPreferences("playback",MODE_PRIVATE).edit().putInt("nw-equal-volume",volumeLevelingStrength).apply();
        if(volumeLevelingStrength==0){loudnessAverage=0;loudnessGain=1;}
        updateFade();
    }
    private java.util.List<String> queueArtists = new ArrayList<>();
    private void setSmartShuffleOrder(){
        int count=player.getMediaItemCount();
        if(count<2)return;
        int current=Math.max(0,player.getCurrentMediaItemIndex());
        java.util.Random random=new java.util.Random();
        ArrayList<String> artists=new ArrayList<>(count);for(int i=0;i<count;i++)artists.add(String.valueOf(player.getMediaItemAt(i).mediaMetadata.artist).toLowerCase(java.util.Locale.ROOT));
        int[] order=QueueShufflePlanner.plan(artists,count,current,random);
        player.setShuffleOrder(new androidx.media3.exoplayer.source.ShuffleOrder.DefaultShuffleOrder(
            order,random.nextLong()));
    }
    void modes(int repeat, boolean shuffle) {
        // Legacy call from cross-device sync and restored playback.
        setShuffleMode(shuffle ? Math.max(1,shuffleMode) : 0);
        setRepeat(repeat);
    }
    private final SmartRepeatPolicy smartRepeat=new SmartRepeatPolicy();
    int smartRepeatCount(){return smartRepeat.count(activeMediaId());}
    void setSmartRepeat(String id,int total){
        if(player==null||id.isEmpty()||!id.equals(activeMediaId()))return;
        clearMoment(momentID);smartRepeat.start(id,total);
        player.setRepeatMode(smartRepeatCount()>1?Player.REPEAT_MODE_ONE:Player.REPEAT_MODE_OFF);
    }
    private void clearSmartRepeat(){
        if(smartRepeat.active()){
            smartRepeat.clear();
            player.setRepeatMode(Player.REPEAT_MODE_OFF);
        }
    }
    void setRepeat(int repeat) {
        clearMoment(momentID);smartRepeat.clear();
        cancelPreparedNext();failedNext.clear();
        player.setRepeatMode(repeat==1?Player.REPEAT_MODE_ALL:
            repeat==2?Player.REPEAT_MODE_ONE:Player.REPEAT_MODE_OFF);
    }
    private final java.util.LinkedHashMap<String,Integer> waveOriginalOrder=new java.util.LinkedHashMap<>();
    void setShuffleMode(int mode) {
        cancelPreparedNext();failedNext.clear();
        shuffleMode=Math.max(0,Math.min(2,mode));
        getSharedPreferences("playback",MODE_PRIVATE).edit().putInt("nw-shuffle-mode",shuffleMode).apply();
        if(waveActive){reorderWaveUpcoming();return;}
        if(shuffleMode==2)setSmartShuffleOrder();
        else if(shuffleMode==1)player.setShuffleOrder(
            new androidx.media3.exoplayer.source.ShuffleOrder.DefaultShuffleOrder(player.getMediaItemCount()));
        player.setShuffleModeEnabled(shuffleMode!=0);
    }
    // Keep recommendation history and automatic refill in chronological order.
    // Shuffle only the upcoming portion, rather than jumping back to played songs.
    private void reorderWaveUpcoming(){
        player.setShuffleModeEnabled(false);
        int start=Math.max(0,player.getCurrentMediaItemIndex()+1),count=player.getMediaItemCount();
        if(count-start<2){waveOriginalOrder.clear();return;}
        java.util.ArrayList<String> ids=new java.util.ArrayList<>();java.util.Map<String,String> artists=new java.util.HashMap<>();
        for(int i=start;i<count;i++){MediaItem item=player.getMediaItemAt(i);ids.add(item.mediaId);artists.put(item.mediaId,String.valueOf(item.mediaMetadata.artist));if(!waveOriginalOrder.containsKey(item.mediaId))waveOriginalOrder.put(item.mediaId,waveOriginalOrder.size());}
        if(shuffleMode==0)ids.sort(java.util.Comparator.comparingInt(id->waveOriginalOrder.getOrDefault(id,Integer.MAX_VALUE)));
        else{
            java.util.Collections.shuffle(ids);
            if(shuffleMode==2){String last=String.valueOf(player.getCurrentMediaItem().mediaMetadata.artist);for(int i=0;i<ids.size();i++){if(last.equals(artists.get(ids.get(i))))for(int j=i+1;j<ids.size();j++)if(!last.equals(artists.get(ids.get(j)))){java.util.Collections.swap(ids,i,j);break;}last=artists.get(ids.get(i));}}
        }
        for(int i=0;i<ids.size();i++){int destination=start+i;for(int j=destination;j<count;j++)if(ids.get(i).equals(player.getMediaItemAt(j).mediaId)){if(j!=destination)player.moveMediaItem(j,destination);break;}}
        waveOriginalOrder.keySet().retainAll(new java.util.HashSet<>(ids));
        int rank=0;for(java.util.Map.Entry<String,Integer> entry:waveOriginalOrder.entrySet())entry.setValue(rank++);
        if(shuffleMode==0)waveOriginalOrder.clear();
    }
    private MediaSource mediaSource(MediaItem item) {
        if(item.localConfiguration!=null && "file".equals(item.localConfiguration.uri.getScheme()))return new DefaultMediaSourceFactory(new androidx.media3.datasource.DefaultDataSource.Factory(this)).createMediaSource(item);

        return item.localConfiguration!=null && MimeTypes.APPLICATION_M3U8.equals(item.localConfiguration.mimeType)
                ? hlsSources.createMediaSource(item) : fileSources.createMediaSource(item);
    }
    private MediaItem mediaItem(JSONObject track,String base) throws Exception {return mediaItem(track,base,offlineAccount,ChildPlaybackPolicy.read(this));}
    private MediaItem mediaItem(JSONObject track,String base,String account,ChildPlaybackPolicy policy) throws Exception {
        NativeAPI.normalizeTrack(track);
        String id=track.getString("id");
        if(!policy.allows(base,account,id))throw new SecurityException("Track not approved");
        if(!id.matches("[A-Za-z0-9_-]{1,80}"))throw new IllegalArgumentException("Invalid track");
        Bundle extras=new Bundle();extras.putString("track",track.toString());
        MediaMetadata.Builder metadata=new MediaMetadata.Builder().setTitle(track.optString("title"))
                .setArtist(track.optString("artist")).setAlbumTitle(track.optString("album")).setExtras(extras);
        String cover=track.optString("cover_url","");
        if(cover.startsWith("/api/covers/"))metadata.setArtworkUri(Uri.parse(base).buildUpon().encodedPath(cover).build());
        if(cover.length()<2800000&&cover.startsWith("data:image/")&&cover.contains(","))try{byte[] bytes=android.util.Base64.decode(cover.substring(cover.indexOf(',')+1),android.util.Base64.DEFAULT);if(bytes.length<2*1024*1024)metadata.setArtworkData(bytes,MediaMetadata.PICTURE_TYPE_FRONT_COVER);}catch(Exception ignored){}
        java.io.File saved=OfflineStore.audioForOwner(this,base,account,track.optString("_offline_account",account),id);
        if(saved!=null)return new MediaItem.Builder().setMediaId(id).setUri(Uri.fromFile(saved)).setMimeType(track.optString("_mime","audio/mp4")).setMediaMetadata(metadata.build()).build();
        if(track.optBoolean("_offline",false))throw new java.io.IOException("Offline file missing");
        return new MediaItem.Builder().setMediaId(id).setUri(StreamPolicy.primary(base,id))
            .setMediaMetadata(metadata.build()).build();
    }
    private String fallbackQuality(JSONObject track,String base) {
        String chosenQuality=getSharedPreferences("playback",MODE_PRIVATE)
            .getString("nw-audio-quality","auto");
        String quality=("low".equals(chosenQuality)||"economy".equals(chosenQuality))?
            "economy":("medium".equals(chosenQuality)||"high".equals(chosenQuality))?"high":"auto";
        boolean supported=getSharedPreferences("playback",MODE_PRIVATE)
            .getBoolean("nw-quality-ready",false) &&
            base.equals(getSharedPreferences("playback",MODE_PRIVATE)
                .getString("nw-quality-ready-origin",""));
        boolean soundcloud=track.optString("source").toLowerCase(java.util.Locale.ROOT).contains("soundcloud") ||
            track.optString("source_url").toLowerCase(java.util.Locale.ROOT).contains("soundcloud.com/");
        return supported&&soundcloud?quality:"auto";
    }
    private boolean ownStream(MediaItem item){
        if(item==null||item.localConfiguration==null||!item.mediaId.matches("[A-Za-z0-9_-]{1,80}"))return false;
        Uri uri=item.localConfiguration.uri;
        String path=uri.getPath();
        return "https".equals(uri.getScheme())&&ServerAddress.sameOrigin(origin,uri.toString())&&path!=null&&
            (path.equals("/api/stream/"+item.mediaId)||path.equals("/api/audio-quality/stream/"+item.mediaId));
    }
    private MediaItem routeItem(MediaItem item,String route){
        return item.buildUpon().setUri(route).setMimeType(route.endsWith("format=hls")?MimeTypes.APPLICATION_M3U8:null).build();
    }
    private MediaItem primaryItem(MediaItem item){
        if(!ownStream(item))return item;
        String route=StreamPolicy.primary(origin,item.mediaId);
        return route.equals(item.localConfiguration.uri.toString())?item:routeItem(item,route);
    }
    private MediaItem nextRoute(MediaItem item){
        if(!ownStream(item))return null;
        String quality="auto";
        try{Bundle extras=item.mediaMetadata.extras;if(extras!=null)quality=fallbackQuality(new JSONObject(extras.getString("track","{}")),origin);}catch(Exception ignored){}
        String route=StreamPolicy.next(origin,item.mediaId,item.localConfiguration.uri.toString(),quality);
        return route==null?null:routeItem(item,route);
    }
    private boolean authenticationFailure(Throwable failure){
        for(Throwable cause=failure;cause!=null;cause=cause.getCause()){
            if(cause instanceof androidx.media3.datasource.HttpDataSource.InvalidResponseCodeException){
                int code=((androidx.media3.datasource.HttpDataSource.InvalidResponseCodeException)cause).responseCode;
                if(code==401||code==403)return true;
            }
        }
        return false;
    }
    private void restorePreviousRoute(String id){
        final String scope=cacheScope;
        waveHandler.post(()->{
            if(player==null||!scope.equals(cacheScope)||id.equals(activeMediaId()))return;
            for(int i=0;i<player.getMediaItemCount();i++){
                MediaItem old=player.getMediaItemAt(i);
                if(!id.equals(old.mediaId)||i==player.getCurrentMediaItemIndex())continue;
                MediaItem primary=primaryItem(old);
                if(!primary.equals(old))player.replaceMediaItem(i,primary);
            }
        });
    }
    private boolean advanceCurrentRoute(){
        if(player==null||!player.getPlayWhenReady()||!networkValidated())return false;
        MediaItem current=player.getCurrentMediaItem(),next=nextRoute(current);
        if(next==null||!ChildPlaybackPolicy.read(this).allows(origin,offlineAccount,next.mediaId))return false;
        int index=player.getCurrentMediaItemIndex();
        long position=Math.max(0,player.getCurrentPosition());
        cancelStreamRetry();cancelPreparedNext();cancelBufferingWatchdog();releaseHandedOff();
        try{
            MediaSource source=mediaSource(next);
            player.addMediaSource(index+1,source);
            player.seekTo(index+1,position);
            player.removeMediaItem(index);
            bufferingRecoveries=0;lastGoodPositionMs=position;
            error="";
            android.util.Log.i("NightwellMusic","Audio fallback: "+next.localConfiguration.uri.getQueryParameter("format"));
            player.prepare();player.play();return true;
        }catch(RuntimeException failure){
            android.util.Log.w("NightwellMusic","Audio route handoff failed",failure);return false;
        }
    }
    private void cancelWaveRequest() {
        waveGeneration++;waveLoading=false;pendingWaveNext=false;waveNextDeadline=0;waveHandler.removeCallbacks(waveNextTimeout);waveRequest.cancel();
    }
    private void rememberPlayed(String id) {
        if(origin.isEmpty())return;
        String account=offlineAccount.isEmpty()?"device":offlineAccount;
        String scope=origin+"|"+account;
        android.content.SharedPreferences prefs=getSharedPreferences("recommendation-history",MODE_PRIVATE);
        try {
            JSONArray prior=new JSONArray(prefs.getString(scope,"[]")),updated=new JSONArray();
            for(int i=Math.max(0,prior.length()-119);i<prior.length();i++) {
                String previous=prior.optString(i);
                if(!previous.isEmpty()&&!previous.equals(id))updated.put(previous);
            }
            updated.put(id);
            prefs.edit().putString(scope,updated.toString()).apply();
        }catch(Exception ignored){}
    }
    private void refillWave() {
        if(queueBuild!=null||ChildPlaybackPolicy.read(this).enabled||!waveActive||waveLoading||(!player.getPlayWhenReady()&&!pendingWaveNext&&!pausedBufferRequested)||player.getCurrentMediaItem()==null||System.currentTimeMillis()<waveRetryAt)return;
        int index=player.getCurrentMediaItemIndex();
        // Maintain a larger cushion: find new recommendations before the
        // listener gets near the last tracks, without fetching audio in bulk.
        if(!pendingWaveNext&&player.getMediaItemCount()-index-1>16)return;
        java.util.LinkedHashSet<String> excluded=new java.util.LinkedHashSet<>(waveSeen);
        for(int i=index;i<player.getMediaItemCount();i++)excluded.add(player.getMediaItemAt(i).mediaId);
        String scope=origin+"|"+(offlineAccount.isEmpty()?"device":offlineAccount);
        java.util.Set<String> hidden=new java.util.HashSet<>(getSharedPreferences("recommendation-hides",MODE_PRIVATE)
            .getStringSet(scope,java.util.Collections.emptySet()));
        hidden.addAll(SkipFeedback.recentIDs(this,origin,offlineAccount));
        java.util.Set<String> blockedArtists=new java.util.HashSet<>(
            getSharedPreferences("recommendation-artists",MODE_PRIVATE)
                .getStringSet(scope,java.util.Collections.emptySet()));
        java.util.Set<String> recent=new java.util.LinkedHashSet<>();
        try {
            JSONArray history=new JSONArray(getSharedPreferences("recommendation-history",MODE_PRIVATE)
                .getString(scope,"[]"));
            for(int i=Math.max(0,history.length()-60);i<history.length();i++)recent.add(history.optString(i));
        }catch(Exception ignored){}
        excluded.addAll(recent);
        java.util.List<String> hiddenList=new java.util.ArrayList<>(hidden);
        java.util.Collections.sort(hiddenList);
        for(int i=0;i<Math.min(70,hiddenList.size());i++)excluded.add(hiddenList.get(i));
        String base=origin;
        String settingsQuery=waveSettings.query();
        final boolean seasonal=holidayWave;final String owner=offlineAccount;
        NativeAPI client=new NativeAPI(this,base);
        long ticket=waveRequest.start(client::close);
        int generation=waveGeneration;waveLoading=true;
        waveIO.execute(()->{
            JSONObject result=null;String failure="Не удалось пополнить волну. Повторим запрос.";
            try {
                if(!waveRequest.pending(ticket))return;
                java.util.List<String> ids=new java.util.ArrayList<>(excluded);
                String query=URLEncoder.encode(String.join(",",ids.subList(
                    Math.max(0,ids.size()-160),ids.size())),"UTF-8");
                if(seasonal)result=new JSONObject().put("tracks",HolidayWave.candidates(this,base,owner,client,null,excluded,blockedArtists,()->waveRequest.pending(ticket)));
                else result=client.search("api/wave?exclude="+query+settingsQuery+"&artists="+URLEncoder.encode(waveSeedArtists.isEmpty()?ArtistTaste.selectedArtists(this):waveSeedArtists,"UTF-8"));
            }catch(Exception ignored){}
            finally{client.close();}
            final JSONObject data=result;final String message=failure;
            waveHandler.post(()->{
                if(!waveRequest.complete(ticket)||generation!=waveGeneration||!waveActive)return;
                waveLoading=false;waveRetryAt=System.currentTimeMillis()+5000;
                if(data==null){pendingWaveNext=false;waveNextDeadline=0;waveHandler.removeCallbacks(waveNextTimeout);error=message;return;}
                try {
                    JSONArray raw=data.getJSONArray("tracks");ArrayList<MediaSource> fresh=new ArrayList<>();
                    HashSet<String> waiting=new HashSet<>(waveSeen);
                    for(int i=player.getCurrentMediaItemIndex();i<player.getMediaItemCount();i++)waiting.add(player.getMediaItemAt(i).mediaId);
                    java.util.List<JSONObject> candidates=new ArrayList<>();for(int i=0;i<raw.length()&&i<20;i++){JSONObject item=raw.optJSONObject(i);if(item!=null&&(!seasonal||HolidayWave.matches(item)))candidates.add(item);}
                    for(JSONObject track:RecommendationOrder.arrange(candidates,recent,hidden,blockedArtists,player.getCurrentMediaItem()==null?"":player.getCurrentMediaItem().mediaId,t->t.optString("id"),t->t.optString("title"),t->t.optString("artist"))){
                        if(waiting.add(track.getString("id")))fresh.add(mediaSource(mediaItem(track,base)));
                    }
                    if(fresh.isEmpty()){pendingWaveNext=false;waveNextDeadline=0;waveHandler.removeCallbacks(waveNextTimeout);error=seasonal?"Новогодние треки пока не найдены.":data.optString("message","Новые треки пока не найдены.");if(seasonal)waveRetryAt=System.currentTimeMillis()+30000;return;}
                    boolean ended=player.getPlaybackState()==Player.STATE_ENDED,continuePlaying=player.getPlayWhenReady();
                    int remove=Math.max(0,player.getCurrentMediaItemIndex()-5);
                    if(remove>0)player.removeMediaItems(0,remove);
                    int firstNew=player.getMediaItemCount();player.addMediaSources(fresh);error="";if(shuffleMode!=0&&!nextPreparing)reorderWaveUpcoming();
                    waveRetryAt=System.currentTimeMillis()+30000;
                    if(pendingWaveNext){pendingWaveNext=false;waveNextDeadline=0;waveHandler.removeCallbacks(waveNextTimeout);requestPreparedNext();}
                    else if(ended&&continuePlaying){player.seekTo(firstNew,0);player.prepare();player.play();}
                }catch(Exception refillError){pendingWaveNext=false;waveNextDeadline=0;waveHandler.removeCallbacks(waveNextTimeout);error=message;android.util.Log.w("NightwellMusic","Wave refill failed",refillError);}
            });
        });
    }
    double level(){return player==null?0:audioMeter.level(player.isPlaying());}
    double bandLevel(int index){return player==null?0:audioMeter.band(index,player.isPlaying());}
    private long lastSaved;private long savedPosition=-1,savedRevision=-1;private String savedTrack="";private boolean savedPlaying;
    void persistPlayback(boolean force){
        if(player==null||player.getCurrentMediaItem()==null||origin.isEmpty()||!force&&android.os.SystemClock.elapsedRealtime()-lastSaved<2000)return;
        long position=player.getCurrentPosition();String track=activeMediaId();boolean playing=player.getPlayWhenReady();
        if(!force&&savedRevision==queueRevision&&track.equals(savedTrack)&&playing==savedPlaying&&Math.abs(position-savedPosition)<2000)return;
        lastSaved=android.os.SystemClock.elapsedRealtime();savedPosition=position;savedRevision=queueRevision;savedTrack=track;savedPlaying=playing;
        try{JSONObject state=snapshotState(true);state.put("account",offlineAccount);final String key=origin+"|"+(offlineAccount.isEmpty()?"device":offlineAccount);savePlaybackState(key,state);}catch(Exception ex){android.util.Log.w("NightwellMusic","Playback state not saved",ex);}
    }
    void restorePlayback(String base,String account){
        if(player==null||player.getMediaItemCount()>0)return;
        String saved=getSharedPreferences("native-playback",MODE_PRIVATE).getString(base+"|"+(account.isEmpty()?"device":account),null);if(saved==null)return;
        try{JSONObject state=new JSONObject(saved);state.put("queue",state.getJSONArray("queueTracks")).put("position",(long)(state.optDouble("position")*1000)).put("origin",base).put("account",account.isEmpty()?"device":account);prepare(state.toString());setRepeat(state.optInt("repeat"));setShuffleMode(state.optInt("shuffleMode",state.optBoolean("shuffle")?1:0));}catch(Exception ignored){}
    }
    private String listenedID="",listenedSession="",listenedArtist="",listenedTitle="",listenedOrigin="",listenedOwner="";
    private double listenedSeconds,submittedListeningSeconds;
    private volatile String acknowledgedListeningSession="";
    private long listenedAt=android.os.SystemClock.elapsedRealtime(),reportedAt;
    private boolean wasAudible,manualTransition;
    private void tickListening(){
        if(player==null)return;
        long now=android.os.SystemClock.elapsedRealtime();String id=player.getCurrentMediaItem()==null?"":player.getCurrentMediaItem().mediaId;
        if(wasAudible){double delta=Math.max(0,Math.min(5,(now-listenedAt)/1000.0));if(delta>0&&!listenedID.isEmpty()){MusicIdentityHistory.record(this,listenedOrigin,listenedOwner,listenedID,listenedTitle,listenedArtist,delta,listenedSession);listenedSeconds+=delta;}}listenedAt=now;
        if(!id.equals(listenedID)){reportListening(manualTransition&&listenedSeconds<30);manualTransition=false;listenedID=id;listenedArtist=player.getCurrentMediaItem()==null?"":String.valueOf(player.getCurrentMediaItem().mediaMetadata.artist);listenedTitle=player.getCurrentMediaItem()==null?"":String.valueOf(player.getCurrentMediaItem().mediaMetadata.title);listenedOrigin=origin;listenedOwner=offlineAccount;listenedSession=java.util.UUID.randomUUID().toString();listenedSeconds=0;submittedListeningSeconds=0;acknowledgedListeningSession="";reportedAt=now;}
        boolean audible=player.isPlaying();
        long interval=listenedSession.equals(acknowledgedListeningSession)?60000L:25000L;
        if((audible&&now-reportedAt>=interval)||wasAudible&&!audible)reportListening();wasAudible=audible;
    }
    private void reportListening(){reportListening(false);}
    private void reportListening(boolean skipped){
        reportedAt=android.os.SystemClock.elapsedRealtime();if(listenedID.isEmpty()||listenedOwner.isEmpty()||listenedOwner.equals("device")||listenedID.startsWith("local_")||listenedSeconds<=0)return;
        if(skipped&&waveActive&&listenedSeconds>=3&&listenedSeconds<30)
            SkipFeedback.record(this,listenedOrigin,listenedOwner,listenedID);
        ArtistTaste.learn(this,listenedSession,listenedArtist,listenedSeconds,skipped);
        if(!skipped&&listenedSeconds<=submittedListeningSeconds+0.05)return;
        final String id=listenedID,sid=listenedSession,base=listenedOrigin,owner=listenedOwner;final double seconds=listenedSeconds;
        submittedListeningSeconds=seconds;
        listeningIO.execute(()->{
            if(!owner.equals(getSharedPreferences("native-api",MODE_PRIVATE).getString("account","")))return;
            NativeAPI client=new NativeAPI(this,base);
            try{client.request("api/listening","POST",new JSONObject()
                .put("session_id",sid).put("track_id",id)
                .put("seconds",seconds).put("skipped",skipped));
                acknowledgedListeningSession=sid;
            }catch(Exception ignored){}finally{client.close();}
        });
    }
    String meterState() {
        try {
            return new JSONObject().put("id",player.getCurrentMediaItem()==null?"":player.getCurrentMediaItem().mediaId)
                .put("level",audioMeter.level(player.isPlaying())).put("ready",true).toString();
        }catch(Exception ignored){return "{}";}
    }
    String snapshot(){return snapshot(true);}
    private final ExecutorService stateIO=Executors.newSingleThreadExecutor();
    private void savePlaybackState(String key,JSONObject state){stateIO.execute(()->{try{getSharedPreferences("native-playback",MODE_PRIVATE).edit().putString(key,state.toString()).apply();}catch(Exception ex){android.util.Log.w("NightwellMusic","Playback state write failed",ex);}});}
    String snapshot(boolean includeQueue){return snapshotState(includeQueue).toString();}
    private JSONObject snapshotState(boolean includeQueue) {
        try {
            JSONObject state=new JSONObject();
            MediaItem item=player.getCurrentMediaItem();
            state.put("id",item==null?"":item.mediaId);
            state.put("origin",origin);
            long position=Math.max(0,player.getCurrentPosition());
            if(item!=null && !item.mediaId.equals(positionTrack)) {
                positionTrack=item.mediaId; lastGoodPositionMs=position; pausedPositionMs=-1;
            }
            if(item!=null && player.getPlayWhenReady()) {
                lastGoodPositionMs=Math.max(lastGoodPositionMs,position);
                // Manual seek() resets the anchor, so ordinary backwards seeking
                // is still honored while stale decoder ticks cannot rewind the UI.
                position=Math.max(position,lastGoodPositionMs);
            } else if(item!=null && pausedPositionMs>=0) {
                position=pausedPositionMs;
            }
            state.put("position",position/1000.0);
            state.put("duration",player.getDuration()==C.TIME_UNSET?0:player.getDuration()/1000.0);
            state.put("playing",player.getPlayWhenReady() && player.getPlaybackState()!=Player.STATE_ENDED);
            state.put("nextPreparing",nextPreparing || pendingWaveNext);
            state.put("displayID",nextPreparing&&!pendingNextId.isEmpty()?pendingNextId:
                item==null?"":item.mediaId);
            // Initial bytes have not yet made the staged stream audible.
            state.put("preparationFraction",0); // Media3 reports completion, not a byte percentage.
            long durationMs=player.getDuration();
            long bufferedMs=player.getBufferedPosition();
            state.put("bufferFraction",durationMs>0&&durationMs!=C.TIME_UNSET?
                Math.max(0,Math.min(1,bufferedMs/(double)durationMs)):0);
            state.put("buffering",player.getPlaybackState()==Player.STATE_BUFFERING && player.getPlayWhenReady());
            state.put("ended",player.getPlaybackState()==Player.STATE_ENDED);
            state.put("smartRepeatCount",smartRepeatCount());state.put("repeat",smartRepeat.active()?0:player.getRepeatMode()==Player.REPEAT_MODE_ALL?1:player.getRepeatMode()==Player.REPEAT_MODE_ONE?2:0);state.put("shuffle",waveActive?shuffleMode!=0:player.getShuffleModeEnabled());state.put("shuffleMode",shuffleMode);
            state.put("error",error);state.put("volume",baseVolume);state.put("smoothTransitions",true);state.put("transitionSeconds",transitionSeconds);
            state.put("wave_preferences",waveSettings.json());state.put("holiday_wave",holidayWave);
            JSONArray seeds=new JSONArray();
            if(!waveSeedArtists.isEmpty())for(String artist:waveSeedArtists.split(","))seeds.put(artist);
            state.put("wave_seed_artists",seeds);state.put("wave",waveActive);state.put("waveSupported",true);
            if(includeQueue&&cachedQueueRevision!=queueRevision){
                JSONArray tracks=new JSONArray(),ids=new JSONArray();
                for(int i=0;i<player.getMediaItemCount();i++){
                    MediaItem entry=player.getMediaItemAt(i);Bundle extras=entry.mediaMetadata.extras;
                    if(extras!=null)tracks.put(CatalogSyncCache.merge(new JSONObject(extras.getString("track","{}")),catalogDisplayMetadata));
                    ids.put(entry.mediaId);
                }
                cachedQueueTracks=tracks;cachedQueueIds=ids;cachedQueueRevision=queueRevision;
            }
            state.put("queueTracks",includeQueue?cachedQueueTracks:new JSONArray());
            state.put("queueIds",includeQueue?cachedQueueIds:new JSONArray());state.put("queueCount",player.getMediaItemCount());
            return state;
        } catch(Exception ex) { return new JSONObject(); }
    }
    @Override public void onDestroy() {
        setSleepTimerMinutes(0);
        networkResume.cancel();if(connectivity!=null&&connectivityCallback!=null)try{connectivity.unregisterNetworkCallback(connectivityCallback);}catch(RuntimeException ignored){}connectivityCallback=null;
        cancelQueueBuild();queueIO.shutdownNow();cancelPreparedNext();
        cancelStreamRetry();
        cancelBufferingWatchdog();
        tickListening();MusicIdentityHistory.flush(this);persistPlayback(true);
        waveActive=false;cancelWaveRequest();audioPrefetchGeneration++;
        waveHandler.removeCallbacksAndMessages(null);waveIO.shutdownNow();listeningIO.shutdownNow();audioPrefetchIO.shutdownNow();artworkIO.shutdownNow();stateIO.shutdown();
        if(session!=null)session.release();if(nextPreloader!=null){nextPreloader.release();nextPreloader=null;}if(player!=null)player.release();if(audioCache!=null)audioCache.release();super.onDestroy();
    }
}



