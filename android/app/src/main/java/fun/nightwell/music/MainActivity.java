package fun.nightwell.music;
import android.graphics.Bitmap;

import android.app.*;
import android.os.*;
import android.content.*;
import android.graphics.Color;
import android.graphics.drawable.GradientDrawable;
import android.view.*;
import android.widget.*;
import android.text.*;
import android.net.Uri;
import org.json.*;
import java.util.*;
import java.util.concurrent.*;

@androidx.annotation.OptIn(markerClass=androidx.media3.common.util.UnstableApi.class)
public final class MainActivity extends Activity {
    private boolean redirectedToFirstRun;
    // A cold process launch can present the coach once. Activity rebuilds and
    // foreground resumes never reset this flag.
    private static boolean homeCoachPresentedThisLaunch;
    private static final String HOME_COACH_DISABLED="nw-home-gesture-coach-disabled-v1";
    private int homeCoachStep;
    private boolean coachSmoke;
    private HomeGestureCoach homeCoach;
    private View homeCoachStage;
    private final Runnable homeCoachShow=this::presentHomeCoach;
    private boolean canPresentHomeCoach(){
        return visible&&!isDestroyed()&&hasWindowFocus()&&"Главная".equals(screen)&&!full&&!backgroundOnly
            &&homeCoachStage!=null&&homeCoachStage.isAttachedToWindow()&&homePlay!=null&&homePlay.isAttachedToWindow()
            &&pendingDeepLinkTrack.isEmpty()&&(coachSmoke||!smokeMode&&!getSharedPreferences("appearance",MODE_PRIVATE).getBoolean(HOME_COACH_DISABLED,false));
    }
    private void scheduleHomeCoach(){
        ui.removeCallbacks(homeCoachShow);
        if(canPresentHomeCoach()&&(homeCoachStep>0||!homeCoachPresentedThisLaunch))
            ui.postDelayed(homeCoachShow,homeCoachStep>0?0:350);
    }
    private void detachHomeCoach(){
        ui.removeCallbacks(homeCoachShow);
        if(homeCoach!=null){homeCoach.detach();homeCoach=null;}
    }
    private void presentHomeCoach(){
        if(!canPresentHomeCoach()||homePlay.getWidth()==0||homeCoachStage.getHeight()==0)return;
        if(homeCoachStep==0){
            if(homeCoachPresentedThisLaunch)return;
            homeCoachStep=1;homeCoachPresentedThisLaunch=true;
        }
        if(homeCoach!=null&&homeCoach.isAttachedToWindow())return;
        if(!(root.getParent() instanceof FrameLayout))return;
        FrameLayout scene=(FrameLayout)root.getParent();
        homeCoach=new HomeGestureCoach(this,root,homeCoachStage,homePlay,homeCoachStep,
            ()->{if(homeCoachStep<3){homeCoachStep++;if(homeCoach!=null)homeCoach.step(homeCoachStep);}},
            ()->finishHomeCoach(false),()->finishHomeCoach(true));
        scene.addView(homeCoach,new FrameLayout.LayoutParams(-1,-1));
    }
    private void finishHomeCoach(boolean disable){
        homeCoachStep=0;homeCoachPresentedThisLaunch=true;
        if(disable&&!coachSmoke)getSharedPreferences("appearance",MODE_PRIVATE).edit().putBoolean(HOME_COACH_DISABLED,true).apply();
        detachHomeCoach();
    }
    @Override public void onWindowFocusChanged(boolean focused){
        super.onWindowFocusChanged(focused);
        if(focused)scheduleHomeCoach();else detachHomeCoach();
    }
    private final Handler ui=new Handler(Looper.getMainLooper());
    private final ExecutorService io=Executors.newFixedThreadPool(3);
    private final ExecutorService playlistMutationIO=Executors.newSingleThreadExecutor();
    private long playlistMutationRevision;
    private final java.util.concurrent.ThreadPoolExecutor searchIO=new java.util.concurrent.ThreadPoolExecutor(1,1,0L,java.util.concurrent.TimeUnit.MILLISECONDS,new java.util.concurrent.ArrayBlockingQueue<>(2),new java.util.concurrent.ThreadPoolExecutor.DiscardOldestPolicy());
    private final java.util.concurrent.ThreadPoolExecutor artistSearchIO=new java.util.concurrent.ThreadPoolExecutor(1,1,0L,java.util.concurrent.TimeUnit.MILLISECONDS,new java.util.concurrent.ArrayBlockingQueue<>(2),new java.util.concurrent.ThreadPoolExecutor.DiscardOldestPolicy());
    private final ExecutorService waveIO=Executors.newSingleThreadExecutor();
    private final ExecutorService prefetch=Executors.newSingleThreadExecutor();
    private final ExecutorService playlistIndexer=Executors.newSingleThreadExecutor();
    private final java.util.concurrent.ThreadPoolExecutor playlistCoverIO=new java.util.concurrent.ThreadPoolExecutor(2,2,0L,java.util.concurrent.TimeUnit.MILLISECONDS,new java.util.concurrent.ArrayBlockingQueue<>(48),new java.util.concurrent.ThreadPoolExecutor.DiscardOldestPolicy());
    private TextView liveHandoff, compactHandoff;
    private boolean handoffCollapsed = false;
    private Runnable handoffCollapseTask;
    private TextView nightwellBadge, nightwellMenuStatus, nightwellMenuMessage, headerConnectionBrandName;
    private ProgressBar nightwellMenuSpinner;
    private String nightwellStatus = "Проверка…";
    private final Runnable nightwellProbe = new Runnable() {
        @Override public void run() {
            if (smokeMode) { setNightwellStatus("Онлайн"); return; }
            if (!visible || isDestroyed()) return;
            io.execute(() -> {
                String result; long catalogRevision=-1;
                if (!hasNetwork()) result = "Оффлайн";
                else {
                    java.net.HttpURLConnection connection = null;
                    try {
                        connection = (java.net.HttpURLConnection) new java.net.URL(origin + "api/me").openConnection();
                        connection.setConnectTimeout(4000);
                        connection.setReadTimeout(4000);
                        connection.setUseCaches(false);
                        connection.setRequestProperty("Accept", "application/json");
                        int code = connection.getResponseCode();
                        try { catalogRevision=Long.parseLong(connection.getHeaderField("X-NW-Catalog-Revision")); }catch(Exception ignored){}
                        String type = connection.getContentType();
                        boolean valid = type != null && type.toLowerCase(java.util.Locale.ROOT).contains("json");
                        result = valid && ((code >= 200 && code < 300) || code == 401) ? "Онлайн" : "Ограничен";
                    } catch (Exception ex) { result = hasNetwork() ? "Ограничен" : "Оффлайн"; }
                    finally { if (connection != null) connection.disconnect(); }
                }
                final String next = result; final long announcedRevision=catalogRevision;
                ui.post(() -> {
                    if (isDestroyed() || !visible) return;
                    setNightwellStatus(next);
                    if(next.equals("Онлайн"))syncPublishedCatalog(announcedRevision);
                    ui.removeCallbacks(nightwellProbe);
                    ui.postDelayed(nightwellProbe, 12000);
                });
            });
        }
    };
    private boolean hasNetwork() {
        android.net.ConnectivityManager manager =
            (android.net.ConnectivityManager) getSystemService(CONNECTIVITY_SERVICE);
        if (manager == null) return false;
        if (Build.VERSION.SDK_INT >= 23) return manager.getActiveNetwork() != null;
        android.net.NetworkInfo info = manager.getActiveNetworkInfo();
        return info != null && info.isConnected();
    }
    private void setNightwellStatus(String value) {
        nightwellStatus = value;
        boolean connecting = value.equals("Загрузка…") || value.equals("Проверка…");
        int color = connecting ? 0xff67a8ff : value.equals("Онлайн") ? 0xff5fe7a3 :
                    value.equals("Ограничен") ? 0xffffc076 : 0xffa7abb7;
        updateWordmarkStatusDot(color);
        if (nightwellBadge != null) {
            nightwellBadge.setText("●");
            nightwellBadge.setTextColor(color);
            nightwellBadge.setContentDescription("Подключение Nightwell: "+value);
        }
        if (nightwellMenuStatus != null) {
            nightwellMenuStatus.setText("●");
            nightwellMenuStatus.setTextColor(color);
            nightwellMenuStatus.setContentDescription("Подключение Nightwell: "+value);
            nightwellMenuStatus.setVisibility(connecting?View.GONE:View.VISIBLE);
        }
        if (nightwellMenuSpinner != null)
            nightwellMenuSpinner.setVisibility(connecting?View.VISIBLE:View.GONE);
        if (nightwellMenuMessage != null) {
            String message=value.equals("Онлайн")?"API доступен. Подключено":
                value.equals("Ограничен")?"API ограничен. Подключение нестабильно":
                value.equals("Оффлайн")?"API недоступен. Нет подключения":
                "Проверка API. Подключаемся";
            nightwellMenuMessage.setText(message);
            nightwellMenuMessage.setContentDescription("Подключение Nightwell: "+message);
        }
    }
    // Use the ordinary i glyph and recolor its actual upper contour.
    // Combining marks and separately positioned circles drift at different font sizes.
    private void updateWordmarkStatusDot(int color) {
        if(headerConnectionBrandName==null)return;
        android.text.SpannableString title=new android.text.SpannableString("Nightwell");
        title.setSpan(new WordmarkDotSpan(color),1,2,android.text.Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
        headerConnectionBrandName.setText(title);
    }
    private static final class WordmarkDotSpan extends android.text.style.ReplacementSpan {
        private final int tint;
        WordmarkDotSpan(int color){tint=color;}
        @Override public int getSize(android.graphics.Paint p,CharSequence t,int a,int b,android.graphics.Paint.FontMetricsInt fm){if(fm!=null)p.getFontMetricsInt(fm);return Math.round(p.measureText("i"));}
        @Override public void draw(android.graphics.Canvas canvas,CharSequence t,int a,int b,float x,int top,int y,int bottom,android.graphics.Paint paint){
            android.graphics.Paint ink=new android.graphics.Paint(paint);
            ink.setStyle(android.graphics.Paint.Style.FILL);ink.setAntiAlias(true);
            android.graphics.Path glyph=new android.graphics.Path();ink.getTextPath("i",0,1,x,y,glyph);
            canvas.drawPath(glyph,ink);
            android.graphics.RectF bounds=new android.graphics.RectF();glyph.computeBounds(bounds,true);
            float split=bounds.top+bounds.height()*.35f;
            android.graphics.PathMeasure contours=new android.graphics.PathMeasure(glyph,false);
            android.graphics.Path dot=new android.graphics.Path();
            do{
                android.graphics.Path part=new android.graphics.Path();
                if(contours.getSegment(0,contours.getLength(),part,true)){
                    android.graphics.RectF r=new android.graphics.RectF();part.computeBounds(r,true);
                    if(r.bottom<split){part.close();dot.addPath(part);}
                }
            }while(contours.nextContour());
            if(!dot.isEmpty()){ink.setColor(tint);canvas.drawPath(dot,ink);}
        }
    }
    private JSONObject liveRemote;
    private boolean liveOwner, liveBusy;
    private int liveRevision;
    private long liveLastPoll, liveLastWrite;
    private String liveDevice(){
        android.content.SharedPreferences prefs=getSharedPreferences("live-sync",MODE_PRIVATE);
        String value=prefs.getString("device","");
        if(!value.matches("[A-Za-z0-9_-]{8,100}")){
            value="android_"+java.util.UUID.randomUUID().toString().replace("-","");
            prefs.edit().putString("device",value).apply();
        }
        return value;
    }
    private void livePoll(){
        if(smokeMode||!sessionReady||user.isEmpty()||playback==null||liveBusy)return;
        long now=android.os.SystemClock.elapsedRealtime();
        if(now-liveLastPoll<4500)return;
        liveLastPoll=now;
        liveBusy=true;
        final String owner=user;
        io.execute(()->{
            try{
                JSONObject state=api.request("api/playback/state");
                ui.post(()->{
                    liveBusy=false;
                    if(isDestroyed()||!owner.equals(user))return;
                    liveRevision=state.optInt("revision");
                    boolean mine=liveDevice().equals(state.optString("device_id"));
                    if(liveOwner&&!mine&&playback!=null&&playback.player.isPlaying())playback.pause();
                    liveOwner=mine;
                    if(mine||state.optString("track_id").isEmpty())liveRemote=null;
                    else liveRemote=state;
                    refreshLiveHandoff();
                    if(liveOwner&&now-liveLastWrite>5000)publishLive(false);
                });
            }catch(Exception ex){ui.post(()->{liveBusy=false;});}
        });
    }
    private void refreshLiveHandoff(){
        boolean show=!user.isEmpty()&&liveRemote!=null&&
            !liveRemote.optString("track_id").isEmpty()&&!backgroundOnly;
        if(!show){
            handoffCollapsed=false;
            if(handoffCollapseTask!=null)ui.removeCallbacks(handoffCollapseTask);
            handoffCollapseTask=null;
        }else if(!handoffCollapsed&&handoffCollapseTask==null){
            handoffCollapseTask=()->{
                handoffCollapseTask=null;
                if(liveRemote==null||isDestroyed())return;
                handoffCollapsed=true;
                refreshLiveHandoff();
            };
            ui.postDelayed(handoffCollapseTask,8000);
        }
        if(liveHandoff!=null){
            int desired=show&&!handoffCollapsed&&!collectionScrolled?View.VISIBLE:View.GONE;
            if(liveHandoff.getVisibility()!=desired)liveHandoff.setVisibility(desired);
        }
        if(compactHandoff!=null){
            int desired=show&&handoffCollapsed&&!collectionScrolled?View.VISIBLE:View.GONE;
            if(compactHandoff.getVisibility()!=desired)compactHandoff.setVisibility(desired);
        }
    }
    private void publishLive(boolean takeover){
        if(smokeMode||liveBusy||user.isEmpty()||playback==null||(!takeover&&!liveOwner))return;
        JSONObject snapshot;
        try{snapshot=new JSONObject(playback.snapshot(true));}
        catch(Exception error){return;}
        JSONArray tracks=snapshot.optJSONArray("queueTracks");
        if(tracks==null)return;
        JSONArray ids=new JSONArray();
        for(int i=0;i<tracks.length()&&i<950;i++){
            JSONObject item=tracks.optJSONObject(i);
            if(item!=null&&!item.optBoolean("_offline"))ids.put(item.optString("id"));
        }
        String selected=snapshot.optString("id");
        if(selected.isEmpty())return;
        boolean found=false;
        for(int i=0;i<ids.length();i++)if(selected.equals(ids.optString(i))){found=true;break;}
        if(!found)return;
        liveBusy=true;
        final String owner=user;
        io.execute(()->{
            try{
                int revision=liveRevision;
                if(takeover)revision=api.request("api/playback/state").optInt("revision");
                JSONObject payload=new JSONObject()
                    .put("revision",revision).put("device_id",liveDevice())
                    .put("takeover",takeover).put("track_id",selected)
                    .put("queue",ids).put("position",Math.max(0,Math.min(86400,snapshot.optDouble("position"))))
                    .put("playing",snapshot.optBoolean("playing"))
                    .put("repeat",snapshot.optInt("repeat"))
                    .put("shuffle",snapshot.optBoolean("shuffle"))
                    .put("wave",snapshot.optBoolean("wave"));
                JSONObject response=api.request("api/playback/state","PUT",payload);
                ui.post(()->{
                    liveBusy=false;
                    if(isDestroyed()||!owner.equals(user))return;
                    liveRevision=response.optInt("revision");liveOwner=true;liveRemote=null;
                    liveLastWrite=android.os.SystemClock.elapsedRealtime();
                    refreshLiveHandoff();
                });
            }catch(Exception ex){ui.post(()->{liveBusy=false;liveOwner=false;});}
        });
    }
    private void continueLiveHere(){
        if(liveBusy||liveRemote==null||playback==null||user.isEmpty())return;
        final String owner=user;liveBusy=true;
        io.execute(()->{
            try{
                JSONObject remote=api.request("api/playback/state");
                if(remote.optString("track_id").isEmpty())throw new java.io.IOException("На другом устройстве нет трека");
                JSONObject library=api.request("api/playback/queue");
                JSONArray songs=library.optJSONArray("tracks");
                if(songs==null)throw new java.io.IOException("Очередь недоступна");
                String target=remote.optString("track_id");
                boolean found=false;
                for(int i=0;i<songs.length();i++){
                    JSONObject item=songs.optJSONObject(i);
                    if(item!=null&&target.equals(item.optString("id"))){found=true;break;}
                }
                if(!found)throw new java.io.IOException("Трек уже недоступен");
                JSONObject wanted=new JSONObject(remote.toString());
                wanted.put("revision",remote.optInt("revision"));
                wanted.put("device_id",liveDevice());wanted.put("takeover",true);
                JSONObject accepted=api.request("api/playback/state","PUT",wanted);
                ui.post(()->{
                    liveBusy=false;
                    if(isDestroyed()||!owner.equals(user)||playback==null)return;
                    try{
                        playback.prepare(new JSONObject()
                            .put("id",target).put("queue",songs).put("origin",origin)
                            .put("account",owner).put("wave",remote.optBoolean("wave"))
                            .put("wave_preferences",WaveSettings.read(this,origin,owner).json())
                            .put("position",Math.max(0,(long)(remote.optDouble("position")*1000))).toString());
                        playback.modes(remote.optInt("repeat"),remote.optBoolean("shuffle"));
                        if(remote.optBoolean("playing"))playback.play();
                        liveRevision=accepted.optInt("revision");liveOwner=true;
                        liveRemote=null;liveLastWrite=android.os.SystemClock.elapsedRealtime();
                        refreshLiveHandoff();updatePlayback();
                    }catch(Exception error){status.setText("Не удалось восстановить очередь");}
                });
            }catch(Exception ex){ui.post(()->{
                liveBusy=false;
                if(!isDestroyed()&&owner.equals(user))status.setText(friendly(ex));
            });}
        });
    }
    private TextView homeLyric,playerInlineLyric;private LinearLayout playerArtworkColumn;private JSONObject activeLyrics;private String homeLine="";private int homeWord=-2;
    private final java.util.ArrayList<Object> homeKineticSpans=new java.util.ArrayList<>();
    private final Runnable homeKineticTicker=new Runnable(){
        @Override public void run(){
            if(isDestroyed()||!visible)return;
            boolean playing=playback!=null&&playback.player.getPlayWhenReady();
            if(playback!=null&&homeLyric!=null&&homeLyric.isAttachedToWindow()&&
                (screen.equals("Главная")||backgroundOnly)&&!full){
                syncHomeLyrics(playback.player.getCurrentPosition()/1000.0);
            }
            ui.postDelayed(this,playing?150:650);
        }
    };private boolean lastPlaying,mixing;private final java.util.ArrayDeque<String> mixRecent=new java.util.ArrayDeque<>();
    private NativeAPI api;
    private String supportUploadTicket="";private boolean supportUploadAdmin;
    private PlaybackService playback;
    private boolean bindingRegistered,visible,full,lyricsOpen,downloads,backgroundOnly;
    private String user="",screen="Главная",selectedPlaylist="",query="",currentID="",origin;
    private String libraryDestination="Медиатека";
    private NightwellThemeView themeBackdrop;
    private int trackTransitionDirection=1;
    private TrackSwipeCarousel miniSwipe,fullSwipe;
    private volatile int generation;
    private final LatestRequest waveRequest=new LatestRequest(),accountRequest=new LatestRequest();
    private JSONArray catalog=new JSONArray(),shown=new JSONArray(),playlists=new JSONArray(),queue=new JSONArray();
    private final Set<String> likes=java.util.concurrent.ConcurrentHashMap.newKeySet();
    private final FavoriteTracks favoriteTracks=new FavoriteTracks();
    private final Set<String> favoritePending=new HashSet<>();
    private final java.util.Map<String,Long> favoriteRecoveryAttempts=new java.util.HashMap<>();
    private final ExecutorService favoriteLookup=Executors.newSingleThreadExecutor();
    private long favoriteRevision;
    private long favoriteLastRecovery;
    private int favoriteRecoveryGeneration;
    private boolean favoriteRecoveryRunning;
    private TextView favoriteCount;
    private long displayedQueueRevision=-1;
    private final java.util.LinkedHashMap<String,JSONArray> searchCache =
        new java.util.LinkedHashMap<String,JSONArray>(24,0.75f,true) {
            @Override protected boolean removeEldestEntry(java.util.Map.Entry<String,JSONArray> entry) {
                return size()>24;
            }
        };
    private final java.util.LinkedHashMap<String,Long> searchCompletedAt =
        new java.util.LinkedHashMap<String,Long>(24,0.75f,true) {
            @Override protected boolean removeEldestEntry(java.util.Map.Entry<String,Long> entry){return size()>24;}
        };
    private LinearLayout root,body,dock,head,landscapeRail;
    private FrameLayout headerHost;
    private LinearLayout headerWordmark;
    private TextView headerCollectionTitle;
    private boolean collectionScrolled;
    private String displayedCollectionScreen = "";
    private TextView collectionLargeTitle;
    private LinearLayout collectionActions, offlineActions;
    private ScrollView playlistCollectionScroll;
    private int savedCollectionFirst, savedCollectionTop, savedPlaylistY;
    private String savedCollectionScreen = "";
    private TextView status,miniTitle,miniArtist,miniPlay,miniPrev,miniNext,miniLike,miniExplicit;
    private String lastNextLoadNotice="";
    private String lastDisplayedPlayerError="";
    private android.widget.ImageView miniCover;private CircularProgressRing miniProgressRing;
    private ArtworkCache artworkCache;
    private TextView fullTime,fullRemainingTime,homePlay,fullPlay,fullLike,fullDislike,fullAudioOutput,fullShuffle,fullRepeat,repeatBadge;
    private SeekBar seek;
    // Search glow renders behind the text and follows its true selection caret.
    // Its frame clock runs only while the input field has focus.
    private static final class WhiteSearchCaretGlow extends View {
        private final android.graphics.Paint paint = new android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG);
        private float caretX = 38f, destinationX = 38f;
        private boolean active;
        WhiteSearchCaretGlow(android.content.Context context){super(context);setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);}
        void follow(float x){destinationX=Math.max(0,x);if(active)invalidate();}
        void running(boolean enabled){active=enabled;caretX=destinationX;invalidate();}
        @Override protected void onDraw(android.graphics.Canvas canvas){
            super.onDraw(canvas);
            if(!active||getWidth()<=0||getHeight()<=0)return;
            // Fast easing makes the soft trailing highlight catch up to cursor
            // moves, including cursor taps and horizontal EditText scrolling.
            caretX+=(destinationX-caretX)*.36f;
            float radius=getResources().getDisplayMetrics().density*89f;
            float x=Math.max(0,Math.min(getWidth(),caretX)),y=getHeight()*.5f;
            float pulse=.89f+.11f*(float)Math.sin(android.os.SystemClock.uptimeMillis()*.014);
            paint.setShader(new android.graphics.RadialGradient(x,y,radius,
                new int[]{android.graphics.Color.argb((int)(112*pulse),255,255,255),0x26ffffff,0x00ffffff},
                new float[]{0f,.38f,1f},android.graphics.Shader.TileMode.CLAMP));
            canvas.drawCircle(x,y,radius,paint);
            paint.setShader(null);
            // Matching iOS: soft white illumination also catches the top and
            // bottom edges of the search pill, following the insertion caret.
            float edgeRadius=getResources().getDisplayMetrics().density*46f;
            paint.setShader(new android.graphics.LinearGradient(
                x-edgeRadius,0,x+edgeRadius,0,
                new int[]{0x00ffffff,0xaaffffff,0x00ffffff},
                null,android.graphics.Shader.TileMode.CLAMP));
            canvas.drawRoundRect(x-edgeRadius,0,x+edgeRadius,
                getResources().getDisplayMetrics().density*2f,
                getResources().getDisplayMetrics().density,
                getResources().getDisplayMetrics().density,paint);
            canvas.drawRoundRect(x-edgeRadius,getHeight()-getResources().getDisplayMetrics().density*2f,
                x+edgeRadius,getHeight(),getResources().getDisplayMetrics().density,
                getResources().getDisplayMetrics().density,paint);
            paint.setShader(null);
            paint.setColor(android.graphics.Color.argb((int)(82*pulse),255,255,255));
            canvas.drawRoundRect(x-3*getResources().getDisplayMetrics().density,y-20*getResources().getDisplayMetrics().density,
                x+3*getResources().getDisplayMetrics().density,y+20*getResources().getDisplayMetrics().density,
                7*getResources().getDisplayMetrics().density,7*getResources().getDisplayMetrics().density,paint);
            postInvalidateDelayed(16);
        }
    }
    private static final class CursorAwareSearchField extends EditText {
        Runnable selectionUpdated;
        CursorAwareSearchField(android.content.Context context){super(context);}
        @Override protected void onSelectionChanged(int start,int end){
            super.onSelectionChanged(start,end);
            if(selectionUpdated!=null)post(selectionUpdated);
        }
    }
    private EditText search;
    private LinearLayout searchSuggestions;
    private LinearLayout artistStrip;
    private TextView lyricsText;private android.widget.ScrollView lyricsScroll;private JSONArray lyricLines;
    private int activeLyric=-2,activeLyricWord=-2;
    private String lyricsTrack="",lyricLayoutTrack="";
    private final android.util.SparseArray<int[]> lyricRanges=new android.util.SparseArray<>();
    private final java.util.ArrayList<Object> lyricDynamicSpans=new java.util.ArrayList<>();
    private static final java.util.regex.Pattern KINETIC_TOKENS=java.util.regex.Pattern.compile("\\S+");
    private final Runnable lyricTicker=new Runnable(){
        @Override public void run(){
            if(lyricsText==null||playback==null)return;
            if(!visible){ui.postDelayed(this,450);return;}
            boolean playing=playback.player.getPlayWhenReady();
            if(playing)syncLyrics(playback.player.getCurrentPosition()/1000.0);
            ui.postDelayed(this,playing?160:450);
        }
    };
    private ListView list;
    private TrackAdapter adapter;
    private ArtworkEdgeGlow artworkGlow;
    private ImageView coverBackdrop;
    private View coverBackdropShade;
    // The iOS dock uses full-width backdrop blur with a soft vertical fade.
    // Keep the glass texture behind sharp tabs, not as bordered tab buttons.
    private DockBackdropView navigationGlassArtwork;
    private DockContentHost dockContentHost;
    private HomeSparklesView atmosphere;
    private Runnable pendingSearch;
    private Dialog navigationPopup;
    private android.widget.ImageView profileAvatarButton;
    private TextView libraryBackButton,librarySettingsButton,libraryExtraButton,premiumTabButton;
    private TextView homeTabButton,searchTabButton,libraryTabButton;
    private View headerBrandButton;
    private android.graphics.Bitmap cachedProfileAvatar;
    private String cachedProfileUser="", cachedProfileNickname="";
    private static final int PLAYLIST_DOCUMENT = 633;
    private NightwellDialog transferDialog;
    private EditText transferInput,transferTitle;
    private Spinner transferMode;
    private Spinner transferMethod;
    private TextView transferNote;
    private int transferReadGeneration;
    private long libraryGeneration,lastResumeRefresh;
    // UI state only. The server remains the authority for device limits.
    private boolean deviceLimitReached,deviceAccessChecking;
    private String deviceLimitMessage="";
    private boolean deviceLimitError(Exception error){
        return error instanceof NetworkRetry.HttpFailure&&((NetworkRetry.HttpFailure)error).deviceLimit();
    }
    private boolean restrictedLibraryScreen(){
        return "Медиатека".equals(screen)||"Избранное".equals(screen)||"Плейлисты".equals(screen)||!selectedPlaylist.isEmpty();
    }
    private void markDeviceLimit(String message){
        boolean changed=!deviceLimitReached;
        deviceLimitReached=true;deviceAccessChecking=false;
        deviceLimitMessage=message==null||message.isEmpty()?"Удали неиспользуемое устройство, чтобы подключить это.":message;
        if(changed){
            libraryGeneration++;favoriteRecoveryGeneration++;
            if(!full&&restrictedLibraryScreen())showScreen();
        }
    }
    private void clearDeviceLimit(){
        deviceLimitReached=false;deviceAccessChecking=false;deviceLimitMessage="";
    }
    private boolean showDeviceLimitDialog(){
        if(!deviceLimitReached)return false;
        new NightwellDialog.Builder(this).setTitle("Лимит устройств достигнут")
            .setMessage(deviceLimitMessage)
            .setPositiveButton("Мои устройства",(d,w)->accountDevices())
            .setNegativeButton("Закрыть",null).show();
        return true;
    }
    private void showDeviceLimitLibrary(){
        LinearLayout panel=column();panel.setGravity(Gravity.CENTER_HORIZONTAL);
        panel.setPadding(dp(24),dp(28),dp(24),dp(28));
        TextView title=text("Лимит устройств достигнут",25);
        title.setTypeface(null,android.graphics.Typeface.BOLD);title.setGravity(Gravity.CENTER);
        panel.addView(title,new LinearLayout.LayoutParams(-1,-2));
        TextView detail=text(deviceLimitMessage,15);detail.setTextColor(NightwellMaterial.secondary(this));
        detail.setGravity(Gravity.CENTER);detail.setPadding(0,dp(12),0,dp(20));
        panel.addView(detail,new LinearLayout.LayoutParams(-1,-2));
        TextView manage=sheetAction("Мои устройства",this::accountDevices);
        panel.addView(manage,new LinearLayout.LayoutParams(-1,dp(52)));
        TextView retry=sheetAction(deviceAccessChecking?"Проверяем доступ…":"Проверить доступ",()->{
            if(deviceAccessChecking)return;deviceAccessChecking=true;showScreen();load();
        });
        retry.setEnabled(!deviceAccessChecking);
        LinearLayout.LayoutParams rp=new LinearLayout.LayoutParams(-1,dp(48));rp.topMargin=dp(8);panel.addView(retry,rp);
        TextView offline=sheetAction("Офлайн-треки",()->navigate("Офлайн"));
        LinearLayout.LayoutParams op=new LinearLayout.LayoutParams(-1,dp(48));op.topMargin=dp(8);panel.addView(offline,op);
        ScrollView scroll=new ScrollView(this);scroll.setFillViewport(true);scroll.setVerticalScrollBarEnabled(false);
        scroll.addView(panel);body.addView(scroll,new LinearLayout.LayoutParams(-1,0,1));configureDockScroll(scroll);
    }
    private int connectionRecoveryAttempts;
    private final Runnable connectionRecovery=()->retryConnectionIfVisible();
    private void retryConnectionIfVisible(){if(visible&&!smokeMode&&!isDestroyed())load();}
    private String downloadProgress="";
    private String pendingDeepLinkTrack="";
    private boolean sessionReady,smokeMode;
    private void acceptDeepLink(Intent intent){
        if(intent==null||intent.getData()==null)return;
        Uri uri=intent.getData();String scheme=uri.getScheme(),host=uri.getHost(),id=null;
        if("https".equalsIgnoreCase(scheme)&&"music.nightwell.fun".equalsIgnoreCase(host)&&uri.getPathSegments().size()==2&&"track".equals(uri.getPathSegments().get(0)))id=uri.getPathSegments().get(1);
        else if("nightwell".equalsIgnoreCase(scheme)&&"track".equalsIgnoreCase(host)&&uri.getPathSegments().size()==1)id=uri.getPathSegments().get(0);
        if(id==null||!id.matches("[0-9a-fA-F]{32}"))return;
        pendingDeepLinkTrack=id;intent.setData(null);
        openPendingTrack();
    }
    private void openPendingTrack(){
        if(!sessionReady||pendingDeepLinkTrack.isEmpty()||api==null||catalog==null||playback==null)return;
        if(user.isEmpty()){auth();return;}
        final String id=pendingDeepLinkTrack;pendingDeepLinkTrack="";
        JSONObject selected=null;
        for(int i=0;i<catalog.length();i++){JSONObject t=catalog.optJSONObject(i);if(t!=null&&id.equalsIgnoreCase(t.optString("id"))){selected=t;break;}}
        if(selected!=null){play(selected,new JSONArray().put(selected),false);openPlayer();return;}
        task(()->api.request("api/shared-track/"+id),v->{
            JSONArray tracks=v.optJSONArray("tracks");if(tracks!=null)for(int i=0;i<tracks.length();i++){
                JSONObject track=tracks.optJSONObject(i);
                if(track!=null&&id.equalsIgnoreCase(track.optString("id"))){play(track,new JSONArray().put(track),false);openPlayer();return;}
            }
            status.setText("Трек по ссылке не найден");
        });
    }
    @Override protected void onNewIntent(Intent intent){super.onNewIntent(intent);setIntent(intent);acceptDeepLink(intent);}

    private long lastDownloadProgressPoll;
    private final Runnable tick=new Runnable(){
        @Override public void run(){
            premiumTick();
            updatePlayback();
            // Text and content descriptions are immutable until the audio
            // route actually changes. Don't invalidate this view every tick.
            if(fullAudioOutput!=null&&fullAudioOutput.isAttachedToWindow()){
                String output=audioOutputName();
                String label="♫  "+output+"  ⌄";
                if(!android.text.TextUtils.equals(fullAudioOutput.getText(),label)){
                    fullAudioOutput.setText(label);
                    fullAudioOutput.setContentDescription(
                        "Устройство вывода: "+output+". Изменить");
                }
            }
            // SharedPreferences.getAll() copies the entire background-download
            // index. No need to do it twice a second while music is playing.
            long now=android.os.SystemClock.elapsedRealtime();
            if(now-lastDownloadProgressPoll>=2500){
                lastDownloadProgressPoll=now;
                String next=BackgroundDownloads.progress(MainActivity.this);
                if(!next.equals(downloadProgress)){
                    downloadProgress=next;
                    if(status!=null)status.setText(next);
                }
            }
            if(visible){
                livePoll();
                ui.postDelayed(this,playback!=null&&playback.player.getPlayWhenReady()?500:1200);
            }
        }
    };
    private final androidx.media3.common.Player.Listener playbackIntentObserver=new androidx.media3.common.Player.Listener(){
        @Override public void onPlayWhenReadyChanged(boolean ready,int reason){if(!ready&&mixing)cancelMix();}
        @Override public void onMediaItemTransition(androidx.media3.common.MediaItem item,int reason){if(mixing)cancelMix();}
    };
    private final ServiceConnection connection=new ServiceConnection(){public void onServiceConnected(ComponentName n,IBinder b){playback=((PlaybackService.LocalBinder)b).getService();playback.player.addListener(playbackIntentObserver);if(smokeMode&&"playback-soak".equals(getIntent().getStringExtra("screen")))DebugPlaybackSoak.start(playback);if(!smokeMode&&pendingDeepLinkTrack.isEmpty())playback.restorePlayback(origin,user);updatePlayback();openPendingTrack();}public void onServiceDisconnected(ComponentName n){playback=null;}};
    @Override public void onCreate(Bundle saved){super.onCreate(saved);if(saved!=null)homeCoachStep=saved.getInt("home.coach.step",0);if(!getSharedPreferences("nw-first-run",MODE_PRIVATE).getBoolean("done-v1",false)&&!getIntent().getBooleanExtra("nativeSmoke",false)&&getIntent().getData()==null){redirectedToFirstRun=true;startActivity(new Intent(this,FirstRunActivity.class));finish();return;}ArtistTaste.load(this);artworkCache=new ArtworkCache(this);smokeMode=(getApplicationInfo().flags&android.content.pm.ApplicationInfo.FLAG_DEBUGGABLE)!=0&&getIntent().getBooleanExtra("nativeSmoke",false);origin="https://music.nightwell.fun/";user=getSharedPreferences("native-api",MODE_PRIVATE).getString("account","");api=new NativeAPI(this,origin);restoreRecent();if(!smokeMode&&!user.isEmpty()){restoreFavoriteIndex(user);restoreLibrarySnapshot(user);}if(Build.VERSION.SDK_INT>=30)getWindow().setDecorFitsSystemWindows(false);else getWindow().getDecorView().setSystemUiVisibility(View.SYSTEM_UI_FLAG_LAYOUT_STABLE|View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN|View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION);if(Build.VERSION.SDK_INT>=28){WindowManager.LayoutParams windowParams=getWindow().getAttributes();windowParams.layoutInDisplayCutoutMode=WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES;getWindow().setAttributes(windowParams);}getWindow().setStatusBarColor(Color.TRANSPARENT);getWindow().setNavigationBarColor(Color.TRANSPARENT);if(Build.VERSION.SDK_INT>=29)getWindow().setNavigationBarContrastEnforced(false);getWindow().setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE);bindingRegistered=bindService(new Intent(this,PlaybackService.class).setAction("nightwell.local"),connection,BIND_AUTO_CREATE);build();if(smokeMode){smokeFixture(getIntent().getStringExtra("screen"));}else{acceptDeepLink(getIntent());load();}
        if(saved!=null&&saved.getBoolean("transfer.open",false)){nativeTransfer();transferTitle.setText(saved.getString("transfer.title","Перенос музыки"));transferInput.setText(getSharedPreferences("transfer-draft",MODE_PRIVATE).getString(transferDraftKey()+"|text",""));transferMode.setSelection(saved.getInt("transfer.mode",2));transferMethod.setSelection(saved.getInt("transfer.method",0));}
    }
    @Override public void onConfigurationChanged(android.content.res.Configuration config){
        super.onConfigurationChanged(config);
        if(redirectedToFirstRun||root==null)return;
        boolean wasFull=full;
        // Rebuild only the views. The playback service and current queue survive.
        build();
        if(wasFull&&current()!=null)openPlayer();
    }
    @Override protected void onSaveInstanceState(Bundle saved){
        saved.putInt("home.coach.step",homeCoachStep);
        if(transferDialog!=null&&transferDialog.isShowing()){
            saved.putBoolean("transfer.open",true);saved.putString("transfer.title",transferTitle.getText().toString());saved.putInt("transfer.mode",transferMode.getSelectedItemPosition());saved.putInt("transfer.method",transferMethod.getSelectedItemPosition());
            // Keep a potentially 1 MB document out of the Activity/Binder state bundle.
            saveTransferDraft(transferTitle,transferInput,transferDraftKey());
        }
        super.onSaveInstanceState(saved);
    }

    @Override protected void onResume(){super.onResume();if(redirectedToFirstRun)return;restoreRecent();visible=true;scheduleHomeCoach();ui.removeCallbacks(nightwellProbe);ui.post(nightwellProbe);if(!smokeMode&&sessionReady&&SystemClock.elapsedRealtime()-lastResumeRefresh>30000)load();if(premiumRefresh!=null)premiumRefresh.run();if(!smokeMode){BackgroundDownloads.reconcile(this);BackgroundDownloads.resumePreparation(this);}if(artworkGlow!=null)artworkGlow.running(!smokeMode);ui.removeCallbacks(tick);if(!smokeMode)ui.post(tick);ui.removeCallbacks(homeKineticTicker);if(!smokeMode)ui.post(homeKineticTicker);if(!smokeMode&&lyricsText!=null){ui.removeCallbacks(lyricTicker);ui.post(lyricTicker);}}
    @Override protected void onPause(){super.onPause();detachHomeCoach();if(redirectedToFirstRun)return;if(childEditingDialog!=null){childEditingDialog.dismiss();childEditingDialog=null;}ui.removeCallbacks(nightwellProbe);ui.removeCallbacks(connectionRecovery);if(navigationPopup!=null)navigationPopup.dismiss();if(playback!=null)playback.persistPlayback(true);visible=false;if(artworkGlow!=null)artworkGlow.running(false);ui.removeCallbacks(tick);ui.removeCallbacks(homeKineticTicker);ui.removeCallbacks(lyricTicker);}
    @Override public void onTrimMemory(int level){super.onTrimMemory(level);if(artworkCache!=null)artworkCache.trimMemory(level);if(level>=android.content.ComponentCallbacks2.TRIM_MEMORY_RUNNING_LOW)searchCache.clear();}
    @Override protected void onDestroy(){if(artistProfileWindow!=null)artistProfileWindow.dismiss();detachHomeCoach();if(redirectedToFirstRun){super.onDestroy();return;}ui.removeCallbacks(nightwellProbe);generation++;cancelMix();accountRequest.cancel();if(api!=null)api.close();ui.removeCallbacksAndMessages(null);if(artworkCache!=null)artworkCache.close();favoriteRecoveryGeneration++;favoriteLookup.shutdownNow();searchIO.shutdownNow();artistSearchIO.shutdownNow();playlistMutationIO.shutdownNow();io.shutdownNow();waveIO.shutdownNow();prefetch.shutdownNow();playlistIndexer.shutdownNow();playlistCoverIO.shutdownNow();if(playback!=null)playback.player.removeListener(playbackIntentObserver);if(bindingRegistered){unbindService(connection);bindingRegistered=false;}super.onDestroy();}
    int dp(float n){return (int)(n*getResources().getDisplayMetrics().density+.5f);}
    boolean isLandscapeLayout(){
        android.content.res.Configuration c=getResources().getConfiguration();
        return c.orientation==android.content.res.Configuration.ORIENTATION_LANDSCAPE
            && c.screenHeightDp<650;
    }
    private void addLandscapeTab(String glyph,String label,String destination){
        TextView button=iconButton(glyph,()->navigate(destination));
        button.setContentDescription(label);
        button.setTextSize(28);
        button.setPadding(0,0,0,0);
        button.setBackground(null);
        button.setTextColor(screen.equals(destination)?Color.WHITE:0xffa3a6ae);
        LinearLayout.LayoutParams params=new LinearLayout.LayoutParams(dp(46),dp(42));
        params.bottomMargin=dp(4);
        landscapeRail.addView(button,params);
    }
    LinearLayout column(){LinearLayout v=new LinearLayout(this);v.setOrientation(LinearLayout.VERTICAL);return v;}
    LinearLayout row(){LinearLayout v=new LinearLayout(this);v.setGravity(Gravity.CENTER_VERTICAL);return v;}
    TextView text(String label,int size){TextView v=new TextView(this);v.setText(label);v.setTextSize(size);v.setTextColor(0xfff3f3f5);v.setFontFeatureSettings("kern");v.setIncludeFontPadding(false);v.setBreakStrategy(android.text.Layout.BREAK_STRATEGY_HIGH_QUALITY);v.setHyphenationFrequency(android.text.Layout.HYPHENATION_FREQUENCY_NORMAL);if(TerminalAppearance.enabled(this))v.setTypeface(android.graphics.Typeface.MONOSPACE);return v;}
    // Android's native marquee only runs for overflowing, attached single-line labels.
    private void scrollLabel(TextView v){
        v.setAutoSizeTextTypeWithDefaults(TextView.AUTO_SIZE_TEXT_TYPE_NONE);
        v.setSingleLine(true);v.setHorizontallyScrolling(true);
        v.setEllipsize(android.text.TextUtils.TruncateAt.MARQUEE);v.setMarqueeRepeatLimit(-1);
        v.setSelected(android.animation.ValueAnimator.areAnimatorsEnabled());
    }
    private TextView marqueeText(String label,int size){TextView v=text(label,size);scrollLabel(v);return v;}
    // One visual system. Dark enough to prevent the underlying player text
    // shining through dialogs, with soft lighting rather than outlined boxes.
    GradientDrawable glass(int corners){return NightwellMaterial.sheet(this,corners);}
    GradientDrawable surface(){return glass(40);}
    GradientDrawable fieldSurface(int color,int corners){return NightwellMaterial.field(this,color,corners);}
    android.graphics.drawable.Drawable touchSurface(int color,int corners){return NightwellMaterial.touch(this,color,corners);}
    TextView sectionLabel(String label){TextView v=text(label.toUpperCase(java.util.Locale.ROOT),11);v.setLetterSpacing(.095f);v.setTextColor(0xffadb0b8);v.setTypeface(android.graphics.Typeface.create("sans-serif-medium",0));v.setPadding(dp(5),dp(12),dp(5),dp(7));return v;}
    void styleField(EditText view){if(TerminalAppearance.enabled(this))view.setTypeface(android.graphics.Typeface.MONOSPACE);view.setTextColor(0xfff4f4f7);view.setHintTextColor(0xff8f95a5);view.setTextSize(15);view.setMinHeight(dp(50));view.setBackground(fieldSurface(0x88262a33,16));view.setPadding(dp(14),dp(10),dp(14),dp(10));}
    void styleSwitch(android.widget.Switch view){
        view.setTextColor(0xfff0f1f6);view.setTextSize(15);view.setPadding(0,dp(9),0,dp(9));view.setMinHeight(dp(48));view.setMaxLines(3);
        android.graphics.drawable.StateListDrawable track=new android.graphics.drawable.StateListDrawable();
        for(boolean checked:new boolean[]{true,false}){
            GradientDrawable shape=new GradientDrawable();shape.setColor(checked?("standard".equals(appearanceTheme())?0xff34c759:NightwellMaterial.accent(this)):NightwellMaterial.cardColors(this)[0]);shape.setCornerRadius(dp(16));shape.setSize(dp(51),dp(31));
            track.addState(checked?new int[]{android.R.attr.state_checked}:new int[]{},shape);
        }
        GradientDrawable thumb=new GradientDrawable();thumb.setColor(Color.WHITE);thumb.setShape(GradientDrawable.OVAL);thumb.setSize(dp(27),dp(27));
        view.setThumbTintList(null);view.setTrackTintList(null);view.setThumbDrawable(thumb);view.setTrackDrawable(track);view.setSwitchMinWidth(dp(51));view.setSwitchPadding(dp(10));view.setSplitTrack(false);
    }
    // Common iOS-like presentation for every Android action, settings and
    // confirmation window: bottom anchored, wide, rounded, softly dimmed.
    void styleSheet(NightwellDialog dialog){dialog.presentation(false);}
    void styleNavigationSheet(NightwellDialog dialog){dialog.presentation(true);}

    // Wrap each logical setting in a quiet surface instead of stacking a
    // wall of loose controls, hints and sliders.
    private GradientDrawable settingsCardSurface(int radius){return NightwellMaterial.card(this,radius);}
    void arrangeSettingsControls(LinearLayout panel){
        java.util.List<View> old=new java.util.ArrayList<>();
        for(int i=0;i<panel.getChildCount();i++)old.add(panel.getChildAt(i));
        panel.removeAllViews();
        for(int i=0;i<old.size();i++){
            View v=old.get(i);
            LinearLayout card=column();
            card.setPadding(dp(14),dp(10),dp(14),dp(10));card.setBackground(settingsCardSurface(20));
            if(v instanceof android.widget.Switch){v.setMinimumHeight(dp(48));}else if(v instanceof TextView&&v.isClickable()){v.setBackground(null);v.setPadding(0,dp(8),0,dp(8));}card.addView(v,new LinearLayout.LayoutParams(-1,-2));
            if(i+1<old.size()){
                View next=old.get(i+1);
                boolean hint=next instanceof TextView &&
                    ((TextView)next).getTextSize()/getResources().getDisplayMetrics().scaledDensity<14 &&
                    !(v instanceof TextView && ((TextView)v).getTextSize()/getResources().getDisplayMetrics().scaledDensity<14);
                boolean seek=next instanceof SeekBar && v instanceof TextView;
                if(hint||seek){
                    i++;
                    LinearLayout.LayoutParams child=new LinearLayout.LayoutParams(-1,-2);
                    child.topMargin=dp(8);
                    card.addView(next,child);
                }
            }
            LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(-1,-2);
            lp.bottomMargin=dp(10);panel.addView(card,lp);
        }
    }

    TextView sheetAction(String label,Runnable run){TextView v=action(label,run);v.setTextSize(14);v.setMaxLines(2);v.setEllipsize(android.text.TextUtils.TruncateAt.END);v.setGravity(Gravity.CENTER_VERTICAL);v.setTextColor(0xfff4f4f6);v.setTypeface(android.graphics.Typeface.create("sans-serif-medium",0));v.setPadding(dp(14),dp(10),dp(14),dp(10));v.setMinHeight(dp(46));v.setBackground(touchSurface(0xff292b30,15));return v;}
    TextView action(String label,Runnable run){TextView v=NativeIconButton.isIcon(label)?new NativeIconButton(this):text(label,16);v.setText(label);v.setTextColor(0xfff3f3f5);v.setTextSize(NativeIconButton.isIcon(label)?20:16);if(NativeIconButton.isIcon(label))v.setContentDescription(iconLabel(label));v.setGravity(Gravity.CENTER);v.setPadding(dp(12),dp(9),dp(12),dp(9));v.setMinHeight(dp(48));v.setOnClickListener(x->run.run());return v;}
    TextView plainIconButton(String label,Runnable run){TextView v=action(label,run);v.setPadding(0,0,0,0);v.setTextSize(19);v.setTextColor(0xfff1f1f6);v.setBackground(null);return v;}
    TextView iconButton(String label,Runnable run){TextView v=plainIconButton(label,run);v.setBackground(touchSurface(0xa52b2e34,16));return v;}
    void toggleBackgroundOnly(){backgroundOnly=!backgroundOnly;build();}
    private int depthQueuePage = 0;

    void showQueue(){
        int current=playback==null?-1:playback.player.getCurrentMediaItemIndex();
        depthQueuePage=queue.length()==0?0:Math.min(queue.length()-1,Math.max(0,current+1));
        boolean depth=getSharedPreferences("appearance",MODE_PRIVATE)
            .getBoolean("nw-depth-queue",true);
        if(depth){showDepthQueue();return;}
        ScrollView scroll=new ScrollView(this);
        scroll.setFillViewport(false);
        scroll.setVerticalScrollBarEnabled(false);
        LinearLayout entries=column();
        entries.setPadding(dp(15),dp(7),dp(15),dp(12));
        scroll.addView(entries);
        int currentIndex=Math.max(0,current);
        int from=Math.max(0,currentIndex-35);
        int to=Math.min(queue.length(),Math.max(currentIndex+85,75));
        if(queue.length()==0){
            TextView empty=text("В очереди пока нет треков",15);
            empty.setGravity(Gravity.CENTER);
            empty.setTextColor(0xffbec0c8);
            empty.setPadding(dp(12),dp(30),dp(12),dp(30));
            entries.addView(empty);
        }
        final View[] focused={null};
        for(int i=from;i<to;i++){
            JSONObject track=queue.optJSONObject(i);
            if(track==null)continue;
            boolean playing=i==current;
            if(i==from||i==current||i==current+1){
                String section=i==current?"СЕЙЧАС ИГРАЕТ":i==current+1?"ДАЛЕЕ":"РАНЕЕ";
                TextView caption=sectionLabel(section);
                caption.setTextColor(playing?0xfffafafa:0xffa2a6af);
                LinearLayout.LayoutParams cp=new LinearLayout.LayoutParams(-1,-2);
                cp.topMargin=dp(i==from?0:12);
                cp.bottomMargin=dp(5);
                entries.addView(caption,cp);
            }
            LinearLayout line=row();
            line.setPadding(dp(10),dp(7),dp(10),dp(7));
            line.setBackground(touchSurface(playing?0xff373940:0xff24262b,17));
            TextView index=text(playing?"♫":String.valueOf(i+1),12);
            index.setTextColor(playing?0xfff6f6f8:0xff999da8);
            index.setGravity(Gravity.CENTER);
            line.addView(index,new LinearLayout.LayoutParams(dp(25),dp(44)));
            ImageView artwork=new ImageView(this);
            artwork.setScaleType(ImageView.ScaleType.CENTER_CROP);
            GradientDrawable shape=new GradientDrawable(GradientDrawable.Orientation.TL_BR,
                new int[]{0xff4c5057,0xff1f2127});
            shape.setCornerRadius(dp(9));
            artwork.setBackground(shape);
            artwork.setClipToOutline(true);
            LinearLayout.LayoutParams imageParams=new LinearLayout.LayoutParams(dp(44),dp(44));
            imageParams.leftMargin=dp(6);
            line.addView(artwork,imageParams);
            if(artworkCache!=null)artworkCache.load(artwork,origin,track.optString("cover_url"));
            LinearLayout names=column();
            names.setGravity(Gravity.CENTER_VERTICAL);
            names.setPadding(dp(12),0,0,0);
            TextView title=marqueeText(catalogDisplayTitle(track, "Без названия"),14);
            title.setTypeface(android.graphics.Typeface.create("sans-serif-medium",0));
            
            
            TextView artist=marqueeText(track.optString("artist","Nightwell Music"),12);
            artist.setTextColor(playing?0xffccd0d9:0xff989ca6);

            artist.setPadding(0,dp(4),0,0);
            names.addView(title);
            names.addView(artist);
            line.addView(names,new LinearLayout.LayoutParams(0,-2,1));
            TextView chevron=text(playing?"▮▮":"›",18);
            chevron.setTextColor(playing?0xfff5f5f7:0xff737781);
            chevron.setGravity(Gravity.CENTER);
            line.addView(chevron,new LinearLayout.LayoutParams(dp(26),dp(44)));
            final JSONObject selected=track;
            line.setOnClickListener(view->play(selected,queue,false));
            LinearLayout.LayoutParams params=new LinearLayout.LayoutParams(-1,dp(62));
            params.bottomMargin=dp(6);
            entries.addView(line,params);
            if(playing)focused[0]=line;
        }
        NightwellDialog dialog=new NightwellDialog.Builder(this)
            .setTitle("Очередь воспроизведения")
            .setView(scroll)
            .setPositiveButton("Готово",null).create();
        styleNavigationSheet(dialog);
        dialog.show();
        if(focused[0]!=null)scroll.post(()->scroll.scrollTo(0,
            Math.max(0,focused[0].getTop()-dp(140))));
    }
    void reorderUpcoming(int from,int to){
        if(playback==null)return;
        playback.moveUpcomingTrack(from,to);
        try{queue=new JSONObject(playback.snapshot(true)).optJSONArray("queueTracks");}
        catch(Exception ignored){}
        if(queue==null)queue=new JSONArray();
        updatePlayback();
    }
    // Visible confirmation without interrupting the current song.
    void depthQueueFeedback(android.view.View card,String message){
        card.performHapticFeedback(android.view.HapticFeedbackConstants.VIRTUAL_KEY);
        android.widget.Toast.makeText(this,message,android.widget.Toast.LENGTH_SHORT).show();
        final float sx=card.getScaleX(),sy=card.getScaleY();
        card.animate().scaleX(sx+0.045f).scaleY(sy+0.045f).setDuration(120)
            .withEndAction(()->card.animate().scaleX(sx).scaleY(sy).setDuration(160).start()).start();
    }

    // A single in-place carousel. Page changes never recreate the dialog.
    // Previously switching between cards closed and reopened NightwellDialog, which
    // looked like flickering and lost swipe/long-press gesture continuity.
    void showDepthQueue(){
        final int playing=playback==null?-1:playback.player.getCurrentMediaItemIndex();
        final int total=queue==null?0:queue.length();
        depthQueuePage=total==0?0:Math.min(total-1,Math.max(0,depthQueuePage));
        final boolean motion=android.animation.ValueAnimator.areAnimatorsEnabled();
        final android.content.res.Configuration configuration=getResources().getConfiguration();
        final boolean landscape=isLandscapeLayout();

        LinearLayout panel=column();
        panel.setPadding(dp(14),dp(14),dp(14),dp(12));
        ScrollView scroll=new ScrollView(this);
        scroll.setFillViewport(false);
        scroll.setVerticalScrollBarEnabled(false);
        scroll.addView(panel);
        TextView eyebrow=text("Т В О Я   М У З Ы К А",10);
        eyebrow.setLetterSpacing(.1f);
        eyebrow.setTextColor(0xffaeb1bb);
        panel.addView(eyebrow);

        LinearLayout heading=row();
        heading.setPadding(0,dp(4),0,dp(10));
        TextView headingTitle=text("Объёмная очередь",22);
        headingTitle.setTypeface(android.graphics.Typeface.create("sans-serif",android.graphics.Typeface.BOLD));
        headingTitle.setSingleLine(true);
        headingTitle.setEllipsize(android.text.TextUtils.TruncateAt.END);
        heading.addView(headingTitle,new LinearLayout.LayoutParams(0,dp(42),1));
        TextView close=iconButton("×",()->{});
        close.setContentDescription("Закрыть очередь");
        close.setBackground(touchSurface(0xff303238,15));
        heading.addView(close,new LinearLayout.LayoutParams(dp(43),dp(43)));
        panel.addView(heading);

        int maxWidth=Math.max(190,configuration.screenWidthDp-(landscape?140:80));
        final int cardWidthDp=Math.min(280,maxWidth);
        final int cardHeightDp=Math.min(Math.round(cardWidthDp*1.08f),
            Math.max(180,Math.round(configuration.screenHeightDp*(landscape?.56f:.50f))));
        final FrameLayout deck=new FrameLayout(this);
        deck.setClipChildren(false);
        deck.setClipToPadding(false);
        panel.addView(deck,new LinearLayout.LayoutParams(-1,dp(cardHeightDp+33)));

        final LinearLayout pager=row();
        pager.setGravity(Gravity.CENTER_VERTICAL);
        pager.setPadding(dp(4),dp(4),dp(4),dp(3));
        TextView previous=iconButton("‹",()->{});
        previous.setContentDescription("Предыдущая карточка в очереди");
        TextView counter=text("",13);
        counter.setGravity(Gravity.CENTER);
        counter.setTextColor(0xffc8cbd2);
        TextView next=iconButton("›",()->{});
        next.setContentDescription("Следующая карточка в очереди");
        pager.addView(previous,new LinearLayout.LayoutParams(dp(46),dp(44)));
        pager.addView(counter,new LinearLayout.LayoutParams(0,dp(44),1));
        pager.addView(next,new LinearLayout.LayoutParams(dp(46),dp(44)));
        panel.addView(pager);

        TextView help=text("Нажатие: воспроизвести   ·   Удержание: следующим\nЛистай влево и вправо, чтобы увидеть всю очередь",11);
        help.setGravity(Gravity.CENTER);
        help.setMaxLines(3);
        help.setLineSpacing(dp(2),1f);
        help.setTextColor(0xffadb1bb);
        help.setPadding(dp(3),dp(10),dp(3),dp(3));
        panel.addView(help);

        NightwellDialog dialog=new NightwellDialog.Builder(this).setView(scroll).create();
        close.setOnClickListener(v->dialog.dismiss());

        final Runnable[] render=new Runnable[1];
        final boolean[] transitioning={false};
        final java.util.function.IntConsumer changePage=direction->{
            int nextPosition=Math.max(0,Math.min(total-1,depthQueuePage+direction));
            if(total==0||nextPosition==depthQueuePage||transitioning[0])return;
            transitioning[0]=true;
            depthQueuePage=nextPosition;
            if(!motion){
                render[0].run();
                transitioning[0]=false;
                return;
            }
            deck.animate().cancel();
            deck.animate().alpha(.25f).translationX(dp(-direction*24))
                .setDuration(125).withEndAction(()->{
                    if(!dialog.isShowing()){transitioning[0]=false;return;}
                    deck.setTranslationX(dp(direction*26));
                    render[0].run();
                    deck.animate().alpha(1f).translationX(0f)
                        .setDuration(225)
                        .setInterpolator(new android.view.animation.DecelerateInterpolator())
                        .withEndAction(()->transitioning[0]=false).start();
                }).start();
        };
        previous.setOnClickListener(v->changePage.accept(-1));
        next.setOnClickListener(v->changePage.accept(1));
        render[0]=()->{
            deck.removeAllViews();
            deck.setClipChildren(false);
            counter.setText(total==0?"Очередь пуста":(depthQueuePage+1)+" / "+total);
            previous.setEnabled(total>0&&depthQueuePage>0);
            next.setEnabled(total>0&&depthQueuePage<total-1);
            previous.setAlpha(previous.isEnabled()?1f:.28f);
            next.setAlpha(next.isEnabled()?1f:.28f);
            if(total==0){
                TextView empty=text("Добавь музыку, чтобы появилась очередь",14);
                empty.setTextColor(0xffc5c7d0);
                empty.setGravity(Gravity.CENTER);
                deck.addView(empty,new FrameLayout.LayoutParams(-1,-1));
                return;
            }
            int available=Math.min(3,total-depthQueuePage);
            for(int rank=available-1;rank>=0;rank--){
                final int position=depthQueuePage+rank;
                final JSONObject track=queue.optJSONObject(position);
                if(track==null)continue;
                final FrameLayout card=new FrameLayout(this);
                card.setClickable(rank==0);
                card.setFocusable(rank==0);
                card.setContentDescription(
                    (position<playing?"Ранее. ":position==playing?"Сейчас играет. ":"Далее. ")+
                    track.optString("title")+", "+track.optString("artist")+
                    ". Нажми для воспроизведения, удерживай чтобы поставить следующим");
                GradientDrawable plate=new GradientDrawable();
                plate.setColor(rank==0?0xff17181d:rank==1?0xff2a2b30:0xff34353b);
                plate.setCornerRadius(dp(18));
                plate.setStroke(dp(1),rank==0?0x77ffffff:0x2cffffff);
                card.setBackground(plate);
                card.setClipToOutline(true);
                card.setElevation(dp(8+available-rank*2));

                ImageView artwork=new ImageView(this);
                artwork.setScaleType(ImageView.ScaleType.CENTER_CROP);
                FrameLayout.LayoutParams coverLayout=new FrameLayout.LayoutParams(
                    -1,dp(cardHeightDp-72),Gravity.TOP);
                card.addView(artwork,coverLayout);
                String coverPath=track.optString("cover_url");
                if(coverPath.isEmpty())coverPath="/api/covers/"+track.optString("id");
                if(artworkCache!=null)artworkCache.load(artwork,origin,coverPath);

                TextView section=text(position<playing?"РАНЕЕ":
                    position==playing?"СЕЙЧАС ИГРАЕТ":"ДАЛЕЕ",10);
                section.setTextColor(0xfff4f5f7);
                section.setTypeface(android.graphics.Typeface.create("sans-serif-medium",0));
                section.setPadding(dp(10),dp(6),dp(10),dp(6));
                section.setBackground(touchSurface(0xff282a2f,13));
                FrameLayout.LayoutParams labelParams=new FrameLayout.LayoutParams(
                    -2,-2,Gravity.TOP|Gravity.START);
                labelParams.leftMargin=dp(11);labelParams.topMargin=dp(11);
                card.addView(section,labelParams);

                LinearLayout description=column();
                description.setGravity(Gravity.CENTER_VERTICAL);
                description.setPadding(dp(13),dp(9),dp(13),dp(9));
                description.setBackgroundColor(0xff191a1e);
                TextView title=marqueeText(catalogDisplayTitle(track, "Без названия"),15);
                title.setTypeface(android.graphics.Typeface.create("sans-serif-medium",0));
                
                
                description.addView(title);
                TextView artist=marqueeText(track.optString("artist","Nightwell Music"),12);
                artist.setTextColor(0xffaaadb7);

                artist.setPadding(0,dp(4),0,0);
                description.addView(artist);
                card.addView(description,new FrameLayout.LayoutParams(
                    -1,dp(72),Gravity.BOTTOM));

                FrameLayout.LayoutParams layout=new FrameLayout.LayoutParams(
                    dp(cardWidthDp),dp(cardHeightDp),Gravity.CENTER_HORIZONTAL|Gravity.TOP);
                layout.topMargin=dp(6);
                deck.addView(card,layout);
                float targetScale=1f-rank*.062f;
                float targetY=dp(rank*18);
                float targetX=dp(rank*20);
                float yaw=rank*8.0f;
                card.setCameraDistance(dp(3500));
                card.setPivotX(dp(cardWidthDp)/2f);
                card.setPivotY(dp(cardHeightDp)/2f);
                card.setTranslationX(targetX);
                card.setRotationX(rank*1.9f);
                card.setRotationY(yaw);
                if(motion){
                    card.setAlpha(0f);
                    card.setScaleX(targetScale*.94f);
                    card.setScaleY(targetScale*.94f);
                    card.setTranslationY(targetY+dp(15));
                    card.animate().alpha(1f).scaleX(targetScale).scaleY(targetScale)
                        .translationY(targetY).setStartDelay((available-1-rank)*38L)
                        .setDuration(265)
                        .setInterpolator(new android.view.animation.DecelerateInterpolator())
                        .start();
                }else{
                    card.setAlpha(1f);card.setScaleX(targetScale);
                    card.setScaleY(targetScale);card.setTranslationY(targetY);
                }

                if(rank!=0)continue;
                Runnable playCard=()->{
                    if(position==playing){depthQueueFeedback(card,"Уже играет");return;}
                    if(dialog.isShowing())dialog.dismiss();
                    play(track,queue,false);
                };
                Runnable playNext=()->{
                    if(position<=playing+1){
                        depthQueueFeedback(card,position<playing?
                            "Этот трек уже звучал":position==playing?
                            "Сейчас играет":"Уже следующий в очереди");
                        return;
                    }
                    reorderUpcoming(position,playing+1);
                    depthQueueFeedback(card,"Добавлено следующим");
                    depthQueuePage=Math.min(queue.length()-1,Math.max(0,playing+1));
                    render[0].run();
                };
                card.setOnClickListener(v->playCard.run());
                card.setOnLongClickListener(v->{playNext.run();return true;});
                android.view.GestureDetector gestures=new android.view.GestureDetector(
                    this,new android.view.GestureDetector.SimpleOnGestureListener(){
                        @Override public boolean onDown(MotionEvent event){return true;}
                        @Override public boolean onSingleTapUp(MotionEvent event){
                            card.performClick();return true;
                        }
                        @Override public void onLongPress(MotionEvent event){
                            card.performLongClick();
                        }
                        @Override public boolean onFling(MotionEvent first,MotionEvent last,
                            float velocityX,float velocityY){
                            if(first==null||last==null)return false;
                            float dx=last.getX()-first.getX();
                            if(Math.abs(dx)<dp(48)||
                                Math.abs(dx)<Math.abs(last.getY()-first.getY())*1.2f||
                                Math.abs(velocityX)<dp(140))return false;
                            changePage.accept(dx<0?1:-1);
                            return true;
                        }
                    });
                card.setOnTouchListener((v,event)->gestures.onTouchEvent(event));
            }
        };
        styleSheet(dialog);
        dialog.show();
        render[0].run();
    }

    private boolean isCollectionScreen(){
        return "Медиатека".equals(screen)||"Избранное".equals(screen)||"Плейлисты".equals(screen)||"Офлайн".equals(screen)||!selectedPlaylist.isEmpty();
    }

    private void updateCollectionHeader(boolean collapsed, boolean animated){
        final boolean collection=isCollectionScreen()&&!full;
        final boolean next=collection&&(collapsed||"Медиатека".equals(screen));
        collectionScrolled=next;
        if(headerCollectionTitle==null||headerWordmark==null)return;
        headerWordmark.animate().cancel();headerWordmark.setAlpha(1f);
        headerWordmark.setVisibility(collection?View.INVISIBLE:View.VISIBLE);
        headerCollectionTitle.animate().cancel();headerCollectionTitle.setText(next?screen:"");
        headerCollectionTitle.setVisibility(next?View.VISIBLE:View.GONE);headerCollectionTitle.setAlpha(1f);
        refreshLiveHandoff();
    }

    // Same 12 dp collapse threshold and near-zero return hysteresis as iPhone.
    private void collectionOffsetChanged(int offsetPixels){
        if(!isCollectionScreen()||full||"Медиатека".equals(screen))return;
        if(!collectionScrolled&&offsetPixels>=dp(12))updateCollectionHeader(true,true);
        else if(collectionScrolled&&offsetPixels<=dp(1))updateCollectionHeader(false,true);
    }

    private void retainCollectionPosition(){
        if(!screen.equals(savedCollectionScreen))return;
        if(playlistCollectionScroll!=null&&"Плейлисты".equals(screen)){
            savedPlaylistY=playlistCollectionScroll.getScrollY();
        }else if(list!=null&&("Избранное".equals(screen)||"Офлайн".equals(screen))){
            savedCollectionFirst=list.getFirstVisiblePosition();
            View first=list.getChildAt(0);
            savedCollectionTop=first==null?0:first.getTop()-list.getPaddingTop();
        }
    }

    void build(){
        detachHomeCoach();homeCoachStage=null;
        // Preserve the active collection scroll position on orientation changes.
        if(root!=null&&isCollectionScreen()&&screen.equals(displayedCollectionScreen))
            retainCollectionPosition();
        if(lyricsOpen)clearPlayerLyrics();playerInlineLyric=null;playerArtworkColumn=null;full=false;lyricsOpen=false;seek=null;fullTime=null;fullRemainingTime=null;fullPlay=null;fullLike=null;fullDislike=null;fullAudioOutput=null;
        // Full-window theme scenery and artwork edge lighting.
        android.widget.FrameLayout scene=new android.widget.FrameLayout(this);
        scene.setBackground(new NativeSceneryDrawable(this));
        themeBackdrop=new NightwellThemeView(this,appearanceTheme(),true);scene.addView(themeBackdrop,new FrameLayout.LayoutParams(-1,-1));
        coverBackdrop=new ImageView(this);
        coverBackdrop.setScaleType(ImageView.ScaleType.CENTER_CROP);
        coverBackdrop.setAlpha(.85f);
        if(Build.VERSION.SDK_INT>=31)
            coverBackdrop.setRenderEffect(android.graphics.RenderEffect.createBlurEffect(
                dp(42),dp(42),android.graphics.Shader.TileMode.CLAMP));
        scene.addView(coverBackdrop,new FrameLayout.LayoutParams(-1,-1));
        coverBackdropShade=new View(this);
        coverBackdropShade.setBackgroundColor(0x9906070b);
        scene.addView(coverBackdropShade,new FrameLayout.LayoutParams(-1,-1));
        atmosphere=new HomeSparklesView(this);scene.addView(atmosphere,new android.widget.FrameLayout.LayoutParams(-1,-1));
        if(artworkGlow==null)artworkGlow=new ArtworkEdgeGlow(this);else if(artworkGlow.getParent() instanceof android.view.ViewGroup)((android.view.ViewGroup)artworkGlow.getParent()).removeView(artworkGlow);artworkGlow.running(visible&&!smokeMode);artworkGlow.energy(()->{if(playback==null)return 0;double sum=0;for(int i=0;i<4;i++){double level=playback.bandLevel(i);if(Double.isFinite(level))sum+=Math.max(0,Math.min(1,level));}double sensitivity=getSharedPreferences("appearance",MODE_PRIVATE).getFloat("nw-ambient-audio-sensitivity",4f);return Math.min(1,Math.pow(sum/4,.56)*Math.max(.5,Math.min(4,sensitivity))*.50);});ui.post(this::applyPremium);
        // Sample the actual scenery, not a second independently cropped album image.
        // Fade the already-blurred pixels, so no rectangle or flat tint is drawn.
        scene.addView(artworkGlow,new FrameLayout.LayoutParams(-1,-1));
        FrameLayout dockGlass=new FrameLayout(this);
        navigationGlassArtwork=new DockBackdropView(this,scene,themeBackdrop,artworkGlow);
        dockGlass.addView(navigationGlassArtwork,new FrameLayout.LayoutParams(-1,-1));
        FrameLayout.LayoutParams glassParams=new FrameLayout.LayoutParams(
            -1,dp(isLandscapeLayout()?132:148),Gravity.BOTTOM);
        // Dock glass is drawn after the scrolling content, before sharp controls.
        dockGlass.setVisibility(backgroundOnly?View.GONE:View.VISIBLE);
        boolean landscape=isLandscapeLayout();
        root=column();root.setClipChildren(false);root.setClipToPadding(false);root.setPadding(dp(landscape?10:20),dp(landscape?0:8),dp(landscape?10:20),0);
        collectionScrolled=false;
        displayedCollectionScreen=isCollectionScreen()&&screen.equals(savedCollectionScreen)
            ?screen:"";
        headerWordmark=null;
        headerCollectionTitle=null;
        playlistCollectionScroll=null;
        scene.addView(root,new android.widget.FrameLayout.LayoutParams(-1,-1));setContentView(scene);
        root.setOnApplyWindowInsetsListener((v,insets)->{
            int top,bottom,systemBottom;
            if(Build.VERSION.SDK_INT>=30){android.graphics.Insets bars=insets.getInsets(WindowInsets.Type.systemBars());top=bars.top;systemBottom=bars.bottom;bottom=Math.max(systemBottom,insets.getInsets(WindowInsets.Type.ime()).bottom);}
            else{top=insets.getSystemWindowInsetTop();bottom=insets.getSystemWindowInsetBottom();systemBottom=bottom;}
            v.setPadding(dp(isLandscapeLayout()?10:20),dp(isLandscapeLayout()?0:8)+top,dp(isLandscapeLayout()?10:20),bottom);
            if(dockContentHost!=null)dockContentHost.insets(systemBottom,Math.max(0,bottom-systemBottom));
            return insets;
        });root.requestApplyInsets();
        head=row();
        libraryBackButton=plainIconButton("‹",this::backFromLibrary);
        libraryBackButton.setTextSize(20);libraryBackButton.setTextColor(Color.WHITE);libraryBackButton.setContentDescription("Назад");
        libraryBackButton.setVisibility(isCollectionScreen()&&!"Медиатека".equals(screen)?View.VISIBLE:View.GONE);
        head.addView(libraryBackButton,new LinearLayout.LayoutParams(dp(44),dp(44)));
        librarySettingsButton=plainIconButton("⚙",this::settings);
        librarySettingsButton.setTextSize(21);librarySettingsButton.setTextColor(Color.WHITE);librarySettingsButton.setContentDescription("Настройки");
        librarySettingsButton.setVisibility(isCollectionScreen()?View.VISIBLE:View.GONE);
        head.addView(librarySettingsButton,new LinearLayout.LayoutParams(dp(44),dp(44)));
        TextView brand=text("N",29);
        brand.setTypeface(android.graphics.Typeface.create("sans-serif-rounded",android.graphics.Typeface.BOLD));
        brand.setGravity(Gravity.CENTER);
        brand.setTextColor(Color.WHITE);
        GradientDrawable brandSurface=new GradientDrawable();
        brandSurface.setColor(NightwellMaterial.sheetColors(this)[2]);
        brandSurface.setCornerRadius(dp(12));
        brandSurface.setStroke(dp(1),0x33ffffff);
        brand.setBackground(brandSurface);
        brand.setOnClickListener(v->navigate("Главная"));
        brand.setContentDescription("На главную");
        head.addView(brand,new LinearLayout.LayoutParams(dp(42),dp(42)));
        headerBrandButton=brand;
        brand.setVisibility(isCollectionScreen()?View.GONE:View.VISIBLE);
        LinearLayout wordmark=column();wordmark.setGravity(Gravity.CENTER_VERTICAL);wordmark.setPadding(dp(9),0,0,0);
        TextView brandName=text("Nightwell",25);headerConnectionBrandName=brandName;brandName.setTypeface(android.graphics.Typeface.DEFAULT,android.graphics.Typeface.BOLD);brandName.setTextColor(0xfff3f3f5);brandName.setIncludeFontPadding(false);brandName.setSingleLine(true);brandName.setAutoSizeTextTypeUniformWithConfiguration(18,25,1,android.util.TypedValue.COMPLEX_UNIT_SP);
        wordmark.addView(brandName,new LinearLayout.LayoutParams(-1,dp(landscape?27:31)));
        TextView brandCaption=text("M U S I C",12);brandCaption.setIncludeFontPadding(false);brandCaption.setSingleLine(true);brandCaption.setTextColor(0xff92959f);LinearLayout.LayoutParams captionParams=new LinearLayout.LayoutParams(-1,-2);captionParams.topMargin=dp(1);wordmark.addView(brandCaption,captionParams);
        wordmark.setOnClickListener(v->navigate("Главная"));wordmark.setContentDescription("Nightwell Music, на главный экран");headerWordmark=wordmark;head.addView(wordmark,new LinearLayout.LayoutParams(0,-2,1));wordmark.setVisibility(isCollectionScreen()?View.INVISIBLE:View.VISIBLE);if(landscape){brandName.setTextSize(20);brandCaption.setTextSize(9);}
        compactHandoff=iconButton("⇄",this::continueLiveHere);
        compactHandoff.setContentDescription("Продолжить на этом устройстве");
        compactHandoff.setVisibility(View.GONE);
        head.addView(compactHandoff,new LinearLayout.LayoutParams(dp(42),dp(44)));
        android.widget.ImageView menuButton=new android.widget.ImageView(this);menuButton.setImageResource(R.drawable.nw_profile_outline);menuButton.setScaleType(android.widget.ImageView.ScaleType.CENTER_CROP);menuButton.setPadding(dp(8),dp(8),dp(8),dp(8));menuButton.setBackground(touchSurface(0x40202228,22));menuButton.setOnClickListener(v->{if(user.isEmpty())auth();else profile();});menuButton.setContentDescription("Открыть профиль");profileAvatarButton=menuButton;
        head.setLayoutTransition(new android.animation.LayoutTransition());
        head.addView(menuButton,new LinearLayout.LayoutParams(dp(44),dp(44)));
        libraryExtraButton=plainIconButton("☰",()->menu(true));
        libraryExtraButton.setTextSize(23);libraryExtraButton.setTextColor(Color.WHITE);libraryExtraButton.setContentDescription("Дополнительно");
        head.addView(libraryExtraButton,new LinearLayout.LayoutParams(dp(44),dp(44)));
        menuButton.setVisibility(isCollectionScreen()?View.GONE:View.VISIBLE);
        libraryExtraButton.setVisibility(isCollectionScreen()?View.VISIBLE:View.GONE);
        refreshProfileAvatar();
        headerHost=new FrameLayout(this);
        headerHost.addView(head,new FrameLayout.LayoutParams(-1,-1));
        headerCollectionTitle=text("",landscape?15:20);
        headerCollectionTitle.setTypeface(android.graphics.Typeface.create("sans-serif-medium",android.graphics.Typeface.NORMAL));
        headerCollectionTitle.setTextColor(Color.WHITE);
        headerCollectionTitle.setGravity(Gravity.CENTER);
        scrollLabel(headerCollectionTitle);
        headerCollectionTitle.setVisibility(View.GONE);
        headerCollectionTitle.setClickable(false);
        headerCollectionTitle.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        FrameLayout.LayoutParams centeredParams=new FrameLayout.LayoutParams(-1,-1,Gravity.CENTER);
        centeredParams.leftMargin=dp(landscape?100:108);
        centeredParams.rightMargin=dp(landscape?100:108);
        headerHost.addView(headerCollectionTitle,centeredParams);
        LinearLayout.LayoutParams headerParams=new LinearLayout.LayoutParams(-1,dp(landscape?52:58));
        headerParams.bottomMargin=dp(landscape?3:6);
        root.addView(headerHost,headerParams);
        if(backgroundOnly)headerHost.setVisibility(View.GONE);
        nightwellBadge = text("", 11);
        nightwellBadge.setContentDescription("Состояние подключения Nightwell");
        setNightwellStatus(nightwellStatus);
        // Connectivity indicator lives beside the Menu title, not in a
        // dedicated line above the contents.
        liveHandoff=sheetAction("Музыка на другом устройстве · Продолжить здесь",this::continueLiveHere);
        liveHandoff.setVisibility(View.GONE);root.addView(liveHandoff);
        refreshLiveHandoff();
        LinearLayout contentRow=row();
        dockContentHost=new DockContentHost(this,contentRow,dockGlass,glassParams.height,dp(landscape?100:116));
        root.addView(dockContentHost,new LinearLayout.LayoutParams(-1,0,1));
        navigationGlassArtwork.content(contentRow);
        // In landscape, navigation stays in the profile menu. Keep the
        // full viewport for the actual library and playback controls.
        landscapeRail=null;
        body=column();
        contentRow.addView(body,new LinearLayout.LayoutParams(0,-1,1));
        status=text("",landscape?10:12);
        status.setMaxLines(landscape?1:3);
        status.setVisibility(View.GONE);
        final TextView statusView=status;
        statusView.addTextChangedListener(new android.text.TextWatcher(){
            public void beforeTextChanged(CharSequence value,int start,int count,int after){}
            public void onTextChanged(CharSequence value,int start,int before,int count){}
            public void afterTextChanged(android.text.Editable value){statusView.setVisibility(value.length()==0?View.GONE:View.VISIBLE);}
        });
        root.addView(status);
        dock=row();dock.setPadding(dp(14),0,dp(14),0);dock.setGravity(Gravity.CENTER_VERTICAL);
        // A separate thin glass capsule over the shared faded backdrop.
        dock.setBackground(null);
        LinearLayout miniPage=row();miniPage.setGravity(Gravity.CENTER_VERTICAL);miniPage.setClickable(true);miniPage.setOnClickListener(v->openPlayer());
        miniCover=new android.widget.ImageView(this);miniCover.setScaleType(android.widget.ImageView.ScaleType.CENTER_CROP);GradientDrawable coverShape=new GradientDrawable(GradientDrawable.Orientation.TL_BR,new int[]{0xff53565c,0xff24262c});coverShape.setCornerRadius(dp(14));miniCover.setBackground(coverShape);miniCover.setClipToOutline(true);miniCover.setOnClickListener(v->openPlayer());LinearLayout.LayoutParams coverParams=new LinearLayout.LayoutParams(dp(landscape?34:42),dp(landscape?34:42));coverParams.rightMargin=dp(7);miniPage.addView(miniCover,coverParams);
        LinearLayout labels=column();miniTitle=text("Выбери трек",14);miniTitle.setMaxLines(1);miniTitle.setTextSize(landscape?12:14);miniTitle.setLetterSpacing(-.015f);miniTitle.setTypeface(android.graphics.Typeface.DEFAULT,android.graphics.Typeface.BOLD);miniArtist=text("Nightwell Music",12);miniArtist.setMaxLines(1);miniArtist.setTextSize(landscape?10:12);miniArtist.setLetterSpacing(.005f);miniArtist.setTextColor(0xa6ffffff);scrollLabel(miniTitle);scrollLabel(miniArtist);if(TerminalAppearance.enabled(this))miniTitle.setTextColor(NightwellMaterial.accent(this));LinearLayout miniTitleRow=row();miniTitleRow.setGravity(Gravity.CENTER_VERTICAL);miniTitleRow.addView(miniTitle,new LinearLayout.LayoutParams(0,-2,1));miniExplicit=playerExplicitBadge();miniExplicit.setVisibility(View.GONE);miniTitleRow.addView(miniExplicit);labels.addView(miniTitleRow);labels.addView(miniArtist);labels.setOnClickListener(v->openPlayer());miniPage.addView(labels,new LinearLayout.LayoutParams(0,-2,1));
        miniSwipe=newTrackCarousel(false,miniPage,landscape,14);dock.addView(miniSwipe,new LinearLayout.LayoutParams(0,-1,1));miniPrev=action("|‹",()->previous());miniPlay=action("▶",()->toggle());miniNext=action("›|",()->{nextTrack();});miniLike=action("♡",()->toggleFavorite(current()));miniLike.setTextColor(Color.WHITE);miniLike.setTextSize(19);miniPlay.setTextSize(23);miniNext.setTextSize(24);miniPlay.setPadding(0,0,0,0);miniNext.setPadding(0,0,0,0);miniPlay.setTextColor(0xffeeeeee);miniPlay.setBackground(null);miniPrev.setPadding(0,0,0,0);miniLike.setPadding(0,0,0,0);miniLike.setBackground(null);miniLike.setVisibility(current()==null?View.GONE:View.VISIBLE);miniLike.setClickable(true);miniLike.setContentDescription("В избранное");dock.addView(miniLike,new LinearLayout.LayoutParams(dp(44),dp(44)));miniProgressRing=new CircularProgressRing(this);miniProgressRing.addView(miniPlay,new android.widget.FrameLayout.LayoutParams(-1,-1));dock.addView(miniProgressRing,new LinearLayout.LayoutParams(dp(landscape?40:48),dp(landscape?40:48)));
        FrameLayout dockContainer=new FrameLayout(this);
        dockContainer.setBackground(new MiniPlayerSurface(this));
        dockContainer.setClickable(true);dockContainer.setFocusable(false);
        dockContainer.setClipToOutline(true);
        dockContainer.addView(dock,new FrameLayout.LayoutParams(-1,dp(landscape?54:68)));
        LinearLayout.LayoutParams dockParams=new LinearLayout.LayoutParams(-1,-2);
        dockParams.topMargin=dp(landscape?3:4);
        root.addView(dockContainer,dockParams);
        if(backgroundOnly)dockContainer.setVisibility(View.GONE);
        homeTabButton=null;searchTabButton=null;libraryTabButton=null;premiumTabButton=null;
        if(!backgroundOnly){
            LinearLayout navigation=row();
            navigation.setGravity(Gravity.CENTER);
            navigation.setPadding(dp(8),0,dp(8),0);
            navigation.setBackgroundColor(Color.TRANSPARENT);
            homeTabButton=addBottomNavigationTab(navigation,"home","Главная",()->navigate("Главная"));
            searchTabButton=addBottomNavigationTab(navigation,"search","Поиск",()->navigate("Поиск"));
            libraryTabButton=addBottomNavigationTab(navigation,"library","Медиатека",()->navigate(isCollectionScreen()?"Медиатека":libraryDestination));
            premiumTabButton=addBottomNavigationTab(navigation,"star","Premium",this::premium);
            premiumTabButton.setVisibility(shouldShowPremiumTab()?View.VISIBLE:View.GONE);
            LinearLayout.LayoutParams navigationParams=new LinearLayout.LayoutParams(-1,dp(44));
            navigationParams.topMargin=dp(landscape?2:4);
            root.addView(navigation,navigationParams);
        }
        fullSwipe=null;
        showScreen();updatePlayback();JSONObject initialTrack=current();setLabel(miniTitle,initialTrack==null?"Выбери трек":initialTrack.optString("title"));setLabel(miniArtist,initialTrack==null?"Nightwell Music":initialTrack.optString("artist"));if(miniExplicit!=null)miniExplicit.setVisibility(initialTrack!=null&&initialTrack.optBoolean("explicit")?View.VISIBLE:View.GONE);refreshFavoriteButtons();loadMiniCover(initialTrack);updateCoverBackdrop();TerminalAppearance.typography(root);
    }
    private TextView addBottomNavigationTab(LinearLayout container,String icon,String label,Runnable click){
        TextView tab=new NightwellTabGlyph(this,icon);
        tab.setGravity(Gravity.CENTER);
        boolean selected=label.equals(screen)||label.equals("Медиатека")&&isCollectionScreen();
        styleNavigationTab(tab,selected);
        tab.setBackground(null);
        tab.setOnClickListener(v->click.run());
        tab.setContentDescription(label);
        container.addView(tab,new LinearLayout.LayoutParams(0,-1,1));
        return tab;
    }
    private void styleNavigationTab(TextView tab,boolean selected){
        if(tab==null)return;
        tab.setSelected(selected);
        tab.setTextColor(selected?NightwellMaterial.accent(this):0x75ffffff);
        tab.invalidate();
    }
    private void refreshNavigationTabSelection(){
        // Tab selection must follow screen changes without rebuilding the
        // entire activity or disturbing the currently playing track.
        styleNavigationTab(homeTabButton,"Главная".equals(screen));
        styleNavigationTab(searchTabButton,"Поиск".equals(screen));
        styleNavigationTab(libraryTabButton,isCollectionScreen()||"Медиатека".equals(screen));
        styleNavigationTab(premiumTabButton,false);
    }
    // Audio routing is controlled by Android. Report the current media route without
    // changing the communication device (which would affect calls instead of music).
    String audioOutputName(){
        try{
            android.media.MediaRouter router=(android.media.MediaRouter)getSystemService(MEDIA_ROUTER_SERVICE);
            if(router!=null){
                android.media.MediaRouter.RouteInfo route=router.getSelectedRoute(android.media.MediaRouter.ROUTE_TYPE_LIVE_AUDIO);
                if(route!=null&&route.getName(this)!=null)return route.getName(this).toString();
            }
        }catch(Exception ignored){}
        return "Аудиовыход Android";
    }
    void chooseAudioOutput(){
        // Use the platform output picker when available. Never allow an unsupported
        // routing API or missing Settings activity to crash the music player.
        try{
            if(android.os.Build.VERSION.SDK_INT>=34){
                android.media.MediaRouter2 router=android.media.MediaRouter2.getInstance(this);
                java.lang.reflect.Method method=android.media.MediaRouter2.class.getMethod("showSystemOutputSwitcher");
                if(Boolean.TRUE.equals(method.invoke(router)))return;
            }
        }catch(Throwable ignored){
            android.util.Log.w("NightwellAudioRoute","System output picker unavailable",ignored);
        }
        try{
            new NightwellDialog.Builder(this)
                .setTitle("Устройство вывода")
                .setMessage("Сейчас: "+audioOutputName()+"\\nВыберите настройки подключения устройства.")
                .setItems(new String[]{"Bluetooth","Настройки звука"},(dialog,which)->{
                    try{
                        Intent intent=new Intent(which==0
                            ?android.provider.Settings.ACTION_BLUETOOTH_SETTINGS
                            :android.provider.Settings.ACTION_SOUND_SETTINGS);
                        if(intent.resolveActivity(getPackageManager())!=null)startActivity(intent);
                        else startActivity(new Intent(android.provider.Settings.ACTION_SETTINGS));
                    }catch(Throwable error){
                        android.util.Log.w("NightwellAudioRoute","Cannot open audio settings",error);
                        android.widget.Toast.makeText(this,"Не удалось открыть настройки устройства",android.widget.Toast.LENGTH_SHORT).show();
                    }
                })
                .setNegativeButton("Отмена",null)
                .show();
        }catch(Throwable error){
            android.util.Log.e("NightwellAudioRoute","Cannot show audio route dialog",error);
            android.widget.Toast.makeText(this,"Выбор устройства сейчас недоступен",android.widget.Toast.LENGTH_SHORT).show();
        }
    }
    // Compact two-level navigation, matching iOS. Only the header owns the
    // connection indicator, Additional action and profile avatar.
    void menu(){menu(false);}
    void menu(boolean startAdditional){
        if(navigationPopup!=null)navigationPopup.dismiss();
        final android.widget.ImageView opener=startAdditional?null:profileAvatarButton;
        LinearLayout shell=column();
        shell.setPadding(0,dp(12),0,dp(12));
        shell.setBackground(glass(32));
        LinearLayout top=row();top.setPadding(dp(20),dp(12),dp(20),dp(12));
        nightwellMenuStatus=text("●",14);
        nightwellMenuStatus.setGravity(Gravity.CENTER);
        top.addView(nightwellMenuStatus,new LinearLayout.LayoutParams(dp(21),dp(36)));
        nightwellMenuSpinner=new ProgressBar(this);
        nightwellMenuSpinner.setIndeterminate(true);
        nightwellMenuSpinner.setIndeterminateTintList(
            android.content.res.ColorStateList.valueOf(0xff67a8ff));
        top.addView(nightwellMenuSpinner,new LinearLayout.LayoutParams(dp(17),dp(24)));
        nightwellMenuMessage=text("",14);
        nightwellMenuMessage.setTextColor(0xffd6d7dd);
        nightwellMenuMessage.setGravity(Gravity.CENTER_VERTICAL);
        nightwellMenuMessage.setMaxLines(2);
        top.addView(nightwellMenuMessage,new LinearLayout.LayoutParams(0,dp(42),1));
        shell.addView(top);
        View headerDivider=new View(this);
        headerDivider.setBackgroundColor(0x26ffffff);
        LinearLayout.LayoutParams dividerParams=new LinearLayout.LayoutParams(-1,dp(1));
        dividerParams.leftMargin=dp(20);
        dividerParams.rightMargin=dp(20);
        dividerParams.bottomMargin=dp(8);
        shell.addView(headerDivider,dividerParams);
        ScrollView scroll=new ScrollView(this);
        scroll.setFillViewport(false);
        scroll.setVerticalScrollBarEnabled(false);
        LinearLayout entries=column();
        entries.setPadding(dp(20),0,dp(20),dp(16));
        scroll.addView(entries);
        shell.addView(scroll,new LinearLayout.LayoutParams(-1,0,1));
        final int width=Math.min(dp(isLandscapeLayout()?760:600),
            getResources().getDisplayMetrics().widthPixels-dp(isLandscapeLayout()?28:16));
        final int maxHeight=(int)(getResources().getDisplayMetrics().heightPixels*
            (isLandscapeLayout()?.94f:.90f));
        final int initialHeight=Math.min(dp(462),maxHeight);
        Dialog popup=new Dialog(this);
        popup.setContentView(shell);
        navigationPopup=popup;
        Window popupWindow=popup.getWindow();
        if(popupWindow!=null){
            popupWindow.setBackgroundDrawableResource(android.R.color.transparent);
            popupWindow.addFlags(WindowManager.LayoutParams.FLAG_DIM_BEHIND);
            WindowManager.LayoutParams attrs=popupWindow.getAttributes();
            attrs.gravity=Gravity.BOTTOM|Gravity.CENTER_HORIZONTAL;
            attrs.dimAmount=.18f;
            popupWindow.setAttributes(attrs);
            popupWindow.setNavigationBarColor(0xff101114);
        }
        popup.setOnDismissListener(ignored->{
            if(navigationPopup==popup)navigationPopup=null;
            nightwellMenuStatus=null;
            nightwellMenuSpinner=null;
            nightwellMenuMessage=null;
            if(opener!=null&&opener.isAttachedToWindow()){
                opener.setVisibility(View.VISIBLE);
                opener.animate().alpha(1f).setDuration(180).start();
            }
        });
        Runnable render=()->{
            entries.removeAllViews();
            String[] tabs=startAdditional
                ? (user.isEmpty()?new String[]{"Слушать вместе","Обращения"}:
                    new String[]{"Слушать вместе","Music Identity","Перенос плейлистов","Обращения"})
                : (user.isEmpty()?new String[]{"Войти","Главная"}:
                    new String[]{"Главная","Избранное","Плейлисты","Офлайн","Профиль"});
            for(String tab:tabs){
                final String glyph;
                switch(tab){
                    case "Главная":glyph="⌂";break;
                    case "Избранное":glyph="♡";break;
                    case "Плейлисты":glyph="▤";break;
                    case "Офлайн":glyph="↓";break;
                    case "Настройки":glyph="⚙";break;
                    case "Nightwell Premium":glyph="✧";break;
                    case "Слушать вместе":glyph="◉";break;
                    case "Music Identity":glyph="▥";break;
                    case "Перенос плейлистов":glyph="⇩";break;
                    default:glyph="↗";
                }
                boolean active=tab.equals(screen);
                LinearLayout item=row();
                item.setPadding(dp(16),0,dp(16),0);
                item.setBackground(touchSurface(active?0xff3b3d43:0xff25272c,19));
                TextView symbol=text(glyph,18);
                symbol.setGravity(Gravity.CENTER);
                symbol.setTextColor(active?0xffffffff:0xffaeb3bd);
                item.addView(symbol,new LinearLayout.LayoutParams(dp(25),dp(49)));
                TextView name=text(tab,16);
                name.setTypeface(android.graphics.Typeface.create(active?"sans-serif-medium":"sans-serif",0));
                name.setSingleLine(true);
                name.setEllipsize(android.text.TextUtils.TruncateAt.END);
                LinearLayout.LayoutParams textParams=new LinearLayout.LayoutParams(0,-2,1);
                textParams.leftMargin=dp(15);
                item.addView(name,textParams);
                TextView chevron=text("›",18);
                chevron.setTextColor(0xff777b85);
                item.addView(chevron);
                item.setOnClickListener(v->{popup.dismiss();selectMenu(tab);});
                LinearLayout.LayoutParams p=new LinearLayout.LayoutParams(-1,dp(49));
                p.bottomMargin=dp(8);
                entries.addView(item,p);
            }
            entries.requestLayout();
        };
        render.run();
        setNightwellStatus(nightwellStatus);
        popup.show();
        if(popupWindow!=null){
            popupWindow.setLayout(width,initialHeight);
            WindowManager.LayoutParams attrs=popupWindow.getAttributes();
            attrs.gravity=Gravity.BOTTOM|Gravity.CENTER_HORIZONTAL;
            attrs.y=dp(8);
            popupWindow.setAttributes(attrs);
        }
        if(android.animation.ValueAnimator.areAnimatorsEnabled()){
            shell.setAlpha(0f);shell.setTranslationY(dp(32));shell.setScaleX(.96f);shell.setScaleY(.96f);
            shell.animate().alpha(1f).translationY(0).scaleX(1f).scaleY(1f).setDuration(300)
                .setInterpolator(new android.view.animation.DecelerateInterpolator()).start();
        }
        if(opener!=null){
            opener.animate().alpha(0f).setDuration(150).withEndAction(()->{
                if(navigationPopup==popup)opener.setVisibility(View.GONE);
            }).start();
        }
    }

    private String togetherCode="";
    private int togetherGeneration=0;

    private String togetherRoomCode(String input){
        String value=input==null?"":input.trim();
        try{
            Uri uri=Uri.parse(value);
            if("https".equalsIgnoreCase(uri.getScheme())){
                if(!Uri.parse(origin).getHost().equalsIgnoreCase(uri.getHost()))return "";
                value=uri.getQueryParameter("together");
            }else if("nightwell".equalsIgnoreCase(uri.getScheme())
                     &&"together".equalsIgnoreCase(uri.getHost()))
                value=uri.getLastPathSegment();
        }catch(Exception ignored){}
        return value!=null&&value.matches("[A-Za-z0-9_-]{24}")?value:"";
    }

    void together(){
        if(user.isEmpty()){auth();return;}
        final String owner=user;
        LinearLayout panel=column();panel.setPadding(dp(18),dp(14),dp(18),dp(18));
        TextView summary=text("Пригласи друга по ссылке и слушайте одну очередь.",13);
        summary.setTextColor(0xffb7bac3);panel.addView(summary);
        EditText invite=new EditText(this);
        invite.setHint("Код комнаты или ссылка");
        invite.setSingleLine(true);styleField(invite);
        LinearLayout.LayoutParams inputParams=new LinearLayout.LayoutParams(-1,-2);
        inputParams.topMargin=dp(15);panel.addView(invite,inputParams);
        TextView state=text(togetherCode.isEmpty()?"Нет активной комнаты":"Комната "+togetherCode,14);
        state.setTextColor(0xffe2e4ea);
        state.setPadding(0,dp(15),0,dp(10));panel.addView(state);
        TextView create=sheetAction("Создать комнату",()->{});
        TextView join=sheetAction("Присоединиться",()->{});
        TextView share=sheetAction("Поделиться приглашением",()->{});
        TextView previous=sheetAction("Предыдущий",()->{});
        TextView toggle=sheetAction("Воспроизведение / пауза",()->{});
        TextView next=sheetAction("Следующий",()->{});
        TextView leave=sheetAction("Покинуть комнату",()->{});
        for(TextView item:new TextView[]{create,join,share,previous,toggle,next,leave}){
            LinearLayout.LayoutParams p=new LinearLayout.LayoutParams(-1,-2);
            p.bottomMargin=dp(8);panel.addView(item,p);
        }
        NightwellDialog dialog=new NightwellDialog.Builder(this).setTitle("Слушать вместе")
            .setView(panel).setPositiveButton("Готово",null).create();
        final Runnable[] refreshUI={null};
        refreshUI[0]=()->{
            boolean joined=!togetherCode.isEmpty();
            state.setText(joined?"Комната "+togetherCode:"Нет активной комнаты");
            invite.setVisibility(joined?View.GONE:View.VISIBLE);
            create.setVisibility(joined?View.GONE:View.VISIBLE);
            join.setVisibility(joined?View.GONE:View.VISIBLE);
            share.setVisibility(joined?View.VISIBLE:View.GONE);
            previous.setVisibility(joined?View.VISIBLE:View.GONE);
            toggle.setVisibility(joined?View.VISIBLE:View.GONE);
            next.setVisibility(joined?View.VISIBLE:View.GONE);
            leave.setVisibility(joined?View.VISIBLE:View.GONE);
        };
        create.setOnClickListener(v->{
            create.setEnabled(false);
            state.setText("Создаём комнату…");
            task(()->api.request("api/together/rooms","POST",new JSONObject()),response->{
                create.setEnabled(true);
                togetherCode=response.optJSONObject("room")==null?"":response.optJSONObject("room").optString("code");
                refreshUI[0].run();
            });
        });
        join.setOnClickListener(v->{
            String target=togetherRoomCode(invite.getText().toString());
            if(target.isEmpty()){state.setText("Введи код из 24 символов или ссылку.");return;}
            join.setEnabled(false);state.setText("Подключаемся…");
            task(()->api.request("api/together/rooms/"+target+"/join","POST",new JSONObject()),
                response->{join.setEnabled(true);togetherCode=target;refreshUI[0].run();});
        });
        share.setOnClickListener(v->{
            if(togetherCode.isEmpty())return;
            String url=origin+"?together="+togetherCode;
            Intent send=new Intent(Intent.ACTION_SEND).setType("text/plain")
                .putExtra(Intent.EXTRA_TEXT,url);
            startActivity(Intent.createChooser(send,"Пригласить слушать вместе"));
        });
        java.util.function.Consumer<String> command=action->{
            if(togetherCode.isEmpty())return;
            final String codeSnapshot=togetherCode;
            task(()->api.request("api/together/rooms/"+codeSnapshot+"/command","POST",
                new JSONObject().put("action",action)),ignored->{});
        };
        previous.setOnClickListener(v->command.accept("previous"));
        toggle.setOnClickListener(v->command.accept("play"));
        next.setOnClickListener(v->command.accept("next"));
        leave.setOnClickListener(v->{
            String codeSnapshot=togetherCode;togetherCode="";
            togetherGeneration++;
            refreshUI[0].run();
            task(()->api.request("api/together/rooms/"+codeSnapshot+"/leave","POST",new JSONObject()),
                ignored->{});
        });
        int generation=++togetherGeneration;
        Runnable[] poll={null};
        poll[0]=()->{
            if(!dialog.isShowing()||!owner.equals(user)||generation!=togetherGeneration)return;
            final String codeSnapshot=togetherCode;
            if(!codeSnapshot.isEmpty()){
                io.execute(()->{
                    try{
                        JSONObject result=api.request("api/together/rooms/"+codeSnapshot);
                        JSONObject room=result.optJSONObject("room");
                        ui.post(()->{
                            if(!dialog.isShowing()||generation!=togetherGeneration||
                               !codeSnapshot.equals(togetherCode)||room==null)return;
                            JSONArray members=room.optJSONArray("members");
                            state.setText("Комната "+codeSnapshot+"\nУчастников: "+
                                (members==null?0:members.length()));
                            JSONObject track=room.optJSONObject("track");
                            if(track!=null&&playback!=null){
                                String desired=track.optString("id");
                                if(!desired.isEmpty()&&!desired.equals(currentID)){
                                    JSONArray tracks=room.optJSONArray("queue");
                                    if(tracks==null||tracks.length()==0)tracks=new JSONArray().put(track);
                                    play(track,tracks,false);
                                }else if(!desired.isEmpty()){
                                    double seconds=room.optDouble("position_ms",0)/1000.0;
                                    if(room.optBoolean("playing")&&
                                       Math.abs(playback.player.getCurrentPosition()/1000.0-seconds)>2.0)
                                        playback.seek(seconds);
                                    if(room.optBoolean("playing")&&!playback.player.getPlayWhenReady())
                                        playback.play();
                                    if(!room.optBoolean("playing")&&playback.player.getPlayWhenReady())
                                        playback.pause();
                                }
                            }
                        });
                    }catch(Exception ignored){}
                });
            }
            ui.postDelayed(poll[0],1600);
        };
        dialog.setOnDismissListener(v->{togetherGeneration++;ui.removeCallbacks(poll[0]);});
        styleSheet(dialog);dialog.show();
        refreshUI[0].run();
        ui.postDelayed(poll[0],800);
    }

    void profile(){
        if(user.isEmpty()){auth();return;}
        LinearLayout panel=column();
        panel.setPadding(dp(20),dp(13),dp(20),dp(14));
        LinearLayout header=row();
        header.setPadding(dp(1),dp(4),dp(1),dp(12));
        android.widget.ImageView avatar=new android.widget.ImageView(this);
        if(cachedProfileAvatar!=null){
            avatar.setImageBitmap(cachedProfileAvatar);
            avatar.setScaleType(android.widget.ImageView.ScaleType.CENTER_CROP);
        }else{
            avatar.setImageResource(R.drawable.nw_profile_outline);
            avatar.setPadding(dp(13),dp(13),dp(13),dp(13));
        }
        avatar.setBackground(fieldSurface(0xff292b30,34));
        avatar.setClipToOutline(true);
        avatar.setElevation(dp(2));
        header.addView(avatar,new LinearLayout.LayoutParams(dp(68),dp(68)));
        LinearLayout identity=column();
        identity.setGravity(Gravity.CENTER_VERTICAL);
        identity.setPadding(dp(16),0,0,0);
        String nickname=cachedProfileNickname.isEmpty()?"Твой профиль":cachedProfileNickname;
        TextView title=text(nickname,21);
        title.setTypeface(android.graphics.Typeface.create("sans-serif-medium",0));
        title.setMaxLines(1);
        title.setEllipsize(android.text.TextUtils.TruncateAt.END);
        identity.addView(title);
        TextView caption=text("Аккаунт Nightwell Music",13);
        caption.setTextColor(0xffa2a6b0);
        caption.setPadding(0,dp(6),0,0);
        identity.addView(caption);
        header.addView(identity,new LinearLayout.LayoutParams(0,dp(68),1));
        panel.addView(header);
        View rule=new View(this);rule.setBackgroundColor(0x26ffffff);
        LinearLayout.LayoutParams line=new LinearLayout.LayoutParams(-1,dp(1));
        line.bottomMargin=dp(14);
        panel.addView(rule,line);
        TextView editAvatar=sheetAction("▧    Изменить аватар    ›",this::selectProfileAvatar);
        TextView editNick=sheetAction("✎    Изменить ник    ›",this::editProfileNickname);
        LinearLayout.LayoutParams a1=new LinearLayout.LayoutParams(-1,dp(53));
        a1.bottomMargin=dp(9);panel.addView(editAvatar,a1);
        panel.addView(editNick,new LinearLayout.LayoutParams(-1,dp(53)));
        TextView devicesButton=sheetAction("▣    Мои устройства    ›",this::accountDevices);
        LinearLayout.LayoutParams deviceParams=new LinearLayout.LayoutParams(-1,dp(53));
        deviceParams.topMargin=dp(9);panel.addView(devicesButton,deviceParams);
        if(premiumAllowed()){
            TextView activePremium=sheetAction("✧    Nightwell Premium · Подписка активна    ›",this::premium);
            LinearLayout.LayoutParams premiumParams=new LinearLayout.LayoutParams(-1,dp(53));
            premiumParams.topMargin=dp(9);
            panel.addView(activePremium,premiumParams);
        }
        View space=new View(this);
        panel.addView(space,new LinearLayout.LayoutParams(-1,dp(16)));
        TextView logout=sheetAction("↪    Выйти из аккаунта",()->{});
        logout.setTextColor(0xffffaaa9);
        logout.setBackground(touchSurface(0xff30262a,17));
        panel.addView(logout,new LinearLayout.LayoutParams(-1,dp(54)));
        NightwellDialog sheet=new NightwellDialog.Builder(this).setTitle("Профиль")
            .setView(panel).setPositiveButton("Готово",null).create();
        logout.setOnClickListener(v->new NightwellDialog.Builder(this)
            .setTitle("Выйти из аккаунта?")
            .setNegativeButton("Отмена",null)
            .setPositiveButton("Выйти",(dialog,which)->{
                sheet.dismiss();
                selectMenu("Выйти");
            }).show());
        styleNavigationSheet(sheet);sheet.show();
    }

    /** Manage registered sessions without revealing another user's device IDs. */
    void accountDevices(){
        if(user.isEmpty()){auth();return;}
        LinearLayout panel=column();
        panel.setPadding(dp(17),dp(14),dp(17),dp(14));
        TextView message=text("Загружаем список устройств…",14);
        panel.addView(message);
        LinearLayout entries=column();
        panel.addView(entries);
        ScrollView scroll=new ScrollView(this);
        scroll.addView(panel);
        NightwellDialog dialog=new NightwellDialog.Builder(this)
            .setTitle("Мои устройства")
            .setView(scroll)
            .setPositiveButton("Готово",null).create();
        styleNavigationSheet(dialog);
        dialog.show();
        String owner=user;
        io.execute(()->{
            try{
                JSONObject data=api.request("api/devices");
                JSONArray devices=data.optJSONArray("devices");
                int limit=data.optInt("limit",2);
                ui.post(()->{
                    if(isDestroyed()||!dialog.isShowing()||!owner.equals(user))return;
                    message.setText("Подключено: "+(devices==null?0:devices.length())+" из "+limit);
                    entries.removeAllViews();
                    if(devices==null)return;
                    for(int i=0;i<devices.length();i++){
                        JSONObject device=devices.optJSONObject(i);
                        if(device==null)continue;
                        String id=device.optString("id");
                        String deviceName=device.optString("name","Устройство");
                        String platform=device.optString("platform","");
                        boolean current=device.optBoolean("current");
                        String label=(platform.equals("ios")?"iPhone":platform.equals("android")?"Android":"Windows")
                            +" · "+deviceName+(current?" · Это устройство":"")
                            +(device.optBoolean("blocked")?" · Недоступно":"");
                        TextView remove=sheetAction(label+"    ×",()->{
                            new NightwellDialog.Builder(this)
                                .setTitle("Удалить устройство?")
                                .setMessage("После отвязки потребуется зарегистрировать его заново.")
                                .setNegativeButton("Отмена",null)
                                .setPositiveButton("Удалить",(ask,which)->io.execute(()->{
                                    try{
                                        if(!owner.equals(user))return;
                                        api.request("api/devices/"+Uri.encode(id),"DELETE",null);
                                        ui.post(()->{
                                            if(isDestroyed()||!owner.equals(user))return;
                                            if(dialog.isShowing())dialog.dismiss();
                                            if(!current){
                                                // Only a successful server registration can unlock the library.
                                                deviceAccessChecking=deviceLimitReached;
                                                if(deviceLimitReached&&!full&&restrictedLibraryScreen())showScreen();
                                                load();
                                            }else accountDevices();
                                        });
                                    }catch(Exception error){
                                        ui.post(()->message.setText("Не удалось удалить: "+friendly(error)));
                                    }
                                })).show();
                        });
                        LinearLayout.LayoutParams params=new LinearLayout.LayoutParams(-1,dp(58));
                        params.topMargin=dp(8);
                        entries.addView(remove,params);
                    }
                });
            }catch(Exception e){
                ui.post(()->{if(!isDestroyed()&&dialog.isShowing())
                    message.setText("Не удалось загрузить устройства. Обнови сервер: "+friendly(e));});
            }
        });
    }

    void selectMenu(String tab){
        if(tab.equals("Перенести музыку")||tab.equals("Перенос плейлистов")){nativeTransfer();return;}
        if(tab.equals("Слушать вместе")){together();return;}
         if(tab.equals("Music Identity")){musicIdentity();return;}
        if(tab.equals("Nightwell Premium")){premium();return;}
        if(tab.equals("Настройки"))settings();
        else if(tab.equals("Настройка подборки"))waveSettings();
        else if(tab.equals("Обращения"))supportTickets(false);
        else if(tab.equals("Профиль"))profile();
        else if(tab.equals("Только фон")||tab.equals("Показать интерфейс"))toggleBackgroundOnly();
        else if(tab.equals("Войти"))auth();
        else if(tab.equals("Выйти")){cancelMix();accountRequest.cancel();task(()->{api.request("api/logout","POST",null);new SessionStore(this).clear();clearLibrarySnapshot();return new JSONObject();},v->{libraryGeneration++;clearDeviceLimit();user="";if(artworkCache!=null)artworkCache.resetArtists();searchCache.clear();playlists=new JSONArray();selectedPlaylist="";sessionReady=true;api.updateCSRF("");getSharedPreferences("native-api",MODE_PRIVATE).edit().putString("account","").apply();catalog=new JSONArray();shown=new JSONArray();likes.clear();if(playback!=null)playback.stop();navigate("Главная");});}
        else navigate(tab);
    }

    View supportCard(String subject,String state,Runnable click){
        LinearLayout card=column();card.setPadding(dp(16),dp(13),dp(16),dp(13));
        TextView name=text(subject,16);name.setTypeface(android.graphics.Typeface.DEFAULT,android.graphics.Typeface.BOLD);
        TextView stateView=text(state.equals("new")?"Новое":state.equals("in_progress")?"В работе":state.equals("waiting_user")?"Ожидает ответа":state.equals("resolved")?"Решено":"Закрыто",12);
        stateView.setTextColor(0xffe7e7e7);
        card.addView(name);card.addView(stateView);
        card.setBackground(touchSurface(0xaa252a33,26));
        LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(-1,-2);lp.setMargins(0,dp(8),0,dp(8));card.setLayoutParams(lp);card.setOnClickListener(v->click.run());
        return card;
    }
    void supportTickets(boolean adminMode){
        if(user.isEmpty()){auth();return;}
        task(()->api.request(adminMode?"api/support/admin/tickets":"api/support/tickets"),data->{
            JSONArray tickets=data.optJSONArray("tickets");
            LinearLayout panel=column();panel.setPadding(dp(18),dp(12),dp(18),dp(12));
            ScrollView scroll=new ScrollView(this);scroll.addView(panel);
            NightwellDialog dialog=new NightwellDialog.Builder(this).setTitle(adminMode?"Управление обращениями":"Обращения").setView(scroll).setNegativeButton("Закрыть",null).create();
            if(!adminMode)panel.addView(action("＋ Новое обращение",()->{dialog.dismiss();supportCreate();}));
            panel.addView(action(adminMode?"Мои обращения":"Администрирование",()->{
                dialog.dismiss();
                if(adminMode)supportTickets(false);
                else task(()->api.request("api/support/admin/tickets"),result->supportTickets(true));
            }));
            if(tickets!=null)for(int i=0;i<tickets.length();i++){
                JSONObject item=tickets.optJSONObject(i);if(item==null)continue;
                String id=item.optString("id");
                panel.addView(supportCard(item.optString("subject"),item.optString("status"),()->{dialog.dismiss();supportDetail(id,adminMode);}));
            }
            styleSheet(dialog);dialog.show();
        });
    }
    @Override protected void onActivityResult(int request,int result,Intent data){
        super.onActivityResult(request,result,data);
        if(request==637){String scope=childAuthScope;childAuthScope="";if(result==RESULT_OK&&scope.equals(origin+"|"+user))childPlaybackPanel(true);else if(status!=null)status.setText("Подтверждение не получено.");return;}
        if(request==635){
            if(result==RESULT_OK&&data!=null&&data.getData()!=null)uploadProfileAvatar(data.getData());
            return;
        }
        if(request==72){handleAudioImportResult(request,result,data);return;}
        if(request==PLAYLIST_DOCUMENT){handlePlaylistDocument(result,data);return;}
        if(request!=631&&request!=632)return;
        if(result!=RESULT_OK||data==null||data.getData()==null||supportUploadTicket.isEmpty()){
            supportUploadTicket="";return;
        }
        final String id=supportUploadTicket;final boolean adminMode=supportUploadAdmin;
        supportUploadTicket="";
        final Uri uri=data.getData();
        task(()->{
            String name="";
            try(android.database.Cursor cursor=getContentResolver().query(uri,new String[]{android.provider.OpenableColumns.DISPLAY_NAME},null,null,null)){
                if(cursor!=null&&cursor.moveToFirst())name=cursor.getString(0);
            }
            byte[] bytes;
            try(java.io.InputStream input=getContentResolver().openInputStream(uri);java.io.ByteArrayOutputStream buffer=new java.io.ByteArrayOutputStream()){
                if(input==null)throw new java.io.IOException("Не удалось открыть файл");
                byte[] chunk=new byte[65536];int n;
                while((n=input.read(chunk))!=-1){if(buffer.size()+n>10*1024*1024)throw new java.io.IOException("Максимум 10 МБ");buffer.write(chunk,0,n);}
                bytes=buffer.toByteArray();
            }
            if(name==null||name.trim().isEmpty()){
                String mime=getContentResolver().getType(uri);
                String extension=mime==null?null:android.webkit.MimeTypeMap.getSingleton().getExtensionFromMimeType(mime);
                name=(extension!=null&&!extension.isEmpty())?"attachment."+extension:"attachment";
            }
            return api.uploadSupportAttachment(id,name,bytes);
        },uploadResult->supportDetail(id,adminMode));
    }
    void chooseSupportAttachment(){
        new NightwellDialog.Builder(this).setTitle("Прикрепить вложение")
            .setItems(new String[]{"Файлы","Галерея"},(dialog,which)->{
                Intent choose=new Intent(which==0?Intent.ACTION_OPEN_DOCUMENT:Intent.ACTION_GET_CONTENT);
                choose.setType(which==0?"*/*":"image/*");
                choose.addCategory(Intent.CATEGORY_OPENABLE);
                try{startActivityForResult(choose,which==0?631:632);}
                catch(android.content.ActivityNotFoundException ex){
                    supportUploadTicket="";
                    Toast.makeText(this,"Нет приложения для выбора вложения",Toast.LENGTH_LONG).show();
                }
            }).setNegativeButton("Отмена",(dialog,which)->supportUploadTicket="").show();
    }
    void supportCreate(){
        LinearLayout form=column();form.setPadding(dp(16),dp(8),dp(16),dp(8));
        EditText subject=new EditText(this),body=new EditText(this);
        subject.setHint("Тема");body.setHint("Описание обращения");body.setMinLines(4);styleField(subject);styleField(body);
        form.addView(subject);
        Spinner kindPicker=new NightwellPicker(this);
        String[] labels={"Вопрос","Ошибка","Предложение","Аккаунт","Другое"};
        String[] values={"question","bug","suggestion","account","other"};
        kindPicker.setAdapter(new ArrayAdapter<String>(this,android.R.layout.simple_spinner_dropdown_item,labels));kindPicker.setBackground(fieldSurface(0x88262a33,18));
        form.addView(kindPicker);form.addView(body);
        NightwellDialog dialog=new NightwellDialog.Builder(this).setTitle("Новое обращение").setView(form).setNegativeButton("Отмена",null).setPositiveButton("Отправить",null).create();
        styleSheet(dialog);dialog.show();
        dialog.getButton(NightwellDialog.BUTTON_POSITIVE).setOnClickListener(v->{
            if(subject.length()<4||body.length()<5){Toast.makeText(this,"Заполни тему и описание",Toast.LENGTH_SHORT).show();return;}
            task(()->api.request("api/support/tickets","POST",new JSONObject().put("subject",subject.getText().toString()).put("body",body.getText().toString()).put("kind",values[kindPicker.getSelectedItemPosition()])),result->{dialog.dismiss();supportTickets(false);});
        });
    }
    void downloadSupportFile(String id,JSONObject attachment){
        io.execute(()->{
            try{
                byte[] bytes=api.downloadSupportAttachment(id,attachment.optString("id"));
                if(bytes.length>10*1024*1024)throw new java.io.IOException("Файл больше 10 МБ");
                String name=attachment.optString("name","attachment").replace("/","_").replace("\\","_");
                String mime=attachment.optString("mime","application/octet-stream");
                if(mime==null||mime.trim().isEmpty())mime="application/octet-stream";
                final String contentType=mime;
                if(android.os.Build.VERSION.SDK_INT<29){
                    java.io.File folder=new java.io.File(getExternalFilesDir(android.os.Environment.DIRECTORY_DOWNLOADS),"Nightwell Music");
                    if(!folder.exists()&&!folder.mkdirs())throw new java.io.IOException("Не удалось создать папку");
                    java.io.File target=new java.io.File(folder,name);
                    try(java.io.FileOutputStream out=new java.io.FileOutputStream(target)){out.write(bytes);}
                    ui.post(()->Toast.makeText(this,"Файл сохранён: "+target.getAbsolutePath(),Toast.LENGTH_LONG).show());
                    return;
                }
                android.content.ContentValues values=new android.content.ContentValues();
                values.put(android.provider.MediaStore.Downloads.DISPLAY_NAME,name);
                values.put(android.provider.MediaStore.Downloads.MIME_TYPE,contentType);
                values.put(android.provider.MediaStore.Downloads.IS_PENDING,1);
                values.put(android.provider.MediaStore.Downloads.RELATIVE_PATH,android.os.Environment.DIRECTORY_DOWNLOADS+"/Nightwell Music");
                Uri saved=getContentResolver().insert(android.provider.MediaStore.Downloads.EXTERNAL_CONTENT_URI,values);
                if(saved==null)throw new java.io.IOException("Не удалось сохранить файл");
                try(java.io.OutputStream out=getContentResolver().openOutputStream(saved)){
                    if(out==null)throw new java.io.IOException("Файл недоступен");
                    out.write(bytes);
                }catch(Exception writeError){
                    getContentResolver().delete(saved,null,null);
                    throw writeError;
                }
                android.content.ContentValues ready=new android.content.ContentValues();
                ready.put(android.provider.MediaStore.Downloads.IS_PENDING,0);
                getContentResolver().update(saved,ready,null,null);
                ui.post(()->{
                    Intent view=new Intent(Intent.ACTION_VIEW).setDataAndType(saved,contentType).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
                    try{startActivity(view);}catch(android.content.ActivityNotFoundException ex){Toast.makeText(this,"Сохранено в Загрузки/Nightwell Music",Toast.LENGTH_LONG).show();}
                });
            }catch(Exception ex){
                ui.post(()->Toast.makeText(this,"Ошибка файла: "+ex.getMessage(),Toast.LENGTH_LONG).show());
            }
        });
    }
    View supportMessage(JSONObject m){
        boolean administrator="admin".equals(m.optString("author_role"));
        LinearLayout bubble=column();bubble.setPadding(dp(14),dp(12),dp(14),dp(12));
        TextView caption=text(administrator?"Поддержка":"Пользователь",12);caption.setTextColor(0xffe7e7e7);
        bubble.addView(caption);bubble.addView(text(m.optString("body"),15));
        GradientDrawable bg=new GradientDrawable();bg.setCornerRadius(dp(22));bg.setColor(administrator?0x663e3051:0x55333340);
        bubble.setBackground(bg);
        LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(-1,-2);lp.setMargins(0,dp(5),0,dp(5));bubble.setLayoutParams(lp);
        return bubble;
    }
    View supportAttachment(JSONObject file,Runnable onClick){
        TextView row=action("📎  "+file.optString("name")+"  ·  "+Math.max(1,(file.optLong("size")+1023)/1024)+" КБ",onClick);
        row.setMinHeight(dp(48));return row;
    }
    void supportDetail(String id,boolean adminMode){
        task(()->api.request((adminMode?"api/support/admin/tickets/":"api/support/tickets/")+id),data->{
            LinearLayout panel=column();panel.setPadding(dp(16),dp(8),dp(16),dp(8));
            panel.addView(supportCard(data.optString("subject"),data.optString("status"),()->{}));
            panel.addView(text("Переписка",17));
            JSONArray messages=data.optJSONArray("messages");
            if(messages!=null)for(int i=0;i<messages.length();i++){JSONObject m=messages.optJSONObject(i);if(m!=null)panel.addView(supportMessage(m));}
            JSONArray attachments=data.optJSONArray("attachments");
            panel.addView(text("Вложения ("+(attachments==null?0:attachments.length())+")",17));
            if(attachments!=null)for(int a=0;a<attachments.length();a++){
                JSONObject attachment=attachments.optJSONObject(a);if(attachment==null)continue;
                panel.addView(supportAttachment(attachment,()->downloadSupportFile(id,attachment)));
            }
            ScrollView scroll=new ScrollView(this);scroll.addView(panel);
            NightwellDialog dialog=new NightwellDialog.Builder(this).setTitle(data.optString("subject")).setView(scroll).setNegativeButton("Закрыть",null).create();
            if(!data.optString("status").equals("closed"))panel.addView(action("Прикрепить файл до 10 МБ",()->{supportUploadTicket=id;supportUploadAdmin=adminMode;dialog.dismiss();chooseSupportAttachment();}));
            if(!data.optString("status").equals("closed"))panel.addView(action(adminMode?"Ответить":"Дополнить",()->{
                EditText reply=new EditText(this);reply.setMinLines(3);
                new NightwellDialog.Builder(this).setTitle("Сообщение").setView(reply).setNegativeButton("Отмена",null).setPositiveButton("Отправить",(d,n)->task(()->api.request((adminMode?"api/support/admin/tickets/":"api/support/tickets/")+id+"/messages","POST",new JSONObject().put("body",reply.getText().toString())),result->{dialog.dismiss();supportDetail(id,adminMode);})).show();
            }));
            if(adminMode)panel.addView(action("Изменить статус",()->{
                String[] statuses={"new","in_progress","waiting_user","resolved","closed"};
                new NightwellDialog.Builder(this).setItems(statuses,(d,n)->task(()->api.request("api/support/admin/tickets/"+id+"/status","PATCH",new JSONObject().put("status",statuses[n])),result->{dialog.dismiss();supportDetail(id,true);})).show();
            }));
            styleSheet(dialog);dialog.show();
        });
    }
    private boolean autoFavoritesEnabled() {
        return !user.isEmpty() && getSharedPreferences("auto-favorites", MODE_PRIVATE).getBoolean(origin+"|"+user,false);
    }
    private void setAutoFavoritesEnabled(boolean enabled) {
        if(user.isEmpty()){auth();return;}
        getSharedPreferences("auto-favorites",MODE_PRIVATE).edit().putBoolean(origin+"|"+user,enabled).apply();
        if(enabled)checkAutoFavoriteDownloads();
    }
    private long lastFavoriteDownloadCheck;
    private void checkAutoFavoriteDownloads() {
        if(!autoFavoritesEnabled()||catalog.length()==0||likes.isEmpty())return;
        long now=android.os.SystemClock.elapsedRealtime();
        if(lastFavoriteDownloadCheck!=0&&now-lastFavoriteDownloadCheck<120000)return;
        lastFavoriteDownloadCheck=now;
        final String account=user,server=origin;
        final JSONArray tracks=catalog;final HashSet<String> liked=new HashSet<>(likes);
        prefetch.execute(()->{
            JSONArray missing=new JSONArray();
            for(int i=0;i<tracks.length();i++){
                if(Thread.currentThread().isInterrupted())return;
                JSONObject track=tracks.optJSONObject(i);
                if(track==null||!liked.contains(track.optString("id")))continue;
                if(OfflineStore.audio(this,server,account,track.optString("id"))==null)missing.put(track);
                if(missing.length()>=500)break;
            }
            ui.post(()->{if(!isDestroyed()&&account.equals(user)&&server.equals(origin)&&autoFavoritesEnabled()&&missing.length()>0)download(missing);});
        });
    }
    void toggleFavorite(JSONObject track){
        if(user.isEmpty()){auth();return;}
        if(track==null||track.optBoolean("_favoriteMissing"))return;
        final String id=track.optString("id");
        if(id.isEmpty()||favoritePending.contains(id))return;
        final String owner=user,server=origin;
        final NativeAPI client=api;
        final boolean wanted=!likes.contains(id);
        final long revision=++favoriteRevision;
        favoritePending.add(id);

        // The UI responds immediately, even when the server takes seconds.
        if(wanted){
            likes.add(id);
            favoriteTracks.remember(CatalogSyncCache.merge(track,currentCatalogRecords()));
            favoriteTracks.promote(id);
            
        }else{
            likes.remove(id);
            favoriteTracks.remove(id);
        }
        saveFavoriteIndex();
        saveLibrarySnapshot();
        refreshFavoriteButtons();
        if(!full&&("Избранное".equals(screen)||"Медиатека".equals(screen)))showScreen();
        else updateList();

        io.execute(()->{
            Exception requestFailure=null;
            boolean requestAccepted=false;
            try{
                // A server may return an empty/non-JSON body even after saving.
                // Always read back /api/likes before deciding what succeeded.
                client.request("api/likes/"+id,wanted?"POST":"DELETE",null);
                requestAccepted=true;
            }catch(Exception ex){requestFailure=ex;}
            JSONArray canonical=null;
            try{canonical=client.request("api/likes").optJSONArray("ids");}
            catch(Exception ignored){}
            final boolean accepted=requestAccepted;
            final JSONArray serverIds=canonical;
            final Exception failure=requestFailure;
            ui.post(()->{
                if(isDestroyed()||!owner.equals(user)||!server.equals(origin)||client!=api)return;
                favoritePending.remove(id);
                boolean confirmed=false,verified=serverIds!=null;
                if(verified){
                    HashSet<String> actual=new HashSet<>();
                    for(int i=0;i<serverIds.length();i++){
                        String entry=serverIds.optString(i);
                        if(!entry.isEmpty())actual.add(entry);
                    }
                    confirmed=actual.contains(id)==wanted;
                    if(revision==favoriteRevision){
                        // Retain optimistic edits still awaiting their own readback.
                        for(String pending:favoritePending){
                            if(likes.contains(pending))actual.add(pending);
                            else actual.remove(pending);
                        }
                        likes.clear();likes.addAll(actual);
                        favoriteTracks.reconcile(likes,serverIds,
                            wanted&&confirmed?id:null);
                    }else{
                        // An older response must not clobber newer user taps.
                        if(actual.contains(id))likes.add(id);else likes.remove(id);
                        favoriteTracks.reconcile(likes,null,
                            wanted&&confirmed?id:null);
                    }
                    if(!likes.contains(id))favoriteTracks.remove(id);
                    else if(wanted)favoriteTracks.remember(CatalogSyncCache.merge(track,currentCatalogRecords()));
                }else if(!accepted){
                    // Neither POST/DELETE nor confirmation succeeded.
                    if(wanted){likes.remove(id);favoriteTracks.remove(id);}
                    else{likes.add(id);favoriteTracks.remember(CatalogSyncCache.merge(track,currentCatalogRecords()));favoriteTracks.promote(id);}
                }
                saveFavoriteIndex();
                saveLibrarySnapshot();
                refreshFavoriteButtons();
                if(!full&&("Избранное".equals(screen)||"Медиатека".equals(screen)))showScreen();
                else updateList();
                if(verified&&confirmed){
                    if(wanted&&autoFavoritesEnabled())download(new JSONArray().put(track));
                }else{
                    String message=verified?
                        "Сервер не подтвердил изменение избранного":
                        accepted?"Изменение отправлено, подтверждение пока недоступно":
                        "Не удалось обновить избранное: "+friendly(failure);
                    if(status!=null)status.setText(message);
                    Toast.makeText(this,message,Toast.LENGTH_SHORT).show();
                }
            });
        });
    }
    void refreshFavoriteButtons(){
        boolean liked=likes.contains(currentID);
        for(TextView button:new TextView[]{miniLike,fullLike})if(button!=null){
            setLabel(button,liked?"♥":"♡");button.setContentDescription(liked?"Убрать из избранного":"Добавить в избранное");
            button.setTextColor(button==fullLike&&"vice".equals(appearanceTheme())?NightwellMaterial.accent(this):Color.WHITE);
        }
    }
    private void backFromLibrary(){if(!selectedPlaylist.isEmpty())navigate("Плейлисты");else navigate("Медиатека");}
    private int screenTransitionDirection=0;
    private int tabPosition(String value){if("Главная".equals(value))return 0;if("Поиск".equals(value))return 1;return 2;}
    void navigate(String next){
        if(!next.equals(screen)){int oldTab=tabPosition(screen),newTab=tabPosition(next);screenTransitionDirection=oldTab==newTab?("Медиатека".equals(next)?-1:1):Integer.compare(newTab,oldTab);}
        generation++;
        api.cancelSearch();
        if(pendingSearch!=null)ui.removeCallbacks(pendingSearch);
        if(!next.equals(screen)){
            savedCollectionScreen="";
            savedCollectionFirst=0;
            savedCollectionTop=0;
            savedPlaylistY=0;
        }
        screen=next;
        selectedPlaylist="";
        if(isCollectionScreen())libraryDestination=next;
        query="";
        if(full)build();else showScreen();
    }
    void showScreen(){
        if(body!=null&&TerminalAppearance.enabled(this))body.post(()->{if(body!=null&&body.isAttachedToWindow())TerminalAppearance.typography(body);});
        detachHomeCoach();homeCoachStage=null;
        if(screen.equals(displayedCollectionScreen)){
            // Do not overwrite a saved position with a detached pre-rotation view.
            if(list!=null&&list.isAttachedToWindow()||
               playlistCollectionScroll!=null&&playlistCollectionScroll.isAttachedToWindow())
                retainCollectionPosition();
        }else{
            savedCollectionScreen=screen;
            savedCollectionFirst=0;
            savedCollectionTop=0;
            savedPlaylistY=0;
            collectionScrolled=false;
        }
        displayedCollectionScreen=screen;
        refreshNavigationTabSelection();
        collectionLargeTitle=null;
        collectionActions=null;
        offlineActions=null;
        playlistCollectionScroll=null;
        if(libraryBackButton!=null)libraryBackButton.setVisibility(isCollectionScreen()&&!"Медиатека".equals(screen)?View.VISIBLE:View.GONE);
        if(librarySettingsButton!=null)librarySettingsButton.setVisibility(isCollectionScreen()?View.VISIBLE:View.GONE);
        if(libraryExtraButton!=null)libraryExtraButton.setVisibility(isCollectionScreen()?View.VISIBLE:View.GONE);
        if(profileAvatarButton!=null)profileAvatarButton.setVisibility(isCollectionScreen()?View.GONE:View.VISIBLE);
        if(headerBrandButton!=null)headerBrandButton.setVisibility(isCollectionScreen()?View.GONE:View.VISIBLE);
        if(headerWordmark!=null)headerWordmark.setVisibility(isCollectionScreen()?View.INVISIBLE:View.VISIBLE);
        if(headerCollectionTitle!=null){
            if(!isCollectionScreen()||!collectionScrolled)updateCollectionHeader(false,false);
            else headerCollectionTitle.setText(screen);
        }
        if(atmosphere!=null)atmosphere.setVisibility(screen.equals("Главная")&&!TerminalAppearance.enabled(this)?View.VISIBLE:View.GONE);
        updateCoverBackdrop();
        int direction=screenTransitionDirection;screenTransitionDirection=0;if(direction!=0&&android.animation.ValueAnimator.areAnimatorsEnabled()){body.animate().cancel();body.setAlpha(.62f);body.setTranslationX(dp(18)*direction);body.animate().alpha(1).translationX(0).setDuration(260).setInterpolator(new android.view.animation.DecelerateInterpolator(1.6f)).start();}
        body.removeAllViews();list=null;search=null;searchSuggestions=null;artistStrip=null;adapter=null;favoriteCount=null;
        if(dockContentHost!=null)dockContentHost.scrolling(!backgroundOnly&&!full&&!isLandscapeLayout()&&!screen.equals("Главная"));
        if(navigationGlassArtwork!=null)navigationGlassArtwork.includeContent(!backgroundOnly&&!full&&!isLandscapeLayout()&&!screen.equals("Главная"));
        if(deviceLimitReached&&restrictedLibraryScreen()){showDeviceLimitLibrary();return;}
        if(screen.equals("Медиатека")){showLibraryOverview();return;}
        if(!screen.equals("Главная")){
            TextView title=text(screen,isLandscapeLayout()?21:34);title.setTypeface(android.graphics.Typeface.DEFAULT,android.graphics.Typeface.BOLD);
            title.setMaxLines(1);title.setEllipsize(android.text.TextUtils.TruncateAt.END);
            LinearLayout.LayoutParams titleLayout=new LinearLayout.LayoutParams(-1,-2);
            titleLayout.bottomMargin=dp(isLandscapeLayout()?7:13);
            if(isCollectionScreen())collectionLargeTitle=title;
            else body.addView(title,titleLayout);
        }
        if(screen.equals("Главная")){
            boolean compact=getResources().getConfiguration().orientation==android.content.res.Configuration.ORIENTATION_LANDSCAPE;
            android.widget.FrameLayout stage=new NightwellHomeStage(this,this::waveSettings);homeCoachStage=stage;body.addView(stage,new LinearLayout.LayoutParams(-1,0,1));
            
            LinearLayout intro=column();intro.setGravity(Gravity.CENTER);intro.setPadding(0,0,0,0);
            TextView theme=text("Твой ритм",compact?29:44);theme.setTextColor(NightwellMaterial.primary(this));theme.setTypeface(android.graphics.Typeface.create("sans-serif",android.graphics.Typeface.BOLD));theme.setLetterSpacing(-.035f);theme.setIncludeFontPadding(false);theme.setLineSpacing(0,.92f);theme.setMaxLines(1);theme.setAutoSizeTextTypeUniformWithConfiguration(29,44,1,android.util.TypedValue.COMPLEX_UNIT_SP);intro.addView(theme);theme.setGravity(Gravity.CENTER);
            android.widget.FrameLayout.LayoutParams introParams=new android.widget.FrameLayout.LayoutParams(-1,-2,Gravity.CENTER);
            introParams.bottomMargin=0;
            stage.addView(intro,introParams);
            homePlay=action("▶",()->{if(playback!=null&&playback.player.getCurrentMediaItem()!=null)toggle();else if(currentID.isEmpty())wave();else toggle();});homePlay.setTextColor(Color.WHITE);homePlay.setTextSize(31);homePlay.setBackground(new PlayerGlassSurface(this,44));homePlay.setElevation(0);homePlay.setOnLongClickListener(v->{wave();return true;});homePlay.setContentDescription("Воспроизвести. Удерживайте для новой подборки");android.widget.FrameLayout.LayoutParams playParams=new android.widget.FrameLayout.LayoutParams(dp(88),dp(88),Gravity.CENTER);if(compact){playParams.gravity=Gravity.CENTER_VERTICAL|Gravity.RIGHT;playParams.rightMargin=dp(50);}else playParams.topMargin=dp(42);stage.addView(homePlay,playParams);
            if(!compact){stage.removeView(homePlay);LinearLayout.LayoutParams centeredPlay=new LinearLayout.LayoutParams(dp(88),dp(88));centeredPlay.gravity=Gravity.CENTER_HORIZONTAL;centeredPlay.topMargin=dp(22);intro.addView(homePlay,centeredPlay);}
            homeLyric=text("",16);homeLine="";homeWord=-2;homeKineticSpans.clear();homeLyric.setGravity(Gravity.CENTER);homeLyric.setTextColor(0xffe1e1e1);homeLyric.setMaxLines(2);homeLyric.setOnClickListener(v->{JSONObject t=current();if(t!=null)showLyrics(t);});android.widget.FrameLayout.LayoutParams lyricParams=new android.widget.FrameLayout.LayoutParams(-1,dp(50),Gravity.BOTTOM);stage.addView(homeLyric,lyricParams);homeLyric.setVisibility(compact||backgroundOnly?View.VISIBLE:View.GONE);
            if(compact&&!backgroundOnly){
                // Real two-column landscape layout. Prevent the album/lyrics
                // area from overlapping playback controls on short screens.
                stage.removeView(intro);
                stage.removeView(homePlay);
                stage.removeView(homeLyric);
                LinearLayout twoColumns=row();
                twoColumns.setGravity(Gravity.CENTER_VERTICAL);
                twoColumns.setPadding(dp(12),dp(4),dp(12),dp(4));
                LinearLayout left=column();
                left.setGravity(Gravity.CENTER);
                left.addView(intro,new LinearLayout.LayoutParams(-1,-2));
                LinearLayout controls=row();controls.setGravity(Gravity.CENTER);
                homePlay.setTextSize(26);
                controls.addView(homePlay,new LinearLayout.LayoutParams(dp(68),dp(68)));
                left.addView(controls,new LinearLayout.LayoutParams(-1,-2));
                twoColumns.addView(left,new LinearLayout.LayoutParams(0,-1,0.46f));
                LinearLayout lyricColumn=column();lyricColumn.setGravity(Gravity.CENTER);
                homeLyric.setTextSize(18);
                homeLyric.setMaxLines(3);
                homeLyric.setGravity(Gravity.CENTER);
                homeLyric.setPadding(dp(12),dp(5),dp(12),dp(5));
                lyricColumn.addView(homeLyric,new LinearLayout.LayoutParams(-1,-2));
                twoColumns.addView(lyricColumn,new LinearLayout.LayoutParams(0,-1,0.54f));
                stage.addView(twoColumns,new android.widget.FrameLayout.LayoutParams(-1,-1));
            }
            if(backgroundOnly){
                intro.setVisibility(View.GONE);
                homePlay.setVisibility(View.GONE);
                homeLyric.setTextSize(27);homeLyric.setAutoSizeTextTypeUniformWithConfiguration(19,29,1,android.util.TypedValue.COMPLEX_UNIT_SP);homeLyric.setLineSpacing(dp(4),1.05f);
                homeLyric.setTypeface(android.graphics.Typeface.create("sans-serif",android.graphics.Typeface.BOLD));
                homeLyric.setTextColor(0xffeeeeee);
                homeLyric.setMaxLines(5);
                homeLyric.setGravity(Gravity.CENTER);
                homeLyric.setPadding(dp(18),dp(12),dp(18),dp(12));
                android.widget.FrameLayout.LayoutParams centeredLyrics=new android.widget.FrameLayout.LayoutParams(-1,-2,Gravity.CENTER);
                centeredLyrics.leftMargin=dp(10);
                centeredLyrics.rightMargin=dp(10);
                homeLyric.setLayoutParams(centeredLyrics);
                homeLyric.setMinHeight(dp(100));
                TextView restore=iconButton("×",this::toggleBackgroundOnly);
                stage.addView(restore,new android.widget.FrameLayout.LayoutParams(dp(48),dp(48),Gravity.TOP|Gravity.LEFT));
            }
            // After a tab/rotation rebuild the new TextView is attached on
            // the next UI traversal. Restore the current lyric immediately.
            ui.postDelayed(()->{
                if(homeLyric!=null&&homeLyric.isAttachedToWindow()&&!full
                    &&(screen.equals("Главная")||backgroundOnly)&&playback!=null)
                    syncHomeLyrics(playback.player.getCurrentPosition()/1000.0);
            },70);
            stage.post(this::scheduleHomeCoach);
            return;
        }
        if(screen.equals("Поиск")){
            FrameLayout searchBox=new FrameLayout(this);
            GradientDrawable searchGlass=NightwellMaterial.searchPill(this);searchBox.setBackground(searchGlass);
            searchBox.setClipToOutline(true);
            WhiteSearchCaretGlow glow=new WhiteSearchCaretGlow(this);
            searchBox.addView(glow,new FrameLayout.LayoutParams(-1,-1));
            CursorAwareSearchField entry=new CursorAwareSearchField(this);
            search=entry;
            search.setTextColor(Color.WHITE);
            search.setSingleLine(true);
            search.setTextSize(17);search.setTypeface(android.graphics.Typeface.create("sans-serif-medium",0));search.setImeOptions(android.view.inputmethod.EditorInfo.IME_ACTION_SEARCH);search.setInputType(android.text.InputType.TYPE_CLASS_TEXT|android.text.InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
            search.setHintTextColor(0x80ffffff);
            search.setGravity(Gravity.CENTER_VERTICAL);search.setIncludeFontPadding(false);search.setPadding(0,0,0,0);
            search.setBackgroundColor(Color.TRANSPARENT);
            search.setHint("Трек или исполнитель");
            search.setSelectAllOnFocus(false);
            FrameLayout searchGlyph=new FrameLayout(this);NavigationMenuIcon magnifier=new NavigationMenuIcon(this,"search",0xdcffffff);searchGlyph.addView(magnifier,new FrameLayout.LayoutParams(dp(20),dp(20),Gravity.CENTER));searchGlyph.setContentDescription("Поиск");searchGlyph.setOnClickListener(v->{search.requestFocus();((android.view.inputmethod.InputMethodManager)getSystemService(INPUT_METHOD_SERVICE)).showSoftInput(search,android.view.inputmethod.InputMethodManager.SHOW_IMPLICIT);});FrameLayout.LayoutParams searchGlyphParams=new FrameLayout.LayoutParams(dp(36),dp(54),Gravity.LEFT|Gravity.CENTER_VERTICAL);searchGlyphParams.leftMargin=dp(10);searchBox.addView(searchGlyph,searchGlyphParams);
            FrameLayout.LayoutParams entryParams=new FrameLayout.LayoutParams(-1,dp(50),Gravity.CENTER_VERTICAL);entryParams.leftMargin=dp(50);entryParams.rightMargin=dp(18);searchBox.addView(search,entryParams);
            FrameLayout clearSearch=new FrameLayout(this);TextView clearGlyph=action("×",()->search.setText(""));clearGlyph.setTextSize(15);clearGlyph.setTextColor(0xff17171b);GradientDrawable clearCircle=new GradientDrawable();clearCircle.setColor(0xc7ffffff);clearCircle.setShape(GradientDrawable.OVAL);clearGlyph.setBackground(clearCircle);clearGlyph.setPadding(0,0,0,0);clearSearch.addView(clearGlyph,new FrameLayout.LayoutParams(dp(23),dp(23),Gravity.CENTER));clearSearch.setContentDescription("Очистить поиск");clearSearch.setOnClickListener(v->search.setText(""));clearSearch.setVisibility(View.GONE);FrameLayout.LayoutParams clearParams=new FrameLayout.LayoutParams(dp(35),dp(54),Gravity.RIGHT|Gravity.CENTER_VERTICAL);clearParams.rightMargin=dp(12);searchBox.addView(clearSearch,clearParams);
            LinearLayout.LayoutParams searchParams=new LinearLayout.LayoutParams(-1,dp(54));
            searchParams.bottomMargin=dp(11);
            body.addView(searchBox,searchParams);
            searchSuggestions=column();
            body.addView(searchSuggestions);
            Runnable moveGlow=()->{
                if(search==null||!search.isAttachedToWindow()||search.getLayout()==null)return;
                int insertion=Math.max(0,search.getSelectionStart());
                float caret=search.getLayout().getPrimaryHorizontal(insertion)
                    +search.getLeft()+search.getTotalPaddingLeft()-search.getScrollX();
                glow.follow(caret);
            };
            entry.selectionUpdated=moveGlow;
            search.setOnFocusChangeListener((view,focused)->{
                moveGlow.run();
                glow.running(focused);
            });
            search.addOnLayoutChangeListener((view,left,top,right,bottom,oldLeft,oldTop,oldRight,oldBottom)->moveGlow.run());
            search.addTextChangedListener(new TextWatcher(){
                public void beforeTextChanged(CharSequence s,int st,int c,int a){}
                public void onTextChanged(CharSequence s,int st,int before,int count){
                    query=s.toString();clearSearch.setVisibility(query.isEmpty()?View.GONE:View.VISIBLE);int inset=dp(query.isEmpty()?18:51);if(entryParams.rightMargin!=inset){entryParams.rightMargin=inset;search.setLayoutParams(entryParams);}updateSearchSuggestions(query);
                    search(query);search.post(moveGlow);
                }
                public void afterTextChanged(Editable e){}
            });
            shown=new JSONArray();
            artistStrip=column();body.addView(artistStrip);
        }
        else if(screen.equals("Избранное")){
            JSONArray previous=shown;
            shown=sortedFavorites(favoriteTracks.visible(likes,catalog,queue,previous));
            favoriteTracks.rememberLiked(shown,likes);
            recoverMissingFavoriteTracks();
            LinearLayout actionsRow=row();actionsRow.setGravity(Gravity.CENTER_VERTICAL);
            int unavailable=favoriteTracks.unresolved(likes,catalog,queue,2000).size();
            TextView count=text(shown.length()+" треков"+
                (unavailable>0?" · "+unavailable+" без сведений":""),12);
            count.setSingleLine(true);
            count.setEllipsize(android.text.TextUtils.TruncateAt.END);
            favoriteCount=count;
            count.setTextColor(0xffaeb2bc);
            actionsRow.addView(count,new LinearLayout.LayoutParams(0,-2,1));
            TextView sort=plainIconButton("⇅",()->favoriteSortMenu());sort.setTextSize(16);sort.setTextColor(0xe6ffffff);sort.setContentDescription("Сортировка избранного");TextView more=plainIconButton("⋯",()->collectionMenu("likes",""));more.setTextSize(18);more.setTextColor(0xe6ffffff);LinearLayout.LayoutParams sortParams=new LinearLayout.LayoutParams(dp(42),dp(44));actionsRow.addView(sort,sortParams);LinearLayout.LayoutParams moreParams=new LinearLayout.LayoutParams(dp(42),dp(44));moreParams.leftMargin=dp(2);actionsRow.addView(more,moreParams);LinearLayout.LayoutParams controlsParams=new LinearLayout.LayoutParams(-1,dp(47));
            controlsParams.bottomMargin=dp(8);
            collectionActions=actionsRow;}
        else if(screen.equals("Плейлисты")){
            android.widget.ScrollView scroll=new android.widget.ScrollView(this);
            LinearLayout entries=column();
            scroll.addView(entries);
            body.addView(scroll,new LinearLayout.LayoutParams(-1,0,1));
            playlistCollectionScroll=scroll;configureDockScroll(scroll);
            if(collectionLargeTitle!=null){
                LinearLayout.LayoutParams largeTitleParams=new LinearLayout.LayoutParams(-1,-2);
                largeTitleParams.bottomMargin=dp(isLandscapeLayout()?7:13);
                entries.addView(collectionLargeTitle,largeTitleParams);
            }
            final boolean[] restoringPlaylist={savedPlaylistY>0};
            scroll.setOnScrollChangeListener((v,x,y,oldX,oldY)->{
                if(playlistCollectionScroll==scroll&&!restoringPlaylist[0])
                    collectionOffsetChanged(y);
            });
            TextView smartPlaylists=sheetAction("Умные плейлисты",()->feature("smart"));
            trackPremiumFeature(smartPlaylists,"Умные плейлисты");
            addSpacedAction(entries,smartPlaylists,8);
            addSpacedAction(entries,sheetAction("Подборки дня · обновляются ежедневно",this::dailyPublicPlaylists),8);
            TextView newPlaylist=sheetAction("＋  Создать плейлист",()->input("Новый плейлист",
                name->task(()->api.request("api/playlists","POST",
                    new JSONObject().put("name",name)),v->load())));
            newPlaylist.setGravity(Gravity.CENTER);
            addSpacedAction(entries,newPlaylist,12);
            boolean wide=isLandscapeLayout();
            LinearLayout left=column(),right=column();
            if(wide){
                LinearLayout columns=row();
                LinearLayout.LayoutParams aColumn=new LinearLayout.LayoutParams(0,-2,1);
                aColumn.rightMargin=dp(6);
                columns.addView(left,aColumn);
                columns.addView(right,new LinearLayout.LayoutParams(0,-2,1));
                entries.addView(columns);
            }
            for(int i=0;i<playlists.length();i++){
                JSONObject p=playlists.optJSONObject(i);
                if(p==null)continue;
                LinearLayout item=row();item.setGravity(Gravity.CENTER_VERTICAL);
                item.setBackground(NightwellMaterial.trackRow(this,false));
                item.setMinimumHeight(dp(72));item.setPadding(dp(12),dp(8),dp(8),dp(8));
                ImageView playlistCover=new ImageView(this);
                playlistCover.setScaleType(ImageView.ScaleType.CENTER_CROP);
                GradientDrawable playlistPlaceholder=new GradientDrawable(
                    GradientDrawable.Orientation.TL_BR,
                    new int[]{0xff454751,0xff202127});
                playlistPlaceholder.setCornerRadius(dp(11));
                playlistCover.setBackground(playlistPlaceholder);
                playlistCover.setClipToOutline(true);
                LinearLayout.LayoutParams playlistCoverParams=
                    new LinearLayout.LayoutParams(dp(52),dp(52));
                playlistCoverParams.rightMargin=dp(9);
                item.addView(playlistCover,playlistCoverParams);
                String playlistArt=p.optString("cover_url","");
                if(playlistArt.isEmpty())loadPlaylistCoverFromSnapshot(playlistCover,p.optString("id"));
                else if(artworkCache!=null)artworkCache.load(playlistCover,origin,playlistArt);
                playlistCover.setOnClickListener(v->openPlaylist(p));
                TextView title=action(p.optString("name"),()->openPlaylist(p));
                title.setGravity(Gravity.CENTER_VERTICAL|Gravity.LEFT);
                title.setBackground(null);
                scrollLabel(title);
                item.addView(title,new LinearLayout.LayoutParams(0,-2,1));
                TextView playlistMore=action("⋯",()->collectionMenu("playlist",p.optString("id")));
                playlistMore.setBackground(null);playlistMore.setTextSize(19);playlistMore.setTextColor(0xc7ffffff);playlistMore.setPadding(0,0,0,0);
                item.addView(playlistMore,new LinearLayout.LayoutParams(dp(44),dp(60)));
                LinearLayout.LayoutParams gap=new LinearLayout.LayoutParams(-1,-2);
                gap.bottomMargin=dp(wide?8:9);
                (wide?(i%2==0?left:right):entries).addView(item,gap);
            }
            if(savedPlaylistY>0){
                final ScrollView restore=scroll;
                final int position=savedPlaylistY;
                restore.post(()->{
                    if(playlistCollectionScroll==restore&&"Плейлисты".equals(screen))
                        restore.scrollTo(0,position);
                    restoringPlaylist[0]=false;
                    collectionOffsetChanged(restore.getScrollY());
                });
            }
            return;
        }
        else if(!selectedPlaylist.isEmpty()){
            final String opened=selectedPlaylist;
            LinearLayout actionsRow=row();actionsRow.setGravity(Gravity.CENTER_VERTICAL);
            View spacer=new View(this);actionsRow.addView(spacer,new LinearLayout.LayoutParams(0,1,1));
            TextView more=plainIconButton("⋯",()->collectionMenu("playlist",opened));
            more.setContentDescription("Действия с плейлистом");more.setTextSize(18);
            actionsRow.addView(more,new LinearLayout.LayoutParams(dp(42),dp(44)));
            collectionActions=actionsRow;
        }
        else if(screen.equals("Офлайн")){
            offlineActions=column();
            addSpacedAction(offlineActions,sheetAction("＋  Добавить аудиофайлы",this::importFiles),10);
            TextView repairNotice=text("",13);
            offlineActions.addView(repairNotice);
            final String offlineOwner=user.isEmpty()?"device":user;final String offlineOrigin=origin;
            task(()->new JSONObject(OfflineStore.operation(this,offlineOrigin,new JSONObject().put("op","listAll").put("account",offlineOwner).toString())),v->{
                if(!screen.equals("Офлайн")||!offlineOrigin.equals(origin)||!offlineOwner.equals(user.isEmpty()?"device":user))return;
                shown=CatalogSyncCache.merge(v.optJSONArray("tracks"),currentCatalogRecords());
                if(favoriteTracks.rememberLikedAndCount(shown,likes)>0)saveFavoriteIndex();
                JSONArray damaged=v.optJSONArray("damaged"),retryable=new JSONArray();
                if(damaged!=null&&damaged.length()>0){
                    repairNotice.setText("Не воспроизводятся: "+damaged.length()+". Названия и обложки сохранились, но аудиофайлы повреждены.");
                    for(int i=0;i<damaged.length();i++){
                        JSONObject item=damaged.optJSONObject(i);
                        if(item!=null&&!item.optString("id").startsWith("local_"))retryable.put(item);
                    }
                    if(retryable.length()>0){
                        TextView retry=action("↻ Скачать повреждённые треки повторно",()->download(retryable));
                        if(offlineActions!=null)offlineActions.addView(retry);
                    }
                }
                updateList();
            });
            shown=new JSONArray();
        }
        list=new ListView(this);
        if(isCollectionScreen()){
            LinearLayout collectionHeader=column();
            if(collectionLargeTitle!=null){
                LinearLayout.LayoutParams largeParams=new LinearLayout.LayoutParams(-1,-2);
                largeParams.bottomMargin=dp(isLandscapeLayout()?7:13);
                collectionHeader.addView(collectionLargeTitle,largeParams);
            }
            if(collectionActions!=null){
                LinearLayout.LayoutParams actionsParams=new LinearLayout.LayoutParams(-1,dp(47));
                actionsParams.bottomMargin=dp(8);
                collectionHeader.addView(collectionActions,actionsParams);
            }
            if(offlineActions!=null)collectionHeader.addView(offlineActions);
            list.addHeaderView(collectionHeader,null,false);
        }
        list.setDivider(new android.graphics.drawable.ColorDrawable(Color.TRANSPARENT));
        list.setDividerHeight(dp(6));
        list.setVerticalScrollBarEnabled(false);
        list.setSelector(new android.graphics.drawable.ColorDrawable(Color.TRANSPARENT));
        list.setClipToPadding(false);
        list.setPadding(0,dp(2),0,dp(8));configureDockScroll(list);
        list.setCacheColorHint(Color.TRANSPARENT);
        adapter=new TrackAdapter();list.setAdapter(adapter);
        body.addView(list,new LinearLayout.LayoutParams(-1,0,1));
        if(isCollectionScreen()){
            final boolean[] restoringRows={
                savedCollectionFirst>0||savedCollectionTop!=0};
            list.setOnScrollListener(new android.widget.AbsListView.OnScrollListener(){
                @Override public void onScrollStateChanged(android.widget.AbsListView view,int scrollState){}
                @Override public void onScroll(android.widget.AbsListView view,int firstVisibleItem,
                                              int visibleItemCount,int totalItemCount){
                    if(list!=view||restoringRows[0])return;
                    View first=view.getChildAt(0);
                    int offset=firstVisibleItem>0?dp(40):
                        (first==null?0:Math.max(0,view.getPaddingTop()-first.getTop()));
                    collectionOffsetChanged(offset);
                }
            });
            if(savedCollectionFirst>0||savedCollectionTop!=0){
                final ListView restore=list;
                final int position=savedCollectionFirst, top=savedCollectionTop;
                restore.post(()->{
                    if(list==restore&&isCollectionScreen()){
                        restore.setSelectionFromTop(position,top);
                        restore.post(()->{
                            if(list!=restore)return;
                            restoringRows[0]=false;
                            View first=restore.getChildAt(0);
                            int offset=restore.getFirstVisiblePosition()>0?dp(40):
                                (first==null?0:Math.max(0,restore.getPaddingTop()-first.getTop()));
                            collectionOffsetChanged(offset);
                        });
                    }else restoringRows[0]=false;
                });
            }
        }
        list.setOnItemClickListener((p,v,pos,id)->{
            JSONObject selected=shown.optJSONObject(pos-list.getHeaderViewsCount());
            if(selected==null)return;
            if(selected.optBoolean("_favoriteMissing")){
                status.setText("Загружаем сведения о треке из избранного");
                recoverMissingFavoriteTracks();
                return;
            }
            play(selected,shown,false);
        });list.setOnItemLongClickListener((p,v,pos,id)->{
            JSONObject selected=shown.optJSONObject(pos-list.getHeaderViewsCount());
            if(selected==null)return false;
            trackMenu(selected);
            return true;
        });
    }
    private void configureDockScroll(View scroll){
        if(dockContentHost==null)return;scroll.setClipToOutline(false);
        if(scroll instanceof ViewGroup)((ViewGroup)scroll).setClipToPadding(false);
        scroll.setPadding(scroll.getPaddingLeft(),scroll.getPaddingTop(),scroll.getPaddingRight(),scroll.getPaddingBottom()+dockContentHost.overlap());
        scroll.setOnScrollChangeListener((v,x,y,oldX,oldY)->{if(navigationGlassArtwork!=null)navigationGlassArtwork.invalidate();});
    }
    private String libraryCount(int count,String one,String few,String many){
        int ending=count%100;return count+" "+(ending>=11&&ending<=14?many:count%10==1?one:count%10>=2&&count%10<=4?few:many);
    }
    private LinearLayout libraryTile(String title,String kind,String detail,Runnable click){
        LinearLayout tile=row();tile.setGravity(Gravity.CENTER_VERTICAL);tile.setMinimumHeight(dp(72));tile.setPadding(0,dp(5),dp(4),dp(5));
        NavigationMenuIcon icon=new NavigationMenuIcon(this,kind,0xe6ffffff);
        GradientDrawable bg=new GradientDrawable();bg.setColor(0x0bffffff);bg.setCornerRadius(dp(12));icon.setBackground(bg);
        LinearLayout.LayoutParams ip=new LinearLayout.LayoutParams(dp(44),dp(44));ip.rightMargin=dp(8);tile.addView(icon,ip);
        LinearLayout labels=column();TextView name=text(title,15);name.setTypeface(android.graphics.Typeface.create("sans-serif-medium",0));name.setMaxLines(2);
        TextView sub=text(detail,12);sub.setTextColor(0x80ffffff);sub.setMaxLines(2);sub.setPadding(0,dp(4),0,0);
        labels.addView(name);labels.addView(sub);tile.addView(labels,new LinearLayout.LayoutParams(0,-2,1));tile.setContentDescription(title+", "+detail);tile.setOnClickListener(v->click.run());return tile;
    }
    private void showLibraryOverview(){
        ScrollView scroll=new ScrollView(this);scroll.setVerticalScrollBarEnabled(false);
        LinearLayout content=column();content.setPadding(0,dp(4),0,dp(8));scroll.addView(content);body.addView(scroll,new LinearLayout.LayoutParams(-1,0,1));configureDockScroll(scroll);
        final JSONArray favorites=sortedFavorites(favoriteTracks.visible(likes,catalog,queue,new JSONArray()));
        LinearLayout entry=row();entry.setMinimumHeight(dp(104));entry.setGravity(Gravity.CENTER_VERTICAL);
        NightwellLibraryHeart heart=new NightwellLibraryHeart(this);
        LinearLayout.LayoutParams hp=new LinearLayout.LayoutParams(dp(76),dp(80));hp.rightMargin=dp(16);entry.addView(heart,hp);
        LinearLayout labels=column();TextView title=text("Избранное",22);title.setTypeface(android.graphics.Typeface.DEFAULT,android.graphics.Typeface.BOLD);
        TextView count=text(libraryCount(likes.size(),"трек","трека","треков"),15);count.setTextColor(0x8cffffff);count.setPadding(0,dp(7),0,0);
        labels.addView(title);labels.addView(count);entry.addView(labels,new LinearLayout.LayoutParams(0,-2,1));
        TextView chevron=action("›",()->navigate("Избранное"));chevron.setTextColor(0x73ffffff);entry.addView(chevron,new LinearLayout.LayoutParams(dp(28),dp(44)));
        entry.setOnClickListener(v->navigate("Избранное"));content.addView(entry,new LinearLayout.LayoutParams(-1,-2));
        for(int i=0;i<Math.min(3,favorites.length());i++){
            JSONObject track=favorites.optJSONObject(i);if(track==null)continue;
            LinearLayout preview=row();preview.setMinimumHeight(dp(62));preview.setPadding(0,dp(4),0,dp(4));
            ImageView cover=new ImageView(this);cover.setScaleType(ImageView.ScaleType.CENTER_CROP);
            GradientDrawable shape=new GradientDrawable();shape.setColor(0xff282830);shape.setCornerRadius(dp(10));cover.setBackground(shape);cover.setClipToOutline(true);
            LinearLayout.LayoutParams cp=new LinearLayout.LayoutParams(dp(48),dp(48));cp.rightMargin=dp(10);preview.addView(cover,cp);
            if(artworkCache!=null)artworkCache.load(cover,origin,track.optString("cover_url"));
            LinearLayout meta=column();TextView name=marqueeText(catalogDisplayTitle(track, ""),15);name.setTypeface(android.graphics.Typeface.create("sans-serif-medium",0));
            TextView artist=marqueeText(track.optString("artist"),12);artist.setTextColor(0x99ffffff);artist.setPadding(0,dp(4),0,0);
            meta.addView(name);meta.addView(artist);preview.addView(meta,new LinearLayout.LayoutParams(0,-2,1));
            preview.addView(action("⋯",()->trackMenu(track)),new LinearLayout.LayoutParams(dp(44),dp(44)));preview.setOnClickListener(v->play(track,favorites,false));content.addView(preview,new LinearLayout.LayoutParams(-1,-2));
        }
        TextView section=text("Ещё в медиатеке",20);section.setTypeface(android.graphics.Typeface.DEFAULT,android.graphics.Typeface.BOLD);section.setPadding(0,dp(18),0,dp(8));content.addView(section);
        LinearLayout[] tiles={
            libraryTile("Плейлисты","list",libraryCount(playlists.length(),"плейлист","плейлиста","плейлистов"),()->navigate("Плейлисты")),
            libraryTile("Офлайн","download","Скачанные треки",()->navigate("Офлайн")),
            libraryTile("Подборки дня","sparkles","Для тебя",this::dailyPublicPlaylists),
            libraryTile("Умные плейлисты","wave","Для тебя",()->feature("smart")),
            libraryTile("История","history","Недавнее и на повторе",this::showRecentLibrary),
            libraryTile("Исполнители","profile",String.valueOf(savedArtists().size()),this::showSavedArtists)
        };
        for(int i=0;i<tiles.length;i+=2){
            LinearLayout pair=row();pair.setGravity(Gravity.TOP);LinearLayout.LayoutParams left=new LinearLayout.LayoutParams(0,-2,1);left.rightMargin=dp(6);
            pair.addView(tiles[i],left);if(i+1<tiles.length)pair.addView(tiles[i+1],new LinearLayout.LayoutParams(0,-2,1));else pair.addView(new View(this),new LinearLayout.LayoutParams(0,1,1));content.addView(pair,new LinearLayout.LayoutParams(-1,-2));
        }
    }
    private void addWindowBlock(LinearLayout parent,View child,int height,int bottom){
        LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(-1,height<0?height:dp(height));
        lp.bottomMargin=dp(bottom);parent.addView(child,lp);
    }
    private void addWindowSegment(LinearLayout parent,TextView button,int height){
        button.setPadding(dp(6),dp(4),dp(6),dp(4));button.setTextSize(13);button.setMaxLines(2);
        LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(0,dp(height),1);
        if(parent.getChildCount()>0)lp.leftMargin=dp(8);
        parent.addView(button,lp);
    }
    private void showRecentLibrary(){
        LinearLayout outer=column(),segments=row(),entries=column();addWindowBlock(outer,segments,-2,12);
        EditText searchField=new EditText(this);searchField.setSingleLine(true);searchField.setHint("Трек или исполнитель");styleField(searchField);addWindowBlock(outer,searchField,50,12);outer.addView(entries,new LinearLayout.LayoutParams(-1,-2));
        final String server=origin,owner=user;int[] mode={0};
        JSONArray history=MusicIdentityHistory.snapshot(this,server,owner);
        if(smokeMode){for(int i=0;i<8;i++){JSONObject t=catalog.optJSONObject(i);if(t!=null)try{history.put(new JSONObject().put("trackID",t.optString("id")).put("title",t.optString("title")).put("artist",t.optString("artist")).put("day",MusicIdentityHistory.dayStart(System.currentTimeMillis())).put("lastPlayed",System.currentTimeMillis()-i*60000L).put("seconds",120+i*30).put("plays",i+1));}catch(JSONException ignored){}}}
        java.util.HashMap<String,JSONObject> known=new java.util.HashMap<>();
        for(JSONArray source:new JSONArray[]{catalog,queue,favoriteTracks.visible(likes,catalog,queue,new JSONArray())}){
            for(int i=0;i<source.length();i++){JSONObject t=source.optJSONObject(i);if(t!=null)known.put(t.optString("id"),t);}
        }
        TextView[] tabs=new TextView[3];Runnable[] render={null};
        render[0]=()->{
            entries.removeAllViews();
            for(int i=0;i<tabs.length;i++)if(tabs[i]!=null){tabs[i].setTextColor(i==mode[0]?NightwellMaterial.accent(this):0x99ffffff);tabs[i].setBackground(fieldSurface(i==mode[0]?0x77ffffff:0x15ffffff,18));}
            String query=searchField.getText().toString().trim().toLowerCase(java.util.Locale.ROOT);
            java.util.Calendar date=java.util.Calendar.getInstance();date.setTimeInMillis(MusicIdentityHistory.dayStart(System.currentTimeMillis()));date.add(java.util.Calendar.DAY_OF_YEAR,mode[0]==1?-6:-29);
            long cutoff=mode[0]==0?0:date.getTimeInMillis();
            java.util.HashMap<String,JSONObject> latest=new java.util.HashMap<>();
            java.util.HashMap<String,Double> seconds=new java.util.HashMap<>();java.util.HashMap<String,Integer> plays=new java.util.HashMap<>();
            for(int i=0;i<history.length();i++){
                JSONObject item=history.optJSONObject(i);if(item==null||item.optLong("day")<cutoff)continue;
                String id=item.optString("trackID"),haystack=(item.optString("title")+" "+item.optString("artist")).toLowerCase(java.util.Locale.ROOT);
                boolean matches=true;for(String term:query.split("\\s+"))if(!haystack.contains(term)){matches=false;break;}if(!matches)continue;
                JSONObject previous=latest.get(id);if(previous==null||previous.optLong("lastPlayed")<item.optLong("lastPlayed"))latest.put(id,item);
                seconds.put(id,seconds.getOrDefault(id,0d)+item.optDouble("seconds",0));plays.put(id,plays.getOrDefault(id,0)+item.optInt("plays"));
            }
            java.util.ArrayList<String> ranking=new java.util.ArrayList<>(latest.keySet());
            ranking.sort((x,y)->{if(mode[0]==0)return Long.compare(latest.get(y).optLong("lastPlayed"),latest.get(x).optLong("lastPlayed"));int cmp=Double.compare(seconds.get(y),seconds.get(x));return cmp!=0?cmp:Integer.compare(plays.get(y),plays.get(x));});
            JSONArray playable=new JSONArray();java.util.HashMap<String,JSONObject> available=new java.util.HashMap<>();
            for(int i=0;i<Math.min(mode[0]==0?150:50,ranking.size());i++){String id=ranking.get(i);JSONObject item=known.get(id);if(item==null)continue;available.put(id,item);playable.put(item);}
            if(playable.length()>0){
                LinearLayout actions=row();
                TextView all=sheetAction(mode[0]==0?"Слушать историю":"Слушать на повторе",()->{if(!owner.equals(user)||!server.equals(origin))return;if(featureWindow!=null)featureWindow.dismiss();play(playable.optJSONObject(0),playable,false);});all.setGravity(Gravity.CENTER);addWindowSegment(actions,all,48);
                TextView shuffle=sheetAction("Перемешать",()->{if(!owner.equals(user)||!server.equals(origin))return;java.util.ArrayList<JSONObject> copy=new java.util.ArrayList<>();for(int i=0;i<playable.length();i++)copy.add(playable.optJSONObject(i));java.util.Collections.shuffle(copy);JSONArray q=new JSONArray(copy);if(featureWindow!=null)featureWindow.dismiss();play(q.optJSONObject(0),q,false);});shuffle.setGravity(Gravity.CENTER);addWindowSegment(actions,shuffle,48);addWindowBlock(entries,actions,-2,12);
            }
            LinearLayout panel=premiumCard(entries,mode[0]==0?"Недавние прослушивания":"На повторе");
            if(ranking.isEmpty())panel.addView(text(query.isEmpty()?"Пока нет прослушиваний за этот период.":"Ничего не найдено.",14));
            for(int i=0;i<Math.min(mode[0]==0?150:50,ranking.size());i++){
                String id=ranking.get(i);JSONObject item=latest.get(id),track=available.get(id);
                LinearLayout line=row();line.setMinimumHeight(dp(64));line.setPadding(0,dp(7),0,dp(7));LinearLayout labels=column();labels.setPadding(0,0,dp(8),0);
                TextView title=marqueeText(item.optString("title"),15);labels.addView(title);
                TextView artist=marqueeText(item.optString("artist"),12);artist.setTextColor(0xaaffffff);artist.setPadding(0,dp(4),0,0);labels.addView(artist);
                TextView detail=text(mode[0]==0?new java.text.SimpleDateFormat("d MMM",new java.util.Locale("ru","RU")).format(new java.util.Date(item.optLong("lastPlayed"))):(int)(seconds.get(id)/60)+" мин · "+plays.get(id)+" просл.",11);detail.setTextColor(0x88ffffff);detail.setPadding(0,dp(4),0,0);labels.addView(detail);line.addView(labels,new LinearLayout.LayoutParams(0,-2,1));
                if(track!=null){TextView playButton=action("▶",()->{if(!owner.equals(user)||!server.equals(origin))return;if(featureWindow!=null)featureWindow.dismiss();play(track,playable,false);});playButton.setBackground(null);playButton.setPadding(0,0,0,0);line.addView(playButton,new LinearLayout.LayoutParams(dp(44),dp(44)));}
                else{TextView unavailable=text("Недоступен",11);unavailable.setTextColor(0x88ffffff);line.addView(unavailable);}addWindowBlock(panel,line,-2,6);
            }
            TextView note=text("История этого устройства, включая офлайн. Старые записи сгруппированы по дням.",12);note.setTextColor(0x99ffffff);note.setPadding(0,dp(4),0,dp(4));entries.addView(note);
        };
        String[] names={"Недавнее","7 дней","30 дней"};
        for(int i=0;i<3;i++){final int index=i;tabs[i]=sheetAction(names[i],()->{mode[0]=index;render[0].run();});tabs[i].setGravity(Gravity.CENTER);addWindowSegment(segments,tabs[i],44);}
        searchField.addTextChangedListener(new TextWatcher(){public void beforeTextChanged(CharSequence s,int start,int count,int after){}public void onTextChanged(CharSequence s,int start,int before,int count){render[0].run();}public void afterTextChanged(Editable e){}});
        render[0].run();featureDialog("История",outer);
    }

    private void addSpacedAction(LinearLayout parent,TextView button,int bottomMarginDp){
        LinearLayout.LayoutParams params=new LinearLayout.LayoutParams(-1,-2);
        params.bottomMargin=dp(bottomMarginDp);
        parent.addView(button,params);
    }
    void updateList(){
        if(shown==null)shown=new JSONArray();
        // Search results are already normalized by NativeAPI off the UI thread.
        if(!screen.equals("Поиск")){
            for(int i=0;i<shown.length();i++)NativeAPI.normalizeTrack(shown.optJSONObject(i));
        }
        if(!user.isEmpty()&&!smokeMode){
            int recovered=favoriteTracks.rememberLikedAndCount(shown,likes);
            if(recovered>0)saveFavoriteIndex();
        }
        if(adapter!=null)adapter.notifyDataSetChanged();
    }
    private String favoriteIndexKey(String owner) {
        return origin+"|"+owner;
    }

    private void restoreFavoriteIndex(String owner) {
        favoriteTracks.clear();
        favoriteRecoveryAttempts.clear();
        favoriteRecoveryGeneration++;
        favoriteRecoveryRunning=false;
        if(owner==null||owner.isEmpty())return;
        try{
            String saved=getSharedPreferences("favorite-tracks-v1",MODE_PRIVATE)
                .getString(favoriteIndexKey(owner),"");
            if(!saved.isEmpty())favoriteTracks.restore(new JSONObject(saved));
            // Migrate metadata preserved by the older v48 Android client.
            String legacy=getSharedPreferences("favorite-track-cache",MODE_PRIVATE)
                .getString(favoriteIndexKey(owner),"");
            if(!legacy.isEmpty()){
                JSONArray entries=new JSONArray(legacy);
                for(int i=0;i<entries.length();i++)
                    favoriteTracks.remember(entries.optJSONObject(i));
            }
        }catch(Exception ignored){}
    }

    private static final ExecutorService favoriteSnapshotIO=Executors.newSingleThreadExecutor(r->{Thread t=new Thread(r,"NightwellFavoriteSnapshot");t.setDaemon(true);return t;});
    private static final java.util.concurrent.ConcurrentHashMap<String,Long> favoriteSnapshotVersions=new java.util.concurrent.ConcurrentHashMap<>();
    private static final java.util.concurrent.atomic.AtomicLong favoriteSnapshotSequence=new java.util.concurrent.atomic.AtomicLong();
    private void saveFavoriteIndex() {
        if(user.isEmpty()||smokeMode)return;
        final String key=favoriteIndexKey(user);
        // Snapshot containers on UI; their private record copies are never mutated.
        final JSONObject snapshot=favoriteTracks.snapshot(1500);
        final long version=favoriteSnapshotSequence.incrementAndGet();
        favoriteSnapshotVersions.put(key,version);
        final android.content.SharedPreferences prefs=getSharedPreferences("favorite-tracks-v1",MODE_PRIVATE);
        favoriteSnapshotIO.execute(()->{
        if(!java.util.Objects.equals(favoriteSnapshotVersions.get(key),version))return;
        String payload=snapshot.toString();
        // Keep the complete ID order even when thousands of cached track
        // records make the metadata index too large for SharedPreferences.
        for(int cap:new int[]{1000,700,400,200,100,0}){
            if(payload.length()<=1900000)break;
            JSONArray source=snapshot.optJSONArray("tracks"), trimmed=new JSONArray();
            if(source!=null)for(int i=0;i<Math.min(cap,source.length());i++)trimmed.put(source.opt(i));
            try{snapshot.put("tracks",trimmed);}catch(Exception ignored){}
            payload=snapshot.toString();
        }
        if(payload.length()>1900000){
            android.util.Log.w("NightwellMusic","Favorite ID index exceeds storage bound");
            return;
        }
        if(java.util.Objects.equals(favoriteSnapshotVersions.get(key),version))
            prefs.edit().putString(key,payload).apply();
        });
    }

    // Fill missing titles/artists from local playlists, offline files and
    // prior searches before querying the server. The server's /api/likes
    // contains IDs on legacy installations, not complete track metadata.
    private static void appendFavoriteMetadata(java.util.List<JSONObject> output,
                                               JSONObject response){
        if(response==null)return;
        for(String field:new String[]{"tracks","items","favorites","results"}){
            JSONArray items=response.optJSONArray(field);
            if(items==null)continue;
            for(int i=0;i<items.length();i++){
                JSONObject item=items.optJSONObject(i);
                if(item==null)continue;
                JSONObject track=item.optJSONObject("track");
                if(track==null)track=item;
                if(!track.optString("id").isEmpty()&&!track.optString("title").isEmpty())
                    output.add(track);
            }
        }
        JSONObject single=response.optJSONObject("track");
        if(single!=null&&!single.optString("id").isEmpty())output.add(single);
    }

    private void applyFavoriteMetadata(String owner,String server,int generation,
                                      java.util.List<JSONObject> tracks) {
        if(isDestroyed()||generation!=favoriteRecoveryGeneration||
            !owner.equals(user)||!server.equals(origin))return;
        int restored=0;
        for(JSONObject track:tracks){
            if(track==null||!likes.contains(track.optString("id")))continue;
            NativeAPI.normalizeTrack(track);
            if(!favoriteTracks.hasMetadata(track.optString("id")))restored++;
            favoriteTracks.remember(CatalogSyncCache.merge(track,currentCatalogRecords()));
        }
        if(restored==0)return;
        saveFavoriteIndex();
        if(!full&&"Избранное".equals(screen)){
            shown=sortedFavorites(favoriteTracks.visible(likes,catalog,queue,shown));
            updateList();
            if(favoriteCount!=null){
                int pending=favoriteTracks.unresolved(likes,catalog,queue,2000).size();
                favoriteCount.setText(shown.length()+" треков"+
                    (pending>0?" · "+pending+" без сведений":""));
            }
        }
    }

    private void recoverMissingFavoriteTracks() {
        if(user.isEmpty()||smokeMode||likes.isEmpty()||favoriteRecoveryRunning)return;
        favoriteTracks.rememberLiked(catalog,likes);
        favoriteTracks.rememberLiked(queue,likes);
        for(JSONArray entries:searchCache.values())favoriteTracks.rememberLiked(entries,likes);

        final long now=SystemClock.elapsedRealtime();
        if(now-favoriteLastRecovery<1400)return;
        final java.util.List<String> unresolved=
            favoriteTracks.unresolved(likes,catalog,queue,1200);
        if(unresolved.isEmpty())return;

        final java.util.ArrayList<String> pending=new java.util.ArrayList<>();
        for(String id:unresolved){
            Long previous=favoriteRecoveryAttempts.get(id);
            if(previous!=null&&now-previous<180000)continue;
            pending.add(id);
            favoriteRecoveryAttempts.put(id,now);
            if(pending.size()>=10)break;
        }
        if(pending.isEmpty()){
            long nextAt=Long.MAX_VALUE;
            for(String id:unresolved){
                Long previous=favoriteRecoveryAttempts.get(id);
                if(previous!=null)nextAt=Math.min(nextAt,previous+180000);
            }
            if(nextAt!=Long.MAX_VALUE&&"Избранное".equals(screen)){
                long pause=Math.max(1500,Math.min(180000,nextAt-now+100));
                ui.postDelayed(this::recoverMissingFavoriteTracks,pause);
            }
            return;
        }
        favoriteLastRecovery=now;
        favoriteRecoveryRunning=true;

        final String owner=user,server=origin;
        final int generation=favoriteRecoveryGeneration;
        final JSONArray savedPlaylists=playlists;
        final java.util.HashSet<String> wanted=new java.util.HashSet<>(likes);
        final java.util.ArrayList<JSONArray> cachedSearches=
            new java.util.ArrayList<>(searchCache.values());
        favoriteLookup.execute(()->{
            java.util.ArrayList<JSONObject> candidates=new java.util.ArrayList<>();
            try{
                // Metadata saved when the user downloaded a track.
                try{
                    String request=new JSONObject().put("op","list")
                        .put("account",owner).toString();
                    appendFavoriteMetadata(candidates,new JSONObject(
                        OfflineStore.operation(this,server,request)));
                }catch(Exception ignored){}

                // Personal playlists already cached on this device.
                android.content.SharedPreferences prefs=
                    getSharedPreferences("playlist-snapshots",MODE_PRIVATE);
                for(int i=0;i<Math.min(100,savedPlaylists.length());i++){
                    JSONObject playlist=savedPlaylists.optJSONObject(i);
                    if(playlist==null)continue;
                    String id=playlist.optString("id");
                    if(id.isEmpty())continue;
                    try{
                        String json=PlaylistSnapshotCache.read(this,"playlist|"+server+"|"+owner+"|"+id,"");
                        if(json.isEmpty())continue;
                        JSONArray items=new JSONArray(json);
                        for(int k=0;k<Math.min(3000,items.length());k++){
                            JSONObject t=items.optJSONObject(k);
                            if(t!=null&&wanted.contains(t.optString("id")))
                                candidates.add(t);
                        }
                    }catch(Exception ignored){}
                }
                for(JSONArray array:cachedSearches){
                    for(int i=0;i<array.length();i++){
                        JSONObject t=array.optJSONObject(i);
                        if(t!=null&&wanted.contains(t.optString("id")))
                            candidates.add(t);
                    }
                }

                java.util.HashSet<String> resolved=new java.util.HashSet<>();
                for(JSONObject item:candidates)resolved.add(item.optString("id"));
                if(!candidates.isEmpty()){
                    final java.util.ArrayList<JSONObject> local=
                        new java.util.ArrayList<>(candidates);
                    ui.post(()->applyFavoriteMetadata(owner,server,generation,local));
                }

                NativeAPI client=new NativeAPI(this,server);
                try{
                    // Newer API versions may include liked track records.
                    try{
                        JSONObject likesResponse=client.request("api/likes");
                        appendFavoriteMetadata(candidates,likesResponse);
                        for(JSONObject item:candidates)resolved.add(item.optString("id"));
                    }catch(Exception ignored){}

                    // Legacy fallback. Keep a bounded batch to avoid flooding
                    // SoundCloud/Audius/Cloud APIs behind the Nightwell server.
                    for(String id:pending){
                        if(resolved.contains(id)||Thread.currentThread().isInterrupted())continue;
                        try{
                            JSONObject response=client.request("api/shared-track/"+
                                java.net.URLEncoder.encode(id,"UTF-8"));
                            java.util.ArrayList<JSONObject> matches=new java.util.ArrayList<>();
                            appendFavoriteMetadata(matches,response);
                            for(JSONObject item:matches)if(id.equals(item.optString("id"))){
                                candidates.add(item);
                                resolved.add(id);
                                break;
                            }
                        }catch(Exception ignored){}
                    }
                }finally{client.close();}
            }catch(Exception ignored){
                // Preserve the visible list of liked IDs on network failures.
            }
            ui.post(()->{
                if(isDestroyed())return;
                if(generation!=favoriteRecoveryGeneration||
                   !owner.equals(user)||!server.equals(origin)){
                    favoriteRecoveryRunning=false;
                    return;
                }
                favoriteRecoveryRunning=false;
                applyFavoriteMetadata(owner,server,generation,candidates);
                // Continue in batches, not only when the user reopens Favorites.
                if(!full&&"Избранное".equals(screen))
                    ui.postDelayed(this::recoverMissingFavoriteTracks,1700);
            });
        });
    }

    private String librarySnapshotScope(String server,String account){return server+"|"+account;}
    private void restoreLibrarySnapshot(String account) {
        try {
            String scope=librarySnapshotScope(origin,account);
            android.content.SharedPreferences prefs=getSharedPreferences("library-snapshot",MODE_PRIVATE);
            String raw=prefs.getString(scope,null);
            if(raw==null)raw=LocalFirstCache.get(this).read(scope);
            if(raw==null && "music.nightwell.fun".equals(Uri.parse(origin).getHost()) && Uri.parse(origin).getPort()==-1){
                String legacy=prefs.getString("snapshot",null);
                if(legacy!=null&&account.equals(new JSONObject(legacy).optString("account")))raw=legacy;
            }
            if(raw==null)return;
            JSONObject snapshot=new JSONObject(raw);
            if(!account.equals(snapshot.optString("account")))return;
            if(snapshot.has("server")&&!origin.equals(snapshot.optString("server")))return;
            JSONArray tracks=snapshot.optJSONArray("tracks");
            if(tracks!=null){
                for(int i=0;i<tracks.length();i++)NativeAPI.normalizeTrack(tracks.optJSONObject(i));
                catalog=CatalogSyncCache.merge(tracks,currentCatalogRecords());
            }
            JSONArray savedPlaylists=snapshot.optJSONArray("playlists");
            if(savedPlaylists!=null)playlists=savedPlaylists;
            JSONArray savedLikes=snapshot.optJSONArray("likes");
            if(savedLikes!=null){
                likes.clear();
                for(int i=0;i<savedLikes.length();i++)likes.add(savedLikes.optString(i));
                favoriteTracks.reconcile(likes,savedLikes,null);
                favoriteTracks.rememberLiked(catalog,likes);
            }
        }catch(Exception ignored){}
    }
    private final Runnable pendingLibrarySave=this::persistLibrarySnapshot;
    private void saveLibrarySnapshot(){
        if(user.isEmpty()||smokeMode)return;
        // Batch the three section responses instead of serializing the
        // complete catalogue three times on the main thread.
        ui.removeCallbacks(pendingLibrarySave);
        ui.postDelayed(pendingLibrarySave,650);
    }
    private void persistLibrarySnapshot(){
        if(user.isEmpty()||smokeMode||isDestroyed())return;
        final String owner=user,server=origin,scope=librarySnapshotScope(server,owner);
        final JSONArray tracks=catalog,lists=playlists,
            ids=favoriteTracks.orderIds(likes);
        io.execute(()->{
            try{
                JSONObject snapshot=new JSONObject();
                snapshot.put("account",owner);snapshot.put("server",server);
                JSONArray trimmed=new JSONArray();
                for(int i=0;i<Math.min(tracks.length(),1500);i++)trimmed.put(tracks.opt(i));
                snapshot.put("tracks",trimmed);
                snapshot.put("playlists",lists);
                snapshot.put("likes",ids);
                String value=snapshot.toString();
                if(value.length()>2000000||!owner.equals(user)||!server.equals(origin))return;
                android.content.SharedPreferences prefs=getSharedPreferences("library-snapshot",MODE_PRIVATE);
                if(LocalFirstCache.get(this).write(scope,value))prefs.edit().remove(scope).remove("snapshot").apply();
                else prefs.edit().putString(scope,value).apply();
            }catch(Exception ignored){}
        });
    }
    private void clearLibrarySnapshot(){
        lastCatalogRefreshScope="";lastCatalogRefreshAt=-1;
        String scope=librarySnapshotScope(origin,user);
        LocalFirstCache.get(this).remove(scope);
        getSharedPreferences("library-snapshot",MODE_PRIVATE).edit().remove(scope).remove("snapshot").apply();
    }
    void load(){
        ui.removeCallbacks(connectionRecovery);
        lastResumeRefresh=SystemClock.elapsedRealtime();
        final long ticket=accountRequest.start(()->{});
        io.execute(()->{
            try {
                JSONObject me=api.request("api/me");
                api.updateCSRF(me.optString("csrf",""));
                JSONObject signedIn=me.optJSONObject("user");
                String accountDeviceError="";
                boolean accountDeviceLimit=false;
                if(signedIn!=null){
                    try{
                        api.request("api/devices/register","POST",
                            new JSONObject()
                                .put("device_id",NativeAPI.deviceID(this))
                                .put("platform","android")
                                .put("name",NativeAPI.deviceLabel()));
                    }catch(NetworkRetry.HttpFailure ex){
                        if(ex.status!=404){
                            accountDeviceError=ex.getMessage();
                            // Registration endpoint returns 409 for a full device allowance.
                            accountDeviceLimit=ex.deviceLimit()||ex.status==409;
                        }
                    }
                }
                final String deviceRegistrationError=accountDeviceError;
                final boolean registrationLimit=accountDeviceLimit;
                ui.post(()->{
                    if(isDestroyed()||!accountRequest.complete(ticket))return;
                    connectionRecoveryAttempts=0;
                    ui.removeCallbacks(connectionRecovery);
                    api.updateCSRF(me.optString("csrf",""));
                    JSONObject account=me.optJSONObject("user");
                    String nextAccount=account==null?"":account.optString("id");
                    if(!nextAccount.equals(user)){
                        clearLibrarySnapshot();
                        libraryGeneration++;favoriteRecoveryGeneration++;catalog=new JSONArray();shown=new JSONArray();playlists=new JSONArray();likes.clear();favoritePending.clear();favoriteTracks.clear();favoriteRecoveryAttempts.clear();selectedPlaylist="";
                        if(playback!=null)playback.stop();
                    }
                    boolean accountChanged=!nextAccount.equals(user);
                    user=nextAccount;
                    boolean wasLimited=deviceLimitReached;
                    deviceAccessChecking=false;
                    if(accountChanged||user.isEmpty()||deviceRegistrationError.isEmpty())clearDeviceLimit();
                    if(registrationLimit)markDeviceLimit(deviceRegistrationError);
                    if(wasLimited&&!deviceLimitReached&&status!=null)status.setText("");
                    if(!nextAccount.equals(getSharedPreferences("native-api",MODE_PRIVATE).getString("account","")))searchCache.clear();
                    if(accountChanged){if(artworkCache!=null)artworkCache.resetArtists();restoreRecent();if(!user.isEmpty())restoreFavoriteIndex(user);}
                    getSharedPreferences("native-api",MODE_PRIVATE).edit().putString("account",user).apply();
                    sessionReady=true;
                    if(!user.isEmpty()&&deviceRegistrationError.isEmpty())BackgroundDownloads.resumePreparation(this);
                    if(!deviceLimitReached&&playback!=null&&pendingDeepLinkTrack.isEmpty())playback.restorePlayback(origin,user);
                    if(!full&&!screen.equals("Поиск"))showScreen();
                    if(!deviceLimitReached)openPendingTrack();
                    if(!user.isEmpty()&&deviceRegistrationError.isEmpty()&&!deviceLimitReached)loadLibrary(user,false);
                    if(!deviceRegistrationError.isEmpty()&&status!=null)status.setText("Устройства: "+deviceRegistrationError);
                });
            }catch(Exception ex){
                ui.post(()->{
                    if(isDestroyed()||!accountRequest.complete(ticket))return;
                    deviceAccessChecking=false;
                    if(deviceLimitError(ex))markDeviceLimit(friendly(ex));
                    else if(deviceLimitReached&&!full&&restrictedLibraryScreen())showScreen();
                    // Only an explicit unauthenticated response invalidates the local session.
                    // Temporary network failures must never discard saved account or music.
                    if(ex instanceof NetworkRetry.HttpFailure && ((NetworkRetry.HttpFailure)ex).status==401){
                        new SessionStore(this).clear();
                        clearLibrarySnapshot();
                        api.updateCSRF("");
                        libraryGeneration++;
                        clearDeviceLimit();
                        user="";
                        catalog=new JSONArray();
                        shown=new JSONArray();
                        playlists=new JSONArray();
                        likes.clear();
                        favoritePending.clear();
                        favoriteTracks.clear();
                        favoriteRecoveryGeneration++;
                        selectedPlaylist="";
                        getSharedPreferences("native-api",MODE_PRIVATE).edit().putString("account","").apply();
                        if(playback!=null)playback.stop();
                        if(!full&&!screen.equals("Поиск"))showScreen();
                    }
                    sessionReady=true;
                    status.setText(friendly(ex));
                    // Reconnect automatically after transient outages, without a busy loop.
                    if(visible && !(ex instanceof NetworkRetry.HttpFailure && ((NetworkRetry.HttpFailure)ex).status==401)
                            && connectionRecoveryAttempts<3){
                        int delay=10000*(1<<connectionRecoveryAttempts++);
                        ui.removeCallbacks(connectionRecovery);
                        ui.postDelayed(connectionRecovery,delay);
                    }
                });
            }
        });
    }
    private String lastCatalogRefreshScope="";
    private long lastCatalogRefreshAt=-1;
    void loadLibrary(String account){loadLibrary(account,true);}
    void loadLibrary(String account,boolean forceCatalog){
        if(deviceLimitReached)return;
        final String scope=origin+"|"+account;
        final boolean fresh=catalog.length()>0&&scope.equals(lastCatalogRefreshScope)&&
            lastCatalogRefreshAt>=0&&SystemClock.elapsedRealtime()-lastCatalogRefreshAt<300000L;
        final long revision=++libraryGeneration;
        final long favoritesAtStart=favoriteRevision;
        final NativeAPI client=api;
        if(forceCatalog||!fresh)io.execute(()->{
            try{
                JSONObject value=client.request("api/tracks");
                JSONArray tracks=value.optJSONArray("tracks");
                final JSONObject records=currentCatalogRecords();
                final JSONArray prepared=tracks==null?null:CatalogSyncCache.reconciled(tracks,records);
                ui.post(()->{if(!isDestroyed()&&client==api&&revision==libraryGeneration&&account.equals(user)&&prepared!=null){
                    if(records!=currentCatalogRecords()){loadLibrary(account,true);return;}
                    catalog=prepared;lastCatalogRefreshScope=scope;lastCatalogRefreshAt=SystemClock.elapsedRealtime();
                    favoriteTracks.rememberLiked(prepared,likes);saveFavoriteIndex();saveLibrarySnapshot();checkAutoFavoriteDownloads();if(!full&&!screen.equals("Поиск"))showScreen();
                }});
            }catch(Exception ex){ui.post(()->{if(!isDestroyed()&&client==api&&revision==libraryGeneration&&account.equals(user)){
                if(deviceLimitError(ex))markDeviceLimit(friendly(ex));else status.setText(friendly(ex));
            }});}
        });
        io.execute(()->{
            try{
                JSONObject value=client.request("api/likes");
                JSONArray ids=value.optJSONArray("ids");
                ui.post(()->{if(!isDestroyed()&&client==api&&revision==libraryGeneration&&account.equals(user)&&ids!=null){
                    if(favoritesAtStart!=favoriteRevision)return; // never overwrite a newer local like
                    likes.clear();
                    for(int i=0;i<ids.length();i++)likes.add(ids.optString(i));
                    favoriteTracks.reconcile(likes,ids,null);
                    favoriteTracks.rememberLiked(catalog,likes);
                    favoriteTracks.rememberLiked(queue,likes);
                    favoriteTracks.rememberLiked(value.optJSONArray("tracks"),likes);
                    favoriteTracks.rememberLiked(value.optJSONArray("items"),likes);
                    favoriteTracks.rememberLiked(value.optJSONArray("favorites"),likes);
                    saveFavoriteIndex();saveLibrarySnapshot();checkAutoFavoriteDownloads();
                    if(!full&&(screen.equals("Избранное")||screen.equals("Медиатека")))showScreen();
                }});
            }catch(Exception ex){ui.post(()->{
                if(!isDestroyed()&&client==api&&revision==libraryGeneration&&account.equals(user)){
                    if(deviceLimitError(ex))markDeviceLimit(friendly(ex));
                    else if("Избранное".equals(screen))status.setText("Не удалось обновить избранное: "+friendly(ex));
                }
            });}
        });
        io.execute(()->{
            try{
                JSONObject value=client.request("api/playlists");
                JSONArray items=value.optJSONArray("playlists");
                ui.post(()->{if(!isDestroyed()&&client==api&&revision==libraryGeneration&&account.equals(user)&&items!=null){
                    playlists=items;ownedSearchIndex=null;saveLibrarySnapshot();warmPlaylistSearchIndex(items,account,revision);if(!full&&(screen.equals("Плейлисты")||screen.equals("Медиатека")))showScreen();
                }});
            }catch(Exception ex){ui.post(()->{
                if(!isDestroyed()&&client==api&&revision==libraryGeneration&&account.equals(user)){
                    if(deviceLimitError(ex))markDeviceLimit(friendly(ex));
                    else if("Плейлисты".equals(screen))status.setText("Не удалось обновить плейлисты: "+friendly(ex));
                }
            });}
        });
    }
    void smokeFixture(String page){try{user="smoke";catalog=new JSONArray();for(int i=0;i<24;i++)catalog.put(new JSONObject().put("id",String.format(java.util.Locale.ROOT,"%032x",i+1)).put("title",i==0?"Очень длинное название трека, которое должно аккуратно поместиться":"Трек "+(i+1)).put("artist","Nightwell Music · Исполнитель"));queue=catalog;playlists=new JSONArray();for(int i=0;i<16;i++)playlists.put(new JSONObject().put("id","fixture"+i).put("name","Мой плейлист "+(i+1)));for(int i=0;i<catalog.length();i++)likes.add(catalog.getJSONObject(i).getString("id"));currentID=catalog.getJSONObject(0).getString("id");miniTitle.setText(catalog.getJSONObject(0).getString("title"));miniArtist.setText("Nightwell Music");if("playback-soak".equals(page)){navigate("Избранное");}else if(page!=null&&page.startsWith("home-coach-")){coachSmoke=true;homeCoachStep=Math.max(1,Math.min(3,Integer.parseInt(page.substring("home-coach-".length()))));navigate("Главная");}else if("transfer".equals(page)){nativeTransfer();}else if("menu".equals(page)){head.post(this::menu);}else if("profile".equals(page))profile();else if("player".equals(page))openPlayer();else if("player-lyrics".equals(page)){activeLyrics=new JSONObject().put("synced",true).put("lines",new JSONArray().put(new JSONObject().put("time",0).put("text","Nightwell Music")).put(new JSONObject().put("time",12).put("text","Синхронный текст песни")));openPlayer();togglePlayerLyrics();}else if("artist-profile".equals(page))openArtistProfile("Nightwell Music");else if("history".equals(page))showRecentLibrary();else if("identity".equals(page))musicIdentity();else if("settings-customization".equals(page))settingsPage("Кастомизация");else if("identity-stories".equals(page))showIdentityStories();else if("themes".equals(page))themesPanel();else if("child-mode".equals(page))childPlaybackPanel(false);else if("settings".equals(page))settings();else if("settings-playback".equals(page))settingsPage("Воспроизведение");else if("premium-sound".equals(page)||"premium-appearance".equals(page)){premiumOwner=user;premiumUntil=System.currentTimeMillis()+3600000;premiumChecked=System.currentTimeMillis();premiumPrefs=new JSONObject().put("bands",new JSONArray("[0,0,0,0,0]")).put("presets",new JSONObject()).put("theme","nightwell").put("ribbon_speed",1).put("ribbon_intensity",1);if("premium-sound".equals(page))equalizerPanel();else appearancePanel();}else if("wave-settings".equals(page))waveSettings();else if("auth".equals(page))auth();else if("queue".equals(page))showQueue();else if("playlist-tracks".equals(page))openPlaylist(playlists.getJSONObject(0));else if("favorites-outside-catalog".equals(page)){
                JSONObject external=new JSONObject().put("id","external_test_9999").put("title","Трек из поиска, которого нет в каталоге").put("artist","Nightwell QA");
                likes.add(external.optString("id"));favoriteTracks.remember(external);favoriteTracks.promote(external.optString("id"));
                navigate("Избранное");
            }else if("favorites-metadata-recovered".equals(page)){
                String id="old_favorite_id_981";
                likes.add(id);
                favoriteTracks.reconcile(likes,new JSONArray().put(id),null);
                favoriteTracks.remember(new JSONObject().put("id",id)
                    .put("title","Восстановленное название песни")
                    .put("artist","Восстановленный исполнитель"));
                navigate("Избранное");
            }else if(page!=null)navigate(page);}catch(JSONException e){throw new IllegalStateException(e);}}
    private static boolean containsMusicProvider(String value){
        if(value==null)return false;
        String t=value.toLowerCase(java.util.Locale.ROOT);
        return t.contains("soundcloud")||t.contains("sound cloud")||t.contains("audius")||t.contains("sndcdn")||t.contains("саундклауд")||t.contains("саунд клауд")||t.equals("cloud")||t.equals("клауд");
    }
    private static String lyricsSheetTitle(String source){
        return source==null||source.isEmpty()||containsMusicProvider(source)?"Текст песни":"Текст песни · "+source;
    }
    String friendly(Exception error){if(error instanceof java.net.UnknownHostException||error instanceof java.net.ConnectException||error instanceof java.net.SocketTimeoutException)return "Нет соединения. Офлайн-файлы доступны в меню.";String message=error.getMessage();if(containsMusicProvider(message))return "Музыкальный каталог временно недоступен. Повтори попытку.";return message!=null&&!message.startsWith("Unable")&&message.length()<180?message:"Не удалось выполнить действие. Повтори попытку.";}
    interface Work{JSONObject run()throws Exception;} interface Done{void run(JSONObject value);}
    void task(Work work,Done done){if(isDestroyed()||io.isShutdown())return;try{io.execute(()->{try{JSONObject value=work.run();ui.post(()->{if(!isDestroyed())done.run(value);});}catch(Exception ex){ui.post(()->{if(!isDestroyed()&&status!=null){if(deviceLimitError(ex))markDeviceLimit(friendly(ex));status.setText(friendly(ex));}});}});}catch(java.util.concurrent.RejectedExecutionException busy){if(status!=null)status.setText("Слишком много запросов. Повтори чуть позже.");}}
    // Fill a small playlist index one by one in a separate executor.
    // Search and all playback requests continue independently.
    private void warmPlaylistSearchIndex(JSONArray list,String owner,long revision){
        final String server=origin;
        playlistIndexer.execute(()->{
            NativeAPI client=new NativeAPI(this,server);
            try{
                for(int i=0;i<Math.min(24,list.length());i++){
                    if(Thread.currentThread().isInterrupted()||isDestroyed()||deviceLimitReached||
                       revision!=libraryGeneration||!owner.equals(user)||!server.equals(origin))return;
                    JSONObject p=list.optJSONObject(i);
                    if(p==null)continue;
                    String id=p.optString("id");
                    if(id.isEmpty())continue;
                    String key="playlist|"+server+"|"+owner+"|"+id;
                    android.content.SharedPreferences prefs=getSharedPreferences("playlist-snapshots",MODE_PRIVATE);
                    if(PlaylistSnapshotCache.contains(this,key))continue;
                    try{
                        JSONObject payload=client.request("api/playlists/"+
                            java.net.URLEncoder.encode(id,"UTF-8")+"/tracks");
                        JSONArray songs=payload.optJSONArray("tracks");
                        if(revision!=libraryGeneration||!owner.equals(user)||!server.equals(origin)||deviceLimitReached)return;
                        if(songs==null)continue;
                        PlaylistSnapshotCache.write(this,key,songs.toString());
                        ownedSearchIndex=null;
                        ui.post(()->{
                            if(isDestroyed()||!owner.equals(user)||!server.equals(origin))return;
                            int found=favoriteTracks.rememberLikedAndCount(songs,likes);
                            if(found>0){
                                saveFavoriteIndex();
                                if(!full&&"Избранное".equals(screen)){
                                    shown=sortedFavorites(favoriteTracks.visible(likes,catalog,queue,shown));
                                    updateList();
                                }
                            }
                            // The next query reads the refreshed local index.
                            // Do not cancel or restart an active global search on every warmed playlist.
                        });
                    }catch(Exception ignored){}
                    try{Thread.sleep(450);}catch(InterruptedException interrupted){
                        Thread.currentThread().interrupt();return;
                    }
                }
            }finally{client.close();}
        });
    }

    private static JSONArray concatTracks(JSONArray... sources){
        JSONArray combined=new JSONArray();
        for(JSONArray list:sources)if(list!=null)
            for(int i=0;i<list.length();i++){
                JSONObject t=list.optJSONObject(i);if(t!=null)combined.put(t);
            }
        return combined;
    }
    // Flatten saved playlist tracks at most once per short search session.
    // Without this, typing each character re-parsed up to 65 large JSON lists.
    private volatile JSONArray ownedSearchIndex;
    private volatile String ownedSearchScope="";
    private volatile long ownedSearchExpires;
    private JSONArray cachedOwnedTracks(){
        String scope=origin+"|"+user+"|"+playlists.length();
        JSONArray memo=ownedSearchIndex;
        if(memo!=null&&scope.equals(ownedSearchScope)&&
            android.os.SystemClock.elapsedRealtime()<ownedSearchExpires)return memo;
        JSONArray result=new JSONArray();
        android.content.SharedPreferences pref=getSharedPreferences("playlist-snapshots",MODE_PRIVATE);
        for(int i=0;i<Math.min(65,playlists.length());i++){
            JSONObject list=playlists.optJSONObject(i);
            if(list==null)continue;
            String raw=PlaylistSnapshotCache.read(this,playlistSnapshotKey(list.optString("id")),"");
            if(raw.isEmpty())continue;
            try{
                JSONArray stored=new JSONArray(raw);
                for(int j=0;j<Math.min(2000,stored.length());j++){
                    JSONObject track=stored.optJSONObject(j);
                    if(track!=null)result.put(track);
                }
            }catch(JSONException ignored){}
        }
        ownedSearchScope=scope;
        ownedSearchExpires=android.os.SystemClock.elapsedRealtime()+90000;
        ownedSearchIndex=result;
        return result;
    }
    private JSONArray rankOwnedSearch(JSONArray input,String query,JSONArray library){
        input=filterCatalogSearch(CatalogSyncCache.merge(input,currentCatalogRecords()));
        Set<String> own=new HashSet<>(likes);
        if(library!=null)for(int i=0;i<library.length();i++){
            JSONObject track=library.optJSONObject(i);
            if(track!=null)own.add(track.optString("id"));
        }
        java.util.LinkedHashMap<String,JSONObject> unique=new java.util.LinkedHashMap<>();
        if(input!=null)for(int i=0;i<input.length();i++){
            JSONObject t=input.optJSONObject(i);
            if(t==null)continue;
            String id=t.optString("id");
            if(!id.isEmpty())unique.put(id,t);
        }
        java.util.List<JSONObject> ranked=new java.util.ArrayList<>(unique.values());
        // Sorting used to normalize titles and artists on every comparator
        // invocation (O(n log n)). Calculate each relevance score only once.
        java.util.HashMap<String,Integer> scores=new java.util.HashMap<>(ranked.size());
        for(JSONObject item:ranked){
            scores.put(item.optString("id"),RecommendationOrder.searchScore(
                query,item.optString("title"),item.optString("artist")));
        }
        ranked.removeIf(item->scores.getOrDefault(item.optString("id"),0)<=0);
        ranked.sort((x,y)->{
            String a=x.optString("id"),b=y.optString("id");
            int relevance=Integer.compare(scores.getOrDefault(b,0),scores.getOrDefault(a,0));
            if(relevance!=0)return relevance;
            return Boolean.compare(own.contains(b),own.contains(a));
        });
        JSONArray out=new JSONArray();
        for(int i=0;i<Math.min(200,ranked.size());i++)out.put(ranked.get(i));
        return out;
    }
    private JSONArray matchingOwnTracks(String query,JSONArray playlistTracks){
        // Use the same scoring for saved and external tracks, including phonetic matches.
        return rankOwnedSearch(concatTracks(playlistTracks,catalog),query,playlistTracks);
    }
    private boolean catalogSyncBusy=false;
    private String catalogSyncScope="";
    private volatile JSONObject catalogSyncSnapshot=new JSONObject();
    private synchronized JSONObject currentCatalogRecords(){
        String scope=CatalogSyncCache.scope(origin,user);
        if(!scope.equals(catalogSyncScope)){
            catalogSyncSnapshot=CatalogSyncCache.load(this,scope);catalogSyncScope=scope;
        }
        return catalogSyncSnapshot.optJSONObject("records");
    }
    private void syncPublishedCatalog(long announced){
        if(announced<0||user.isEmpty()||!sessionReady||deviceLimitReached||catalogSyncBusy||isDestroyed())return;
        final String base=origin,owner=user,scope=CatalogSyncCache.scope(base,owner);
        currentCatalogRecords();
        final JSONObject previous=catalogSyncSnapshot;
        if(previous.optLong("cursor",0)==announced)return;
        final NativeAPI client=api;
        final JSONArray beforeCatalog=catalog,beforeShown=shown,beforeIndex=ownedSearchIndex;
        final long beforeLibrary=libraryGeneration;
        final int beforeSearch=generation;
        catalogSyncBusy=true;
        io.execute(()->{
            try{
                JSONObject snapshot=new JSONObject(previous.toString());
                JSONObject records=snapshot.optJSONObject("records");if(records==null)records=new JSONObject();
                long cursor=snapshot.optLong("cursor",0),aliasRevision=snapshot.optLong("alias_revision",0);
                boolean aliasChanged=false,changed=false;
                Set<String> lyricsChanged=new HashSet<>();
                JSONObject delta=new JSONObject();
                JSONArray hiddenSearch=null,hiddenRecommendations=null;
                for(int pageNumber=0;pageNumber<12;pageNumber++){
                    JSONObject page=client.seasonalSearch("api/catalog-cms/sync?after="+cursor,10000);
                    JSONArray entries=page.optJSONArray("changes");
                    if(entries==null)throw new java.io.IOException("Invalid catalog sync response");
                    if(page.optBoolean("reset")){records=new JSONObject();delta=new JSONObject();aliasChanged=true;}
                    if(page.optLong("alias_revision")!=aliasRevision){aliasRevision=page.optLong("alias_revision");aliasChanged=true;}
                    for(int i=0;i<entries.length();i++){
                        JSONObject entry=entries.getJSONObject(i);String id=entry.optString("id");if(id.isEmpty())continue;
                        JSONObject row=entry.optJSONObject("track");
                        if(row==null){records.remove(id);delta.remove(id);}
                        else {
                            row.put("catalog_revision",entry.optLong("revision"));
                            JSONObject old=records.optJSONObject(id);
                            if(old==null||!old.toString().equals(row.toString())){records.put(id,row);delta.put(id,row);}
                        }
                        long lyricRevision=entry.optLong("lyrics_revision");
                        if(lyricRevision>CatalogSyncCache.lyricRevision(this,base,id)){
                            CatalogSyncCache.markLyrics(this,base,id,lyricRevision);lyricsChanged.add(id);
                        }
                    }
                    changed|=entries.length()>0;
                    hiddenSearch=page.optJSONArray("hidden_search");hiddenRecommendations=page.optJSONArray("hidden_recommendations");
                    cursor=page.getLong("cursor");
                    snapshot.put("cursor",cursor).put("alias_revision",aliasRevision).put("records",records);
                    if(!page.optBoolean("has_more"))break;
                }
                final JSONObject delivered=snapshot,updated=records,changedRecords=delta;
                final boolean aliases=aliasChanged,edited=changed;
                final boolean hasEdits=edited||aliases;
                // All JSON copying and reference-based artist reconciliation off UI.
                final JSONArray preparedCatalog=hasEdits?CatalogSyncCache.reconciled(beforeCatalog,updated):beforeCatalog;
                final JSONArray preparedShown=hasEdits?CatalogSyncCache.merge(beforeShown,updated):beforeShown;
                final JSONArray preparedIndex=hasEdits&&beforeIndex!=null?CatalogSyncCache.merge(beforeIndex,updated):beforeIndex;
                final JSONArray deniedSearch=hiddenSearch,deniedRecommendations=hiddenRecommendations;
                ui.post(()->{
                    catalogSyncBusy=false;
                    if(isDestroyed()||client!=api||!base.equals(origin)||!owner.equals(user))return;
                    // A search or library reload during preparation must never be replaced
                    // with an old snapshot. Retry from the previous cursor on the next probe.
                    if(hasEdits&&(catalog!=beforeCatalog||shown!=beforeShown||ownedSearchIndex!=beforeIndex||
                        beforeLibrary!=libraryGeneration||beforeSearch!=generation))return;
                    synchronized(this){catalogSyncSnapshot=delivered;catalogSyncScope=scope;}
                    Set<String> a=new HashSet<>(),b=new HashSet<>();
                    if(deniedSearch!=null)for(int i=0;i<deniedSearch.length();i++)a.add(deniedSearch.optString(i));
                    if(deniedRecommendations!=null)for(int i=0;i<deniedRecommendations.length();i++)b.add(deniedRecommendations.optString(i));
                    boolean visibilityChanged=!a.equals(catalogHidden("search"))||!b.equals(catalogHidden("recommendations"));
                    getSharedPreferences("catalog-visibility",MODE_PRIVATE).edit().putStringSet(scope+"|search",a).putStringSet(scope+"|recommendations",b).apply();
                    if(edited||aliases||visibilityChanged){
                        catalog=preparedCatalog;
                        shown=preparedShown;
                        ownedSearchIndex=preparedIndex;
                        java.util.Iterator<String> ids=changedRecords.keys();
                        while(ids.hasNext()){String id=ids.next();JSONObject row=changedRecords.optJSONObject(id);if(row!=null&&likes.contains(id))favoriteTracks.remember(row);}
                        searchCache.clear();searchCompletedAt.clear();cancelMix();
                        if(playback!=null){playback.applyCatalogMetadata(base,owner,updated);updatePlayback();}
                        saveFavoriteIndex();saveLibrarySnapshot();
                        if(full&&updated.has(currentID))openPlayer();
                        else if(!full){if("Поиск".equals(screen)){shown=filterCatalogSearch(shown);updateList();}else updateList();}
                    }
                    if(lyricsChanged.contains(currentID)){
                        final String id=currentID;
                        prefetch.execute(()->{try{JSONObject value=cachedLyrics(id);ui.post(()->{if(base.equals(origin)&&owner.equals(user)&&currentID.equals(id))acceptLyrics(id,value);});}catch(Exception ignored){}});
                    }
                    io.execute(()->CatalogSyncCache.save(this,scope,delivered));
                    if(aliases)loadLibrary(owner,true);
                });
            }catch(Exception failure){ui.post(()->catalogSyncBusy=false);}
        });
    }
    private final java.util.concurrent.ConcurrentHashMap<String,Long> catalogVisibilityChecked = new java.util.concurrent.ConcurrentHashMap<>();
    private Set<String> catalogHidden(String kind) {
        return new HashSet<>(getSharedPreferences("catalog-visibility",MODE_PRIVATE)
            .getStringSet(hiddenRecommendationKey()+"|"+kind,java.util.Collections.emptySet()));
    }
    private JSONArray filterCatalogSearch(JSONArray rows) {
        JSONArray out=new JSONArray();
        Set<String> hidden=catalogHidden("search");
        if(rows!=null)for(int i=0;i<rows.length();i++){
            JSONObject row=rows.optJSONObject(i);
            if(row!=null&&!hidden.contains(row.optString("id")))out.put(row);
        }
        return out;
    }
    private boolean refreshCatalogVisibility(NativeAPI client,boolean force) {
        if(user.isEmpty())return false;
        String scope=hiddenRecommendationKey();
        long now=SystemClock.elapsedRealtime();
        Long checked=catalogVisibilityChecked.get(scope);
        if(!force&&checked!=null&&now-checked<4000)return false;
        try{
            JSONObject response=client.request("api/catalog-cms/visibility");
            JSONArray search=response.optJSONArray("hidden_search"),recs=response.optJSONArray("hidden_recommendations");
            if(search==null||recs==null||!scope.equals(hiddenRecommendationKey()))return false;
            Set<String> a=new HashSet<>(),b=new HashSet<>();
            for(int i=0;i<search.length();i++)a.add(search.optString(i));
            for(int i=0;i<recs.length();i++)b.add(recs.optString(i));
            boolean changed=!a.equals(catalogHidden("search"))||!b.equals(catalogHidden("recommendations"));
            getSharedPreferences("catalog-visibility",MODE_PRIVATE).edit().putStringSet(scope+"|search",a).putStringSet(scope+"|recommendations",b).apply();
            catalogVisibilityChecked.put(scope,now);
            if(changed)ui.post(()->{if(scope.equals(hiddenRecommendationKey())){searchCache.clear();searchCompletedAt.clear();if(screen.equals("Поиск")){shown=filterCatalogSearch(shown);updateList();}}});
            return changed;
        }catch(Exception ignored){return false;}
    }
    private String hiddenRecommendationKey() { return origin + "|" + (user.isEmpty() ? "device" : user); }
    private String recentKey() { return origin + "|" + (user.isEmpty() ? "device" : user); }
    private static String limitedExclusions(java.util.Set<String> values) {
        java.util.List<String> items=new java.util.ArrayList<>(values);
        return android.text.TextUtils.join(",",items.subList(Math.max(0,items.size()-160),items.size()));
    }
    private void restoreRecent() {
        mixRecent.clear();
        String encoded=getSharedPreferences("recommendation-history",MODE_PRIVATE).getString(recentKey(),"[]");
        try {
            JSONArray items=new JSONArray(encoded);
            for(int i=Math.max(0,items.length()-120);i<items.length();i++) {
                String id=items.optString(i);
                if(!id.isEmpty())mixRecent.addLast(id);
            }
        }catch(Exception ignored){}
    }
    private void rememberRecent(String id) {
        if(id.isEmpty())return;
        mixRecent.remove(id);mixRecent.addLast(id);
        while(mixRecent.size()>120)mixRecent.removeFirst();
        getSharedPreferences("recommendation-history",MODE_PRIVATE).edit()
            .putString(recentKey(),new JSONArray(mixRecent).toString()).apply();
    }
    private java.util.Set<String> hiddenArtists() {
        return new java.util.HashSet<>(getSharedPreferences("recommendation-artists",MODE_PRIVATE)
            .getStringSet(hiddenRecommendationKey(),java.util.Collections.emptySet()));
    }
    private boolean isArtistHidden(JSONObject track) {
        return hiddenArtists().contains(RecommendationOrder.key(track.optString("artist")));
    }
    private void toggleArtistHidden(JSONObject track) {
        String normalized=RecommendationOrder.key(track.optString("artist"));
        if(normalized.isEmpty())return;
        java.util.Set<String> artists=hiddenArtists();
        if(!artists.add(normalized))artists.remove(normalized);
        getSharedPreferences("recommendation-artists",MODE_PRIVATE).edit()
            .putStringSet(hiddenRecommendationKey(),artists).apply();
        status.setText(artists.contains(normalized)?"Исполнитель скрыт из подборок":"Исполнитель возвращён в подборки");
    }
    private java.util.Set<String> hiddenRecommendations() {
        return new java.util.HashSet<>(getSharedPreferences("recommendation-hides", MODE_PRIVATE)
            .getStringSet(hiddenRecommendationKey(), java.util.Collections.emptySet()));
    }
    void toggleRecommendationHidden(JSONObject track) {
        java.util.Set<String> hidden = hiddenRecommendations();
        String id = track.optString("id");
        if (id.isEmpty()) return;
        if (!hidden.add(id)) hidden.remove(id);
        getSharedPreferences("recommendation-hides", MODE_PRIVATE).edit()
            .putStringSet(hiddenRecommendationKey(), hidden).apply();
        status.setText(hidden.contains(id) ? "Трек больше не появится в новых подборках" : "Трек снова может появляться в подборках");
    }
    private void updateSearchSuggestions(String value){
        if(searchSuggestions==null)return;
        searchSuggestions.removeAllViews();
        String term=value==null?"":value.trim().toLowerCase(java.util.Locale.ROOT);
        if(term.length()<2)return;
        java.util.LinkedHashSet<String> choices=new java.util.LinkedHashSet<>();
        java.util.HashSet<String> seen=new java.util.HashSet<>();
        for(JSONArray source:new JSONArray[]{shown,catalog,queue}){
            if(source==null)continue;
            for(int i=0;i<Math.min(80,source.length())&&choices.size()<3;i++){
                JSONObject track=source.optJSONObject(i);
                if(track==null)continue;
                for(String candidate:new String[]{track.optString("title"),
                        track.optString("artist")}){
                    if(candidate.toLowerCase(java.util.Locale.ROOT).contains(term)
                        &&!candidate.equalsIgnoreCase(value.trim())&&!candidate.isEmpty()&&seen.add(java.text.Normalizer.normalize(candidate,java.text.Normalizer.Form.NFD).replaceAll("\\p{M}","").toLowerCase(java.util.Locale.ROOT)))
                        choices.add(candidate);
                    if(choices.size()>=3)break;
                }
            }
            if(choices.size()>=3)break;
        }
        for(String suggestion:choices){
            LinearLayout option=row();option.setPadding(dp(12),0,dp(12),0);option.setBackground(touchSurface(0x18ffffff,12));
            NativeIconButton glyph=new NativeIconButton(this);glyph.setText("⌕");glyph.setTextColor(0xa6ffffff);glyph.setTextSize(13);option.addView(glyph,new LinearLayout.LayoutParams(dp(24),dp(26)));
            TextView label=text(suggestion,14);label.setSingleLine(true);label.setEllipsize(android.text.TextUtils.TruncateAt.END);label.setPadding(dp(6),0,0,0);option.addView(label,new LinearLayout.LayoutParams(0,-2,1));
            TextView arrow=text("↖",11);arrow.setTextColor(0x73ffffff);option.addView(arrow);
            LinearLayout.LayoutParams p=new LinearLayout.LayoutParams(-1,dp(36));p.bottomMargin=dp(5);searchSuggestions.addView(option,p);
            option.setOnClickListener(view->{if(search!=null){search.setText(suggestion);search.setSelection(search.length());}});
        }
    }

    private boolean hasStrongSearchMatch(JSONArray tracks,String query){
        if(tracks==null)return false;
        for(int i=0;i<tracks.length();i++){
            JSONObject track=tracks.optJSONObject(i);if(track==null)continue;
            if(RecommendationOrder.searchScore(query,track.optString("title"),track.optString("artist"))>=9000)return true;
        }
        return false;
    }
    private boolean mergeSearchRows(java.util.LinkedHashMap<String,JSONObject> pool,JSONArray rows){
        boolean changed=false;
        if(rows!=null)for(int i=0;i<rows.length();i++){
            JSONObject track=rows.optJSONObject(i);if(track==null)continue;
            String id=track.optString("id");if(id.isEmpty())continue;
            JSONObject before=pool.get(id);
            if(before==null||!before.toString().equals(track.toString())){pool.put(id,track);changed=true;}
        }
        return changed;
    }
    void search(String value) { search(value,0); }
    void search(String value,int attempt) {
        if(deviceLimitReached)return;
        final int gen=++generation;
        api.cancelSearch();
        if(pendingSearch!=null)ui.removeCallbacks(pendingSearch);
        final String text=value.trim();
        if(text.isEmpty()){
            shown=new JSONArray();updateList();
            if(artistStrip!=null)artistStrip.removeAllViews();
            status.setText("");return;
        }
        if(text.length()<2){
            shown=new JSONArray();updateList();
            if(artistStrip!=null)artistStrip.removeAllViews();
            status.setText("Введи ещё один символ");return;
        }
        final String cacheKey=hiddenRecommendationKey()+"|"+text.toLowerCase(java.util.Locale.ROOT);
        final JSONArray cached=attempt==0?searchCache.get(cacheKey):null;
        final Long completed=searchCompletedAt.get(cacheKey);
        final boolean fresh=hasStrongSearchMatch(cached,text)&&completed!=null&&
            SystemClock.elapsedRealtime()-completed<90000L;
        if(attempt==0) {
            shown=filterCatalogSearch(cached);
            updateList();
        }
        pendingSearch=()->{
            status.setText("Ищем полные версии…");
            searchIO.getQueue().clear();searchIO.execute(()->{
                if(gen!=generation)return;
                boolean visibilityChanged=refreshCatalogVisibility(api,false);
                if(gen!=generation)return;
                final JSONArray library=cachedOwnedTracks();
                final JSONArray own=filterCatalogSearch(matchingOwnTracks(text,library));
                if(attempt==0) {
                    JSONArray quick=rankOwnedSearch(concatTracks(own,cached),text,library);
                    final JSONArray localArtists=localArtistSuggestions(text,quick);
                    ui.post(()->{
                        if(gen==generation&&screen.equals("Поиск")) {
                            shown=quick;updateList();
                            showArtistStrip(localArtists);
                            if(fresh&&!visibilityChanged)status.setText("");
                        }
                    });
                }
                if(fresh&&!visibilityChanged)return;
                try {
                    if(gen!=generation)return;
                    if(attempt==0&&!user.isEmpty()) {
                        // Do not block audio-track search while the artist directory responds.
                        artistSearchIO.getQueue().clear();artistSearchIO.execute(()->{
                            if(gen!=generation||isDestroyed())return;
                            try {
                                JSONObject artistData=api.request("api/artists?q="+java.net.URLEncoder.encode(text,"UTF-8")+"&limit=16");
                                JSONArray serverArtists=artistData.optJSONArray("artists");
                                if(serverArtists!=null&&serverArtists.length()>0) {
                                    final JSONArray verified = verifyDirectoryArtists(serverArtists);
                                    ui.post(()->{if(gen==generation&&screen.equals("Поиск"))
                                        showArtistStrip(verified);});
                                }
                            } catch(Exception ignored) { /* Older server: keep local suggestions. */ }
                        });
                    }
                    if(gen!=generation)return;
                    String encoded=java.net.URLEncoder.encode(text,"UTF-8");
                    JSONArray indexedTracks=null;
                    if(attempt==0&&!user.isEmpty()){
                        try {
                            JSONObject indexed=api.fastSearch("api/search/fast?q="+encoded);
                            if(gen!=generation)return;
                            indexedTracks=indexed.optJSONArray("tracks");
                            final JSONArray instant=rankOwnedSearch(concatTracks(own,indexedTracks),text,library);
                            final JSONArray instantArtists=localArtistSuggestions(text,instant);
                            final boolean complete=false; // Fast index is only an immediate preview.
                            ui.post(()->{
                                if(gen!=generation||!screen.equals("Поиск"))return;
                                if(instant.length()>0){shown=instant;updateList();showArtistStrip(instantArtists);}
                                if(complete){searchCache.put(cacheKey,instant);searchCompletedAt.put(cacheKey,SystemClock.elapsedRealtime());status.setText("");}
                                else if(instant.length()>0)status.setText("Ищем ещё треки…");
                            });
                            if(complete)return;
                        }catch(Exception ignored){if(gen!=generation)return;}
                    }
                    if(gen!=generation)return;
                    java.util.LinkedHashMap<String,JSONObject> pool=new java.util.LinkedHashMap<>();
                    mergeSearchRows(pool,concatTracks(own,cached,indexedTracks));
                    SearchRequestPlan plan=new SearchRequestPlan(RecommendationOrder.searchQueries(text));
                    JSONArray visible=rankOwnedSearch(new JSONArray(pool.values()),text,library);
                    SearchRequestPlan.Request request;
                    while((request=plan.next(SystemClock.elapsedRealtime()))!=null){
                        if(gen!=generation)return;
                        long until=SystemClock.elapsedRealtime()+request.delay;
                        while(gen==generation&&SystemClock.elapsedRealtime()<until)Thread.sleep(100);
                        if(gen!=generation)return;
                        JSONObject response;
                        try{
                            response=api.search("api/tracks?q="+java.net.URLEncoder.encode(request.query,"UTF-8")+"&provider="+request.provider);
                        }catch(Exception failed){
                            if(gen!=generation)return;
                            plan.failed(request,SystemClock.elapsedRealtime());
                            android.util.Log.d("NightwellMusic","Track search request failed: "+failed.getClass().getSimpleName());
                            continue;
                        }
                        if(gen!=generation)return;
                        JSONArray incoming=response.optJSONArray("tracks");
                        boolean pending=response.optBoolean("search_pending"),limited=response.optBoolean("search_limited");
                        plan.received(request,pending||limited,hasStrongSearchMatch(incoming,text),
                            response.optLong("search_retry_after",2)*1000,SystemClock.elapsedRealtime());
                        if(mergeSearchRows(pool,incoming)){
                            JSONArray updated=rankOwnedSearch(new JSONArray(pool.values()),text,library);
                            if(!updated.toString().equals(visible.toString())){
                                visible=updated;
                                final JSONArray shownResult=visible,artists=localArtistSuggestions(text,visible);
                                ui.post(()->{if(gen==generation&&screen.equals("Поиск")){
                                    shown=shownResult;updateList();showArtistStrip(artists);status.setText("Ищем ещё треки…");
                                }});
                            }
                        }
                    }
                    final JSONArray remote=visible;
                    final JSONArray remoteArtists=localArtistSuggestions(text,remote);
                    final boolean complete=plan.isComplete();
                    ui.post(()->{
                        if(gen!=generation||!screen.equals("Поиск"))return;
                        if(!shown.toString().equals(remote.toString())){shown=remote;updateList();}
                        showArtistStrip(remoteArtists);
                        if(complete){searchCache.put(cacheKey,remote);searchCompletedAt.put(cacheKey,SystemClock.elapsedRealtime());}
                        status.setText(complete?(remote.length()==0?"Совпадений пока нет":""):"Не все источники завершили поиск. Можно повторить запрос");
                    });
                }catch(Exception ex){
                    ui.post(()->{if(gen==generation)status.setText(friendly(ex));});
                }
            });
        };
        ui.postDelayed(pendingSearch,attempt==0?150:0);
    }


    private java.util.List<String> splitArtistNames(String raw) {
        if(!ArtistAttribution.isKnown(raw))return new java.util.ArrayList<>();
        java.util.LinkedHashMap<String,String> artists=new java.util.LinkedHashMap<>();
        if(raw==null)return new java.util.ArrayList<>();
        String prepared=raw.replaceAll("(?i)[(\\[]\\s*(?:feat\\.?|ft\\.?|featuring)\\s+",", ")
            .replaceAll("(?i)\\s+(?:feat\\.?|ft\\.?|featuring|&|×|x)\\s+",", ")
            .replaceAll("[)\\]]","");
        for(String token:prepared.split(",")) {
            String name=token.trim(),key=RecommendationOrder.key(name);
            if(!key.isEmpty()&&!artists.containsKey(key)&&name.length()<160)artists.put(key,name);
            if(artists.size()>=10)break;
        }
        return new java.util.ArrayList<>(artists.values());
    }

    private boolean trackByArtist(JSONObject track,String name) {
        if(track==null)return false;
        String wanted=RecommendationOrder.key(name);
        for(String artist:splitArtistNames(track.optString("artist"))) {
            if(wanted.equals(RecommendationOrder.key(artist)))return true;
        }
        return false;
    }

    private JSONArray localArtistSuggestions(String query,JSONArray tracks) {
        java.util.LinkedHashMap<String,JSONObject> found=new java.util.LinkedHashMap<>();
        String q=RecommendationOrder.key(query);
        if(q.length()<2)return new JSONArray();
        for(int i=0;i<tracks.length()&&found.size()<12;i++) {
            JSONObject track=tracks.optJSONObject(i);
            if(track==null)continue;
            for(String name:splitArtistNames(track.optString("artist"))) {
                String key=RecommendationOrder.key(name);
                if(key.contains(q)&&!found.containsKey(key)) {
                    JSONObject item=new JSONObject();
                    try{item.put("id",key).put("name",name);}catch(JSONException ignored){}
                    found.put(key,item);
                }
            }
        }
        JSONArray values=new JSONArray();for(JSONObject value:found.values())values.put(value);
        return values;
    }

    private JSONArray verifyDirectoryArtists(JSONArray candidates){
        // Called from the IO executor, never from the main/UI thread.
        java.util.HashSet<String> known=new java.util.HashSet<>();
        for(JSONArray list:new JSONArray[]{shown,catalog}){
            if(list==null)continue;
            for(int i=0;i<Math.min(list.length(),2500);i++){
                JSONObject track=list.optJSONObject(i);
                if(track==null)continue;
                for(String artist:splitArtistNames(track.optString("artist")))
                    known.add(RecommendationOrder.key(artist));
            }
        }
        JSONArray verified=new JSONArray();
        for(int i=0;i<Math.min(candidates.length(),16);i++){
            JSONObject candidate=candidates.optJSONObject(i);
            if(candidate==null)continue;
            if("nightwell".equals(candidate.optString("source"))&&
               !known.contains(RecommendationOrder.key(candidate.optString("name"))))continue;
            verified.put(candidate);
        }
        return verified;
    }

    private void showArtistStrip(JSONArray artists) {
        if(artistStrip==null||!screen.equals("Поиск"))return;
        artistStrip.removeAllViews();
        if(artists==null||artists.length()==0)return;
        TextView heading=text("Исполнители",15);
        heading.setPadding(dp(2),dp(12),0,dp(8));
        artistStrip.addView(heading);
        HorizontalScrollView scroll=new HorizontalScrollView(this);
        scroll.setHorizontalScrollBarEnabled(false);
        LinearLayout row=row();row.setGravity(Gravity.CENTER_VERTICAL);
        for(int i=0;i<Math.min(16,artists.length());i++) {
            JSONObject item=artists.optJSONObject(i);
            if(item==null)continue;
            String name=item.optString("name").trim(),url=item.optString("image_url");
            if(!ArtistAttribution.isKnown(name))continue;
            // Older artist-directory APIs can list remote posting accounts. Never expose
            // such a directory entry unless a normalized track really credits that name.
            LinearLayout chip=row();chip.setGravity(Gravity.CENTER_VERTICAL);
            chip.setPadding(dp(10),dp(6),dp(12),dp(6));
            chip.setBackground(touchSurface(0x20ffffff,24));
            TextView initial=text(name.substring(0,1).toUpperCase(java.util.Locale.ROOT),14);
            initial.setGravity(Gravity.CENTER);
            initial.setBackground(touchSurface(0x6635353c,14));
            chip.addView(initial,new LinearLayout.LayoutParams(dp(30),dp(30)));
            if(artworkCache!=null) {
                FrameLayout avatar=new FrameLayout(this);
                GradientDrawable shape=new GradientDrawable();shape.setColor(0xff18191d);shape.setCornerRadius(dp(15));
                avatar.setBackground(shape);avatar.setClipToOutline(true);
                chip.removeView(initial);initial.setBackgroundColor(Color.TRANSPARENT);
                avatar.addView(initial,new FrameLayout.LayoutParams(-1,-1));
                ImageView image=new ImageView(this);image.setScaleType(ImageView.ScaleType.CENTER_CROP);
                avatar.addView(image,new FrameLayout.LayoutParams(-1,-1));
                chip.addView(avatar,new LinearLayout.LayoutParams(dp(30),dp(30)));
                artworkCache.loadArtistByName(image,name,url,api,user);
            }
            TextView label=marqueeText(name,13);label.setMaxWidth(dp(145));
            LinearLayout labels=column();labels.setPadding(dp(8),0,0,0);labels.addView(label);if(item.has("track_count")&&!item.isNull("track_count")){TextView count=text(item.optInt("track_count")+" треков",10);count.setTextColor(0x99ffffff);labels.addView(count);}chip.addView(labels);
            chip.setOnClickListener(v->openArtistProfile(name));
            LinearLayout.LayoutParams params=new LinearLayout.LayoutParams(-2,dp(42));
            params.rightMargin=dp(8);
            row.addView(chip,params);
        }
        scroll.addView(row);
        artistStrip.addView(scroll);
    }

    private String savedArtistKey(){return origin+"|"+(user.isEmpty()?"device":user);}
    private ArrayList<String> savedArtists(){
        ArrayList<String> result=new ArrayList<>();
        try{JSONArray values=new JSONArray(getSharedPreferences("saved-artists",MODE_PRIVATE).getString(savedArtistKey(),"[]"));
            for(int i=0;i<values.length();i++){String name=values.optString(i);if(!name.isEmpty())result.add(name);}
        }catch(Exception ignored){}
        return result;
    }
    private boolean artistSaved(String name){
        for(String item:savedArtists())if(RecommendationOrder.key(item).equals(RecommendationOrder.key(name)))return true;
        return false;
    }
    private void toggleSavedArtist(String name){
        ArrayList<String> values=savedArtists();
        if(!values.removeIf(item->RecommendationOrder.key(item).equals(RecommendationOrder.key(name))))values.add(0,name);
        getSharedPreferences("saved-artists",MODE_PRIVATE).edit().putString(savedArtistKey(),new JSONArray(values).toString()).apply();
        if(!full&&"Медиатека".equals(screen))showScreen();
    }
    private int[] artistBackground(){
        switch(appearanceTheme()){
            case "vice":return new int[]{0xff241238,0xff10091c,0xff000000};
            case "winter":return new int[]{0xff10241d,0xff091511,0xff000000};
            case "terminal":return NightwellMaterial.sheetColors(this);
            default:return new int[]{0xff090b10,0xff000000,0xff000000};
        }
    }
    private void showSavedArtists(){
        LinearLayout content=column();content.setPadding(dp(18),dp(10),dp(18),dp(20));
        content.setBackground(NightwellMaterial.shape(this,artistBackground(),0));
        ArrayList<String> values=savedArtists();
        if(values.isEmpty()){TextView hint=text("Добавь исполнителя на его странице.",15);hint.setTextColor(0x99ffffff);hint.setPadding(0,dp(22),0,dp(22));content.addView(hint);}
        for(int i=0;i<values.size();i+=2){
            LinearLayout pair=row();pair.setGravity(Gravity.TOP);
            for(int j=i;j<Math.min(i+2,values.size());j++){
                String name=values.get(j);LinearLayout card=column();
                FrameLayout imageFrame=new FrameLayout(this){
                    @Override protected void onMeasure(int w,int h){
                        int width=View.MeasureSpec.getSize(w);
                        super.onMeasure(w,View.MeasureSpec.makeMeasureSpec(width,View.MeasureSpec.EXACTLY));
                    }
                };
                GradientDrawable shape=new GradientDrawable();shape.setColor(0xff14161a);shape.setCornerRadius(dp(18));
                imageFrame.setBackground(shape);imageFrame.setClipToOutline(true);
                TextView initial=text(name.substring(0,1).toUpperCase(Locale.ROOT),42);initial.setGravity(Gravity.CENTER);
                imageFrame.addView(initial,new FrameLayout.LayoutParams(-1,-1));
                ImageView image=new ImageView(this);image.setScaleType(ImageView.ScaleType.CENTER_CROP);
                imageFrame.addView(image,new FrameLayout.LayoutParams(-1,-1));
                card.addView(imageFrame,new LinearLayout.LayoutParams(-1,-2));
                TextView label=marqueeText(name,16);label.setTypeface(null,android.graphics.Typeface.BOLD);label.setPadding(0,dp(10),0,0);
                card.addView(label,new LinearLayout.LayoutParams(-1,-2));
                LinearLayout.LayoutParams p=new LinearLayout.LayoutParams(0,-2,1);p.setMargins(0,0,j==i?dp(16):0,dp(24));pair.addView(card,p);
                card.setOnClickListener(v->openArtistProfile(name));
                card.setOnLongClickListener(v->{new NightwellDialog.Builder(this).setTitle(name).setPositiveButton("Убрать из коллекции",(d,w)->{
                    toggleSavedArtist(name);if(content.getParent() instanceof ScrollView){View parent=(View)content.getParent();if(parent.getParent() instanceof ViewGroup){card.setVisibility(View.GONE);}}
                }).setNegativeButton("Отмена",null).show();return true;});
                if(artworkCache!=null)image.post(()->artworkCache.loadArtistByName(image,name,"",api,user));
            }
            if(i+1==values.size())pair.addView(new View(this),new LinearLayout.LayoutParams(0,1,1));
            content.addView(pair,new LinearLayout.LayoutParams(-1,-2));
        }
        ScrollView scroll=new ScrollView(this);scroll.setVerticalScrollBarEnabled(false);scroll.setFillViewport(true);scroll.addView(content);
        NightwellDialog dialog=new NightwellDialog.Builder(this).setTitle("Исполнители").setView(scroll).create().tall().artistSurface();
        dialog.show();
    }

    private void chooseArtist(String raw) {
        if(!ArtistAttribution.isKnown(raw))return;
        java.util.List<String> artists=splitArtistNames(raw);
        if(artists.isEmpty())return;
        if(artists.size()==1){openArtistProfile(artists.get(0));return;}
        NightwellDialog dialog=new NightwellDialog.Builder(this).setTitle("Выбери исполнителя")
            .setItems(artists.toArray(new String[0]),(d,index)->openArtistProfile(artists.get(index)))
            .create();
        styleSheet(dialog);dialog.show();
    }

    /** Artist profile owns the whole viewport, not a nested sheet. */
    private Dialog artistProfileWindow;

    private NativeIconButton artistControl(String symbol,String description,int size,int color,Runnable click){
        NativeIconButton button=new NativeIconButton(this);
        button.setText(symbol);button.setTextSize(size);button.setTextColor(color);
        button.setGravity(Gravity.CENTER);button.setContentDescription(description);
        button.setBackgroundColor(Color.TRANSPARENT);button.setOnClickListener(v->click.run());
        return button;
    }

    private LinearLayout artistAction(String symbol,String label,Runnable click){
        LinearLayout control=column();control.setGravity(Gravity.CENTER);
        NativeIconButton icon=artistControl(symbol,label,29,Color.WHITE,click);
        control.addView(icon,new LinearLayout.LayoutParams(dp(44),dp(40)));
        TextView caption=text(label,12);caption.setGravity(Gravity.CENTER);
        caption.setSingleLine(true);caption.setEllipsize(android.text.TextUtils.TruncateAt.END);
        caption.setAutoSizeTextTypeUniformWithConfiguration(9,12,1,android.util.TypedValue.COMPLEX_UNIT_SP);
        control.addView(caption,new LinearLayout.LayoutParams(-1,dp(22)));
        control.setOnClickListener(v->click.run());
        return control;
    }

    private void openArtistProfile(String name) {
        final String artistName=name.trim();
        if(artistName.isEmpty()||showDeviceLimitDialog())return;
        if(artistProfileWindow!=null)artistProfileWindow.dismiss();
        final Dialog dialog=new Dialog(this,android.R.style.Theme_Material_NoActionBar);
        artistProfileWindow=dialog;
        final String owner=user,server=origin;
        final NativeAPI client=api;
        dialog.setOnDismissListener(d->{if(artistProfileWindow==dialog)artistProfileWindow=null;});
        final int bg=0xff000000;
        FrameLayout root=new FrameLayout(this);root.setBackgroundColor(bg);
        root.setFocusableInTouchMode(true);
        ScrollView scroll=new ScrollView(this);
        scroll.setVerticalScrollBarEnabled(false);scroll.setFillViewport(true);scroll.setClipToPadding(false);
        LinearLayout content=column();content.setBackgroundColor(bg);
        scroll.addView(content,new ScrollView.LayoutParams(-1,-2));
        root.addView(scroll,new FrameLayout.LayoutParams(-1,-1));

        FrameLayout hero=new FrameLayout(this);
        hero.setBackground(NightwellMaterial.shape(this,artistBackground(),0));
        ImageView photo=new ImageView(this);photo.setScaleType(ImageView.ScaleType.CENTER_CROP);
        hero.addView(photo,new FrameLayout.LayoutParams(-1,-1));
        View shade=new View(this);
        shade.setBackground(new GradientDrawable(GradientDrawable.Orientation.TOP_BOTTOM,
            new int[]{0x08000000,0x08000000,0x18000000,0x99000000,bg}));
        hero.addView(shade,new FrameLayout.LayoutParams(-1,-1));
        LinearLayout meta=column();meta.setPadding(dp(20),0,dp(20),dp(18));
        TextView title=marqueeText(artistName,32);title.setTypeface(null,android.graphics.Typeface.BOLD);
        meta.addView(title,new LinearLayout.LayoutParams(-1,dp(88)));
        title.setGravity(Gravity.BOTTOM);
        TextView info=text("Обновляем каталог…",14);info.setTextColor(0xbbffffff);
        LinearLayout.LayoutParams ip=new LinearLayout.LayoutParams(-1,-2);ip.topMargin=dp(8);ip.bottomMargin=dp(14);meta.addView(info,ip);

        final JSONArray[] current={new JSONArray()};
        LinearLayout actions=row();actions.setGravity(Gravity.CENTER_VERTICAL);
        final Runnable toggleSave=()->toggleSavedArtist(artistName);
        final LinearLayout[] saveRef=new LinearLayout[1];
        Runnable saveAction=()->{
            toggleSave.run();
            if(saveRef[0]!=null){
                boolean saved=artistSaved(artistName);
                ((TextView)saveRef[0].getChildAt(0)).setText(saved?"♥":"♡");
                ((TextView)saveRef[0].getChildAt(0)).setContentDescription(saved?"Убрать из коллекции":"Добавить в коллекцию");
                ((TextView)saveRef[0].getChildAt(1)).setText(saved?"Добавлен":"Добавить");
            }
        };
        LinearLayout save=artistAction(artistSaved(artistName)?"♥":"♡",artistSaved(artistName)?"Добавлен":"Добавить",saveAction);saveRef[0]=save;
        Runnable shuffled=()->{
            ArrayList<JSONObject> items=new ArrayList<>();
            for(int i=0;i<current[0].length();i++){JSONObject t=current[0].optJSONObject(i);if(t!=null)items.add(t);}
            if(items.isEmpty())return;
            Collections.shuffle(items);dialog.dismiss();play(items.get(0),new JSONArray(items),false);
        };
        LinearLayout shuffle=artistAction("⇄","Перемешать",shuffled);
        actions.addView(save,new LinearLayout.LayoutParams(0,dp(66),1));
        actions.addView(shuffle,new LinearLayout.LayoutParams(0,dp(66),1));
        actions.addView(new View(this),new LinearLayout.LayoutParams(0,1,.55f));
        NativeIconButton playButton=artistControl("▶","Воспроизвести",30,Color.BLACK,()->{
            JSONObject first=current[0].optJSONObject(0);
            if(first!=null){dialog.dismiss();play(first,current[0],false);}
        });
        GradientDrawable playCircle=new GradientDrawable();playCircle.setColor(Color.WHITE);playCircle.setCornerRadius(dp(32));playButton.setBackground(playCircle);
        actions.addView(playButton,new LinearLayout.LayoutParams(dp(62),dp(62)));
        meta.addView(actions,new LinearLayout.LayoutParams(-1,dp(66)));
        hero.addView(meta,new FrameLayout.LayoutParams(-1,-2,Gravity.BOTTOM));
        int width=getResources().getDisplayMetrics().widthPixels;
        int heroHeight=Math.max(dp(410),Math.min(dp(510),width+dp(45)));
        content.addView(hero,new LinearLayout.LayoutParams(-1,heroHeight));

        LinearLayout trackSection=column();trackSection.setPadding(dp(20),dp(8),dp(20),dp(22));
        LinearLayout headingRow=row();
        TextView heading=text("Все треки",24);heading.setTypeface(null,android.graphics.Typeface.BOLD);
        headingRow.addView(heading,new LinearLayout.LayoutParams(0,-2,1));
        TextView count=text("",14);count.setTextColor(0x88ffffff);headingRow.addView(count);
        trackSection.addView(headingRow,new LinearLayout.LayoutParams(-1,-2));
        LinearLayout searchPill=row();searchPill.setGravity(Gravity.CENTER_VERTICAL);
        GradientDrawable pill=new GradientDrawable();pill.setColor(0x16ffffff);pill.setCornerRadius(dp(24));searchPill.setBackground(pill);
        NativeIconButton searchIcon=artistControl("⌕","Поиск по трекам",22,0xbbffffff,()->{});
        searchIcon.setClickable(false);
        searchPill.addView(searchIcon,new LinearLayout.LayoutParams(dp(42),dp(44)));
        EditText searchField=new EditText(this);searchField.setSingleLine(true);searchField.setHint("Найти трек");
        searchField.setTextColor(Color.WHITE);searchField.setHintTextColor(0x88ffffff);
        searchField.setTextSize(15);searchField.setBackgroundColor(Color.TRANSPARENT);searchField.setPadding(0,0,dp(12),0);
        searchField.setImeOptions(android.view.inputmethod.EditorInfo.IME_ACTION_SEARCH);
        searchPill.addView(searchField,new LinearLayout.LayoutParams(0,dp(44),1));
        LinearLayout.LayoutParams sp=new LinearLayout.LayoutParams(-1,dp(48));sp.topMargin=dp(12);sp.bottomMargin=dp(12);trackSection.addView(searchPill,sp);
        TextView feedback=text("",14);feedback.setTextColor(0x99ffffff);feedback.setPadding(dp(4),dp(12),dp(4),dp(12));feedback.setVisibility(View.GONE);
        trackSection.addView(feedback);
        LinearLayout songs=column();trackSection.addView(songs);
        content.addView(trackSection,new LinearLayout.LayoutParams(-1,-2));

        // A lightweight transparent scrim, never a separate blurred image.
        FrameLayout toolbar=new FrameLayout(this);
        View toolbarShade=new View(this);
        toolbarShade.setBackground(new GradientDrawable(GradientDrawable.Orientation.TOP_BOTTOM,
            new int[]{0x6b000000,0x38000000,0x00000000}));
        toolbar.addView(toolbarShade,new FrameLayout.LayoutParams(-1,-1));
        LinearLayout nav=row();nav.setGravity(Gravity.CENTER_VERTICAL);nav.setPadding(dp(10),0,dp(10),0);
        NativeIconButton back=artistControl("‹","Назад",28,Color.WHITE,dialog::dismiss);
        nav.addView(back,new LinearLayout.LayoutParams(dp(48),dp(48)));
        nav.addView(new View(this),new LinearLayout.LayoutParams(0,1,1));
        NativeIconButton more=artistControl("⋯","Действия с исполнителем",25,Color.WHITE,()->{
            String favorite=artistSaved(artistName)?"Убрать из коллекции":"Добавить в коллекцию";
            NightwellDialog menu=new NightwellDialog.Builder(this).setTitle(artistName)
                .setItems(new String[]{favorite,"Поделиться"},(d,index)->{
                    if(index==0)saveAction.run();
                    else{
                        Intent share=new Intent(Intent.ACTION_SEND);share.setType("text/plain");
                        share.putExtra(Intent.EXTRA_TEXT,artistName+" · Nightwell Music");
                        startActivity(Intent.createChooser(share,"Поделиться"));
                    }
                }).create();menu.show();
        });
        nav.addView(more,new LinearLayout.LayoutParams(dp(48),dp(48)));
        toolbar.addView(nav,new FrameLayout.LayoutParams(-1,dp(48),Gravity.BOTTOM));
        root.addView(toolbar,new FrameLayout.LayoutParams(-1,dp(76),Gravity.TOP));
        // Fade into a solid background only after the photo has scrolled away.
        scroll.setOnScrollChangeListener((view,xOffset,yOffset,oldX,oldY)->{
            float fraction=Math.max(0f,Math.min(1f,(yOffset-(hero.getHeight()-toolbar.getHeight()*2f))/Math.max(1f,toolbar.getHeight())));
            toolbar.setBackgroundColor(((int)(fraction*235))<<24);
        });

        Runnable render=()->{
            songs.removeAllViews();String needle=RecommendationOrder.key(searchField.getText().toString());
            int shownCount=0;
            for(int i=0;i<current[0].length();i++){
                JSONObject track=current[0].optJSONObject(i);if(track==null)continue;
                if(!needle.isEmpty()&&!RecommendationOrder.key(track.optString("title")).contains(needle))continue;
                shownCount++;
                LinearLayout line=row();line.setGravity(Gravity.CENTER_VERTICAL);line.setPadding(dp(9),dp(8),dp(6),dp(8));
                GradientDrawable rowShape=new GradientDrawable();rowShape.setColor(track.optString("id").equals(currentID)?0x21ffffff:0x0cffffff);rowShape.setCornerRadius(dp(16));line.setBackground(rowShape);
                ImageView cover=new ImageView(this);cover.setScaleType(ImageView.ScaleType.CENTER_CROP);
                GradientDrawable corners=new GradientDrawable();corners.setColor(0xff17191d);corners.setCornerRadius(dp(10));cover.setBackground(corners);cover.setClipToOutline(true);
                line.addView(cover,new LinearLayout.LayoutParams(dp(48),dp(48)));if(artworkCache!=null)artworkCache.load(cover,origin,track.optString("cover_url"));
                LinearLayout labels=column();labels.setPadding(dp(12),0,dp(6),0);
                TextView song=marqueeText(catalogDisplayTitle(track, ""),16);song.setTypeface(null,android.graphics.Typeface.BOLD);
                TextView artist=marqueeText(track.optString("artist"),13);artist.setTextColor(0x99ffffff);
                labels.addView(song);labels.addView(artist);line.addView(labels,new LinearLayout.LayoutParams(0,-2,1));
                NativeIconButton options=artistControl("⋯","Действия с треком",21,Color.WHITE,()->trackMenu(track));
                line.addView(options,new LinearLayout.LayoutParams(dp(42),dp(44)));
                LinearLayout.LayoutParams params=new LinearLayout.LayoutParams(-1,-2);params.bottomMargin=dp(6);
                line.setOnClickListener(v->{dialog.dismiss();play(track,current[0],false);});songs.addView(line,params);
            }
            count.setText(String.valueOf(current[0].length()));
            if(!needle.isEmpty()){feedback.setText(shownCount==0?"Ничего не найдено":"");feedback.setVisibility(shownCount==0?View.VISIBLE:View.GONE);}
            else if(current[0].length()>0)feedback.setVisibility(View.GONE);
            boolean ready=current[0].length()>0;playButton.setEnabled(ready);playButton.setAlpha(ready?1f:.45f);shuffle.setAlpha(ready?1f:.45f);
        };
        searchField.addTextChangedListener(new TextWatcher(){public void beforeTextChanged(CharSequence s,int start,int count,int after){}public void onTextChanged(CharSequence s,int start,int before,int count){render.run();}public void afterTextChanged(Editable s){}});

        // Render known tracks immediately, then merge exact artist matches from the server.
        LinkedHashMap<String,JSONObject> cached=new LinkedHashMap<>();
        for(JSONArray source:new JSONArray[]{catalog,shown,queue,favoriteTracks.visible(likes,catalog,queue,new JSONArray())}){
            if(source==null)continue;
            for(int i=0;i<source.length()&&cached.size()<250;i++){
                JSONObject track=source.optJSONObject(i);
                if(trackByArtist(track,artistName)&&!track.optString("id").isEmpty())cached.putIfAbsent(track.optString("id"),track);
            }
        }
        current[0]=new JSONArray(cached.values());
        if(current[0].length()>0)info.setText(libraryCount(current[0].length(),"трек","трека","треков")+" · Обновляем");
        render.run();
        dialog.setContentView(root);
        Window window=dialog.getWindow();
        if(window!=null){
            window.setBackgroundDrawableResource(android.R.color.black);
            window.clearFlags(WindowManager.LayoutParams.FLAG_DIM_BEHIND);
            window.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE|WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_HIDDEN);
            window.setStatusBarColor(Color.TRANSPARENT);window.setNavigationBarColor(Color.BLACK);
            if(Build.VERSION.SDK_INT>=30)window.setDecorFitsSystemWindows(false);
            else window.getDecorView().setSystemUiVisibility(View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN|View.SYSTEM_UI_FLAG_LAYOUT_STABLE);
        }
        root.setOnApplyWindowInsetsListener((view,insets)->{
            int top,bottom,left,right;
            if(Build.VERSION.SDK_INT>=30){
                android.graphics.Insets bars=insets.getInsets(WindowInsets.Type.systemBars()|WindowInsets.Type.displayCutout());
                top=bars.top;bottom=Math.max(bars.bottom,insets.getInsets(WindowInsets.Type.ime()).bottom);left=bars.left;right=bars.right;
            }else{top=insets.getSystemWindowInsetTop();bottom=insets.getSystemWindowInsetBottom();left=insets.getSystemWindowInsetLeft();right=insets.getSystemWindowInsetRight();}
            FrameLayout.LayoutParams tp=(FrameLayout.LayoutParams)toolbar.getLayoutParams();tp.height=top+dp(48);toolbar.setLayoutParams(tp);
            nav.setPadding(dp(10)+left,0,dp(10)+right,0);
            int headerHeight=top+dp(48);
            LinearLayout.LayoutParams heroFrame=(LinearLayout.LayoutParams)hero.getLayoutParams();
            int totalHeroHeight=heroHeight+headerHeight;
            if(heroFrame.height!=totalHeroHeight){heroFrame.height=totalHeroHeight;hero.setLayoutParams(heroFrame);}
            scroll.setPadding(left,0,right,bottom);
            return insets;
        });
        dialog.show();
        if(window!=null){window.setLayout(-1,-1);if(Build.VERSION.SDK_INT>=30&&window.getInsetsController()!=null)window.getInsetsController().setSystemBarsAppearance(0,WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS|WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS);}
        root.requestFocus();root.requestApplyInsets();
        if(artworkCache!=null)photo.post(()->{if(dialog.isShowing())artworkCache.loadArtistByName(photo,artistName,"",client,owner);});
        if(smokeMode){info.setText(libraryCount(current[0].length(),"трек","трека","треков"));return;}
        io.execute(()->{
            JSONObject profile=null;JSONArray candidates=null;Exception failure=null;
            try{
                String encoded=java.net.URLEncoder.encode(artistName,"UTF-8");
                try{profile=client.request("api/artists/profile?name="+encoded);candidates=profile.optJSONArray("tracks");}
                catch(Exception ex){if(deviceLimitError(ex))throw ex;}
                boolean credited=false;
                if(candidates!=null)for(int i=0;i<candidates.length();i++)if(trackByArtist(candidates.optJSONObject(i),artistName)){credited=true;break;}
                if(!credited){
                    profile=null;candidates=client.request("api/tracks?q="+encoded).optJSONArray("tracks");
                }
            }catch(Exception ex){failure=ex;}
            LinkedHashMap<String,JSONObject> merged=new LinkedHashMap<>();
            if(candidates!=null)for(int i=0;i<candidates.length()&&merged.size()<250;i++){
                JSONObject track=candidates.optJSONObject(i);
                if(trackByArtist(track,artistName)&&!track.optString("id").isEmpty())merged.put(track.optString("id"),track);
            }
            for(Map.Entry<String,JSONObject> entry:cached.entrySet())if(merged.size()<250)merged.putIfAbsent(entry.getKey(),entry.getValue());
            final JSONArray finalTracks=new JSONArray(merged.values());final JSONObject finalProfile=profile;final Exception error=failure;
            ui.post(()->{
                if(!dialog.isShowing()||isDestroyed()||!owner.equals(user)||!server.equals(origin)||client!=api)return;
                if(error!=null&&deviceLimitError(error)){dialog.dismiss();markDeviceLimit(friendly(error));showDeviceLimitDialog();return;}
                JSONObject artist=finalProfile==null?null:finalProfile.optJSONObject("artist");
                if(artist!=null&&artworkCache!=null)artworkCache.loadArtistByName(photo,artistName,artist.optString("image_url"),client,owner);
                current[0]=finalTracks;
                info.setText(libraryCount(finalTracks.length(),"трек","трека","треков"));
                render.run();
                if(error!=null||finalTracks.length()==0){
                    feedback.setText(error!=null?"Не удалось обновить каталог. Нажми, чтобы повторить.":"Треки пока не найдены.");
                    feedback.setVisibility(View.VISIBLE);
                    if(error!=null)feedback.setOnClickListener(v->openArtistProfile(artistName));
                }
            });
        });
    }

    void play(JSONObject track,JSONArray tracks,boolean wave){
        play(track,tracks,wave,new JSONArray());
    }
    void play(JSONObject track,JSONArray tracks,boolean wave,JSONArray seedArtists){play(track,tracks,wave,seedArtists,false);}
    void play(JSONObject track,JSONArray tracks,boolean wave,JSONArray seedArtists,boolean holiday){if(track==null)return;if(!ChildPlaybackPolicy.read(this).allows(origin,user,track.optString("id"))){status.setText("Трек не одобрен в детском режиме.");return;}if(user.isEmpty()&&!track.optBoolean("_offline")){auth();return;}if(playback==null){status.setText("Аудиоплеер запускается. Повтори через секунду.");return;}try{cancelMix();final String owner=user,server=origin;final PlaybackService service=playback;final String loading="Подготавливаем очередь…";
            String request=new JSONObject().put("id",track.getString("id")).put("queue",CatalogSyncCache.merge(tracks,currentCatalogRecords())).put("origin",origin).put("account",user.isEmpty()?"device":user).put("wave",wave).put("holiday_wave",holiday).put("wave_seed_artists",seedArtists).put("wave_preferences",WaveSettings.read(this,origin,user).json()).toString();
            service.prepareAsync(request,result->{if(isDestroyed()||service!=playback||!owner.equals(user)||!server.equals(origin))return;if(result==null){if(loading.contentEquals(status.getText()))status.setText("");return;}if(!result.isEmpty()){status.setText(result);return;}status.setText("");updatePlayback();publishLive(true);});
            status.setText(loading);
        }catch(Exception ex){status.setText(friendly(ex));}}
    void toggle(){cancelMix();if(playback!=null){if(playback.player.getPlayWhenReady())playback.pause();else playback.play();updatePlayback();if(liveOwner)publishLive(false);}}
    private long lastPrevious;private String previousID="";
    void nextTrack(){trackTransitionDirection=1;cancelMix();if(playback!=null){playback.requestPreparedNext();updatePlayback();}}
    void previous(){trackTransitionDirection=-1;cancelMix();if(playback==null)return;long now=SystemClock.uptimeMillis();boolean restart=playback.player.getCurrentPosition()>3000&&!(currentID.equals(previousID)&&now-lastPrevious<3000);if(restart){previousID=currentID;lastPrevious=now;}else previousID="";playback.requestPrevious(restart);updatePlayback();}
    void waveSettings(){
        if(user.isEmpty()){auth();return;}
        final String account=user;
        WaveSettings draft=WaveSettings.read(this,origin,account);
        LinearLayout panel=column();panel.setPadding(dp(20),dp(10),dp(20),dp(14));
        TextView hint=text("Выбери, что хочется услышать сейчас",15);hint.setTextColor(0xffd0d0d0);hint.setTypeface(android.graphics.Typeface.DEFAULT,android.graphics.Typeface.BOLD);panel.addView(hint);
        TextView caption=text("Свайпни вверх на главном экране, чтобы настроить подборку.",13);caption.setTextColor(0xff9ea6b9);caption.setPadding(0,dp(4),0,dp(8));panel.addView(caption);
        final Runnable[] render={null};
        render[0]=()->{
            while(panel.getChildCount()>2)panel.removeViewAt(2);
            LinearLayout holidayCard=row();holidayCard.setGravity(Gravity.CENTER_VERTICAL);holidayCard.setPadding(dp(13),dp(13),dp(13),dp(13));
            GradientDrawable holidayFill=new GradientDrawable();holidayFill.setColor(draft.holiday?0x20ffffff:0x0dffffff);holidayFill.setCornerRadius(dp(22));holidayFill.setStroke(dp(1),draft.holiday?NightwellMaterial.accent(this):0x20ffffff);holidayCard.setBackground(holidayFill);
            TextView snow=text("❄",25);snow.setGravity(Gravity.CENTER);snow.setTextColor(NightwellMaterial.accent(this));holidayCard.addView(snow,new LinearLayout.LayoutParams(dp(44),dp(44)));
            LinearLayout holidayLabels=column();TextView holidayTitle=text("Новогодняя подборка",16);holidayTitle.setTypeface(android.graphics.Typeface.DEFAULT,android.graphics.Typeface.BOLD);holidayLabels.addView(holidayTitle);TextView holidayDetail=text("Только новогодние и рождественские треки",12);holidayDetail.setTextColor(0xffaaaaaa);holidayDetail.setPadding(0,dp(4),0,0);holidayLabels.addView(holidayDetail);
            LinearLayout.LayoutParams holidayLabelsParams=new LinearLayout.LayoutParams(0,-2,1);holidayLabelsParams.setMargins(dp(10),0,dp(8),0);holidayCard.addView(holidayLabels,holidayLabelsParams);
            TextView holidayCheck=text(draft.holiday?"●":"○",24);holidayCheck.setTextColor(draft.holiday?NightwellMaterial.accent(this):0x59ffffff);holidayCard.addView(holidayCheck,new LinearLayout.LayoutParams(dp(26),-2));holidayCard.setSelected(draft.holiday);holidayCard.setContentDescription("Новогодняя подборка, "+(draft.holiday?"включена":"выключена"));holidayCard.setOnClickListener(v->{draft.holiday=!draft.holiday;render[0].run();});panel.addView(holidayCard,new LinearLayout.LayoutParams(-1,-2));
            if(draft.holiday)return;
            for(int group=0;group<3;group++){
                final int section=group;TextView title=text(WaveSettings.TITLES[group],15);title.setTypeface(android.graphics.Typeface.DEFAULT,android.graphics.Typeface.BOLD);title.setTextColor(0xfff2f2f6);title.setPadding(0,dp(10),0,dp(5));panel.addView(title);
                for(int start=0;start<WaveSettings.VALUES[group].length;start+=2){LinearLayout line=row();
                    for(int option=start;option<Math.min(start+2,WaveSettings.VALUES[group].length);option++){
                        final int choice=option;boolean checked=draft.selected[section]==choice;
                        TextView chip=action((checked?"✓  ":"")+WaveSettings.LABELS[section][choice],()->{draft.selected[section]=choice;render[0].run();});
                        chip.setTextSize(13);chip.setTextColor(checked?0xff201914:0xfff0e7f7);GradientDrawable chipFill=new GradientDrawable();chipFill.setCornerRadius(dp(24));chipFill.setColor(checked?0xffeeeeee:0xaa282c35);chipFill.setStroke(dp(1),checked?0x4dfff0d0:0x20ffffff);chip.setBackground(chipFill);chip.setSelected(checked);
                        LinearLayout.LayoutParams params=new LinearLayout.LayoutParams(0,dp(44),1);params.setMargins(dp(3),dp(3),dp(3),dp(3));line.addView(chip,params);
                    }panel.addView(line);
                }
            }
            TextView note=text("Настроение и язык определяются по описанию треков и могут совпадать не точно.",12);note.setTextColor(0xffaaaaaa);note.setPadding(0,dp(8),0,0);panel.addView(note);
        };render[0].run();
        android.widget.ScrollView scroll=new android.widget.ScrollView(this);scroll.addView(panel);
        NightwellDialog dialog=new NightwellDialog.Builder(this).setTitle("Настроить подборку").setView(scroll).setPositiveButton("Применить",null).setNeutralButton("Сбросить",null).setNegativeButton("Отмена",null).create();
        styleSheet(dialog);dialog.show();
        dialog.getButton(NightwellDialog.BUTTON_NEUTRAL).setOnClickListener(v->{java.util.Arrays.fill(draft.selected,0);draft.holiday=false;render[0].run();});
        dialog.getButton(NightwellDialog.BUTTON_POSITIVE).setOnClickListener(v->{
            if(draft.holiday||!hasNetwork()){
                if(!account.equals(user)||isDestroyed())return;
                WaveSettings previous=WaveSettings.read(this,origin,account);
                cancelMix();draft.save(this,origin,account);dialog.dismiss();wave(previous);return;
            }
            dialog.getButton(NightwellDialog.BUTTON_POSITIVE).setEnabled(false);
            task(()->{try{JSONObject result=api.request("api/wave-options");if(result.optInt("version")<1)throw new java.io.IOException();return result;}catch(Exception error){ui.post(()->{if(dialog.isShowing())dialog.getButton(NightwellDialog.BUTTON_POSITIVE).setEnabled(true);});throw new java.io.IOException("Для настроек подборки нужно обновить сервер Nightwell Music.");}},value->{
                if(!account.equals(user)||isDestroyed())return;
                cancelMix();draft.save(this,origin,account);dialog.dismiss();wave();
            });
        });
    }
    void cancelMix(){waveRequest.cancel();mixing=false;}
    void wave(){wave(null);}
    private void wave(WaveSettings previous){
        if(showDeviceLimitDialog())return;
        if(ChildPlaybackPolicy.read(this).enabled){status.setText("Подборка недоступна в детском режиме. Выбери одобренный трек.");return;}
        if(mixing)return;if(user.isEmpty()){auth();return;}
        final NativeAPI client=new NativeAPI(this,origin);
        final long ticket=waveRequest.start(client::close);
        final String account=user,playingID=currentID;
        final WaveSettings settings=WaveSettings.read(this,origin,account);
        final java.util.Set<String> hidden=hiddenRecommendations();
        hidden.addAll(SkipFeedback.recentIDs(this,origin,account));
        final java.util.Set<String> blockedArtists=hiddenArtists();
        mixing=true;status.setText(settings.holiday?"Подбираем новогодние треки…":"Подбираем…");
        final java.util.LinkedHashSet<String> excluded=new java.util.LinkedHashSet<>(mixRecent);
        for(int i=0;i<Math.min(8,queue.length());i++)excluded.add(queue.optJSONObject(i).optString("id"));
        if(!playingID.isEmpty())excluded.add(playingID);
        java.util.List<String> hiddenForServer=new java.util.ArrayList<>(hidden);
        java.util.Collections.sort(hiddenForServer);
        for(int i=0;i<Math.min(hiddenForServer.size(),80);i++)excluded.add(hiddenForServer.get(i));
        final java.util.Set<String> recentForRank=new java.util.HashSet<>(mixRecent);
        waveIO.execute(()->{
            try{
                if(!waveRequest.pending(ticket))return;
                refreshCatalogVisibility(client,true);
                if(!waveRequest.pending(ticket)||!account.equals(user))return;
                hidden.addAll(catalogHidden("recommendations"));
                JSONArray raw;
                if(settings.holiday){
                    Set<String> banned=new HashSet<>(hidden);banned.add(playingID);
                    raw=HolidayWave.candidates(this,origin,account,client,concatTracks(catalog,cachedOwnedTracks(),queue),banned,blockedArtists,()->waveRequest.pending(ticket));
                }else{
                    String nonce=UUID.randomUUID().toString();
                    JSONObject value=client.search("api/wave?mix="+nonce+settings.query()+"&exclude="+java.net.URLEncoder.encode(limitedExclusions(excluded),"UTF-8"));
                    raw=value.optJSONArray("tracks");
                    if((raw==null||raw.length()==0)&&!playingID.isEmpty())raw=client.search("api/wave?mix="+nonce+settings.query()+"&exclude="+playingID).optJSONArray("tracks");
                }
                final JSONArray fresh=new JSONArray();
                if(raw!=null)for(int i=0;i<raw.length();i++){JSONObject item=raw.optJSONObject(i);if(item!=null&&(!settings.holiday||HolidayWave.matches(item))&&!playingID.equals(item.optString("id"))&&!hidden.contains(item.optString("id")))fresh.put(item);}
                // Sort and deduplicate on the recommendation worker.
                final JSONArray ordered=new JSONArray();
                if(fresh.length()>0){
                    java.util.List<JSONObject> candidates=new java.util.ArrayList<>();
                    for(int i=0;i<fresh.length();i++)candidates.add(fresh.optJSONObject(i));
                    for(JSONObject track:RecommendationOrder.arrange(
                            candidates,recentForRank,hidden,blockedArtists,playingID,
                            t->t.optString("id"),t->t.optString("title"),t->t.optString("artist")))
                        ordered.put(track);
                }
                ui.post(()->{
                    if(isDestroyed()||!waveRequest.complete(ticket))return;
                    mixing=false;
                    if(!account.equals(user))return;
                    if(ordered.length()>0){
                        status.setText("");play(ordered.optJSONObject(0),ordered,true,new JSONArray(),settings.holiday);
                    }else if(settings.holiday){if(previous!=null)previous.save(this,origin,account);status.setText(HolidayWave.online(this)?"Новогодние треки пока не найдены. Попробуй ещё раз.":"Нет скачанных новогодних треков.");}
                    else status.setText(fresh.length()>0
                        ?"Все найденные треки скрыты фильтрами рекомендаций."
                        :"Новых треков пока нет. Попробуй чуть позже.");
                });
            }catch(Exception e){ui.post(()->{if(isDestroyed()||!waveRequest.complete(ticket))return;mixing=false;if(!account.equals(user))return;if(settings.holiday&&previous!=null)previous.save(this,origin,account);status.setText(friendly(e));});}
            finally{client.close();}
        });
    }

    void setLabel(TextView view,String value){if(view!=null&&!android.text.TextUtils.equals(view.getText(),value))view.setText(value);}
    void updatePlayback(){if(smokeMode||playback==null)return;try{JSONObject state=new JSONObject(playback.snapshot(false));String next=state.optString("id");boolean trackChanged=!currentID.equals(next);boolean queueChanged=trackChanged||queue==null||queue.length()!=state.optInt("queueCount")||displayedQueueRevision!=playback.queueRevision();if(queueChanged){queue=new JSONObject(playback.snapshot(true)).optJSONArray("queueTracks");displayedQueueRevision=playback.queueRevision();}if(queue==null)queue=new JSONArray();
        if(queueChanged&&!user.isEmpty()&&!smokeMode){
            if(favoriteTracks.rememberLikedAndCount(queue,likes)>0)saveFavoriteIndex();
        }
        JSONObject t=null;if(queueChanged){for(int i=0;i<queue.length();i++){JSONObject item=queue.optJSONObject(i);if(item!=null&&next.equals(item.optString("id"))){t=item;break;}}setLabel(miniTitle,t==null?"Выбери трек":t.optString("title"));if(miniExplicit!=null)miniExplicit.setVisibility(t!=null&&t.optBoolean("explicit",false)?View.VISIBLE:View.GONE);setLabel(miniArtist,t==null?"Nightwell Music":t.optString("artist"));}if(miniLike!=null){miniLike.setVisibility(next.isEmpty()?View.GONE:View.VISIBLE);miniLike.setContentDescription(likes.contains(next)?"Убрать из избранного":"В избранное");}if(miniProgressRing!=null){
        boolean pending=state.optBoolean("nextPreparing");
        boolean buffering=state.optBoolean("buffering");
        miniProgressRing.setPlaybackState(
            state.optDouble("position")/Math.max(1,state.optDouble("duration")),
            state.optDouble("bufferFraction"),pending,
            state.optDouble("preparationFraction"),buffering);
        miniPlay.setContentDescription(pending?
            (state.optDouble("preparationFraction")>.008?
                "Подготовка следующего трека, загружено "+
                    (int)Math.round(state.optDouble("preparationFraction")*100)+"%":
                "Подготовка следующего трека"):
            buffering?"Подготовка аудио":
                (state.optBoolean("playing")?"Пауза":"Воспроизвести"));
    }setLabel(miniPlay,state.optBoolean("playing")?"Ⅱ":"▶");if(homePlay!=null)setLabel(homePlay,state.optBoolean("playing")?"Ⅱ":"▶");if(fullPlay!=null)setLabel(fullPlay,state.optBoolean("playing")?"Ⅱ":"▶");if(artworkGlow!=null)artworkGlow.playing(state.optBoolean("playing"));if(trackChanged){boolean swipeTransition=(miniSwipe!=null&&miniSwipe.isCommitting())||(fullSwipe!=null&&fullSwipe.isCommitting());if(miniSwipe!=null)miniSwipe.resetForTrackChange();if(fullSwipe!=null)fullSwipe.resetForTrackChange();currentID=next;updateCoverBackdrop();refreshFavoriteButtons();if(!next.isEmpty()){rememberRecent(next);checkTrackAudioQuality(t);}activeLyrics=null;homeLine="";homeWord=-2;homeKineticSpans.clear();if(homeLyric!=null)homeLyric.setText("");loadMiniCover(t);fetchLyricsAndPreload();if(!swipeTransition)animateTrackTransition();updateList();if(full)openPlayer();}if(seek!=null&&!seek.isPressed()){int duration=(int)Math.max(1,state.optDouble("duration"));if(seek.getMax()!=duration)seek.setMax(duration);int progress=(int)state.optDouble("position");if(seek.getProgress()!=progress)seek.setProgress(progress);seek.setSecondaryProgress((int)(duration*state.optDouble("bufferFraction")));if(seek instanceof PreparingSeekBar)((PreparingSeekBar)seek).setPreparation(state.optBoolean("nextPreparing")||state.optBoolean("buffering"),state.optBoolean("nextPreparing")?state.optDouble("preparationFraction"):state.optDouble("bufferFraction"));}if(seek==null||!seek.isPressed())updatePlayerTime(state.optDouble("position"),state.optDouble("duration"));if(full&&fullRepeat!=null)updateRepeatControl();String playbackError=state.optString("error");
        if(!playbackError.isEmpty()&&status!=null){
            setLabel(status,playbackError);
            lastDisplayedPlayerError=playbackError;
        }else if(!lastDisplayedPlayerError.isEmpty()){
            if(status!=null&&lastDisplayedPlayerError.contentEquals(status.getText()))
                status.setText("");
            lastDisplayedPlayerError="";
        }
        if(playbackError.startsWith(FailedNextSkipPolicy.FAILURE_MESSAGE)){
            if(!playbackError.equals(lastNextLoadNotice)){
                lastNextLoadNotice=playbackError;
                Toast.makeText(this,FailedNextSkipPolicy.FAILURE_MESSAGE+
                    ". Повторное нажатие «Далее» пропустит недоступный трек.",
                    Toast.LENGTH_LONG).show();
            }
        }else lastNextLoadNotice="";syncLyrics(state.optDouble("position"));syncHomeLyrics(state.optDouble("position"));syncPlayerInlineLyric(state.optDouble("position"),state.optBoolean("playing"));if(lastPlaying!=state.optBoolean("playing")){lastPlaying=state.optBoolean("playing");updateList();}}catch(Exception failure){android.util.Log.w("NightwellMusic","Playback UI update failed",failure);}}
    void animateTrackTransition(){
        if(dock==null||!dock.isShown())return;
        final float slide=dp(24)*trackTransitionDirection;
        for(View view:new View[]{miniCover,miniTitle,miniArtist}){
            if(view==null)continue;
            view.animate().cancel();
            view.setAlpha(.25f);
            view.setTranslationX(slide);
            view.animate().translationX(0).alpha(1f).setDuration(340)
                .setInterpolator(new android.view.animation.DecelerateInterpolator()).start();
        }
    }
    String time(double seconds){int v=Math.max(0,(int)seconds);return String.format(java.util.Locale.ROOT,"%d:%02d",v/60,v%60);}
    JSONObject current(){if(queue==null)return null;for(int i=0;i<queue.length();i++){JSONObject t=queue.optJSONObject(i);if(t!=null&&t.optString("id").equals(currentID))return t;}return null;}
    String iconLabel(String icon){switch(icon){case "⌕":return "Поиск музыки";case "☰":return "Открыть меню";case "⋯":return "Действия с треком";case "⌄":return "Свернуть плеер";case "×":return "Закрыть";case "|‹":return "Предыдущий трек";case "›|":return "Следующий трек";case "♡":case "♥":return "Избранное";case "⇄":return "Перемешать";case "↻":return "Повтор";default:return "Воспроизведение";}}
    private void closePlayer(){
        if(!full)return;
        full=false;
        if(lyricsOpen)clearPlayerLyrics();
        lyricsOpen=false;playerInlineLyric=null;playerArtworkColumn=null;seek=null;
        fullTime=null;fullRemainingTime=null;fullPlay=null;fullLike=null;fullDislike=null;fullAudioOutput=null;fullShuffle=null;fullRepeat=null;repeatBadge=null;fullSwipe=null;
        if(body==null||root==null||dock==null||headerHost==null){build();return;}
        body.animate().cancel();body.setAlpha(1);body.setTranslationY(0);body.setTranslationX(0);
        int visibility=backgroundOnly?View.GONE:View.VISIBLE;
        dock.setVisibility(visibility);
        if(dock.getParent() instanceof View)((View)dock.getParent()).setVisibility(visibility);
        if(homeTabButton!=null&&homeTabButton.getParent() instanceof View)((View)homeTabButton.getParent()).setVisibility(visibility);
        if(navigationGlassArtwork!=null&&navigationGlassArtwork.getParent() instanceof View)((View)navigationGlassArtwork.getParent()).setVisibility(visibility);
        headerHost.setVisibility(visibility);
        if(landscapeRail!=null)landscapeRail.setVisibility(visibility);
        showScreen();updatePlayback();loadMiniCover(current());updateCoverBackdrop();
    }
    void openPlayer(){
        JSONObject track=current();if(track==null)return;detachHomeCoach();boolean opening=!full;if(opening){retainCollectionPosition();lyricsOpen=false;}if(lyricsOpen)clearPlayerLyrics();playerInlineLyric=null;playerArtworkColumn=null;full=true;if(dockContentHost!=null)dockContentHost.scrolling(false);updateCoverBackdrop();
        if(landscapeRail!=null)landscapeRail.setVisibility(View.GONE);if(atmosphere!=null)atmosphere.setVisibility(View.GONE);dock.setVisibility(View.GONE);if(dock.getParent() instanceof View)((View)dock.getParent()).setVisibility(View.GONE);if(homeTabButton!=null&&homeTabButton.getParent() instanceof View)((View)homeTabButton.getParent()).setVisibility(View.GONE);if(navigationGlassArtwork!=null&&navigationGlassArtwork.getParent() instanceof View)((View)navigationGlassArtwork.getParent()).setVisibility(View.GONE);headerHost.setVisibility(View.GONE);body.removeAllViews();
        if(TerminalAppearance.enabled(this))body.post(()->{if(full&&body!=null)TerminalAppearance.typography(body);});
        final boolean compactPlayer=isLandscapeLayout()||getResources().getConfiguration().screenHeightDp<670;
        LinearLayout top=row();
        TextView close=iconButton("⌄",()->{
            if(!android.animation.ValueAnimator.areAnimatorsEnabled()){
                closePlayer();return;
            }
            body.animate().cancel();
            body.animate().alpha(.35f).translationY(dp(36)).setDuration(180)
                .setInterpolator(new android.view.animation.AccelerateInterpolator())
                .withEndAction(()->{closePlayer();}).start();
        });
        int headerButton=compactPlayer?38:44;close.setBackground(new PlayerGlassSurface(this,compactPlayer?20:24));close.setTextSize(20);top.addView(close,new LinearLayout.LayoutParams(dp(headerButton),dp(headerButton)));
        LinearLayout center=column();center.setGravity(Gravity.CENTER);
        fullAudioOutput=text("♫  "+audioOutputName()+"  ⌄",12);
        fullAudioOutput.setGravity(Gravity.CENTER);
        fullAudioOutput.setSingleLine(true);
        fullAudioOutput.setEllipsize(android.text.TextUtils.TruncateAt.END);
        fullAudioOutput.setPadding(dp(10),0,dp(10),0);
        fullAudioOutput.setMinHeight(0);
        fullAudioOutput.setBackground(new PlayerGlassSurface(this,16));
        fullAudioOutput.setContentDescription("Устройство вывода: "+audioOutputName()+". Изменить");
        fullAudioOutput.setOnClickListener(v->chooseAudioOutput());
        LinearLayout.LayoutParams routeParams=new LinearLayout.LayoutParams(-2,dp(30));
        routeParams.gravity=Gravity.CENTER_HORIZONTAL;
        center.addView(fullAudioOutput,routeParams);
        TextView caption=text("СЕЙЧАС ИГРАЕТ",11);caption.setLetterSpacing(.16f);caption.setTextColor(0xffc4c5cc);
        caption.setGravity(Gravity.CENTER);
        LinearLayout.LayoutParams captionParams=new LinearLayout.LayoutParams(-1,dp(24));
        center.addView(caption,captionParams);
        top.addView(center,new LinearLayout.LayoutParams(0,dp(50),1));
        TextView playerMenu=iconButton("⋯",()->fullPlayerMenu(track));playerMenu.setBackground(new PlayerGlassSurface(this,compactPlayer?20:24));playerMenu.setTextSize(20);top.addView(playerMenu,new LinearLayout.LayoutParams(dp(headerButton),dp(headerButton)));
        body.addView(top);
        if(opening&&android.animation.ValueAnimator.areAnimatorsEnabled()){
            body.animate().cancel();
            body.setAlpha(.45f);
            body.setTranslationY(dp(36));
            body.animate().alpha(1f).translationY(0).setDuration(280)
                .setInterpolator(new android.view.animation.DecelerateInterpolator()).start();
        }
        // The metadata and transport are measured first. Only the artwork/lyrics
        // region consumes the remaining height; it cannot extend the screen.
        LinearLayout content=column();content.setPadding(0,dp(6),0,dp(4));content.setClipChildren(true);
        body.addView(content,new LinearLayout.LayoutParams(-1,0,1));
        boolean landscapePlayer=isLandscapeLayout();
        LinearLayout artworkColumn=new PlayerArtworkSlot(this);
        LinearLayout details=column();
        if(landscapePlayer){
            LinearLayout split=row();split.setGravity(Gravity.CENTER_VERTICAL);content.addView(split,new LinearLayout.LayoutParams(-1,0,1));
            split.addView(artworkColumn,new LinearLayout.LayoutParams(0,-1,.40f));
            ScrollView detailScroll=new ScrollView(this);detailScroll.setFillViewport(true);detailScroll.setVerticalScrollBarEnabled(false);
            details.setPadding(dp(8),0,dp(8),0);details.setGravity(Gravity.CENTER_VERTICAL);detailScroll.addView(details,new ScrollView.LayoutParams(-1,-2));
            split.addView(detailScroll,new LinearLayout.LayoutParams(0,-1,.60f));
        }else{
            content.addView(artworkColumn,new LinearLayout.LayoutParams(-1,0,1));
            content.addView(details,new LinearLayout.LayoutParams(-1,-2));
        }
        addPlayerArtwork(track,artworkColumn);
        LinearLayout metadata=row();metadata.setGravity(Gravity.CENTER_VERTICAL);
        LinearLayout names=column();
        TextView title=marqueeText(track.optString("title"),compactPlayer?17:20);title.setLetterSpacing(-.025f);title.setTypeface(android.graphics.Typeface.DEFAULT,android.graphics.Typeface.BOLD);title.setPadding(0,dp(5),dp(4),dp(8));title.setTextColor(("vice".equals(appearanceTheme())||TerminalAppearance.enabled(this))?NightwellMaterial.primary(this):Color.WHITE);LinearLayout fullTitleRow=row();fullTitleRow.setGravity(Gravity.CENTER_VERTICAL);fullTitleRow.addView(title,new LinearLayout.LayoutParams(0,-2,1));TextView fullExplicit=playerExplicitBadge();fullExplicit.setVisibility(track.optBoolean("explicit",false)?View.VISIBLE:View.GONE);fullTitleRow.addView(fullExplicit);names.addView(fullTitleRow);
        TextView artist=marqueeText(track.optString("artist"),12);artist.setTextColor("vice".equals(appearanceTheme())?NightwellMaterial.progress(this):NightwellMaterial.secondary(this));LinearLayout artistPill=row();artistPill.setPadding(dp(10),dp(5),dp(10),dp(5));artistPill.setBackground(touchSurface(0x14ffffff,20));artistPill.setOnClickListener(v->chooseArtist(track.optString("artist")));artistPill.setContentDescription("Открыть исполнителя: "+track.optString("artist"));artistPill.addView(artist,new LinearLayout.LayoutParams(0,-2,1));TextView artistArrow=text("›",15);artistArrow.setPadding(dp(5),0,0,0);artistPill.addView(artistArrow);names.addView(artistPill);
        metadata.addView(names,new LinearLayout.LayoutParams(0,-2,1));
        fullLike=iconButton(likes.contains(track.optString("id"))?"♥":"♡",()->toggleFavorite(current()));
        fullLike.setContentDescription(likes.contains(track.optString("id"))?"Убрать из избранного":"Добавить в избранное");
        fullLike.setTextColor(likes.contains(track.optString("id"))?0xffeeeeee:0xffa4a6b1);
        int metadataButton=compactPlayer?38:44;fullLike.setBackground(new PlayerGlassSurface(this,metadataButton/2));fullLike.setTextColor("vice".equals(appearanceTheme())?NightwellMaterial.accent(this):Color.WHITE);fullLike.setTextSize(compactPlayer?17:20);LinearLayout.LayoutParams likeParams=new LinearLayout.LayoutParams(dp(metadataButton),dp(metadataButton));
        likeParams.setMargins(dp(4),0,dp(0),0);
        fullDislike=iconButton("⊖",()->{
            JSONObject selected=current();
            if(selected==null)return;
            toggleRecommendationHidden(selected);
            if(fullDislike!=null){
                boolean hidden=hiddenRecommendations().contains(selected.optString("id"));
                fullDislike.setAlpha(1f);fullDislike.setTextColor(hidden?Color.WHITE:0xa6ffffff);setLabel(fullDislike,hidden?"⊖1":"⊖");
                fullDislike.setContentDescription(hidden?"Вернуть в рекомендации":"Не рекомендовать");
            }
        });
        boolean hidden=hiddenRecommendations().contains(track.optString("id"));
        fullDislike.setAlpha(1f);fullDislike.setTextColor(hidden?Color.WHITE:0xa6ffffff);setLabel(fullDislike,hidden?"⊖1":"⊖");
        fullDislike.setTextSize(compactPlayer?16:19);
        fullDislike.setContentDescription(hidden?"Вернуть в рекомендации":"Не рекомендовать");
        fullDislike.setBackground(new PlayerGlassSurface(this,metadataButton/2));metadata.addView(fullDislike,new LinearLayout.LayoutParams(dp(metadataButton),dp(metadataButton)));
        metadata.addView(fullLike,likeParams);
        LinearLayout.LayoutParams metadataParams=new LinearLayout.LayoutParams(-1,-2);
        metadataParams.bottomMargin=dp(4);
        details.addView(metadata,metadataParams);
        LinearLayout transport=column();
        transport.setPadding(0,0,0,0);
        transport.setBackground(null);
        transport.setClipChildren(false);
        transport.setClipToPadding(false);
        LinearLayout.LayoutParams transportParams=new LinearLayout.LayoutParams(-1,-2);
        transportParams.topMargin=dp(compactPlayer?8:14);
        details.addView(transport,transportParams);
        seek=new PreparingSeekBar(this);((PreparingSeekBar)seek).setPlayerKnob(true);seek.setMinimumHeight(0);seek.setProgressTintList(android.content.res.ColorStateList.valueOf(0xfff0f0f0));seek.setSecondaryProgressTintList(android.content.res.ColorStateList.valueOf(0x88c6c9d0));seek.setProgressBackgroundTintList(android.content.res.ColorStateList.valueOf(0x333b3d43));android.graphics.drawable.GradientDrawable tinyThumb=new android.graphics.drawable.GradientDrawable();tinyThumb.setShape(android.graphics.drawable.GradientDrawable.OVAL);tinyThumb.setColor(0xfff8f8f8);tinyThumb.setStroke(dp(1),0x88ffffff);tinyThumb.setSize(dp(8),dp(8));seek.setThumb(tinyThumb);seek.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener(){public void onProgressChanged(SeekBar b,int p,boolean user){if(user)updatePlayerTime(p,b.getMax());}public void onStartTrackingTouch(SeekBar b){updatePlayerTime(b.getProgress(),b.getMax());}public void onStopTrackingTouch(SeekBar b){cancelMix();if(playback!=null)playback.seek(b.getProgress());updatePlayerTime(b.getProgress(),b.getMax());}});transport.addView(seek,new LinearLayout.LayoutParams(-1,dp(compactPlayer?34:40)));LinearLayout timestamps=row();timestamps.setPadding(0,0,0,0);fullTime=text("0:00",compactPlayer?11:12);fullTime.setTextColor(NightwellMaterial.secondary(this));fullTime.setFontFeatureSettings("tnum");fullTime.setGravity(Gravity.LEFT|Gravity.CENTER_VERTICAL);fullTime.setSingleLine(true);fullTime.setContentDescription("Прошедшее время");fullRemainingTime=text("−0:00",compactPlayer?11:12);fullRemainingTime.setTextColor(NightwellMaterial.secondary(this));fullRemainingTime.setFontFeatureSettings("tnum");fullRemainingTime.setSingleLine(true);fullRemainingTime.setGravity(Gravity.RIGHT|Gravity.CENTER_VERTICAL);fullRemainingTime.setContentDescription("Оставшееся время");timestamps.addView(fullTime,new LinearLayout.LayoutParams(0,-2,1));timestamps.addView(fullRemainingTime,new LinearLayout.LayoutParams(0,-2,1));LinearLayout.LayoutParams timeParams=new LinearLayout.LayoutParams(-1,-2);timeParams.topMargin=dp(compactPlayer?5:8);transport.addView(timestamps,timeParams);
        LinearLayout controls=row();controls.setGravity(Gravity.CENTER);
        TextView shuffleButton=plainIconButton("⇄",()->{
            if(playback==null)return;
            int next=(playback.shuffleMode+1)%3;
            playback.setShuffleMode(next);
            next=playback.shuffleMode;
            if(fullShuffle!=null){
                fullShuffle.setText(next==2?"⇄✦":"⇄");
                fullShuffle.setTextColor(next==0?0x99ffffff:NightwellMaterial.progress(this));
                fullShuffle.setContentDescription(new String[]{"Перемешивание выключено","Обычное перемешивание","Умное перемешивание"}[next]);
            }
        });
        fullShuffle=shuffleButton;
        int activeShuffle=playback==null?0:playback.shuffleMode;
        shuffleButton.setText(activeShuffle==2?"⇄✦":"⇄");
        shuffleButton.setTextColor(activeShuffle==0?0x99ffffff:NightwellMaterial.progress(this));
        shuffleButton.setContentDescription(new String[]{"Перемешивание выключено","Обычное перемешивание","Умное перемешивание"}[activeShuffle]);
        TextView backward=plainIconButton("|‹",this::previous);
        fullPlay=iconButton(playback!=null&&playback.player.getPlayWhenReady()?"Ⅱ":"▶",this::toggle);
        TextView forward=plainIconButton("›|",this::nextTrack);
        TextView repeatButton=plainIconButton("↻",()->{
            if(playback==null)return;
            int mode=playback.player.getRepeatMode();
            playback.setRepeat(playback.smartRepeatCount()>0?0:mode==androidx.media3.common.Player.REPEAT_MODE_ONE?0:mode==androidx.media3.common.Player.REPEAT_MODE_ALL?2:1);
            updateRepeatControl();updatePlayback();
        });
        fullRepeat=repeatButton;
        repeatButton.setOnLongClickListener(v->{smartRepeatPopup(v);return true;});
        repeatButton.setContentDescription("Повтор. Удерживайте для умного повтора");
        for(TextView button:new TextView[]{shuffleButton,backward,forward,repeatButton}){
            // Transparent normal state, full-sized clickable area and immediate touch feedback.
            button.setBackground(new android.graphics.drawable.RippleDrawable(android.content.res.ColorStateList.valueOf(0x20ffffff),null,new android.graphics.drawable.ColorDrawable(Color.WHITE)));button.setPadding(0,0,0,0);button.setTextSize(compactPlayer?17:20);button.setClickable(true);button.setFocusable(true);button.setEnabled(true);
        }
        backward.setTextSize(compactPlayer?17:20);forward.setTextSize(compactPlayer?17:20);backward.setTextColor(NightwellMaterial.progress(this));forward.setTextColor(NightwellMaterial.progress(this));
        fullPlay.setTextColor(0xffeeeeee);fullPlay.setTextSize(compactPlayer?21:25);
        fullPlay.setBackground(new PlayerGlassSurface(this,compactPlayer?27:34));
        fullPlay.setTextColor(NightwellMaterial.progress(this));
        fullPlay.setElevation(0);
        fullPlay.setPadding(0,0,0,0);
        controls.addView(shuffleButton,new LinearLayout.LayoutParams(0,dp(compactPlayer?44:56),1));
        controls.addView(backward,new LinearLayout.LayoutParams(0,dp(compactPlayer?44:59),1));
        LinearLayout.LayoutParams centerPlay=new LinearLayout.LayoutParams(dp(compactPlayer?54:68),dp(compactPlayer?54:68));
        centerPlay.leftMargin=0;centerPlay.rightMargin=0;
        controls.addView(fullPlay,centerPlay);
        controls.addView(forward,new LinearLayout.LayoutParams(0,dp(compactPlayer?44:59),1));
        FrameLayout repeatFrame=new FrameLayout(this);repeatFrame.addView(repeatButton,new FrameLayout.LayoutParams(-1,-1));repeatBadge=text("",10);repeatBadge.setGravity(Gravity.CENTER);repeatBadge.setTextColor(0xff17171a);GradientDrawable badgeShape=new GradientDrawable();badgeShape.setColor(NightwellMaterial.progress(this));badgeShape.setCornerRadius(dp(8));repeatBadge.setBackground(badgeShape);repeatBadge.setPadding(dp(4),0,dp(4),0);repeatBadge.setVisibility(View.GONE);FrameLayout.LayoutParams badgeParams=new FrameLayout.LayoutParams(-2,dp(15),Gravity.TOP|Gravity.RIGHT);badgeParams.topMargin=dp(4);badgeParams.rightMargin=dp(10);repeatFrame.addView(repeatBadge,badgeParams);controls.addView(repeatFrame,new LinearLayout.LayoutParams(0,dp(compactPlayer?44:56),1));updateRepeatControl();
        LinearLayout.LayoutParams controlsParams=new LinearLayout.LayoutParams(-1,-2);controlsParams.topMargin=dp(compactPlayer?10:16);transport.addView(controls,controlsParams);
        LinearLayout quick=row();quick.setGravity(Gravity.CENTER);quick.setBackground(new PlayerGlassSurface(this,compactPlayer?25:32));
        String[] glyphs=lyricsOpen?new String[]{"lyrics","search","queue","sound"}:new String[]{"lyrics","queue","sound"};String[] captions=lyricsOpen?new String[]{"Текст песни","Найти строку","Очередь","Звук трека"}:new String[]{"Текст песни","Очередь","Звук трека"};
        Runnable[] actions=lyricsOpen?new Runnable[]{this::togglePlayerLyrics,this::findLyricLine,this::showQueue,()->trackSoundPanel(track)}:new Runnable[]{this::togglePlayerLyrics,this::showQueue,()->trackSoundPanel(track)};
        for(int i=0;i<glyphs.length;i++){NavigationMenuIcon glyph=new NavigationMenuIcon(this,glyphs[i],"vice".equals(appearanceTheme())?NightwellMaterial.accent(this):Color.WHITE);FrameLayout hit=new FrameLayout(this);final Runnable action=actions[i];hit.setContentDescription(captions[i]);hit.setOnClickListener(v->action.run());FrameLayout.LayoutParams gp=new FrameLayout.LayoutParams(dp(compactPlayer?17:20),dp(compactPlayer?17:20),Gravity.CENTER);hit.addView(glyph,gp);quick.addView(hit,new LinearLayout.LayoutParams(0,dp(compactPlayer?38:50),1));}
        LinearLayout.LayoutParams queueParams=new LinearLayout.LayoutParams(-1,dp(compactPlayer?38:50));queueParams.topMargin=dp(compactPlayer?6:10);transport.addView(quick,queueParams);
        if(opening&&android.animation.ValueAnimator.areAnimatorsEnabled()){
            content.setAlpha(0f);
            content.setTranslationY(dp(10));
            content.animate().alpha(1f).translationY(0f).setDuration(270)
                .setInterpolator(new android.view.animation.DecelerateInterpolator()).start();
        }
        updatePlayback();
    }
    private void updatePlayerTime(double position,double duration){if(!Double.isFinite(position))position=0;if(!Double.isFinite(duration))duration=0;if(fullTime!=null)setLabel(fullTime,time(position));if(fullRemainingTime!=null)setLabel(fullRemainingTime,"−"+time(Math.max(0,duration-position)));}
    private void updateRepeatControl(){
        if(fullRepeat==null||playback==null)return;
        int count=playback.smartRepeatCount(),mode=playback.player.getRepeatMode();
        setLabel(fullRepeat,count==0&&mode==androidx.media3.common.Player.REPEAT_MODE_ONE?"↻1":"↻");
        fullRepeat.setTextColor(count>0||mode!=androidx.media3.common.Player.REPEAT_MODE_OFF?("vice".equals(appearanceTheme())?NightwellMaterial.progress(this):Color.WHITE):0x99ffffff);
        fullRepeat.setContentDescription(count>0?"Умный повтор. Осталось "+count:mode==androidx.media3.common.Player.REPEAT_MODE_ONE?"Повтор трека. Удерживайте для умного повтора":mode==androidx.media3.common.Player.REPEAT_MODE_ALL?"Повтор очереди. Удерживайте для умного повтора":"Повтор выключен. Удерживайте для умного повтора");
        if(repeatBadge!=null){repeatBadge.setVisibility(count>0?View.VISIBLE:View.GONE);setLabel(repeatBadge,String.valueOf(count));}
    }
    private void smartRepeatPopup(View anchor){
        if(playback==null||currentID.isEmpty())return;
        final String id=currentID;
        LinearLayout panel=column();panel.setPadding(dp(14),dp(12),dp(14),dp(12));panel.setBackground(glass(24));
        TextView heading=text("Умный повтор",17);heading.setTypeface(android.graphics.Typeface.DEFAULT,android.graphics.Typeface.BOLD);heading.setGravity(Gravity.CENTER);panel.addView(heading);
        LinearLayout controls=row();controls.setGravity(Gravity.CENTER);
        EditText count=new EditText(this);count.setInputType(android.text.InputType.TYPE_CLASS_NUMBER);count.setSingleLine(true);count.setGravity(Gravity.CENTER);count.setTextSize(24);count.setFilters(new InputFilter[]{new InputFilter.LengthFilter(3)});styleField(count);count.setTextSize(24);
        count.setText(String.valueOf(playback.smartRepeatCount()>0?playback.smartRepeatCount():3));count.setSelectAllOnFocus(true);
        java.util.function.IntSupplier value=()->{try{return Math.max(1,Math.min(999,Integer.parseInt(count.getText().toString())));}catch(Exception e){return 1;}};
        controls.addView(action("−",()->count.setText(String.valueOf(Math.max(1,value.getAsInt()-1)))),new LinearLayout.LayoutParams(dp(42),dp(48)));
        controls.addView(count,new LinearLayout.LayoutParams(dp(82),dp(48)));
        controls.addView(action("+",()->count.setText(String.valueOf(Math.min(999,value.getAsInt()+1)))),new LinearLayout.LayoutParams(dp(42),dp(48)));panel.addView(controls);
        android.widget.PopupWindow popup=new android.widget.PopupWindow(panel,dp(246),-2,true);popup.setBackgroundDrawable(new android.graphics.drawable.ColorDrawable(Color.TRANSPARENT));popup.setOutsideTouchable(true);popup.setElevation(dp(8));popup.setInputMethodMode(android.widget.PopupWindow.INPUT_METHOD_NEEDED);popup.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE|WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_HIDDEN);
        TextView apply=sheetAction("Применить",()->{if(playback!=null&&id.equals(currentID)){playback.setSmartRepeat(id,value.getAsInt());updateRepeatControl();}popup.dismiss();});apply.setGravity(Gravity.CENTER);panel.addView(apply);
        TextView cancel=sheetAction("Отмена",popup::dismiss);cancel.setGravity(Gravity.CENTER);panel.addView(cancel);panel.setFocusableInTouchMode(true);panel.requestFocus();popup.showAsDropDown(anchor,-dp(178),-dp(210));
    }
    void updateCoverBackdrop(){
        if(coverBackdrop==null)return;
        if(themeBackdrop!=null)themeBackdrop.setPlayer(full);
        boolean visibleCover=!TerminalAppearance.enabled(this)&&full&&!lyricsOpen&&!"classic".equals(getSharedPreferences("appearance",MODE_PRIVATE).getString("nw-cover-style","classic"));
        coverBackdrop.setVisibility(visibleCover?View.VISIBLE:View.GONE);
        if(coverBackdropShade!=null)coverBackdropShade.setVisibility(visibleCover?View.VISIBLE:View.GONE);
        JSONObject selected=current();
        String url=selected==null?"":selected.optString("cover_url");
        if(artworkGlow!=null){artworkGlow.setVisibility(TerminalAppearance.enabled(this)?View.GONE:View.VISIBLE);artworkGlow.configure(appearanceTheme(),premiumAllowed()?premiumPrefs.optDouble("ribbon_speed",1):1,premiumAllowed()?premiumPrefs.optDouble("ribbon_intensity",1):1);artworkGlow.placement(full?ArtworkEdgeGlow.BOTTOM:"Главная".equals(screen)?ArtworkEdgeGlow.PERIMETER:ArtworkEdgeGlow.TOP);if(selected!=null)artworkGlow.refresh(artworkCache,origin,selected.optString("id"),url);}
        // Refresh the actual background after artwork palette / theme changes.
        if(navigationGlassArtwork!=null)navigationGlassArtwork.invalidate();
        if(!visibleCover)return;
        if(artworkCache!=null)artworkCache.load(coverBackdrop,origin,url);
        else coverBackdrop.setImageDrawable(null);
    }
    void loadMiniCover(JSONObject track) {
        if (miniCover == null || artworkCache == null) return;
        artworkCache.load(miniCover,origin,track==null?"":track.optString("cover_url"));
    }
    private final class PlayerArtworkSlot extends LinearLayout {
        int maxCover=Integer.MAX_VALUE;
        PlayerArtworkSlot(Context c){super(c);setOrientation(VERTICAL);setGravity(Gravity.CENTER);setClipChildren(true);}
        @Override protected void onMeasure(int widthSpec,int heightSpec){
            int width=MeasureSpec.getSize(widthSpec),height=MeasureSpec.getSize(heightSpec);
            int available=Math.max(0,height-getPaddingTop()-getPaddingBottom());
            TrackSwipeCarousel cover=null;LinearLayout.LayoutParams coverParams=null;
            for(int i=0;i<getChildCount();i++){
                View child=getChildAt(i);if(child.getVisibility()==GONE)continue;
                LinearLayout.LayoutParams lp=(LinearLayout.LayoutParams)child.getLayoutParams();
                if(child instanceof TrackSwipeCarousel){cover=(TrackSwipeCarousel)child;coverParams=lp;}
                else if(lp.height>=0&&lp.weight==0)available-=lp.height+lp.topMargin+lp.bottomMargin;
            }
            if(cover!=null&&coverParams!=null){
                // Reduce decorative margins first on short phones and when inline lyrics appear.
                int padding=Math.min(dp(16),Math.max(0,available/12));
                coverParams.topMargin=padding;coverParams.bottomMargin=padding;
                int side=Math.max(0,Math.min(maxCover,Math.min(width-getPaddingLeft()-getPaddingRight(),available-padding*2)));
                coverParams.width=coverParams.height=side;
            }
            super.onMeasure(widthSpec,heightSpec);
        }
    }
    void addCover(JSONObject track,LinearLayout parent) {
        boolean classic="classic".equals(getSharedPreferences("appearance",MODE_PRIVATE)
            .getString("nw-cover-style","immersive"));
        boolean landscape=getResources().getConfiguration().orientation==
            android.content.res.Configuration.ORIENTATION_LANDSCAPE;
        int width=getResources().getConfiguration().screenWidthDp;
        int height=getResources().getConfiguration().screenHeightDp;
        // A cover must not push playback controls outside the viewport.
        // Immersive remains broad, while classic has wider side margins.
        int preferred=classic?width-54:width-40;
        int availableHeight=Math.max(145,height-(landscape?115:380));
        int side=landscape?Math.min(width/2-36,height-116):
            Math.min(preferred,availableHeight);
        side=Math.max(145,Math.min(side,landscape?380:560));
        int rounding=Math.max(36,Math.min(52,Math.round(side*.145f)));
        FrameLayout artwork=swipeArtwork(track,rounding,true);
        fullSwipe=newTrackCarousel(true,artwork,landscape,rounding);fullSwipe.setContentDescription("Обложка трека");
        LinearLayout.LayoutParams layout=new LinearLayout.LayoutParams(dp(side),dp(side));
        layout.gravity=Gravity.CENTER_HORIZONTAL;layout.topMargin=dp(landscape?8:height>=760?38:height>=650?26:14);layout.bottomMargin=dp(landscape?8:20);
        parent.addView(fullSwipe,layout);
        if(parent instanceof PlayerArtworkSlot)((PlayerArtworkSlot)parent).maxCover=dp(side);
    }
    private JSONObject adjacentSwipeTrack(int direction){
        if(playback==null||playback.player==null)return null;
        int index=playback.player.getCurrentMediaItemIndex()+direction;
        if(index<0||index>=playback.player.getMediaItemCount())return null;
        androidx.media3.common.MediaItem item=playback.player.getMediaItemAt(index);
        if(!ChildPlaybackPolicy.read(this).allows(origin,user,item.mediaId))return null;
        android.os.Bundle extras=item.mediaMetadata.extras;
        if(extras!=null)try{return new JSONObject(extras.getString("track","{}"));}catch(Exception ignored){}
        for(int i=0;i<queue.length();i++){JSONObject t=queue.optJSONObject(i);if(t!=null&&item.mediaId.equals(t.optString("id")))return t;}
        return null;
    }
    private String swipeActiveId(){return playback==null||playback.player==null||playback.player.getCurrentMediaItem()==null?currentID:playback.player.getCurrentMediaItem().mediaId;}
    private PlayerSwipeUpAction swipeUpAction(){
        return PlayerSwipeUpAction.resolve(getSharedPreferences("appearance",MODE_PRIVATE)
            .getString(PlayerSwipeUpAction.KEY,"share"));
    }
    private void performPlayerSwipeUp(){
        if(!full||lyricsOpen||isFinishing()||isDestroyed())return;
        JSONObject track=current();
        PlayerSwipeUpAction action=swipeUpAction();
        switch(action){
            case SHARE: if(track==null)return;share(origin+"track/"+track.optString("id"));break;
            case QUEUE: showQueue();break;
            case LYRICS: togglePlayerLyrics();break;
            case FAVORITE: if(track==null)return;toggleFavorite(track);break;
            case SOUND: if(track==null)return;trackSoundPanel(track);break;
            case SLEEP_TIMER: showSleepTimer();break;
            case DISABLED: return;
        }
        if(body!=null)body.performHapticFeedback(android.view.HapticFeedbackConstants.VIRTUAL_KEY);
    }
    private TrackSwipeCarousel newTrackCarousel(boolean expanded,View currentPage,boolean landscape,int radius){
        TrackSwipeCarousel carousel=new TrackSwipeCarousel(this,currentPage,new TrackSwipeCarousel.Source(){
            public String active(){return swipeActiveId();}
            public JSONObject adjacent(int direction){return adjacentSwipeTrack(direction);}
            public View page(JSONObject track){return expanded?swipeArtwork(track,radius,false):swipeMiniPage(track,landscape);}
            public boolean commit(String from,String to,int direction){
                if(playback==null||!from.equals(swipeActiveId()))return false;
                JSONObject adjacent=adjacentSwipeTrack(direction);if(adjacent==null||!to.equals(adjacent.optString("id")))return false;
                trackTransitionDirection=direction;cancelMix();playback.selectTrack(to);return true;
            }
            public void tap(){if(!expanded)openPlayer();}
            public void dismiss(){if(expanded&&full&&!lyricsOpen){closePlayer();}}
            public void swipeUp(){if(expanded)performPlayerSwipeUp();}
        },expanded);
        carousel.setContentDescription("Проведи влево или вправо, чтобы выбрать соседний трек");return carousel;
    }
    private FrameLayout swipeArtwork(JSONObject track,int radius,boolean animate){
        FrameLayout artwork=new FrameLayout(this);
        GradientDrawable backdrop=new GradientDrawable(GradientDrawable.Orientation.TL_BR,new int[]{0xff4b4e55,0xff292b31,0xff131418});backdrop.setCornerRadius(dp(radius));artwork.setBackground(backdrop);artwork.setClipToOutline(true);artwork.setOutlineProvider(new ViewOutlineProvider(){@Override public void getOutline(View view,android.graphics.Outline outline){outline.setRoundRect(0,0,view.getWidth(),view.getHeight(),dp(radius));}});
        TextView placeholder=text("N",94);placeholder.setGravity(Gravity.CENTER);placeholder.setTypeface(android.graphics.Typeface.create("sans-serif-black",0));placeholder.setTextColor(0x25ffffff);placeholder.setContentDescription("Обложка Nightwell Music");artwork.addView(placeholder,new FrameLayout.LayoutParams(-1,-1));
        ImageView cover=animate&&!"classic".equals(getSharedPreferences("appearance",MODE_PRIVATE).getString("nw-cover-style","immersive"))?new NightwellMotionCover(this,false):new ImageView(this);cover.setScaleType(ImageView.ScaleType.CENTER_CROP);artwork.addView(cover,new FrameLayout.LayoutParams(-1,-1));if(artworkCache!=null)artworkCache.load(cover,origin,track.optString("cover_url"));return artwork;
    }
    private View swipeMiniPage(JSONObject track,boolean landscape){
        LinearLayout page=row();page.setGravity(Gravity.CENTER_VERTICAL);
        ImageView cover=new ImageView(this);cover.setScaleType(ImageView.ScaleType.CENTER_CROP);cover.setBackground(fieldSurface(0x33ffffff,14));cover.setClipToOutline(true);LinearLayout.LayoutParams cp=new LinearLayout.LayoutParams(dp(landscape?34:42),dp(landscape?34:42));cp.rightMargin=dp(7);page.addView(cover,cp);if(artworkCache!=null)artworkCache.load(cover,origin,track.optString("cover_url"));
        LinearLayout names=column();TextView title=marqueeText(catalogDisplayTitle(track, ""),14);title.setTypeface(android.graphics.Typeface.DEFAULT,android.graphics.Typeface.BOLD);names.addView(title);TextView artist=marqueeText(track.optString("artist"),12);artist.setTextColor(0xa6ffffff);names.addView(artist);page.addView(names,new LinearLayout.LayoutParams(0,-2,1));return page;
    }
    String[] trackNames(JSONArray items){String[] names=new String[items.length()];for(int i=0;i<names.length;i++)names[i]=items.optJSONObject(i).optString("title");return names;}
    JSONObject cachedLyrics(String id)throws Exception {
        final long required=CatalogSyncCache.lyricRevision(this,origin,id);
        JSONObject fallback=null;
        // Application files survive automatic cache eviction. The name is
        // scoped by server and hashed so provider IDs cannot escape the folder.
        java.security.MessageDigest digest=java.security.MessageDigest.getInstance("SHA-256");
        byte[] raw=digest.digest((origin+"|"+id).getBytes(java.nio.charset.StandardCharsets.UTF_8));
        StringBuilder key=new StringBuilder();
        for(byte b:raw)key.append(String.format(java.util.Locale.ROOT,"%02x",b&0xff));
        java.io.File root=new java.io.File(getFilesDir(),"native-lyrics");
        if(!root.isDirectory()&&!root.mkdirs())throw new java.io.IOException("No lyrics storage");
        java.io.File file=new java.io.File(root,key+".json");
        if(file.isFile()&&file.length()>0&&file.length()<1024*1024){
            try{
                JSONObject saved=new JSONObject(new String(java.nio.file.Files.readAllBytes(
                    file.toPath()),java.nio.charset.StandardCharsets.UTF_8));
                if("found".equals(saved.optString("status"))||"instrumental".equals(saved.optString("status"))){
                    if(saved.optLong("catalog_lyrics_revision",0)>=required)return saved;
                    fallback=saved;
                }
            }catch(Exception ignored){}
        }
        // Migrate the former purgeable 30-day cache without requiring network.
        if(id.matches("[A-Za-z0-9_-]{1,80}")){
            java.io.File legacy=new java.io.File(new java.io.File(getCacheDir(),"native-lyrics"),id+".json");
            if(legacy.isFile()&&legacy.length()>0&&legacy.length()<1024*1024)try{
                JSONObject saved=new JSONObject(new String(java.nio.file.Files.readAllBytes(
                    legacy.toPath()),java.nio.charset.StandardCharsets.UTF_8));
                if("found".equals(saved.optString("status"))||"instrumental".equals(saved.optString("status"))){
                    java.nio.file.Files.write(file.toPath(),saved.toString().getBytes(java.nio.charset.StandardCharsets.UTF_8));
                    if(saved.optLong("catalog_lyrics_revision",0)>=required)return saved;
                    if(fallback==null)fallback=saved;
                }
            }catch(Exception ignored){}
        }
        JSONObject value;
        try{value=api.request("api/lyrics/"+id);}catch(Exception failure){if(fallback!=null)return fallback;throw failure;}
        if(value.optLong("catalog_lyrics_revision",0)<required&&fallback!=null)return fallback;
        if("found".equals(value.optString("status"))||"instrumental".equals(value.optString("status"))){
            // Keep the entire JSON, including line/word timestamps and plain
            // lyric text. Do not replace a richer saved version with less data.
            if(file.isFile())try{
                JSONObject previous=new JSONObject(new String(java.nio.file.Files.readAllBytes(
                    file.toPath()),java.nio.charset.StandardCharsets.UTF_8));
                boolean authoritative=value.optLong("catalog_lyrics_revision",0)>previous.optLong("catalog_lyrics_revision",0);
                if(!authoritative&&value.optJSONArray("lines")==null&&previous.optJSONArray("lines")!=null)
                    value.put("lines",previous.getJSONArray("lines")).put("synced",true);
                if(!authoritative&&value.optString("plain").isEmpty()&&!previous.optString("plain").isEmpty())
                    value.put("plain",previous.optString("plain"));
            }catch(Exception ignored){}
            byte[] bytes=value.toString().getBytes(java.nio.charset.StandardCharsets.UTF_8);
            if(bytes.length<1024*1024)java.nio.file.Files.write(file.toPath(),bytes);
        }
        return value;
    }
    boolean lyricsPending(JSONObject value){String state=value.optString("status");return state.equals("loading")||state.equals("pending")||state.equals("unavailable");}
    void fetchLyricsAndPreload(){final String id=currentID;if(id.isEmpty())return;final JSONArray upcoming=new JSONArray();for(int i=0;i<queue.length();i++)if(queue.optJSONObject(i).optString("id").equals(id)){for(int j=i+1;j<Math.min(queue.length(),i+13);j++)upcoming.put(queue.optJSONObject(j).optString("id"));break;}
        if(artworkCache!=null) {
            int warmed=0;
            for(int i=0;i<queue.length()&&warmed<3;i++) {
                JSONObject next=queue.optJSONObject(i);
                if(next!=null&&next.optString("id").equals(id)) {
                    for(int j=i+1;j<queue.length()&&warmed<3;j++,warmed++) {
                        JSONObject upcomingTrack=queue.optJSONObject(j);
                        if(upcomingTrack!=null)artworkCache.prefetch(origin,upcomingTrack.optString("cover_url"));
                    }
                    break;
                }
            }
        }
        // Request server preloads only once current playback is audible. Lyrics never block them.
        if(!user.isEmpty()&&upcoming.length()>0){
            final Runnable warm=new Runnable(){int attempts=0;
                @Override public void run(){
                    if(!currentID.equals(id)||isDestroyed())return;
                    if(playback==null||!playback.player.isPlaying()){
                        if(++attempts<12)ui.postDelayed(this,500);
                        return;
                    }
                    io.execute(()->{try{api.request("api/preload","POST",new JSONObject().put("ids",upcoming).put("current_id",id));}catch(Exception ignored){}});
                }
            };
            ui.postDelayed(warm,1000);
        }
        prefetch.execute(()->{try{JSONObject value=cachedLyrics(id);ui.post(()->{if(currentID.equals(id))acceptLyrics(id,value);});if(!user.isEmpty()){for(int i=0;i<Math.min(2,upcoming.length());i++)try{cachedLyrics(upcoming.optString(i));}catch(Exception ignored){}}}catch(Exception ignored){}});
    }
    private String lyricsPollID="";private int lyricsRound;
    void acceptLyrics(String id,JSONObject value){
        if(!currentID.equals(id)||isDestroyed())return;
        long incomingVersion=value.optLong("catalog_lyrics_revision",0);
        if(activeLyrics!=null&&activeLyrics.optLong("catalog_lyrics_revision",0)>incomingVersion)return;
        activeLyrics=value;
        if(homeLyric!=null&&playback!=null)
            syncHomeLyrics(playback.player.getCurrentPosition()/1000.0);
        if(playback!=null)syncPlayerInlineLyric(playback.player.getCurrentPosition()/1000.0,playback.player.isPlaying());
        if(lyricsText!=null&&lyricsTrack.equals(id)){lyricLines=value.optBoolean("synced")?value.optJSONArray("lines"):null;activeLyric=-2;activeLyricWord=-2;lyricLayoutTrack="";if(lyricLines==null||lyricLines.length()==0)lyricsText.setText(value.optString("plain",value.optString("message",lyricsPending(value)?"Ищем подходящий текст…":"Текст пока не найден")));syncLyrics(playback==null?0:playback.player.getCurrentPosition()/1000.0);}
        if(!lyricsPollID.equals(id)){lyricsPollID=id;lyricsRound=0;}
        if(lyricsPending(value)&&lyricsRound++<20){int round=lyricsRound;ui.postDelayed(()->{if(!currentID.equals(id)||round!=lyricsRound)return;task(()->cachedLyrics(id),next->acceptLyrics(id,next));},Math.max(2000,Math.min(60000,value.optLong("retry_after",3)*1000)));}
    }
    void syncHomeLyrics(double position){
        if(homeLyric==null||!homeLyric.isAttachedToWindow())return;
        String line="";JSONObject active=null,next=null;
        // Media3 isPlaying briefly becomes false during rebuffering, even
        // while the same song remains selected. Don't erase its last lyric.
        boolean hasTrack=playback!=null&&!currentID.isEmpty();
        if(getSharedPreferences("appearance",MODE_PRIVATE)
                .getBoolean("ambient-lyrics",true)&&hasTrack&&
                activeLyrics!=null&&activeLyrics.optBoolean("synced")){
            JSONArray lines=activeLyrics.optJSONArray("lines");
            if(lines!=null){
                for(int i=0;i<lines.length();i++){
                    JSONObject candidate=lines.optJSONObject(i);
                    if(candidate==null)continue;
                    if(candidate.optDouble("time")<=position){
                        active=candidate;
                        next=lines.optJSONObject(i+1);
                    }else break;
                }
                if(active!=null){
                    // A gap between LRC lines is not a reason to blank Home.
                    // Keep the latest line until the next timestamp.
                    line=active.optString("text");
                }
            }
        }
        boolean kinetic=getSharedPreferences("appearance",MODE_PRIVATE)
            .getBoolean("nw-kinetic-lyrics",true);
        int word=kinetic&&active!=null&&!line.isEmpty()?
            lyricWordAt(active,next,position):-1;
        boolean changedLine=!line.equals(homeLine)
            ||!line.contentEquals(homeLyric.getText());
        // The previous opacity animation could be cancelled while alpha=0.
        // Restore visibility on every update, including when no word changes.
        homeLyric.animate().cancel();
        if(homeLyric.getAlpha()<1f)homeLyric.setAlpha(1f);
        if(homeLyric.getTranslationY()!=0f)homeLyric.setTranslationY(0f);
        if(changedLine){
            homeLine=line;
            homeWord=-2;
            homeKineticSpans.clear();
            if(line.isEmpty()){
                homeLyric.setText("");
                return;
            }
            homeLyric.setText(new android.text.SpannableStringBuilder(line),
                TextView.BufferType.SPANNABLE);
        }
        if(line.isEmpty()||(!changedLine&&homeWord==word))return;
        homeWord=word;
        if(!(homeLyric.getText() instanceof android.text.Spannable))return;
        android.text.Spannable styled=(android.text.Spannable)homeLyric.getText();
        for(Object span:homeKineticSpans)styled.removeSpan(span);
        homeKineticSpans.clear();
        if(!kinetic)return;
        java.util.regex.Matcher matcher=KINETIC_TOKENS.matcher(line);
        int ordinal=0;
        while(matcher.find()){
            int from=matcher.start(),to=matcher.end();
            android.text.style.ForegroundColorSpan color=
                new android.text.style.ForegroundColorSpan(
                    ordinal<=word?0xffffffff:0xffa0a2af);
            styled.setSpan(color,from,to,android.text.Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
            homeKineticSpans.add(color);
            ordinal++;
        }
        homeLyric.invalidate();
    }
    private void clearPlayerLyrics(){ui.removeCallbacks(lyricTicker);lyricsText=null;lyricsScroll=null;lyricLines=null;lyricLayoutTrack="";lyricDynamicSpans.clear();}
    private void togglePlayerLyrics(){if(!full)return;if(lyricsOpen)clearPlayerLyrics();lyricsOpen=!lyricsOpen;openPlayer();}
    private void addPlayerArtwork(JSONObject track,LinearLayout parent){
        playerArtworkColumn=parent;
        if(!lyricsOpen){
            addCover(track,parent);
            playerInlineLyric=text("",19);playerInlineLyric.setGravity(Gravity.CENTER);playerInlineLyric.setMaxLines(2);playerInlineLyric.setTypeface(android.graphics.Typeface.DEFAULT,android.graphics.Typeface.BOLD);playerInlineLyric.setVisibility(View.GONE);
            LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(-1,dp(54));lp.setMargins(dp(8),dp(6),dp(8),0);parent.addView(playerInlineLyric,lp);
            if(playback!=null)syncPlayerInlineLyric(playback.player.getCurrentPosition()/1000.0,playback.player.isPlaying());return;
        }
        fullSwipe=null;String id=track.optString("id");lyricsTrack=id;activeLyric=-2;activeLyricWord=-2;lyricLayoutTrack="";
        lyricsScroll=new ScrollView(this);lyricsScroll.setVerticalScrollBarEnabled(false);lyricsScroll.setFillViewport(true);
        lyricsText=text("Ищем подходящий текст…",26);lyricsText.setTypeface(android.graphics.Typeface.DEFAULT,android.graphics.Typeface.BOLD);lyricsText.setGravity(Gravity.CENTER_VERTICAL);lyricsText.setPadding(dp(18),dp(18),dp(18),dp(18));lyricsText.setLineSpacing(dp(12),1f);lyricsScroll.addView(lyricsText,new ScrollView.LayoutParams(-1,-2));
        int height=getResources().getConfiguration().screenHeightDp;
        parent.addView(lyricsScroll,new LinearLayout.LayoutParams(-1,0,1));
        if(activeLyrics!=null){JSONObject data=activeLyrics;lyricLines=data.optBoolean("synced")?data.optJSONArray("lines"):null;if(lyricLines==null||lyricLines.length()==0)lyricsText.setText(data.optString("plain",data.optString("message","Текст пока не найден")));else syncLyrics(playback==null?0:playback.player.getCurrentPosition()/1000.0);}
        else if(!smokeMode)task(()->cachedLyrics(id),data->{if(full&&lyricsOpen&&id.equals(currentID))acceptLyrics(id,data);});
        ui.removeCallbacks(lyricTicker);ui.postDelayed(lyricTicker,160);
    }
    private void syncPlayerInlineLyric(double position,boolean playing){
        if(!full||lyricsOpen||playerInlineLyric==null)return;TextView line=playerInlineLyric;String value="";JSONObject active=null,next=null;
        if(playing&&getSharedPreferences("appearance",MODE_PRIVATE).getBoolean("nw-player-inline-lyrics",true)&&activeLyrics!=null&&activeLyrics.optBoolean("synced")){
            JSONArray lines=activeLyrics.optJSONArray("lines");if(lines!=null)for(int i=0;i<lines.length();i++){JSONObject item=lines.optJSONObject(i);if(item==null)continue;if(item.optDouble("time")>position)break;active=item;next=lines.optJSONObject(i+1);}if(active!=null)value=active.optString("text");
        }
        if(value.isEmpty()){if(line.getVisibility()!=View.GONE)line.setVisibility(View.GONE);return;}
        int word=active==null?-1:lyricWordAt(active,next,position);String tag=value+"|"+word;
        if(!tag.equals(line.getTag())){android.text.SpannableString styled=new android.text.SpannableString(value);java.util.regex.Matcher matcher=KINETIC_TOKENS.matcher(value);int i=0;while(matcher.find()){styled.setSpan(new android.text.style.ForegroundColorSpan(i++<=word?Color.WHITE:0xffa0a2af),matcher.start(),matcher.end(),android.text.Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);}line.setText(styled);line.setTag(tag);}
        if(line.getVisibility()!=View.VISIBLE){line.setVisibility(View.VISIBLE);if(android.animation.ValueAnimator.areAnimatorsEnabled()){line.setAlpha(0f);line.animate().alpha(1).setDuration(280).start();}}
    }
    private void findLyricLine(){
        if(!full||!lyricsOpen)return;final String id=currentID;JSONArray entries=lyricLines;
        if(entries==null||entries.length()==0){status.setText("Синхронизированные строки пока недоступны.");return;}
        LinearLayout outer=column(),matches=column();EditText query=new EditText(this);styleField(query);query.setHint("Найти строку");query.setSingleLine(true);outer.addView(query);outer.addView(matches);
        final Dialog dialog=premiumSheet("Найти строку",outer,true,null);
        Runnable render=()->{matches.removeAllViews();String term=query.getText().toString().trim().toLowerCase(java.util.Locale.ROOT);int count=0;for(int i=0;i<entries.length();i++){JSONObject item=entries.optJSONObject(i);if(item==null||!item.optString("text").toLowerCase(java.util.Locale.ROOT).contains(term))continue;if(count++>=80)break;double seconds=item.optDouble("time",-1);if(!Double.isFinite(seconds)||seconds<0)continue;TextView row=sheetAction(time(seconds)+"  "+item.optString("text"),()->{dialog.dismiss();if(full&&lyricsOpen&&id.equals(currentID)&&playback!=null){playback.seek(seconds);syncLyrics(seconds);}});matches.addView(row);}if(count==0)matches.addView(text("Строки не найдены",14));};
        query.addTextChangedListener(new TextWatcher(){public void beforeTextChanged(CharSequence s,int start,int count,int after){}public void onTextChanged(CharSequence s,int start,int before,int count){render.run();}public void afterTextChanged(Editable e){}});render.run();dialog.show();
    }
    void showLyrics(JSONObject track){if(full){if(!lyricsOpen)togglePlayerLyrics();return;}String id=track.optString("id");status.setText("Ищем текст…");task(()->cachedLyrics(id),v->{
        if(!currentID.equals(id))return;acceptLyrics(id,v);lyricLines=v.optBoolean("synced")?v.optJSONArray("lines"):null;lyricsTrack=id;activeLyric=-2;activeLyricWord=-2;
        lyricsScroll=new android.widget.ScrollView(this);lyricsText=text("",26);lyricsText.setGravity(Gravity.CENTER);lyricsText.setTypeface(android.graphics.Typeface.DEFAULT,android.graphics.Typeface.BOLD);lyricsText.setPadding(dp(22),dp(28),dp(22),dp(28));lyricsText.setLineSpacing(dp(16),1);lyricsScroll.addView(lyricsText);
        if(lyricLines==null||lyricLines.length()==0)lyricsText.setText(v.optString("plain",v.optString("message",lyricsPending(v)?"Ищем подходящий текст…":"Текст пока не найден")));
        NightwellDialog dialog=new NightwellDialog.Builder(this).setTitle(lyricsSheetTitle(v.optString("source"))).setView(lyricsScroll).setPositiveButton("Закрыть",null).create();dialog.setOnDismissListener(d->{ui.removeCallbacks(lyricTicker);lyricsText=null;lyricsScroll=null;lyricLines=null;lyricLayoutTrack="";lyricDynamicSpans.clear();});styleSheet(dialog);dialog.show();status.setText("");syncLyrics(playback==null?0:playback.player.getCurrentPosition()/1000.0);ui.removeCallbacks(lyricTicker);ui.postDelayed(lyricTicker,160);
    });}
    // Build clickable lyric spans once per lyrics payload. Each word tick updates
    // only the existing paint spans, not the text, its layout, or the scroll offset.
    void prepareLyricLayout(){
        if(lyricsText==null||lyricLines==null)return;
        lyricRanges.clear();lyricDynamicSpans.clear();
        StringBuilder content=new StringBuilder();
        final String track=lyricsTrack;
        for(int i=0;i<lyricLines.length();i++){
            JSONObject line=lyricLines.optJSONObject(i);
            if(line==null)continue;
            int begin=content.length();
            content.append(line.optString("text")).append("\n\n");
            lyricRanges.put(i,new int[]{begin,content.length()});
        }
        android.text.SpannableStringBuilder styled=new android.text.SpannableStringBuilder(content);
        if(styled.length()>0)styled.setSpan(
            new android.text.style.ForegroundColorSpan(0xff9c9c9c),0,styled.length(),
            android.text.Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
        for(int i=0;i<lyricLines.length();i++){
            int[] range=lyricRanges.get(i);
            JSONObject line=lyricLines.optJSONObject(i);
            if(range==null||line==null||range[0]>=range[1])continue;
            final double seconds=line.optDouble("time",-1);
            if(seconds<0||!Double.isFinite(seconds))continue;
            styled.setSpan(new android.text.style.ClickableSpan(){
                @Override public void onClick(View view){
                    if(track.equals(currentID)&&playback!=null)playback.seek(seconds);
                }
                @Override public void updateDrawState(android.text.TextPaint paint){
                    paint.setUnderlineText(false);
                }
            },range[0],range[1],android.text.Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
        }
        lyricsText.setHighlightColor(Color.TRANSPARENT);lyricsText.setTextIsSelectable(false);
        lyricsText.setMovementMethod(android.text.method.LinkMovementMethod.getInstance());
        lyricsText.setText(styled,android.widget.TextView.BufferType.SPANNABLE);
        lyricLayoutTrack=lyricsTrack;
    }

    // Optional exact word stamps from the server (seconds or Lyricsfile ms),
    // otherwise interpolate using phonetic-length weights in a bounded window.
    int lyricWordAt(JSONObject line,JSONObject next,double position){
        if(line==null)return -1;
        String text=line.optString("text","");
        JSONArray exact=line.optJSONArray("words");
        double lineStart=line.optDouble("time",position);
        double lineEnd=next==null?lineStart+4:next.optDouble("time",lineStart+4);
        if(exact!=null&&exact.length()>0){
            StringBuilder combined=new StringBuilder();
            double prior=-1;
            int selected=-1;boolean valid=true;
            for(int j=0;j<exact.length();j++){
                JSONObject word=exact.optJSONObject(j);
                if(word==null){valid=false;break;}
                combined.append(word.optString("text",""));
                double start=word.has("start")?word.optDouble("start",-1):
                    word.has("time")?word.optDouble("time",-1):
                    word.optDouble("start_ms",-1000)/1000.0;
                if(!Double.isFinite(start)||start<lineStart-.25||
                   start>lineEnd+.5||start<prior){valid=false;break;}
                if(start<=position)selected=j;
                prior=start;
            }
            // Highlight indices must match the visible whitespace tokens.
            java.util.regex.Matcher matched=KINETIC_TOKENS.matcher(text);
            int visibleWords=0;
            while(matched.find())visibleWords++;
            if(valid&&exact.length()==visibleWords&&
                combined.toString().trim().equals(text.trim()))return selected;
        }
        java.util.regex.Matcher matcher=KINETIC_TOKENS.matcher(text);
        java.util.ArrayList<Double> weights=new java.util.ArrayList<>();
        double sum=0;
        while(matcher.find()){
            String token=matcher.group();int letters=0,vowels=0;boolean punctuation=false;
            for(int j=0;j<token.length();j++){
                char c=token.charAt(j);
                if(Character.isLetter(c))letters++;
                if("aeiouyAEIOUYаеёиоуыэюяАЕЁИОУЫЭЮЯ".indexOf(c)>=0)vowels++;
                if(",.!?:;".indexOf(c)>=0)punctuation=true;
            }
            double weight=.55+Math.min(letters,16)*.16+
                Math.min(vowels,8)*.18+(punctuation?.20:0);
            weights.add(weight);sum+=weight;
        }
        if(weights.isEmpty())return -1;
        double span=Math.max(.3,lineEnd-lineStart);
        double singing=Math.min(span,Math.max(1.1,weights.size()*1.45));
        double progress=Math.max(0,Math.min(.99999,(position-lineStart)/singing));
        double cumulative=0;
        for(int j=0;j<weights.size();j++){
            cumulative+=weights.get(j)/Math.max(.01,sum);
            if(progress<cumulative)return j;
        }
        return weights.size()-1;
    }

    void syncLyrics(double position){
        if(lyricsText==null||lyricLines==null||lyricLines.length()==0||!currentID.equals(lyricsTrack))return;
        int current=-1;
        for(int i=0;i<lyricLines.length();i++){
            JSONObject entry=lyricLines.optJSONObject(i);
            if(entry!=null&&entry.optDouble("time")<=position)current=i;
        }
        boolean kinetic=getSharedPreferences("appearance",MODE_PRIVATE)
            .getBoolean("nw-kinetic-lyrics",true);
        int word=kinetic&&current>=0
            ?lyricWordAt(lyricLines.optJSONObject(current),lyricLines.optJSONObject(current+1),position)
            :-1;
        if(!lyricsTrack.equals(lyricLayoutTrack)||lyricRanges.size()!=lyricLines.length()){
            prepareLyricLayout();activeLyric=-2;activeLyricWord=-2;
        }
        if(current==activeLyric&&word==activeLyricWord)return;
        boolean changedLine=current!=activeLyric;
        activeLyric=current;activeLyricWord=word;
        if(!(lyricsText.getText() instanceof android.text.Spannable))return;
        android.text.Spannable styled=(android.text.Spannable)lyricsText.getText();
        for(Object span:lyricDynamicSpans)styled.removeSpan(span);
        lyricDynamicSpans.clear();
        if(current>=0){
            int[] range=lyricRanges.get(current);
            JSONObject line=lyricLines.optJSONObject(current);
            if(range!=null&&line!=null){
                android.text.style.ForegroundColorSpan activeColor=
                    new android.text.style.ForegroundColorSpan(kinetic?0xffbcbcc9:0xffeeeeee);
                styled.setSpan(activeColor,range[0],range[1],android.text.Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
                lyricDynamicSpans.add(activeColor);
                if(kinetic){
                    java.util.regex.Matcher m=KINETIC_TOKENS.matcher(line.optString("text",""));
                    int ordinal=0;
                    while(m.find()){
                        int begin=range[0]+m.start(),finish=range[0]+m.end();
                        if(ordinal<=word){
                            android.text.style.ForegroundColorSpan lit=
                                new android.text.style.ForegroundColorSpan(0xffffffff);
                            styled.setSpan(lit,begin,finish,android.text.Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
                            lyricDynamicSpans.add(lit);
                        }
                        ordinal++;
                    }
                }
            }
        }
        lyricsText.invalidate();
        if(changedLine&&current>=0){
            int[] highlighted=lyricRanges.get(current);
            final int offset=highlighted==null?0:highlighted[0];
            lyricsText.post(()->{
                if(lyricsText==null||lyricsScroll==null||lyricsText.getLayout()==null)return;
                int line=lyricsText.getLayout().getLineForOffset(
                    Math.min(offset,lyricsText.length()));
                lyricsScroll.smoothScrollTo(0,Math.max(0,
                    lyricsText.getLayout().getLineTop(line)-lyricsScroll.getHeight()/3));
            });
        }
    }

    // Seeded Rhythm uses the same streaming endpoint as the existing Wave.
    // Matching and deduplication happen off the UI thread.
    void seededRhythmByTrack(JSONObject track){
        if(track!=null)startSeededRhythm(new JSONArray().put(track),track);
    }
    void seededRhythmByPlaylist(String playlistID){
        if(user.isEmpty()){auth();return;}
        status.setText("Подбираем похожую музыку…");
        task(()->api.request("api/playlists/"+playlistID+"/tracks"),response->{
            JSONArray seeds=response.optJSONArray("tracks");
            if(seeds==null||seeds.length()==0){status.setText("В плейлисте пока нет треков.");return;}
            startSeededRhythm(seeds,null);
        });
    }
    void startSeededRhythm(JSONArray seeds,JSONObject selected){
        if(ChildPlaybackPolicy.read(this).enabled){status.setText("Подборка недоступна в детском режиме.");return;}
        if(user.isEmpty()){auth();return;}
        if(mixing)return;
        final NativeAPI client=new NativeAPI(this,origin);
        final long ticket=waveRequest.start(client::close);
        final String owner=user;
        final WaveSettings preferences=WaveSettings.read(this,origin,user);
        final Set<String> hidden=hiddenRecommendations(),blocked=hiddenArtists();
        final java.util.List<String> artists=SeededRhythm.artists(seeds);
        mixing=true;status.setText("Подбираем похожую музыку…");
        io.execute(()->{
            try{
                if(!waveRequest.pending(ticket))return;
                final JSONArray playlistCopies=cachedOwnedTracks();
                refreshCatalogVisibility(client,true);
                if(!waveRequest.pending(ticket)||!owner.equals(user))return;
                hidden.addAll(catalogHidden("recommendations"));
                JSONArray local=SeededRhythm.rank(
                    concatTracks(catalog,playlistCopies,queue),seeds,hidden,blocked);
                JSONArray fresh=local;
                if(local.length()<24){
                    java.util.LinkedHashSet<String> excluded=new java.util.LinkedHashSet<>();
                    for(int i=0;i<Math.min(100,seeds.length());i++){
                        JSONObject seed=seeds.optJSONObject(i);if(seed!=null)excluded.add(seed.optString("id"));
                    }
                    String url="api/wave?mix="+UUID.randomUUID()
                        +preferences.query()+"&artists="+java.net.URLEncoder.encode(
                            android.text.TextUtils.join(",",artists),"UTF-8")
                        +"&exclude="+java.net.URLEncoder.encode(limitedExclusions(excluded),"UTF-8");
                    try {
                        JSONObject response=client.search(url);
                        fresh=SeededRhythm.rank(
                            concatTracks(local,response.optJSONArray("tracks")),seeds,hidden,blocked);
                    } catch(Exception offline) {
                        // Keep usable local recommendations if the provider is slow or offline.
                        fresh=local;
                    }
                }
                final JSONArray result=fresh;
                ui.post(()->{
                    if(isDestroyed()||!waveRequest.complete(ticket))return;
                    mixing=false;
                    if(!owner.equals(user))return;
                    if(result.length()==0){
                        status.setText("Не удалось найти похожие треки в доступном каталоге.");
                        return;
                    }
                    JSONArray playing=new JSONArray();
                    if(selected!=null)playing.put(selected);
                    for(int i=0;i<result.length();i++)playing.put(result.optJSONObject(i));
                    JSONArray artistSeeds=new JSONArray();
                    for(String artist:artists)artistSeeds.put(artist);
                    status.setText("");
                    play(playing.optJSONObject(0),playing,true,artistSeeds);
                });
            }catch(Exception error){
                ui.post(()->{
                    if(!isDestroyed()&&waveRequest.complete(ticket)){
                        mixing=false;status.setText(friendly(error));
                    }
                });
            }finally{client.close();}
        });
    }

    // Verified YouTube IDs are stored in Android's private app storage,
    // not in a RAM-only map. They survive restarts and application upgrades.
    private final Set<String> clipPending=new HashSet<>();
    private String clipKey(JSONObject track){
        if(track==null)return "";
        String title=track.optString("title").trim().toLowerCase(java.util.Locale.ROOT);
        String artist=track.optString("artist").trim().toLowerCase(java.util.Locale.ROOT);
        if(title.isEmpty()||artist.isEmpty())return "";
        return origin+"|"+title+"|"+artist;
    }
    private String foundClip(JSONObject track){
        String key=clipKey(track);
        if(key.isEmpty())return null;
        String video=getSharedPreferences("nightwell-clip-links",MODE_PRIVATE)
            .getString(key,null);
        return video!=null&&video.matches("[A-Za-z0-9_-]{11}")?video:null;
    }
    private void searchClip(JSONObject track){
        if(track==null||user.isEmpty()){
            if(status!=null)status.setText("Войди в Nightwell Music для поиска клипов");
            return;
        }
        final String key=clipKey(track);
        if(key.isEmpty()){
            if(status!=null)status.setText("Не указано название или исполнитель трека");
            return;
        }
        if(clipPending.contains(key)){
            if(status!=null)status.setText("Поиск клипа уже выполняется");
            return;
        }
        clipPending.add(key);
        if(status!=null)status.setText("Ищем клип…");
        final String title=track.optString("title"),artist=track.optString("artist");
        final String owner=user,server=origin;
        final NativeAPI client=api;
        final int requestGeneration=generation;
        io.execute(()->{
            String video=null;
            try{
                String url="api/music-videos/clip?title="+java.net.URLEncoder.encode(title,"UTF-8")
                    +"&artist="+java.net.URLEncoder.encode(artist,"UTF-8");
                JSONObject match=client.request(url);
                if(match.optBoolean("available")){
                    String candidate=match.optString("video_id");
                    if(candidate.matches("[A-Za-z0-9_-]{11}"))video=candidate;
                }
            }catch(Exception ignored){}
            final String ready=video;
            ui.post(()->{
                clipPending.remove(key);
                // Persist positive matches only. Network errors never erase
                // existing links and negative results are not saved to disk.
                if(ready!=null)
                    getSharedPreferences("nightwell-clip-links",MODE_PRIVATE)
                        .edit().putString(key,ready).apply();
                if(isDestroyed()||!owner.equals(user)||!server.equals(origin)
                    ||generation!=requestGeneration)return;
                if(ready==null){
                    if(status!=null)status.setText("Клип не найден или поиск временно недоступен");
                }else{
                    if(status!=null)status.setText("");
                    openClip(track);
                }
            });
        });
    }
    void openClip(JSONObject track){
        String video=foundClip(track);
        if(video==null){searchClip(track);return;}
        if(playback!=null)playback.pause();
        android.webkit.WebView web=new android.webkit.WebView(this);
        web.getSettings().setJavaScriptEnabled(true);
        web.getSettings().setDomStorageEnabled(true);
        web.setWebChromeClient(new android.webkit.WebChromeClient());
        String html="<html><head><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"></head>"
            +"<body style=\"margin:0;background:black\"><iframe width=\"100%\" height=\"100%\" "
            +"src=\"https://www.youtube-nocookie.com/embed/"+video+"?playsinline=1&amp;controls=1\" "
            +"allow=\"accelerometer;autoplay;encrypted-media;gyroscope;picture-in-picture\" "
            +"allowfullscreen referrerpolicy=\"strict-origin-when-cross-origin\" style=\"border:0\"></iframe></body></html>";
        web.loadDataWithBaseURL(origin,html,"text/html","UTF-8",null);
        android.widget.FrameLayout videoFrame=new android.widget.FrameLayout(this);
        videoFrame.addView(web,new android.widget.FrameLayout.LayoutParams(-1,dp(260)));
        NightwellDialog dialog=new NightwellDialog.Builder(this)
            .setTitle("Клип · "+track.optString("title")).setView(videoFrame)
            .setNegativeButton("Закрыть",null).create();
        dialog.setOnDismissListener(d->{
            web.stopLoading();
            web.loadUrl("about:blank");
            web.destroy();
        });
        styleSheet(dialog);
        dialog.show();
    }
    private void soundParameter(LinearLayout panel,String title,int max,int initial,java.util.function.IntFunction<String> display,java.util.function.IntConsumer change){
        LinearLayout header=row();TextView name=text(title,14);header.addView(name,new LinearLayout.LayoutParams(0,-2,1));TextView amount=text(display.apply(initial),13);amount.setTextColor(0xaaffffff);header.addView(amount);panel.addView(header);
        PreparingSeekBar slider=new PreparingSeekBar(this);slider.setContentDescription(title);slider.setMax(max);slider.setProgress(initial);
        slider.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener(){public void onProgressChanged(SeekBar bar,int value,boolean fromUser){amount.setText(display.apply(value));if(fromUser)change.accept(value);}public void onStartTrackingTouch(SeekBar bar){}public void onStopTrackingTouch(SeekBar bar){}});
        panel.addView(slider,new LinearLayout.LayoutParams(-1,dp(38)));
    }
    private void trackSoundPanel(JSONObject track){
        if(track==null)return;String id=track.optString("id"),owner=user,server=origin;if(id.isEmpty())return;
        TrackSoundProfile[] draft={TrackSoundProfile.load(this,server,owner,id)};
        LinearLayout outer=column(),summary=row();ImageView art=new ImageView(this);art.setScaleType(ImageView.ScaleType.CENTER_CROP);GradientDrawable clip=new GradientDrawable();clip.setColor(0xff26262a);clip.setCornerRadius(dp(11));art.setBackground(clip);art.setClipToOutline(true);if(artworkCache!=null)artworkCache.load(art,server,track.optString("cover_url"));LinearLayout.LayoutParams ap=new LinearLayout.LayoutParams(dp(48),dp(48));ap.rightMargin=dp(12);summary.addView(art,ap);LinearLayout names=column();TextView title=marqueeText(catalogDisplayTitle(track, ""),15);title.setTypeface(android.graphics.Typeface.DEFAULT,android.graphics.Typeface.BOLD);names.addView(title);TextView artist=marqueeText(track.optString("artist"),12);artist.setTextColor(0x99ffffff);names.addView(artist);summary.addView(names,new LinearLayout.LayoutParams(0,-2,1));outer.addView(summary);
        LinearLayout controls=premiumCard(outer,"");Runnable[] render={null};
        render[0]=()->{
            controls.removeAllViews();TrackSoundProfile profile=draft[0];
            android.widget.Switch enabled=new android.widget.Switch(this);enabled.setText("Индивидуальный звук");styleSwitch(enabled);enabled.setChecked(profile.enabled);controls.addView(enabled);enabled.setOnCheckedChangeListener((b,on)->{profile.enabled=on;render[0].run();});
            if(!profile.enabled)return;
            LinearLayout presets=row();String[] labels={"Оригинал","Slowed","Speed Up"};double[] speeds={1,.8,1.25},pitches={0,-2,2};
            for(int i=0;i<3;i++){final int index=i;TextView preset=sheetAction(labels[i],()->{profile.speed=speeds[index];profile.pitch=pitches[index];render[0].run();});preset.setGravity(Gravity.CENTER);preset.setTextSize(12);if(Math.abs(profile.speed-speeds[i])<.001&&Math.abs(profile.pitch-pitches[i])<.001)preset.setBackground(fieldSurface(0x99ffffff,20));presets.addView(preset,new LinearLayout.LayoutParams(0,dp(44),1));}controls.addView(presets);
            soundParameter(controls,"Скорость",30,(int)Math.round((profile.speed-.5)*20),v->String.format(java.util.Locale.ROOT,"%.2f×",.5+v*.05),v->profile.speed=.5+v*.05);
            soundParameter(controls,"Тональность",24,(int)Math.round(profile.pitch+12),v->String.format(java.util.Locale.ROOT,"%+d пт",v-12),v->profile.pitch=v-12);
            soundParameter(controls,"Громкость",100,(int)Math.round(profile.volume*100),v->v+"%",v->profile.volume=v/100.0);
            TextView space=text("Пространство",15);space.setTypeface(android.graphics.Typeface.DEFAULT,android.graphics.Typeface.BOLD);space.setPadding(0,dp(10),0,dp(6));controls.addView(space);
            LinearLayout roomModes=row();
            TextView dry=sheetAction("Без эффекта",()->{profile.acousticMix=0;render[0].run();});
            TextView room=sheetAction("Acoustic",()->{profile.applyAcoustic();render[0].run();});
            dry.setGravity(Gravity.CENTER);room.setGravity(Gravity.CENTER);dry.setTextSize(12);room.setTextSize(12);
            (profile.acousticSelected()?room:dry).setBackground(fieldSurface(0x99ffffff,20));
            roomModes.addView(dry,new LinearLayout.LayoutParams(0,dp(44),1));roomModes.addView(room,new LinearLayout.LayoutParams(0,dp(44),1));controls.addView(roomModes);
            if(profile.acousticSelected()){
                TextView hint=text("Эффект огромного пустого ангара: отражения от стен и длинный объёмный хвост.",12);hint.setTextColor(0x99ffffff);controls.addView(hint);
                soundParameter(controls,"Глубина",70,(int)Math.round(profile.acousticAmount()),v->v+"%",v->profile.acousticMix=v);
            }
            LinearLayout eqHeader=row();TextView eq=text("Эквалайзер",15);eq.setTypeface(android.graphics.Typeface.DEFAULT,android.graphics.Typeface.BOLD);eqHeader.setPadding(0,dp(10),0,dp(6));eqHeader.setGravity(Gravity.CENTER_VERTICAL);eqHeader.addView(eq,new LinearLayout.LayoutParams(0,-2,1));
            TextView neutral=sheetAction("Нейтральный",()->{java.util.Arrays.fill(profile.bands,0);render[0].run();});neutral.setTextSize(12);eqHeader.addView(neutral);controls.addView(eqHeader);
            String[] frequencies={"60 Гц","250 Гц","1 кГц","4 кГц","12 кГц"};
            for(int i=0;i<5;i++){final int band=i;soundParameter(controls,frequencies[i],24,(int)Math.round((profile.bands[i]+6)*2),v->String.format(java.util.Locale.ROOT,"%+.1f дБ",v*.5-6),v->profile.bands[band]=v*.5-6);}
        };
        render[0].run();
        Runnable save=()->{if(!owner.equals(user)||!server.equals(origin))return;TrackSoundProfile.save(this,server,owner,id,draft[0]);if(playback!=null)playback.refreshTrackSound(id);};
        TextView saveButton=sheetAction("Сохранить",()->{save.run();if(featureWindow!=null)featureWindow.dismiss();});saveButton.setGravity(Gravity.CENTER);saveButton.setTextColor(Color.BLACK);GradientDrawable button=new GradientDrawable();button.setColor(NightwellMaterial.accent(this));button.setCornerRadius(dp(24));saveButton.setBackground(button);addSpacedAction(outer,saveButton,8);
        TextView reset=sheetAction("Сбросить настройки",()->{draft[0]=new TrackSoundProfile();save.run();render[0].run();});reset.setGravity(Gravity.CENTER);outer.addView(reset);featureDialog("Звук трека",outer);
    }
    private void trackMomentsPanel(JSONObject track){
        if(track==null)return;final String id=track.optString("id"),owner=user,server=origin;if(id.isEmpty())return;
        double knownDuration=track.optDouble("duration",0);
        if(playback!=null&&id.equals(currentID)&&playback.player.getDuration()>0)knownDuration=Math.max(knownDuration,playback.player.getDuration()/1000.0);
        final double duration=Double.isFinite(knownDuration)?Math.min(604800,Math.max(0,knownDuration)):0;
        LinearLayout outer=column(),editor=premiumCard(outer,"Фрагмент"),saved=premiumCard(outer,"Сохранённые");
        TextView title=marqueeText(track.optString("title")+" · "+track.optString("artist"),15);outer.addView(title,0);
        JSONArray moments=TrackMoments.load(this,server,owner,id);
        double[] range={0,Math.min(15,duration)};
        boolean[] looping={true};
        EditText name=new EditText(this);name.setSingleLine(true);name.setHint("Название момента (необязательно)");styleField(name);
        TextView span=text("",13);span.setTextColor(0xaaffffff);
        if(duration>=1){
            PreparingSeekBar begin=new PreparingSeekBar(this),finish=new PreparingSeekBar(this);
            int maximum=Math.max(1,(int)Math.round(duration*10));begin.setMax(maximum);finish.setMax(maximum);finish.setProgress((int)Math.round(range[1]*10));
            TextView beginLabel=text("Начало · "+time(range[0]),14),finishLabel=text("Конец · "+time(range[1]),14);
            Runnable refresh=()->{beginLabel.setText("Начало · "+time(range[0]));finishLabel.setText("Конец · "+time(range[1]));span.setText("Фрагмент · "+String.format(java.util.Locale.ROOT,"%.1f с",range[1]-range[0]));};
            begin.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener(){public void onProgressChanged(SeekBar bar,int v,boolean fromUser){if(!fromUser)return;range[0]=Math.max(0,Math.min(duration-1,v/10.0));range[1]=Math.min(duration,Math.max(range[1],range[0]+1));begin.setProgress((int)Math.round(range[0]*10));finish.setProgress((int)Math.round(range[1]*10));refresh.run();}public void onStartTrackingTouch(SeekBar b){}public void onStopTrackingTouch(SeekBar b){}});
            finish.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener(){public void onProgressChanged(SeekBar bar,int v,boolean fromUser){if(!fromUser)return;range[1]=Math.min(duration,Math.max(1,v/10.0));range[0]=Math.max(0,Math.min(range[0],range[1]-1));begin.setProgress((int)Math.round(range[0]*10));finish.setProgress((int)Math.round(range[1]*10));refresh.run();}public void onStartTrackingTouch(SeekBar b){}public void onStopTrackingTouch(SeekBar b){}});
            editor.addView(beginLabel);editor.addView(begin,new LinearLayout.LayoutParams(-1,dp(40)));editor.addView(finishLabel);editor.addView(finish,new LinearLayout.LayoutParams(-1,dp(40)));editor.addView(span);refresh.run();
            editor.addView(name);
        }else editor.addView(text("Запусти трек, чтобы определить его длительность и создать момент.",14));
        android.widget.Switch loop=new android.widget.Switch(this);loop.setText("Зацикливать");styleSwitch(loop);loop.setChecked(true);loop.setOnCheckedChangeListener((b,v)->looping[0]=v);editor.addView(loop);
        Runnable[] render={null};
        render[0]=()->{saved.removeAllViews();TextView heading=text("Сохранённые",16);heading.setTypeface(android.graphics.Typeface.DEFAULT,android.graphics.Typeface.BOLD);saved.addView(heading);
            if(moments.length()==0)saved.addView(text("Пока нет сохранённых моментов.",14));
            for(int i=0;i<moments.length();i++){final int index=i;JSONObject moment=moments.optJSONObject(i);if(moment==null)continue;LinearLayout line=row();line.setMinimumHeight(dp(54));
                TextView playButton=sheetAction("▶  "+moment.optString("name")+"\n"+time(moment.optDouble("start"))+" – "+time(moment.optDouble("end")),()->{if(!owner.equals(user)||!server.equals(origin))return;if(playback==null)return;if(!id.equals(currentID)){JSONArray q=new JSONArray().put(track);play(track,q,false);}if(playback.playMoment(id,moment.optDouble("start"),moment.optDouble("end"),looping[0])){if(featureWindow!=null)featureWindow.dismiss();}else status.setText("Не удалось воспроизвести момент.");});line.addView(playButton,new LinearLayout.LayoutParams(0,-2,1));
                TextView remove=action("×",()->{if(!owner.equals(user)||!server.equals(origin))return;moments.remove(index);TrackMoments.save(this,server,owner,id,moments);render[0].run();});remove.setContentDescription("Удалить "+moment.optString("name"));line.addView(remove,new LinearLayout.LayoutParams(dp(44),dp(48)));saved.addView(line);
            }
        };
        if(duration>=1){TextView save=sheetAction("Сохранить момент",()->{if(!owner.equals(user)||!server.equals(origin)||range[1]-range[0]<.999)return;try{String label=name.getText().toString().trim();JSONObject moment=new JSONObject().put("id",java.util.UUID.randomUUID().toString()).put("name",label.isEmpty()?"Момент "+time(range[0]):label).put("start",range[0]).put("end",range[1]);for(int i=Math.min(49,moments.length());i>0;i--)moments.put(i,moments.optJSONObject(i-1));moments.put(0,moment);TrackMoments.save(this,server,owner,id,moments);name.setText("");render[0].run();}catch(Exception ignored){}});save.setGravity(Gravity.CENTER);editor.addView(save);}
        if(id.equals(currentID)){TextView whole=sheetAction("Играть трек целиком",()->{if(playback!=null)playback.clearMoment(id);if(featureWindow!=null)featureWindow.dismiss();});outer.addView(whole);}
        render[0].run();featureDialog("Моменты",outer);
    }
    private boolean replacementBusy;
    private static boolean containsTrack(JSONArray tracks,String id){if(tracks==null)return false;for(int i=0;i<tracks.length();i++){JSONObject t=tracks.optJSONObject(i);if(t!=null&&id.equals(t.optString("id")))return true;}return false;}
    private String replacementOrderKey(String playlist){return origin+"|"+user+"|"+playlist;}
    private boolean canonicalPlaylistOrder(String playlist){
        return getSharedPreferences("nw-replacement-order",MODE_PRIVATE).getBoolean(replacementOrderKey(playlist)+"|server-v2",false);
    }
    private void acceptPlaylistOrderVersion(String playlist,int version){
        android.content.SharedPreferences.Editor edit=getSharedPreferences("nw-replacement-order",MODE_PRIVATE).edit();
        if(version>=2)edit.putBoolean(replacementOrderKey(playlist)+"|server-v2",true).remove(replacementOrderKey(playlist));
        else edit.remove(replacementOrderKey(playlist)+"|server-v2");
        edit.apply();
    }
    private JSONArray orderedPlaylistReplacement(JSONArray tracks,String playlist){
        if(canonicalPlaylistOrder(playlist))return tracks;
        try{return ReplacementOrder.mergeTracks(tracks,new JSONArray(getSharedPreferences("nw-replacement-order",MODE_PRIVATE).getString(replacementOrderKey(playlist),"[]")),true);}catch(Exception e){return tracks;}
    }
    private void replacementPanel(JSONObject original){
        if(original==null||original.optString("id").isEmpty())return;
        final String owner=user,server=origin,old=original.optString("id");final NativeAPI client=api;
        LinearLayout outer=column(),results=column();TextView explanation=text("Выбери другую запись и нажми «Заменить». Прослушивание само по себе не изменяет избранное или плейлисты.",13);explanation.setTextColor(0xaaffffff);outer.addView(explanation);
        TextView note=text("Ищем другую запись…",13);outer.addView(note);outer.addView(results);
        JSONArray local=new JSONArray();for(JSONArray source:new JSONArray[]{catalog,queue,shown})if(source!=null)for(int i=0;i<source.length();i++)local.put(source.optJSONObject(i));final JSONArray owned=playlists;
        featureDialog("Найти замену",outer);final Dialog window=featureWindow;
        playlistIndexer.execute(()->{
            JSONArray remote=null;try{if(!owner.isEmpty())remote=client.request("api/tracks?q="+Uri.encode(original.optString("artist")+" "+original.optString("title"))).optJSONArray("tracks");}catch(Exception ignored){}
            if(remote!=null)for(int i=0;i<remote.length();i++)local.put(remote.optJSONObject(i));
            java.util.LinkedHashMap<String,JSONObject> unique=new java.util.LinkedHashMap<>();
            for(int i=0;i<local.length();i++){JSONObject t=local.optJSONObject(i);if(t!=null&&ReplacementOrder.score(original,t)>0)unique.putIfAbsent(t.optString("id"),t);}
            java.util.ArrayList<JSONObject> found=new java.util.ArrayList<>(unique.values());found.sort((x,y)->Integer.compare(ReplacementOrder.score(original,y),ReplacementOrder.score(original,x)));
            java.util.ArrayList<JSONObject> matches=new java.util.ArrayList<>();
            for(int i=0;i<owned.length();i++){JSONObject item=owned.optJSONObject(i);if(item==null)continue;String id=item.optString("id");if(!id.matches("[A-Za-z0-9_-]+"))continue;try{JSONArray tracks=client.request("api/playlists/"+id+"/tracks").optJSONArray("tracks");if(containsTrack(tracks,old))matches.add(item);}catch(Exception ignored){}}
            ui.post(()->{if(isDestroyed()||!window.isShowing()||!owner.equals(user)||!server.equals(origin)||client!=api)return;note.setText(found.isEmpty()?"Подходящих записей пока нет.":"Выбери подходящий вариант.");
                for(int i=0;i<Math.min(12,found.size());i++){JSONObject candidate=found.get(i);LinearLayout card=premiumCard(results,"");LinearLayout header=row();ImageView art=new ImageView(this);art.setScaleType(ImageView.ScaleType.CENTER_CROP);art.setBackground(fieldSurface(0x20ffffff,9));art.setClipToOutline(true);if(artworkCache!=null)artworkCache.load(art,server,candidate.optString("cover_url"));header.addView(art,new LinearLayout.LayoutParams(dp(44),dp(44)));
                    LinearLayout info=column();info.setPadding(dp(10),0,0,0);info.addView(marqueeText(catalogDisplayTitle(candidate, ""),15));TextView sub=marqueeText(candidate.optString("artist"),12);sub.setTextColor(0xaaffffff);info.addView(sub);header.addView(info,new LinearLayout.LayoutParams(0,-2,1));
                    TextView audition=action("▶",()->{if(playback!=null&&owner.equals(user)&&server.equals(origin)){if(queue.length()==0){play(candidate,new JSONArray().put(candidate),false);return;}if(playback.previewReplacement(candidate)){queue=new JSONObjectSafe(playback.snapshot(true)).tracks();updatePlayback();}else note.setText("Не удалось открыть запись.");}});audition.setContentDescription("Послушать");header.addView(audition,new LinearLayout.LayoutParams(dp(44),dp(44)));card.addView(header);
                    TextView replace=sheetAction("Заменить",()->{
                        java.util.ArrayList<String> labels=new java.util.ArrayList<>(),targets=new java.util.ArrayList<>();
                        if(containsTrack(queue,old)){labels.add("В очереди воспроизведения");targets.add("queue");}
                        if(likes.contains(old)){labels.add("В избранном");targets.add("favorites");}
                        for(JSONObject playlist:matches){labels.add("В «"+playlist.optString("name")+"»");targets.add("playlist|"+playlist.optString("id"));}
                        if(targets.isEmpty()){note.setText("Трек не найден в очереди, избранном или доступных плейлистах.");return;}
                        nightwellOptions("Где заменить?",labels.toArray(new String[0]),index->nightwellOptions("Заменить трек?\n"+original.optString("title")+" → "+candidate.optString("title"),new String[]{"Заменить · "+labels.get(index),"Отмена"},choice->{if(choice==0)replaceRecording(original,candidate,targets.get(index),note,owner,server,client);}));
                    });replace.setGravity(Gravity.CENTER);replace.setTextColor(Color.BLACK);replace.setBackground(fieldSurface(NightwellMaterial.accent(this),24));addSpacedAction(card,replace,0);
                }
            });
        });
    }
    private static final class JSONObjectSafe{
        private final JSONObject value;JSONObjectSafe(String text){JSONObject parsed;try{parsed=new JSONObject(text);}catch(Exception e){parsed=new JSONObject();}value=parsed;}
        JSONArray tracks(){JSONArray a=value.optJSONArray("queueTracks");return a==null?new JSONArray():a;}
    }
    private void replaceRecording(JSONObject original,JSONObject candidate,String target,TextView note,String owner,String server,NativeAPI client){
        if(replacementBusy||!owner.equals(user)||!server.equals(origin)||client!=api)return;String old=original.optString("id"),next=candidate.optString("id");if(!old.matches("[A-Za-z0-9_-]+")||!next.matches("[A-Za-z0-9_-]+")||old.equals(next))return;
        if("queue".equals(target)){boolean ok=playback!=null&&playback.replaceQueueRecording(old,candidate);if(ok){queue=new JSONObjectSafe(playback.snapshot(true)).tracks();updatePlayback();updateList();publishLive(false);}note.setText(ok?"Трек заменён в очереди.":"Не удалось заменить трек в очереди.");return;}
        boolean favorite="favorites".equals(target);String playlist=favorite?"":target.substring("playlist|".length());if(owner.isEmpty()||(!favorite&&!playlist.matches("[A-Za-z0-9_-]+")))return;
        if(favorite&&!favoritePending.isEmpty()){note.setText("Дождись завершения изменений избранного.");return;}
        JSONArray beforeOrder=favorite?favoriteTracks.orderIds(likes):new JSONArray();
        replacementBusy=true;note.setText("Заменяем трек…");if(favorite){favoritePending.add(old);favoritePending.add(next);favoriteRevision++;}
        if(!favorite)playlistMutationRevision++;
        playlistMutationIO.execute(()->{JSONArray verified=null,desired=null;String error="";boolean canonical=false;
            String path=favorite?"api/likes":"api/playlists/"+playlist+"/tracks",key=favorite?"ids":"tracks";
            try{
                JSONObject snapshot=client.request(path);
                JSONArray before=snapshot.optJSONArray(key);if(before==null)throw new java.io.IOException("no collection");
                canonical=!favorite&&snapshot.optInt("playlist_order_version")>=2;
                if(canonical){
                    JSONObject replaced=client.request("api/playlists/"+playlist+"/replace/"+old+"/"+next,"POST",null);
                    verified=replaced.optJSONArray("tracks");
                    if(verified==null||!containsTrack(verified,next)||containsTrack(verified,old))throw new java.io.IOException("not confirmed");
                    desired=ReplacementOrder.ids(verified);
                }else{
                JSONArray ids=favorite?before:ReplacementOrder.ids(before);if(!ReplacementOrder.has(ids,old))throw new java.io.IOException("original missing");
                JSONArray preferred=favorite?beforeOrder:new JSONArray(getSharedPreferences("nw-replacement-order",MODE_PRIVATE).getString(server+"|"+owner+"|"+playlist,"[]"));
                JSONArray ordered=ReplacementOrder.merge(ids,preferred,favorite);
                if(!ReplacementOrder.has(ids,next))client.request(path+"/"+next,"POST",null);
                JSONArray added=client.request(path).optJSONArray(key);if(added==null||!ReplacementOrder.has(favorite?added:ReplacementOrder.ids(added),next))throw new java.io.IOException("not added");
                if(!owner.equals(user)||!server.equals(origin)||client!=api)throw new java.io.IOException("session changed");
                client.request(path+"/"+old,"DELETE",null);
                verified=client.request(path).optJSONArray(key);
                JSONArray actual=verified==null?new JSONArray():favorite?verified:ReplacementOrder.ids(verified);
                if(!ReplacementOrder.has(actual,next)||ReplacementOrder.has(actual,old))throw new java.io.IOException("not confirmed");
                desired=ReplacementOrder.merge(actual,ReplacementOrder.replace(ordered,old,next),favorite);
                }
            }catch(Exception e){error="Не удалось подтвердить замену. Обнови коллекцию и повтори.";}
            final JSONArray confirmed=verified,order=desired;final String failure=error;final boolean authoritative=canonical;
            ui.post(()->{replacementBusy=false;if(!owner.equals(user)||!server.equals(origin)||client!=api)return;
                if(favorite){favoritePending.remove(old);favoritePending.remove(next);favoriteRevision++;}
                if(!failure.isEmpty()||confirmed==null||order==null){note.setText(failure);if(!owner.isEmpty())loadLibrary(owner);return;}
                if(favorite){HashSet<String> actual=new HashSet<>();for(int i=0;i<confirmed.length();i++)actual.add(confirmed.optString(i));for(String pending:favoritePending){if(likes.contains(pending))actual.add(pending);else actual.remove(pending);}likes.clear();likes.addAll(actual);favoriteTracks.remember(candidate);favoriteTracks.applyOrder(order,likes);favoriteTracks.reconcile(likes,confirmed,null);saveFavoriteIndex();saveLibrarySnapshot();refreshFavoriteButtons();if(!TrackSoundProfile.load(this,server,owner,next).enabled)TrackSoundProfile.save(this,server,owner,next,TrackSoundProfile.load(this,server,owner,old));if(autoFavoritesEnabled())download(new JSONArray().put(candidate));if(!full&&("Избранное".equals(screen)||"Медиатека".equals(screen)))showScreen();}
                else{acceptPlaylistOrderVersion(playlist,authoritative?2:0);JSONArray sorted=authoritative?confirmed:ReplacementOrder.mergeTracks(confirmed,order,true);if(!authoritative)getSharedPreferences("nw-replacement-order",MODE_PRIVATE).edit().putString(replacementOrderKey(playlist),order.toString()).apply();PlaylistSnapshotCache.write(this,playlistSnapshotKey(playlist),sorted.toString());playlistMutationRevision++;ownedSearchIndex=null;if(playlist.equals(selectedPlaylist)){shown=sorted;updateList();}}
                note.setText("Трек заменён. Исходная позиция сохранена.");
            });
        });
    }
    private void showSleepTimer(){
        if(playback==null)return;
        LinearLayout panel=column();panel.setPadding(dp(8),dp(8),dp(8),dp(8));
        TextView countdown=text("Выключен",32);countdown.setGravity(Gravity.CENTER);panel.addView(countdown);
        TextView hint=text("До автоматической паузы",13);hint.setGravity(Gravity.CENTER);panel.addView(hint);
        EditText minutes=new EditText(this);styleField(minutes);minutes.setSingleLine(true);
        minutes.setInputType(android.text.InputType.TYPE_CLASS_NUMBER);
        minutes.setFilters(new InputFilter[]{new InputFilter.LengthFilter(3)});
        minutes.setText("30");minutes.setHint("Минуты, от 1 до 180");
        LinearLayout presets=row();
        for(int value:new int[]{15,30,45,60}){
            TextView choice=sheetAction(value+" мин",()->minutes.setText(String.valueOf(value)));
            choice.setGravity(Gravity.CENTER);choice.setPadding(dp(4),dp(6),dp(4),dp(6));
            presets.addView(choice,new LinearLayout.LayoutParams(0,dp(44),1));
        }
        panel.addView(presets);panel.addView(minutes);
        panel.addView(sheetAction("Запустить таймер",()->{
            if(playback==null)return;
            int value;
            try{value=Integer.parseInt(minutes.getText().toString());}catch(Exception invalid){minutes.setError("От 1 до 180 минут");return;}
            if(value<1||value>180){minutes.setError("От 1 до 180 минут");return;}
            minutes.setError(null);playback.setSleepTimerMinutes(value);
        }));
        panel.addView(sheetAction("Выключить таймер",()->{if(playback!=null)playback.setSleepTimerMinutes(0);}));
        NightwellDialog dialog=new NightwellDialog.Builder(this).setTitle("Таймер сна").setView(panel).setNegativeButton("Готово",null).create();
        styleSheet(dialog);dialog.show();
        Runnable refresh=new Runnable(){@Override public void run(){
            if(isDestroyed()||!dialog.isShowing())return;
            long left=playback==null?0:(playback.sleepTimerRemainingMs()+999)/1000;
            countdown.setText(left==0?"Выключен":String.format(java.util.Locale.ROOT,"%d:%02d",left/60,left%60));
            hint.setText(left==0?"Музыка остановится через выбранное время":"До автоматической паузы");
            ui.postDelayed(this,1000);
        }};
        ui.post(refresh);
    }
    void fullPlayerMenu(JSONObject track){
        boolean video=foundClip(track)!=null;
        boolean classic="classic".equals(getSharedPreferences("appearance",MODE_PRIVATE)
            .getString("nw-cover-style","immersive"));
        boolean animate=getSharedPreferences("appearance",MODE_PRIVATE)
            .getBoolean("nw-animated-album-artwork",true);
        java.util.List<String> options=new java.util.ArrayList<>();
        options.add("Твой ритм по треку");
        options.add(video?"Клип":"Найти клип");
        options.add("Качество звука");options.add("Таймер сна");options.add("Поделиться");options.add("Моменты");options.add("Найти замену");
        
        if(!classic)options.add(animate?"Отключить анимацию обложки":"Включить анимацию обложки");
        options.add("Действия с треком");
        nightwellOptions("Плеер",options.toArray(new String[0]),n->{
            String item=options.get(n);
            if(item.equals("Твой ритм по треку"))seededRhythmByTrack(track);
            else if(item.equals("Клип")||item.equals("Найти клип"))openClip(track);
            else if(item.equals("Качество звука"))qualityPlayerMenu();
            else if(item.equals("Таймер сна"))showSleepTimer();
            else if(item.equals("Поделиться"))share(origin+"track/"+track.optString("id"));
            else if(item.equals("Моменты"))trackMomentsPanel(track);
            else if(item.equals("Найти замену"))replacementPanel(track);
            
            else if(item.contains("анимацию обложки")){
                getSharedPreferences("appearance",MODE_PRIVATE).edit()
                    .putBoolean("nw-animated-album-artwork",!animate).apply();
                if(full)openPlayer();
            }else trackMenu(track);
        });
    }
    void qualityPlayerMenu(){
        final String[] labels={"Авто","Низкое","Среднее","Высокое"};
        final String[] codes={"auto","low","medium","high"};
        String chosen=getSharedPreferences("playback",MODE_PRIVATE)
            .getString("nw-audio-quality","auto");
        if("economy".equals(chosen))chosen="low";
        String[] options=new String[labels.length];
        for(int i=0;i<labels.length;i++)
            options[i]=(codes[i].equals(chosen)?"✓  ":"")+labels[i];
        nightwellOptions("Качество звука",options,selection->{
            String quality=codes[selection];
            getSharedPreferences("playback",MODE_PRIVATE).edit()
                .putString("nw-audio-quality",quality).apply();
            lastQualityNoticeKey="";
            status.setText("Качество изменится со следующего трека");
            verifyAudioQualitySupport();
        });
    }
    void trackMenu(JSONObject track){
        String id=track.optString("id");
        final boolean video=foundClip(track)!=null;
        java.util.List<String> actionsList=new java.util.ArrayList<>();
        actionsList.add("Твой ритм по треку");
        actionsList.add(video?"Клип":"Найти клип");
        boolean downloaded=OfflineStore.audioForOwner(this,origin,user,track.optString("_offline_account",user),id)!=null;
        actionsList.addAll(java.util.Arrays.asList(
            likes.contains(id)?"Убрать из избранного":"В избранное",
            downloaded?"Удалить загрузку":"Скачать","Поделиться","Добавить в плейлист",
            hiddenRecommendations().contains(id)?"Вернуть в рекомендации":"Не рекомендовать",
            isArtistHidden(track)?"Вернуть исполнителя":"Не рекомендовать исполнителя"));
        actionsList.add("Звук трека");actionsList.add("Моменты");actionsList.add("Найти замену");
        if(!togetherCode.isEmpty()&&!user.isEmpty())
            actionsList.add("Добавить в совместное прослушивание");
        nightwellOptions(track.optString("title","Действия с треком"),
            actionsList.toArray(new String[0]),chosen->{
                if(chosen==0){seededRhythmByTrack(track);return;}
                if(chosen==1){openClip(track);return;}
                if("Звук трека".equals(actionsList.get(chosen))){trackSoundPanel(track);return;}
                if("Моменты".equals(actionsList.get(chosen))){trackMomentsPanel(track);return;}
                if("Найти замену".equals(actionsList.get(chosen))){replacementPanel(track);return;}
                if("Добавить в совместное прослушивание".equals(actionsList.get(chosen))){
                    String room=togetherCode;
                    if(room.isEmpty())return;
                    task(()->api.request("api/together/rooms/"+room+"/queue","POST",
                        new JSONObject().put("track_id",id)),v->status.setText("Трек добавлен в общую очередь"));
                    return;
                }
                int n=chosen-2;
                if(n==0)toggleFavorite(track);
                else if(n==1){
                    if(downloaded){
                        task(()->new JSONObject(OfflineStore.operation(this,origin,
                            new JSONObject().put("op","remove").put("account",track.optString("_offline_account",user.isEmpty()?"device":user))
                                .put("id",id).toString())),
                            result->{status.setText(result.optBoolean("ok")?"Загрузка удалена":result.optString("error","Не удалось удалить загрузку"));if(screen.equals("Офлайн"))showScreen();});
                    }else download(new JSONArray().put(track));
                }
                else if(n==2)share(origin+"track/"+id);
                else if(n==4)toggleRecommendationHidden(track);
                else if(n==5)toggleArtistHidden(track);
                else {
                    String[] names=new String[playlists.length()];
                    for(int i=0;i<names.length;i++)names[i]=playlists.optJSONObject(i).optString("name");
                    NightwellDialog choose=new NightwellDialog.Builder(this).setTitle("В плейлист")
                        .setItems(names,(x,i)->{
                            JSONObject target=playlists.optJSONObject(i);
                            if(target!=null)addPlaylistTrackAtFront(target.optString("id"),id);
                        }).create();
                    styleSheet(choose);choose.show();
                }
            });
    }
    private void addPlaylistTrackAtFront(String playlist,String id){
        if(playlist.isEmpty()||id.isEmpty()||playlistMutationIO.isShutdown())return;
        final String owner=user,server=origin;final NativeAPI client=api;
        final String path="api/playlists/"+Uri.encode(playlist)+"/tracks";
        final String orderKey=replacementOrderKey(playlist),snapshotKey=playlistSnapshotKey(playlist);
        playlistMutationRevision++;
        playlistMutationIO.execute(()->{
            try{
                if(!owner.equals(user)||!server.equals(origin)||client!=api)return;
                android.content.SharedPreferences preferences=getSharedPreferences("nw-replacement-order",MODE_PRIVATE);
                boolean canonical=preferences.getBoolean(orderKey+"|server-v2",false);
                JSONArray before=null;
                if(!canonical){
                    JSONObject snapshot=client.request(path);
                    before=snapshot.optJSONArray("tracks");
                    if(before==null)throw new java.io.IOException("Не удалось получить плейлист");
                    canonical=snapshot.optInt("playlist_order_version")>=2;
                }
                JSONObject mutation=client.request(path+"/"+Uri.encode(id)+"?snapshot=1","POST",null);
                JSONArray result=mutation.optJSONArray("tracks");
                int version=mutation.optInt("playlist_order_version");
                JSONArray preferred=new JSONArray();
                if(version<2||result==null){
                    JSONArray after=client.request(path).optJSONArray("tracks");
                    if(after==null||!containsTrack(after,id))throw new java.io.IOException("Сервер не подтвердил добавление");
                    if(before!=null){
                        JSONArray previous=new JSONArray(preferences.getString(orderKey,"[]"));
                        JSONArray oldOrder=ReplacementOrder.ids(ReplacementOrder.mergeTracks(before,previous,true));
                        if(!containsTrack(before,id))preferred.put(id);
                        for(int j=0;j<oldOrder.length();j++)preferred.put(oldOrder.optString(j));
                    }
                    result=ReplacementOrder.mergeTracks(after,preferred,true);
                    version=0;
                }
                if(!containsTrack(result,id))throw new java.io.IOException("Сервер не подтвердил добавление");
                final JSONArray tracks=result,order=preferred;final int protocol=version;
                if(!owner.equals(user)||!server.equals(origin)||client!=api)return;
                android.content.SharedPreferences.Editor edit=preferences.edit();
                if(protocol>=2)edit.putBoolean(orderKey+"|server-v2",true).remove(orderKey);
                else edit.remove(orderKey+"|server-v2").putString(orderKey,order.toString());
                edit.apply();
                PlaylistSnapshotCache.write(this,snapshotKey,tracks.toString());
                ui.post(()->{
                    if(!owner.equals(user)||!server.equals(origin)||client!=api||isDestroyed())return;
                    playlistMutationRevision++;ownedSearchIndex=null;
                    if(playlist.equals(selectedPlaylist)){shown=tracks;updateList();}
                });
            }catch(Exception failed){
                ui.post(()->{if(!isDestroyed()&&owner.equals(user)&&server.equals(origin)&&status!=null)status.setText(friendly(failed));});
            }
        });
    }
    private void loadPlaylistCoverFromSnapshot(ImageView target,String id){
        final String key=playlistSnapshotKey(id),server=origin,owner=user;
        final java.lang.ref.WeakReference<ImageView> ref=new java.lang.ref.WeakReference<>(target);
        if(playlistCoverIO.isShutdown())return;
        playlistCoverIO.execute(()->{
            String cover="";
            try{
                JSONArray tracks=new JSONArray(PlaylistSnapshotCache.read(this,key,"[]"));
                for(int i=0;i<Math.min(8,tracks.length());i++){
                    JSONObject t=tracks.optJSONObject(i);
                    if(t!=null&&!t.optString("cover_url").isEmpty()){cover=t.optString("cover_url");break;}
                }
            }catch(Exception ignored){}
            if(cover.isEmpty())return;
            final String result=cover;
            ui.post(()->{ImageView view=ref.get();if(!isDestroyed()&&view!=null&&view.isAttachedToWindow()
                &&server.equals(origin)&&owner.equals(user)&&artworkCache!=null)artworkCache.load(view,server,result);});
        });
    }
    private String playlistSnapshotKey(String id){return "playlist|"+origin+"|"+user+"|"+id;}
    void openPlaylist(JSONObject p){
        if(showDeviceLimitDialog())return;
        final int gen=++generation;api.cancelSearch();
        if(pendingSearch!=null)ui.removeCallbacks(pendingSearch);
        final String id=p.optString("id");
        screenTransitionDirection=1;screen=p.optString("name");selectedPlaylist=id;
        if(smokeMode){shown=catalog;showScreen();updateList();return;}
        final String cacheKey=playlistSnapshotKey(id),owner=user,server=origin;
        final NativeAPI client=api;
        final long revision=playlistMutationRevision;
        final String legacyOrder=getSharedPreferences("nw-replacement-order",MODE_PRIVATE).getString(replacementOrderKey(id),"[]");
        final boolean canonical=canonicalPlaylistOrder(id);
        final JSONObject records=currentCatalogRecords();
        shown=new JSONArray();showScreen();updateList();
        if(io.isShutdown())return;
        io.execute(()->{
            try{
                String cached=PlaylistSnapshotCache.read(this,cacheKey,null);
                if(cached!=null){
                    JSONArray tracks=new JSONArray(cached);
                    if(!canonical)tracks=ReplacementOrder.mergeTracks(tracks,new JSONArray(legacyOrder),true);
                    final JSONArray prepared=CatalogSyncCache.merge(tracks,records);
                    for(int i=0;i<prepared.length();i++)NativeAPI.normalizeTrack(prepared.optJSONObject(i));
                    ui.post(()->{
                        if(isDestroyed()||gen!=generation||revision!=playlistMutationRevision||client!=api||!id.equals(selectedPlaylist)||!owner.equals(user)||!server.equals(origin))return;
                        shown=prepared;updateList();
                    });
                }
            }catch(Exception ignored){}
            try{
                JSONObject response=client.request("api/playlists/"+android.net.Uri.encode(id)+"/tracks");
                JSONArray tracks=response.optJSONArray("tracks");if(tracks==null)return;
                int version=response.optInt("playlist_order_version");
                if(version<2)try{tracks=ReplacementOrder.mergeTracks(tracks,new JSONArray(legacyOrder),true);}catch(Exception ignored){}
                final JSONArray prepared=CatalogSyncCache.merge(tracks,records);
                final String payload=prepared.toString();
                ui.post(()->{
                    if(isDestroyed()||gen!=generation||revision!=playlistMutationRevision||client!=api||!id.equals(selectedPlaylist)||!owner.equals(user)||!server.equals(origin))return;
                    acceptPlaylistOrderVersion(id,version);
                    shown=prepared;updateList();ownedSearchIndex=null;
                    if(!playlistMutationIO.isShutdown())playlistMutationIO.execute(()->PlaylistSnapshotCache.write(this,cacheKey,payload));
                });
            }catch(Exception failed){ui.post(()->{if(!isDestroyed()&&gen==generation&&client==api&&id.equals(selectedPlaylist)&&status!=null)status.setText(friendly(failed));});}
        });
    }
    void nightwellOptions(String title,String[] options,java.util.function.IntConsumer selected){
        LinearLayout panel=column();panel.setPadding(dp(4),dp(4),dp(4),dp(8));
        NightwellDialog dialog=new NightwellDialog.Builder(this).setTitle(title).setView(panel).create();
        for(int index=0;index<options.length;index++){
            final int choice=index;
            TextView entry=sheetAction(options[index],()->{dialog.dismiss();selected.accept(choice);});
            entry.setTextSize(16);
            entry.setMinHeight(dp(49));
            entry.setPadding(dp(16),0,dp(16),0);
            entry.setBackground(touchSurface(0x10ffffff,16));
            LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(-1,dp(49));
            lp.setMargins(0,dp(4),0,dp(4));panel.addView(entry,lp);
        }
        styleNavigationSheet(dialog);dialog.show();
    }
    private final java.util.Set<String> managingPlaylists=new java.util.HashSet<>();
    private JSONObject ownedPlaylist(String id){
        for(int i=0;i<playlists.length();i++){
            JSONObject p=playlists.optJSONObject(i);
            if(p!=null&&id.equals(p.optString("id")))return p;
        }
        return null;
    }
    private void renameOwnedPlaylist(String id){
        JSONObject playlist=ownedPlaylist(id);
        if(playlist==null||user.isEmpty())return;
        EditText field=new EditText(this);
        field.setText(playlist.optString("name"));field.setSingleLine(true);field.setSelectAllOnFocus(true);
        NightwellDialog dialog=new NightwellDialog.Builder(this).setTitle("Переименовать плейлист")
            .setView(field).setPositiveButton("Сохранить",(d,n)->{
                String name=field.getText().toString().trim();
                if(name.isEmpty()||name.codePointCount(0,name.length())>80){
                    android.widget.Toast.makeText(this,"Название должно содержать от 1 до 80 символов",android.widget.Toast.LENGTH_LONG).show();
                    return;
                }
                mutateOwnedPlaylist(id,name);
            }).setNegativeButton("Отмена",null).create();
        styleSheet(dialog);dialog.show();
    }
    private void deleteOwnedPlaylist(String id){
        JSONObject playlist=ownedPlaylist(id);
        if(playlist==null||user.isEmpty())return;
        NightwellDialog confirm=new NightwellDialog.Builder(this)
            .setMessage("Удалить плейлист «"+playlist.optString("name")+"» из аккаунта?")
            .setNegativeButton("Отмена",null)
            .setPositiveButton("Удалить",(d,b)->mutateOwnedPlaylist(id,null)).create();
        styleSheet(confirm);confirm.show();
    }
    private void mutateOwnedPlaylist(String id,String name){
        if(user.isEmpty()||ownedPlaylist(id)==null||playlistMutationIO.isShutdown())return;
        final NativeAPI client=api;
        final String owner=user,server=origin,cacheKey=playlistSnapshotKey(id);
        final String pendingKey=server+"|"+owner+"|"+id;
        if(!managingPlaylists.add(pendingKey))return;
        playlistMutationIO.execute(()->{
            try{
                JSONObject response=client.request("api/playlists/"+android.net.Uri.encode(id),
                    name==null?"DELETE":"PATCH",name==null?null:new JSONObject().put("name",name));
                if(name!=null&&(!id.equals(response.optString("id"))||response.optString("name").isEmpty()))
                    throw new java.io.IOException("Сервер не подтвердил переименование");
                if(name==null)PlaylistSnapshotCache.remove(this,cacheKey);
                ui.post(()->{
                    managingPlaylists.remove(pendingKey);
                    if(isDestroyed()||client!=api||!owner.equals(user)||!server.equals(origin))return;
                    libraryGeneration++;playlistMutationRevision++;ownedSearchIndex=null;
                    JSONArray next=new JSONArray();
                    JSONObject updated=null;
                    for(int i=0;i<playlists.length();i++){
                        JSONObject p=playlists.optJSONObject(i);if(p==null)continue;
                        if(id.equals(p.optString("id"))){
                            if(name==null)continue;
                            try{p=new JSONObject(p.toString()).put("name",response.optString("name"));}catch(JSONException ignored){}
                            updated=p;
                        }
                        next.put(p);
                    }
                    playlists=next;saveLibrarySnapshot();
                    if(id.equals(selectedPlaylist)){
                        if(name==null)navigate("Плейлисты");
                        else if(updated!=null){screen=updated.optString("name");showScreen();updateList();}
                    }else if(!full&&(screen.equals("Плейлисты")||screen.equals("Медиатека")))showScreen();
                    loadLibrary(owner,false);
                });
            }catch(Exception ex){ui.post(()->{
                managingPlaylists.remove(pendingKey);
                if(!isDestroyed()&&client==api&&owner.equals(user)&&server.equals(origin))
                    android.widget.Toast.makeText(this,friendly(ex),android.widget.Toast.LENGTH_LONG).show();
            });}
        });
    }
    void collectionMenu(String kind,String id){
        String[] options=kind.equals("playlist")
            ?new String[]{"Твой ритм по плейлисту","Скачать всё","Поделиться","Переименовать","Удалить плейлист"}
            :new String[]{"Скачать всё","Поделиться"};
        nightwellOptions("Действия",options,selected->{
            if(kind.equals("playlist")&&selected==0){seededRhythmByPlaylist(id);return;}
            int n=selected-(kind.equals("playlist")?1:0);
            if(n==0){if(kind.equals("likes"))download(shown);else task(()->api.request("api/playlists/"+id+"/tracks"),v->download(v.optJSONArray("tracks")));}
            else if(n==1)shareCollection(kind,id);
            else if(n==2)renameOwnedPlaylist(id);
            else if(n==3)deleteOwnedPlaylist(id);
        });
    }
    void shareCollection(String kind,String playlistID){
        final String server=origin;
        final NativeAPI client=api;
        final String owner=user;
        status.setText("Готовим подборку для отправки…");
        io.execute(()->{
            String content=null;
            // New servers can return a public, revocable share link. Validate
            // the destination, never concatenate a path without a separator.
            try{
                JSONObject response=client.request("api/shares","POST",
                    new JSONObject().put("kind",kind).put("playlist_id",playlistID));
                String path=response.optString("path","").trim();
                if(!path.isEmpty()){
                    java.net.URI base=new java.net.URI(server);
                    java.net.URI link=base.resolve(path).normalize();
                    if("https".equalsIgnoreCase(link.getScheme()) &&
                        base.getHost().equalsIgnoreCase(link.getHost())){
                        content=link.toString();
                    }
                }
            }catch(Exception ignored){
                // Old Nightwell servers do not have /api/shares.
            }
            if(content==null){
                try{
                    JSONArray tracks=new JSONArray();
                    String label="Избранное";
                    if("playlist".equals(kind)){
                        JSONObject data=client.request("api/playlists/"+playlistID+"/tracks");
                        JSONArray received=data.optJSONArray("tracks");
                        if(received!=null)tracks=received;
                        for(int i=0;i<playlists.length();i++){
                            JSONObject p=playlists.optJSONObject(i);
                            if(p!=null && playlistID.equals(p.optString("id"))){
                                label=p.optString("name","Плейлист");break;
                            }
                        }
                    } else {
                        for(int i=0;i<catalog.length();i++){
                            JSONObject track=catalog.optJSONObject(i);
                            if(track!=null&&likes.contains(track.optString("id")))tracks.put(track);
                        }
                    }
                    if(tracks.length()>0){
                        StringBuilder text=new StringBuilder("🎵 ").append(label)
                            .append("\nNightwell Music\n");
                        for(int i=0;i<Math.min(tracks.length(),300);i++){
                            JSONObject track=tracks.optJSONObject(i);
                            if(track==null)continue;
                            text.append("\n").append(i+1).append(". ")
                                .append(track.optString("artist","Исполнитель"))
                                .append(" — ").append(track.optString("title","Трек"));
                        }
                        if(tracks.length()>300)
                            text.append("\nИ ещё ").append(tracks.length()-300).append(" треков");
                        content=text.toString();
                    }
                }catch(Exception ignored){}
            }
            final String ready=content;
            ui.post(()->{
                if(isDestroyed()||!server.equals(origin)||!owner.equals(user))return;
                if(ready!=null&&!ready.isEmpty()){
                    status.setText("");
                    share(ready);
                }else status.setText("Не удалось подготовить подборку для отправки");
            });
        });
    }
    void share(String url){startActivity(Intent.createChooser(new Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT,url),"Поделиться"));}
    void download(JSONArray items){if(items==null)return;if(user.isEmpty()){auth();return;}String account=user;status.setText("Добавляем в фоновую очередь…");task(()->{if(!api.request("api/premium/me").optBoolean("premium"))throw new java.io.IOException("Скачивание доступно с Premium — 150 ₽ за 30 дней.");BackgroundDownloads.enqueue(this,origin,account,items);return new JSONObject();},v->status.setText(BackgroundDownloads.progress(this)));}
    interface InputDone{void run(String value);}
    void input(String title,InputDone done){EditText field=new EditText(this);NightwellDialog dialog=new NightwellDialog.Builder(this).setTitle(title).setView(field).setPositiveButton("Сохранить",(d,n)->done.run(field.getText().toString())).setNegativeButton("Отмена",null).create();styleSheet(dialog);dialog.show();}
    private String lastQualityNoticeKey="";
    private void verifyAudioQualitySupport() {
        if(user.isEmpty()||api==null)return;
        final String host=origin, owner=user;
        final NativeAPI client=api;
        io.execute(()->{
            boolean supported=false;
            try{
                JSONObject result=client.request("api/audio-quality/options");
                JSONArray options=result.optJSONArray("options");
                for(int i=0;options!=null&&i<options.length();i++){
                    JSONObject option=options.optJSONObject(i);
                    if(option!=null&&"high".equals(option.optString("id"))){
                        supported=true;break;
                    }
                }
            }catch(Exception ignored){}
            final boolean ready=supported;
            ui.post(()->{
                if(isDestroyed()||!host.equals(origin)||!owner.equals(user))return;
                getSharedPreferences("playback",MODE_PRIVATE).edit()
                    .putBoolean("nw-quality-ready",ready)
                    .putString("nw-quality-ready-origin",host).apply();
                if(!ready)status.setText("Сервер не поддерживает выбор качества, используется обычный поток");
            });
        });
    }
    private void checkTrackAudioQuality(JSONObject track) {
        if(track==null||track.optBoolean("_offline")||api==null)return;
        final String quality=getSharedPreferences("playback",MODE_PRIVATE)
            .getString("nw-audio-quality","auto");
        if("auto".equals(quality))return;
        final String requested=("low".equals(quality)||"economy".equals(quality))?
            "economy":"high";
        final String trackID=track.optString("id"), host=origin,owner=user;
        final String key=host+"|"+trackID+"|"+quality;
        if(trackID.isEmpty()||key.equals(lastQualityNoticeKey))return;
        lastQualityNoticeKey=key;
        boolean supported=getSharedPreferences("playback",MODE_PRIVATE)
            .getBoolean("nw-quality-ready",false)&&
            host.equals(getSharedPreferences("playback",MODE_PRIVATE)
            .getString("nw-quality-ready-origin",""));
        if(!supported){
            status.setText("Качество изменится со следующего трека после проверки сервера");
            verifyAudioQualitySupport();
            return;
        }
        final NativeAPI client=api;
        io.execute(()->{
            String notice="";
            try {
                JSONObject result=client.request("api/audio-quality/options?track_id="+
                    java.net.URLEncoder.encode(trackID,"UTF-8")+"&quality="+requested);
                if(result.optBoolean("fallback")){
                    String available=result.optString("selected_quality","original");
                    String label="economy".equals(available)?"Низкое":
                        "high".equals(available)?"Высокое":"Исходное";
                    notice="Выбранное качество недоступно. Используется: "+label;
                }
            }catch(Exception ignored){
                notice="Качество не проверено, воспроизводится доступный поток";
            }
            final String finalNotice=notice;
            ui.post(()->{
                if(isDestroyed()||!host.equals(origin)||!owner.equals(user)||
                    !trackID.equals(currentID))return;
                if(!finalNotice.isEmpty())status.setText(finalNotice);
            });
        });
    }

    private void editProfileNickname(){
        if(user.isEmpty()){auth();return;}
        task(()->api.request("api/profile/me"),profile->{
            android.widget.EditText field=new android.widget.EditText(this);
            field.setSingleLine(true);
            field.setText(profile.optString("nickname",""));
            field.setHint("Ник, от 2 до 32 символов");
            new NightwellDialog.Builder(this).setTitle("Изменить ник")
                .setView(field).setNegativeButton("Отмена",null)
                .setPositiveButton("Сохранить",(d,which)->{
                    String nickname=field.getText().toString().trim();
                    if(nickname.length()<2||nickname.length()>32){
                        status.setText("Ник должен содержать от 2 до 32 символов");return;
                    }
                    task(()->{
                        JSONObject body=new JSONObject();body.put("nickname",nickname);
                        return api.request("api/profile/me","PUT",body);
                    },saved->{cachedProfileNickname=saved.optString("nickname",nickname);
                        status.setText("Ник сохранён");});
                }).show();
        });
    }
    private void selectProfileAvatar(){
        if(user.isEmpty()){auth();return;}
        try{
            Intent intent=new Intent(Intent.ACTION_GET_CONTENT);
            intent.setType("image/*");
            intent.addCategory(Intent.CATEGORY_OPENABLE);
            startActivityForResult(Intent.createChooser(intent,"Выбери аватар"),635);
        }catch(Throwable error){status.setText("Не удалось открыть галерею");}
    }
    private void uploadProfileAvatar(Uri uri){
        if(user.isEmpty())return;
        task(()->{
            android.graphics.Bitmap bitmap;
            try(java.io.InputStream input=getContentResolver().openInputStream(uri)){
                if(input==null)throw new java.io.IOException("Не удалось открыть фотографию");
                bitmap=android.graphics.BitmapFactory.decodeStream(input);
            }
            if(bitmap==null)throw new java.io.IOException("Неподдерживаемый формат");
            int width=bitmap.getWidth(),height=bitmap.getHeight();
            float scale=Math.min(1f,512f/Math.max(width,height));
            android.graphics.Bitmap image=android.graphics.Bitmap.createScaledBitmap(bitmap,
                Math.max(1,Math.round(width*scale)),Math.max(1,Math.round(height*scale)),true);
            java.io.ByteArrayOutputStream output=new java.io.ByteArrayOutputStream();
            image.compress(android.graphics.Bitmap.CompressFormat.JPEG,76,output);
            byte[] bytes=output.toByteArray();
            if(bytes.length>768*1024)throw new java.io.IOException("Уменьши размер фотографии");
            JSONObject body=new JSONObject();
            body.put("mime","image/jpeg");
            body.put("avatar_base64",android.util.Base64.encodeToString(bytes,android.util.Base64.NO_WRAP));
            return api.request("api/profile/avatar","POST",body);
        },saved->{cachedProfileUser="";refreshProfileAvatar();status.setText("Аватар обновлён");});
    }
    private void refreshProfileAvatar(){
        if(user.isEmpty()){cachedProfileUser="";cachedProfileNickname="";cachedProfileAvatar=null;return;}
        if(user.equals(cachedProfileUser)){
            if(cachedProfileAvatar!=null&&profileAvatarButton!=null){
                profileAvatarButton.setPadding(0,0,0,0);
                profileAvatarButton.setImageBitmap(cachedProfileAvatar);
            }
            return;
        }
        final String requestedUser=user;
        cachedProfileUser=user;
        io.execute(()->{
            try{
                JSONObject profile=api.request("api/profile/me");
                String urlPath=profile.optString("avatar_url","");
                String nickname=profile.optString("nickname","");
                android.graphics.Bitmap image=null;
                if(urlPath.startsWith("/api/profile/avatar/")){
                    String requestOrigin=origin.endsWith("/")?origin.substring(0,origin.length()-1):origin;
                    java.net.HttpURLConnection c=(java.net.HttpURLConnection)new java.net.URL(requestOrigin+urlPath).openConnection();
                    c.setConnectTimeout(5000);c.setReadTimeout(5000);
                    try{
                        if(c.getResponseCode()==200){
                            java.io.ByteArrayOutputStream out=new java.io.ByteArrayOutputStream();
                            try(java.io.InputStream stream=c.getInputStream()){
                                byte[] buffer=new byte[8192];int len;
                                while((len=stream.read(buffer))!=-1&&out.size()<=768*1024)out.write(buffer,0,len);
                            }
                            if(out.size()<=768*1024)image=android.graphics.BitmapFactory.decodeByteArray(out.toByteArray(),0,out.size());
                        }
                    }finally{c.disconnect();}
                }
                final android.graphics.Bitmap ready=image;
                ui.post(()->{if(!requestedUser.equals(user))return;
                    cachedProfileNickname=nickname;cachedProfileAvatar=ready;
                    if(profileAvatarButton!=null&&ready!=null){
                        profileAvatarButton.setPadding(0,0,0,0);profileAvatarButton.setImageBitmap(ready);
                    }
                });
            }catch(Exception ignored){cachedProfileUser="";}
        });
    }

    void settings(){
        LinearLayout list=column();
        list.setPadding(0,dp(4),0,dp(12));
        TextView introduction=text("Настрой музыку под себя",13);
        introduction.setTextColor(0xffadb0b9);
        introduction.setPadding(dp(4),0,0,dp(18));introduction.setTextSize(14);
        // iOS settings start with category rows, without a separate introduction.
        final String[] pages={"Темы","Кастомизация","Воспроизведение","Детский режим","О приложении"};
        final String[] captions={
            "Стандартная, Vice Nights, Winter Edition и Terminal",
            "Вкладки, обложки, очередь, текст и фон",
            "Звук, буфер, громкость и офлайн",
            "Только одобренные песни на этом устройстве",
            "Версия и сведения о сборке"
        };
        final String[] symbols={"palette","sliders","wave","shield","info"};
        NightwellDialog dialog=new NightwellDialog.Builder(this).setTitle("Настройки")
            .setView(list).create().tall();
        for(int i=0;i<pages.length;i++){
            final String selected=pages[i];
            LinearLayout item=row();
            item.setPadding(dp(16),dp(6),dp(16),dp(6));
            item.setBackground(settingsCardSurface(18));
            FrameLayout iconBox=new FrameLayout(this);NavigationMenuIcon symbol=new NavigationMenuIcon(this,symbols[i],NightwellMaterial.foreground(this));iconBox.addView(symbol,new FrameLayout.LayoutParams(dp(21),dp(21),Gravity.CENTER));item.addView(iconBox,new LinearLayout.LayoutParams(dp(28),dp(42)));
            LinearLayout names=column();names.setPadding(dp(14),0,0,0);
            TextView title=text(selected,16);
            title.setTypeface(android.graphics.Typeface.create("sans-serif-medium",0));
            TextView subtitle=text(captions[i],12);subtitle.setMaxLines(2);
            subtitle.setTextColor(NightwellMaterial.secondary(this));subtitle.setPadding(0,dp(4),0,0);
            names.addView(title);names.addView(subtitle);
            item.addView(names,new LinearLayout.LayoutParams(0,-2,1));
            TextView chevron=text("›",21);chevron.setTextColor(0xff9b9da6);
            item.addView(chevron,new LinearLayout.LayoutParams(dp(18),-2));
            LinearLayout.LayoutParams params=new LinearLayout.LayoutParams(-1,-2);
            item.setMinimumHeight(dp(68));params.bottomMargin=dp(12);
            list.addView(item,params);
            item.setOnClickListener(v->{dialog.dismiss();if("Темы".equals(selected))themesPanel();else if("Детский режим".equals(selected))childPlaybackPanel(false);else settingsPage(selected);});
        }
        styleNavigationSheet(dialog);dialog.show();
    }

    private String childAuthScope="";
    private Dialog childEditingDialog;
    private void childPlaybackPanel(boolean unlocked){
        ChildPlaybackPolicy policy=ChildPlaybackPolicy.read(this);String server=origin,owner=user;
        LinearLayout outer=column(),card=premiumCard(outer,"Детский режим");
        card.addView(text(policy.enabled?"Включён: только одобренные треки":"Выключен",16));
        TextView info=text("Возрастной маркировки в каталоге пока нет. Режим разрешает только вручную выбранные записи. Это локальное ограничение воспроизведения, не полноценный родительский контроль.",13);info.setTextColor(0xaaffffff);card.addView(info);
        if(!unlocked){
            card.addView(sheetAction("Изменить настройки",()->{
                android.app.KeyguardManager manager=(android.app.KeyguardManager)getSystemService(KEYGUARD_SERVICE);
                if(manager==null||!manager.isDeviceSecure()){status.setText("Настрой PIN-код или пароль устройства для защиты режима.");return;}
                Intent confirmation=manager.createConfirmDeviceCredentialIntent("Детский режим","Изменить ограничения Nightwell Music");
                if(confirmation==null){status.setText("Подтверждение недоступно.");return;}
                childAuthScope=origin+"|"+user;if(featureWindow!=null)featureWindow.dismiss();startActivityForResult(confirmation,637);
            }));
        }else{
            java.util.HashSet<String> selected=new java.util.HashSet<>();if(policy.sameScope(server,owner))selected.addAll(policy.approved);
            if(policy.enabled){TextView disable=sheetAction("Выключить детский режим",()->applyChildPolicy(new ChildPlaybackPolicy(),server,owner));disable.setTextColor(0xffff7777);card.addView(disable);}
            TextView count=text("Одобрено: "+selected.size(),14);card.addView(count);
            EditText field=new EditText(this);field.setSingleLine(true);field.setHint("Найти трек для одобрения");styleField(field);card.addView(field);
            LinearLayout rows=column();card.addView(rows);java.util.LinkedHashMap<String,JSONObject> candidates=new java.util.LinkedHashMap<>();
            for(JSONArray source:new JSONArray[]{favoriteTracks.visible(likes,catalog,queue,new JSONArray()),catalog,queue,shown})if(source!=null)for(int i=0;i<source.length();i++){JSONObject item=source.optJSONObject(i);if(item!=null&&!item.optBoolean("_favoriteMissing")&&!item.optString("id").isEmpty())candidates.putIfAbsent(item.optString("id"),item);}
            TextView save=sheetAction(policy.enabled?"Сохранить список":"Включить детский режим",()->{if(!selected.isEmpty())applyChildPolicy(new ChildPlaybackPolicy(true,server,owner,selected),server,owner);});save.setGravity(Gravity.CENTER);
            Runnable render=()->{
                rows.removeAllViews();String query=field.getText().toString().trim().toLowerCase(java.util.Locale.ROOT);int displayed=0;
                for(JSONObject item:candidates.values()){String id=item.optString("id"),hay=(item.optString("title")+" "+item.optString("artist")).toLowerCase(java.util.Locale.ROOT);boolean matches=true;for(String term:query.split("\\s+"))if(!hay.contains(term)){matches=false;break;}if(!matches)continue;if(displayed++>=60){rows.addView(text("Показано 60 треков. Уточни поиск.",12));break;}
                    TextView choice=sheetAction((selected.contains(id)?"✓  ":"○  ")+item.optString("title")+"\n"+item.optString("artist"),()->{});choice.setOnClickListener(v->{if(selected.contains(id))selected.remove(id);else selected.add(id);choice.setText((selected.contains(id)?"✓  ":"○  ")+item.optString("title")+"\n"+item.optString("artist"));count.setText("Одобрено: "+selected.size());save.setEnabled(!selected.isEmpty());save.setAlpha(selected.isEmpty()?.4f:1f);});rows.addView(choice);
                }
                count.setText("Одобрено: "+selected.size());save.setEnabled(!selected.isEmpty());save.setAlpha(selected.isEmpty()?.4f:1f);
            };
            field.addTextChangedListener(new TextWatcher(){public void beforeTextChanged(CharSequence s,int start,int count,int after){}public void onTextChanged(CharSequence s,int start,int before,int count){render.run();}public void afterTextChanged(Editable e){}});render.run();card.addView(save);card.addView(sheetAction("Закрыть настройки",()->childPlaybackPanel(false)));
        }
        TextView note=text("Режим привязан к аккаунту и серверу на этом устройстве. Он не скрывает весь контент и не защищает другие приложения, браузеры или устройства.",12);note.setTextColor(0x99ffffff);outer.addView(note);
        featureDialog("Детский режим",outer);if(unlocked)childEditingDialog=featureWindow;
    }
    private void applyChildPolicy(ChildPlaybackPolicy value,String server,String owner){
        if(!server.equals(origin)||!owner.equals(user)||childEditingDialog==null||!childEditingDialog.isShowing())return;
        if(!value.save(this)){status.setText("Не удалось сохранить ограничение.");return;}
        cancelMix();if(playback!=null){playback.stop();playback.persistPlayback(true);}queue=new JSONArray();currentID="";updatePlayback();showScreen();childEditingDialog=null;childPlaybackPanel(false);
    }
    private String appearanceTheme(){return getSharedPreferences("appearance",MODE_PRIVATE).getString("nw-appearance-theme","standard");}
    private void themesPanel(){
        LinearLayout outer=column(),card=premiumCard(outer,"Темы оформления");
        TextView explanation=text("Стандартная тема остаётся прежней. Выбранное оформление сохраняется и включается сразу.",12);explanation.setTextColor(0x99ffffff);card.addView(explanation);
        String[] ids={"standard","vice","winter","terminal"},titles={"Стандартная","Vice Nights","Winter Edition","Terminal"},subs={"Чёрно-белый Nightwell","Неон и закат в стиле GTA VI","Зимняя ночь и шампанское золото","Код, двоичные потоки и настраиваемый неон"};
        LinearLayout[] boxes=new LinearLayout[ids.length];
        for(int i=0;i<ids.length;i+=2){
            LinearLayout pair=row();pair.setGravity(Gravity.TOP);
            for(int j=i;j<Math.min(i+2,ids.length);j++){
                final int k=j;LinearLayout tile=column();boxes[j]=tile;tile.setPadding(dp(8),dp(8),dp(8),dp(8));
                tile.setBackground(themeTileSurface(ids[j],ids[j].equals(appearanceTheme())));
                FrameLayout preview=new FrameLayout(this);GradientDrawable clip=new GradientDrawable();clip.setColor(Color.BLACK);clip.setCornerRadius(dp(16));preview.setBackground(clip);preview.setClipToOutline(true);
                preview.addView(new NightwellThemeView(this,ids[j],false),new FrameLayout.LayoutParams(-1,-1));
                TextView mark=text(ids[j].equals("terminal")?">_":"N",28);mark.setTypeface(android.graphics.Typeface.DEFAULT,android.graphics.Typeface.BOLD);FrameLayout.LayoutParams mp=new FrameLayout.LayoutParams(-2,-2,Gravity.TOP|Gravity.LEFT);mp.leftMargin=dp(12);mp.topMargin=dp(10);preview.addView(mark,mp);
                TextView name=text(ids[j].equals("vice")?"VICE NIGHTS":ids[j].equals("winter")?"WINTER EDITION":ids[j].equals("terminal")?"SYS // ONLINE":"NIGHTWELL",10);name.setLetterSpacing(.12f);name.setTypeface(android.graphics.Typeface.DEFAULT,android.graphics.Typeface.BOLD);FrameLayout.LayoutParams np=new FrameLayout.LayoutParams(-2,-2,Gravity.BOTTOM|Gravity.LEFT);np.leftMargin=dp(12);np.bottomMargin=dp(12);preview.addView(name,np);tile.addView(preview,new LinearLayout.LayoutParams(-1,dp(130)));
                TextView label=text(titles[j],13);label.setTypeface(android.graphics.Typeface.DEFAULT,android.graphics.Typeface.BOLD);label.setPadding(0,dp(8),0,0);tile.addView(label);
                TextView desc=text(subs[j],11);desc.setTextColor(0x99ffffff);desc.setMinHeight(dp(34));tile.addView(desc);
                tile.setContentDescription("Тема "+titles[j]);tile.setOnClickListener(v->{getSharedPreferences("appearance",MODE_PRIVATE).edit().putString("nw-appearance-theme",ids[k]).apply();for(int z=0;z<boxes.length;z++)if(boxes[z]!=null)boxes[z].setBackground(themeTileSurface(ids[z],z==k));refreshAppearance();themesPanel();});
                LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(0,-2,1);lp.setMargins(dp(4),dp(6),dp(4),dp(6));pair.addView(tile,lp);
            }
            if(i+1>=ids.length)pair.addView(new View(this),new LinearLayout.LayoutParams(0,1,1));card.addView(pair);
        }
        TextView note=text("Winter Edition — фирменное сезонное оформление Nightwell Music.",11);note.setTextColor(0x88ffffff);card.addView(note);
        if(TerminalAppearance.enabled(this))terminalSettings(outer);
        featureDialog("Темы",outer);
    }
    private void refreshAppearance(){
        boolean wasFull=full,wasLyrics=lyricsOpen;
        build();
        if(wasFull&&current()!=null){openPlayer();if(wasLyrics)togglePlayerLyrics();}
        applyPremium();
    }
    private void terminalSettings(LinearLayout outer){
        android.content.SharedPreferences prefs=TerminalAppearance.prefs(this);
        LinearLayout card=premiumCard(outer,"> CONFIG / TERMINAL");
        NightwellThemeView preview=new NightwellThemeView(this,"terminal",true);
        card.addView(preview,new LinearLayout.LayoutParams(-1,dp(105)));
        final String[] keys={TerminalAppearance.ACCENT,TerminalAppearance.CODE,TerminalAppearance.BINARY};
        final String[] defaults={TerminalAppearance.DEFAULT_ACCENT,TerminalAppearance.DEFAULT_CODE,TerminalAppearance.DEFAULT_BINARY};
        final String[] labels={"Интерфейс","Строки кода","Единицы и нули"};
        EditText[] fields=new EditText[3];
        LinearLayout presets=row();String[] colors={"65FFB1","35CBFF","B586FF","FFB74D","FF527E","E4E9EF"};
        for(String color:colors){
            TextView swatch=text("●",24);swatch.setGravity(Gravity.CENTER);swatch.setTextColor(TerminalAppearance.color(color,defaults[0]));swatch.setContentDescription("Цвет #"+color);swatch.setOnClickListener(v->{android.content.SharedPreferences.Editor e=prefs.edit();for(int i=0;i<3;i++){fields[i].setText(color);e.putString(keys[i],color);}e.apply();refreshAppearance();themesPanel();});
            presets.addView(swatch,new LinearLayout.LayoutParams(0,dp(44),1));
        }
        card.addView(presets);
        for(int i=0;i<3;i++){
            TextView label=text(labels[i],13);label.setTextColor(NightwellMaterial.accent(this));card.addView(label);
            EditText field=new EditText(this);styleField(field);field.setSingleLine(true);field.setTypeface(android.graphics.Typeface.MONOSPACE);field.setFilters(new InputFilter[]{new InputFilter.LengthFilter(7)});field.setHint("RRGGBB");field.setText(prefs.getString(keys[i],defaults[i]));fields[i]=field;card.addView(field,new LinearLayout.LayoutParams(-1,dp(46)));
        }
        android.widget.Switch motion=new android.widget.Switch(this);motion.setText("Анимация");styleSwitch(motion);motion.setChecked(prefs.getBoolean(TerminalAppearance.MOTION,true));card.addView(motion);
        motion.setOnCheckedChangeListener((b,on)->{prefs.edit().putBoolean(TerminalAppearance.MOTION,on).apply();preview.refreshTerminal();if(themeBackdrop!=null)themeBackdrop.refreshTerminal();});
        String[] rangeKeys={TerminalAppearance.SPEED,TerminalAppearance.DENSITY};String[] rangeNames={"Скорость","Плотность"};float[] mins={.25f,.2f},defaultValues={.8f,.7f};int[] maxima={35,16};
        for(int i=0;i<2;i++){
            final int index=i;TextView caption=text("",13);SeekBar slider=new SeekBar(this);slider.setMax(maxima[i]);slider.setProgress(Math.round((prefs.getFloat(rangeKeys[i],defaultValues[i])-mins[i])/.05f));slider.setProgressTintList(android.content.res.ColorStateList.valueOf(NightwellMaterial.accent(this)));slider.setThumbTintList(android.content.res.ColorStateList.valueOf(NightwellMaterial.accent(this)));
            java.util.function.IntConsumer update=progress->{float value=mins[index]+progress*.05f;caption.setText(rangeNames[index]+"  "+(index==0?String.format(java.util.Locale.ROOT,"%.2f×",value):Math.round(value*100)+"%"));};
            update.accept(slider.getProgress());card.addView(caption);card.addView(slider,new LinearLayout.LayoutParams(-1,dp(42)));
            slider.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener(){public void onProgressChanged(SeekBar s,int progress,boolean fromUser){update.accept(progress);if(fromUser){prefs.edit().putFloat(rangeKeys[index],mins[index]+progress*.05f).apply();preview.refreshTerminal();if(themeBackdrop!=null)themeBackdrop.refreshTerminal();}}public void onStartTrackingTouch(SeekBar s){}public void onStopTrackingTouch(SeekBar s){}});
        }
        card.addView(premiumAction("Сохранить цвета",()->{
            android.content.SharedPreferences.Editor edit=prefs.edit();for(int i=0;i<3;i++){String value=TerminalAppearance.hex(fields[i].getText().toString(),"");if(value.isEmpty()){fields[i].setError("Введите 6 шестнадцатеричных цифр");return;}edit.putString(keys[i],value);}edit.apply();refreshAppearance();themesPanel();
        }));
        card.addView(premiumAction("Сбросить цвета и эффекты",()->{prefs.edit().remove(TerminalAppearance.ACCENT).remove(TerminalAppearance.CODE).remove(TerminalAppearance.BINARY).remove(TerminalAppearance.MOTION).remove(TerminalAppearance.SPEED).remove(TerminalAppearance.DENSITY).apply();refreshAppearance();themesPanel();}));
    }
    private GradientDrawable themeTileSurface(String id,boolean selected){
        GradientDrawable d=new GradientDrawable();d.setColor(selected?((NightwellThemeView.accent(this,id)&0x00ffffff)|0x22000000):0x09ffffff);d.setCornerRadius(dp(20));d.setStroke(dp(1),selected?NightwellThemeView.accent(this,id):0x1affffff);return d;
    }
    void settingsPage(String page){
        LinearLayout panel=column();
        panel.setPadding(0,dp(4),0,dp(12));
        ScrollView scroll=new ScrollView(this);
        scroll.setFillViewport(false);
        scroll.setVerticalScrollBarEnabled(false);
        scroll.addView(panel);
        if("Кастомизация".equals(page)){
        TextView swipeButton=sheetAction("Свайп вверх в плеере · "+swipeUpAction().title,()->{});
        swipeButton.setOnClickListener(v->{
            PlayerSwipeUpAction[] actions=PlayerSwipeUpAction.values();
            String[] options=new String[actions.length];
            for(int i=0;i<actions.length;i++)options[i]=(actions[i]==swipeUpAction()?"✓  ":"")+actions[i].title;
            nightwellOptions("Свайп вверх в плеере",options,index->{
                if(index<0||index>=actions.length)return;
                getSharedPreferences("appearance",MODE_PRIVATE).edit().putString(PlayerSwipeUpAction.KEY,actions[index].code).apply();
                swipeButton.setText("Свайп вверх в плеере · "+actions[index].title);
            });
        });
        panel.addView(swipeButton);
        TextView swipeHint=text("Действие при свайпе вверх по обложке. Текст песни и перемотка не меняются.",12);
        swipeHint.setTextColor(NightwellMaterial.secondary(this));panel.addView(swipeHint);
        final String currentCoverStyle=getSharedPreferences("appearance",MODE_PRIVATE)
            .getString("nw-cover-style","immersive");
        TextView coverStyleButton=sheetAction(
            "Стиль обложки · "+("classic".equals(currentCoverStyle)?"Классическая":"Во весь экран"),
            ()->{});
        coverStyleButton.setOnClickListener(view->nightwellOptions("Стиль обложки",
            new String[]{"Во весь экран · плавные края","Классическая · скруглённый квадрат"},
            option->{
                String style=option==1?"classic":"immersive";
                getSharedPreferences("appearance",MODE_PRIVATE).edit()
                    .putString("nw-cover-style",style).apply();
                coverStyleButton.setText("Стиль обложки · "+
                    (option==1?"Классическая":"Во весь экран"));
                if(full)ui.post(()->openPlayer());
            }));
        panel.addView(coverStyleButton);
        android.widget.Switch depthQueue=new android.widget.Switch(this);
        depthQueue.setText("Объёмная очередь");
        styleSwitch(depthQueue);
        depthQueue.setChecked(getSharedPreferences("appearance",MODE_PRIVATE)
            .getBoolean("nw-depth-queue",true));
        depthQueue.setOnCheckedChangeListener((view,enabled)->
            getSharedPreferences("appearance",MODE_PRIVATE).edit()
                .putBoolean("nw-depth-queue",enabled).apply());
        panel.addView(depthQueue);
        TextView depthHint=text("Стопка обложек и быстрый выбор следующей песни. Если выключить, останется обычная очередь.",12);
        depthHint.setTextColor(0xff9fa6b8);panel.addView(depthHint);
        android.widget.Switch kineticText=new android.widget.Switch(this);
        kineticText.setText("Кинетический текст песен");
        styleSwitch(kineticText);
        kineticText.setChecked(getSharedPreferences("appearance",MODE_PRIVATE)
            .getBoolean("nw-kinetic-lyrics",true));
        kineticText.setOnCheckedChangeListener((view,enabled)->
            getSharedPreferences("appearance",MODE_PRIVATE).edit()
                .putBoolean("nw-kinetic-lyrics",enabled).apply());
        panel.addView(kineticText);
        android.widget.Switch inlineLyrics=new android.widget.Switch(this);inlineLyrics.setText("Текст под обложкой в плеере");styleSwitch(inlineLyrics);inlineLyrics.setChecked(getSharedPreferences("appearance",MODE_PRIVATE).getBoolean("nw-player-inline-lyrics",true));inlineLyrics.setOnCheckedChangeListener((view,enabled)->{getSharedPreferences("appearance",MODE_PRIVATE).edit().putBoolean("nw-player-inline-lyrics",enabled).apply();if(full)openPlayer();});panel.addView(inlineLyrics);
            android.widget.Switch animatedCover=new android.widget.Switch(this);
            animatedCover.setText("Анимация полноэкранной обложки");
            styleSwitch(animatedCover);
            animatedCover.setChecked(getSharedPreferences("appearance",MODE_PRIVATE)
                .getBoolean("nw-animated-album-artwork",true));
            animatedCover.setEnabled(!"classic".equals(getSharedPreferences("appearance",MODE_PRIVATE)
                .getString("nw-cover-style","immersive")));
            animatedCover.setOnCheckedChangeListener((button,enabled)->{
                getSharedPreferences("appearance",MODE_PRIVATE).edit()
                    .putBoolean("nw-animated-album-artwork",enabled).apply();
                if(full)openPlayer();
            });
            panel.addView(animatedCover);
        }else if("Воспроизведение".equals(page)){
            addCatalogExplicitPreference(panel);
            TextView equalizer=sheetAction("Эквалайзер",()->feature("sound"));trackPremiumFeature(equalizer,"Эквалайзер");panel.addView(equalizer);
            android.widget.Switch keepPlaying=new android.widget.Switch(this);
            keepPlaying.setText("Играть текущий трек до готовности следующего");
            styleSwitch(keepPlaying);
            keepPlaying.setChecked(getSharedPreferences("playback",MODE_PRIVATE)
                .getBoolean("nw-keep-current-until-ready",true));
            keepPlaying.setOnCheckedChangeListener((button,enabled)->{
                getSharedPreferences("playback",MODE_PRIVATE).edit()
                    .putBoolean("nw-keep-current-until-ready",enabled).apply();
                if(playback!=null)playback.settingKeepCurrentUntilReady(enabled);
            });
            panel.addView(keepPlaying);
            TextView keepHint=text("Название и обложка следующего трека появляются во время подготовки. Предыдущий продолжает звучать до готовности нового.",12);
            keepHint.setTextColor(0xffaeb2ba);panel.addView(keepHint);
        android.widget.Switch autoFavorites=new android.widget.Switch(this);
        trackPremiumFeature(autoFavorites,"Автоматически скачивать избранное");
        styleSwitch(autoFavorites);
        autoFavorites.setChecked(autoFavoritesEnabled());
        autoFavorites.setEnabled(!user.isEmpty());
        autoFavorites.setOnCheckedChangeListener((b,enabled)->setAutoFavoritesEnabled(enabled));
        panel.addView(autoFavorites);
        TextView label=text("Переход между треками · 0.8 с",15);
        label.setTypeface(android.graphics.Typeface.DEFAULT,android.graphics.Typeface.BOLD);
        panel.addView(label);
        SeekBar duration=new PreparingSeekBar(this);duration.setMax(50);
        duration.setProgress((int)(getSharedPreferences("playback",MODE_PRIVATE).getFloat("nw-transition-seconds",.8f)*10));
        duration.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener(){
            public void onProgressChanged(SeekBar b,int p,boolean fromUser){
                label.setText("Переход между треками · "+p/10.0+" с");
                if(fromUser&&playback!=null)playback.transitionDuration(p/10.0);
            }
            public void onStartTrackingTouch(SeekBar b){}
            public void onStopTrackingTouch(SeekBar b){}
        });
        panel.addView(duration);
        final int[] values={0,4,8,12};
        int selected=getSharedPreferences("playback",MODE_PRIVATE).getInt("nw-stream-buffer-seconds",0);
        int selectedIndex=0;
        for(int i=0;i<values.length;i++)if(values[i]==selected)selectedIndex=i;
        TextView bufferLabel=text("Буфер потока · "+(selected==0?"Авто":selected+" с"),15);
        bufferLabel.setTypeface(android.graphics.Typeface.DEFAULT,android.graphics.Typeface.BOLD);
        panel.addView(bufferLabel);
        SeekBar buffer=new PreparingSeekBar(this);buffer.setMax(values.length-1);buffer.setProgress(selectedIndex);
        buffer.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener(){
            public void onProgressChanged(SeekBar bar,int progress,boolean fromUser){
                int seconds=values[Math.min(values.length-1,Math.max(0,progress))];
                bufferLabel.setText("Буфер потока · "+(seconds==0?"Авто":seconds+" с"));
                if(fromUser)getSharedPreferences("playback",MODE_PRIVATE).edit().putInt("nw-stream-buffer-seconds",seconds).apply();
            }
            public void onStartTrackingTouch(SeekBar bar){}
            public void onStopTrackingTouch(SeekBar bar){}
        });
        panel.addView(buffer);
        TextView equalLabel=text("Одинаковая громкость · Выкл.",15);
        equalLabel.setTypeface(android.graphics.Typeface.DEFAULT,android.graphics.Typeface.BOLD);
        panel.addView(equalLabel);
        SeekBar equalVolume=new PreparingSeekBar(this);equalVolume.setMax(10);
        int equalPreset=Math.max(0,Math.min(100,getSharedPreferences("playback",MODE_PRIVATE).getInt("nw-equal-volume",0)));
        equalVolume.setProgress(equalPreset/10);
        equalLabel.setText(equalPreset==0?"Одинаковая громкость · Выкл.":"Одинаковая громкость · "+equalPreset+"%");
        equalVolume.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener(){
            public void onProgressChanged(SeekBar b,int value,boolean fromUser){
                int percent=value*10;
                equalLabel.setText(percent==0?"Одинаковая громкость · Выкл.":"Одинаковая громкость · "+percent+"%");
                if(fromUser){
                    getSharedPreferences("playback",MODE_PRIVATE).edit().putInt("nw-equal-volume",percent).apply();
                    if(playback!=null)playback.setEqualVolume(percent);
                }
            }
            public void onStartTrackingTouch(SeekBar b){}
            public void onStopTrackingTouch(SeekBar b){}
        });
        panel.addView(equalVolume);
        TextView loudnessHint=text("Выравнивает громкие записи по измеренному звуку без дополнительных сетевых запросов.",12);
        loudnessHint.setTextColor(0xffa3a3ae);panel.addView(loudnessHint);
        TextView hint=text("Быстрый режим уменьшает ожидание звука, 8–12 с помогают при нестабильной сети. Изменение применяется после полного перезапуска Nightwell Music.",12);
        hint.setTextColor(0xffa3a3ae);hint.setPadding(0,0,0,dp(12));panel.addView(hint);
        TextView metrics=text("Диагностика: "+(playback==null?"Плеер запускается":playback.playbackDiagnostics()),12);
        metrics.setTextColor(0xffbcbcc3);panel.addView(metrics);
        android.widget.Switch ambient=new android.widget.Switch(this);
        ambient.setText("Показывать текст на главной");
        styleSwitch(ambient);
        ambient.setChecked(getSharedPreferences("appearance",MODE_PRIVATE).getBoolean("ambient-lyrics",true));
        ambient.setOnCheckedChangeListener((button,checked)->getSharedPreferences("appearance",MODE_PRIVATE).edit().putBoolean("ambient-lyrics",checked).apply());
        panel.addView(ambient);
        }else if("Оформление".equals(page)){
        TextView themes=sheetAction("Темы",this::themesPanel);
        
        panel.addView(themes);

        }else{
        TextView version=text("Nightwell Music "+BuildConfig.VERSION_NAME+" ("+BuildConfig.VERSION_CODE+")",12);
        version.setTextColor(0xff9696a1);version.setPadding(0,dp(12),0,0);panel.addView(version);
        }
        arrangeSettingsControls(panel);
        NightwellDialog dialog=new NightwellDialog.Builder(this).setTitle(page).setView(scroll).create().tall().back(this::settings);
        styleNavigationSheet(dialog);dialog.show();
    }

    private JSONObject premiumPrefs=new JSONObject();private String premiumOwner="";private long premiumUntil,premiumChecked;private boolean premiumLoading,premiumVerified;
    private final java.util.WeakHashMap<TextView,String> premiumFeatureViews=new java.util.WeakHashMap<>();
    boolean shouldShowPremiumTab(){return sessionReady&&(user.isEmpty()||premiumVerified&&!premiumAllowed());}
    String premiumFeatureLabel(String title){return !premiumVerified||premiumAllowed()?title:title+" · Premium";}
    void trackPremiumFeature(TextView view,String title){
        premiumFeatureViews.put(view,title);
        view.setText(premiumFeatureLabel(title));
    }
    boolean premiumAllowed(){return !user.isEmpty()&&user.equals(premiumOwner)&&System.currentTimeMillis()<premiumUntil;}
    void applyPremium(){
        boolean allowed=premiumAllowed();double[] values=new double[5];JSONArray raw=premiumPrefs.optJSONArray("bands");if(allowed&&raw!=null)for(int i=0;i<5;i++)values[i]=raw.optDouble(i,0);
        if(playback!=null)playback.premiumEqualizer.set(values,allowed?premiumUntil:0);
        if(artworkGlow!=null)artworkGlow.configure(appearanceTheme(),allowed?premiumPrefs.optDouble("ribbon_speed",1):1,allowed?premiumPrefs.optDouble("ribbon_intensity",1):1);
        if(root!=null)root.setBackgroundColor(Color.TRANSPARENT);
        if(premiumTabButton!=null)premiumTabButton.setVisibility(shouldShowPremiumTab()?View.VISIBLE:View.GONE);
        // Update labels in already-open settings panels without closing them.
        for(java.util.Map.Entry<TextView,String> entry:new java.util.ArrayList<>(premiumFeatureViews.entrySet())){
            TextView view=entry.getKey();
            if(view!=null)view.setText(premiumFeatureLabel(entry.getValue()));
        }
    }
    void premiumTick(){
        if(!premiumOwner.equals(user)){
            premiumUntil=0;premiumPrefs=new JSONObject();premiumOwner=user;
            premiumVerified=false;premiumChecked=0;applyPremium();
        }else if(premiumUntil>0&&!premiumAllowed()){
            premiumUntil=0;premiumPrefs=new JSONObject();
            premiumChecked=0;premiumVerified=true;applyPremium();
        }
        if(!premiumLoading&&System.currentTimeMillis()-premiumChecked>300000)loadPremium(()->{});
    }
    void loadPremium(Runnable done){
        if(premiumLoading){
            // Multiple callers await the same in-flight verification, without
            // clearing a confirmed subscription or swallowing feature taps.
            ui.postDelayed(()->loadPremium(done),250);
            return;
        }
        premiumLoading=true;
        premiumChecked=System.currentTimeMillis();
        String owner=user;
        io.execute(()->{
            JSONObject prefs=null;
            long expiry=0;
            boolean verified=false;
            try{
                JSONObject state=api.request("api/premium/me");
                verified=true;
                if(state.optBoolean("premium")){
                    expiry=(long)(state.optDouble("expires_at",0)*1000);
                    try{
                        JSONObject response=api.request("api/premium/preferences");
                        prefs=response.optJSONObject("preferences");
                    }catch(Exception ignored){
                        // Preferences are optional; they must never revoke an
                        // otherwise confirmed paid subscription.
                    }
                }
            }catch(Exception ignored){
                // Network failures must not invalidate the last confirmed tier.
            }
            final JSONObject result=prefs;
            final long until=expiry;
            final boolean checked=verified;
            ui.post(()->{
                premiumLoading=false;
                if(isDestroyed()||!owner.equals(user))return;
                if(checked){
                    premiumOwner=owner;
                    premiumUntil=until;
                    premiumVerified=true;
                    if(result!=null)premiumPrefs=result;
                    else if(!premiumAllowed())premiumPrefs=new JSONObject();
                    applyPremium();
                }
                done.run();
            });
        });
    }
    void feature(String kind){if(kind.equals("smart")&&showDeviceLimitDialog())return;if(kind.equals("appearance")){themesPanel();return;}if(kind.equals("stats")){musicIdentity();return;}loadPremium(()->{if(!premiumVerified){status.setText("Не удалось проверить Premium. Проверь подключение.");return;}if(!premiumAllowed()){status.setText("Для этой функции нужен Premium. Музыку можно слушать бесплатно.");return;}if(kind.equals("sound"))equalizerPanel();else if(kind.equals("appearance"))appearancePanel();else if(kind.equals("smart"))smartPanel();else statisticsPanel();});}
    void savePremium(TextView note){if(!premiumAllowed()){note.setText("Нужен действующий Premium");return;}String owner=user;try{JSONObject draft=new JSONObject(premiumPrefs.toString());draft.remove("aura_color_speed");task(()->api.request("api/premium/preferences","PUT",draft),data->{if(!owner.equals(user)){premiumUntil=0;applyPremium();return;}applyPremium();note.setText("Настройки сохранены в аккаунте.");});}catch(Exception e){note.setText("Не удалось сохранить настройки");}}
    private Dialog featureWindow;
    private Runnable presetAction;
    LinearLayout premiumCard(LinearLayout parent,String title){
        LinearLayout card=column();card.setPadding(dp(14),dp(12),dp(14),dp(12));card.setBackground(new NativeSurfaceDrawable(card,26));
        LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(-1,-2);lp.bottomMargin=dp(12);parent.addView(card,lp);
        if(!title.isEmpty()){TextView label=text(title,17);label.setTextColor(0xfff3f3f5);label.setTypeface(null,android.graphics.Typeface.BOLD);label.setPadding(0,0,0,dp(8));card.addView(label);}return card;
    }
    TextView premiumAction(String label,Runnable action){TextView button=sheetAction(label,action);button.setMinHeight(dp(48));button.setPadding(dp(14),dp(10),dp(14),dp(10));LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(-1,-2);lp.topMargin=dp(8);button.setLayoutParams(lp);if(label.startsWith("Сохранить")||label.equals("Проверить оплату")){button.setGravity(Gravity.CENTER);button.setTypeface(null,android.graphics.Typeface.BOLD);button.setTextColor(0xff191a20);button.setBackground(touchSurface(0xffeeeeee,24));}return button;}
    EditText premiumInput(String hint,int limit){EditText input=new EditText(this);input.setHint(hint);input.setTextColor(Color.WHITE);input.setHintTextColor(0xff999ca8);input.setSingleLine(true);input.setFilters(new InputFilter[]{new InputFilter.LengthFilter(limit)});input.setPadding(dp(12),dp(12),dp(12),dp(12));input.setBackground(touchSurface(0xff292c33,22));return input;}
    Dialog premiumSheet(String title,LinearLayout panel,boolean compact,Runnable extra){
        panel.setPadding(0,dp(4),0,dp(4));
        NightwellDialog dialog=new NightwellDialog.Builder(this).setTitle(title).setView(panel).create();
        dialog.presentation(!compact);if(extra!=null)dialog.extra(extra);return dialog;
    }
    void featureDialog(String title,LinearLayout panel){if(featureWindow!=null)featureWindow.dismiss();Dialog dialog=premiumSheet(title,panel,false,title.equals("Эквалайзер")?presetAction:null);featureWindow=dialog;dialog.setOnDismissListener(d->{if(featureWindow==dialog)featureWindow=null;});dialog.show();}
    void equalizerPanel(){
        LinearLayout panel=column(),card=premiumCard(panel,"Звук под вас · ±6 дБ");
        TextView note=text("Настройте звучание под себя",14);note.setTextColor(0xffa4a6b1);note.setPadding(0,0,0,dp(12));card.addView(note);
        final String[] names={"Без изменений","Бас","Вокал","Мягкий звук"};final double[][] presets={{0,0,0,0,0},{4,2,0,-1,0},{-2,0,3,2,-1},{1,0,-1,-2,-3}};
        final String[] chosen={""};SeekBar[] sliders=new SeekBar[5];
        final TextView[] selectorRef=new TextView[1];
        TextView selector=premiumAction("Пресет · Свои настройки  ▾",()->{
            ArrayList<String> choices=new ArrayList<>(Arrays.asList(names));JSONObject custom=premiumPrefs.optJSONObject("presets");if(custom!=null)custom.keys().forEachRemaining(choices::add);
            nightwellOptions("Пресет",choices.toArray(new String[0]),index->{double[] selected=new double[5];if(index<4)selected=presets[index];else{JSONArray own=premiumPrefs.optJSONObject("presets").optJSONArray(choices.get(index));for(int i=0;i<5;i++)selected[i]=own.optDouble(i);}
                try{JSONArray bands=new JSONArray();for(double db:selected)bands.put(db);premiumPrefs.put("bands",bands);}catch(JSONException ignored){}
                for(int i=0;i<5;i++)sliders[i].setProgress((int)((selected[i]+6)*2));chosen[0]=choices.get(index);selectorRef[0].setText("Пресет · "+chosen[0]+"  ▾");applyPremium();savePremium(note);
            });
        });selectorRef[0]=selector;card.addView(selector);
        LinearLayout rack=row();rack.setPadding(0,dp(16),0,dp(16));card.addView(rack);String[] frequencies={"60","250","1k","4k","12k"};JSONArray values=premiumPrefs.optJSONArray("bands");
        for(int i=0;i<5;i++){final int band=i;LinearLayout lane=column();lane.setGravity(Gravity.CENTER);rack.addView(lane,new LinearLayout.LayoutParams(0,-2,1));double initial=values==null?0:values.optDouble(i);TextView label=text(String.format(Locale.ROOT,"%+.1f",initial),12);lane.addView(label);VerticalEqualizerSlider slider=new VerticalEqualizerSlider(this);slider.setContentDescription(new String[]{"60 Гц","250 Гц","1 кГц","4 кГц","12 кГц"}[i]);slider.setProgressTintList(android.content.res.ColorStateList.valueOf(0xffeeeeee));slider.setThumbTintList(android.content.res.ColorStateList.valueOf(0xffeeeeee));slider.setProgress((int)((initial+6)*2));sliders[i]=slider;
            slider.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener(){public void onProgressChanged(SeekBar b,int value,boolean fromUser){double db=value/2.0-6;try{premiumPrefs.getJSONArray("bands").put(band,db);}catch(Exception ignored){}label.setText(String.format(Locale.ROOT,"%+.1f",db));if(fromUser){chosen[0]="";selector.setText("Пресет · Свои настройки  ▾");}applyPremium();}public void onStartTrackingTouch(SeekBar b){}public void onStopTrackingTouch(SeekBar b){savePremium(note);}});
            slider.onCommit=()->{chosen[0]="";selector.setText("Пресет · Свои настройки  ▾");savePremium(note);};lane.addView(slider,new LinearLayout.LayoutParams(dp(40),dp(180)));lane.addView(text(frequencies[i],12));
        }
        presetAction=()->{
            LinearLayout options=column(),entry=premiumCard(options,"Свой пресет");EditText name=premiumInput("Название",40);entry.addView(name);TextView result=text("Можно сохранить до восьми пресетов",14);entry.addView(result);
            entry.addView(premiumAction("Сохранить пресет",()->{String key=name.getText().toString().trim();if(key.isEmpty()||Arrays.asList(names).contains(key)||Arrays.asList("__proto__","constructor","prototype").contains(key)){result.setText("Введите другое название");return;}try{JSONObject own=premiumPrefs.optJSONObject("presets");if(own==null){own=new JSONObject();premiumPrefs.put("presets",own);}if(!own.has(key)&&own.length()>=8){result.setText("Можно сохранить до восьми пресетов");return;}own.put(key,new JSONArray(premiumPrefs.getJSONArray("bands").toString()));chosen[0]=key;selector.setText("Пресет · "+key+"  ▾");savePremium(result);}catch(Exception e){result.setText("Не удалось сохранить пресет");}}));
            if(!chosen[0].isEmpty()&&premiumPrefs.optJSONObject("presets")!=null&&premiumPrefs.optJSONObject("presets").has(chosen[0]))entry.addView(premiumAction("Удалить свой пресет",()->{premiumPrefs.optJSONObject("presets").remove(chosen[0]);chosen[0]="";selector.setText("Пресет · Свои настройки  ▾");savePremium(result);}));
            premiumSheet("Настройки эквалайзера",options,true,null).show();
        };
        featureDialog("Эквалайзер",panel);
    }
    void appearancePanel(){themesPanel();}
    void dailyPublicPlaylists(){
        if(showDeviceLimitDialog())return;
        final String owner=user;
        if(owner.isEmpty()){auth();return;}
        task(()->api.request("api/daily-public-playlists"),data->{
            if(!owner.equals(user))return;
            JSONArray items=data.optJSONArray("playlists");
            LinearLayout outer=column(),panel=premiumCard(outer,"Подборки дня");
            panel.addView(text("Обновляются раз в сутки для твоего аккаунта",14));
            if(items==null||items.length()==0)panel.addView(text("Пока нет доступных подборок",14));
            for(int i=0;items!=null&&i<items.length();i++){
                JSONObject playlist=items.optJSONObject(i);
                if(playlist==null)continue;
                JSONArray tracks=playlist.optJSONArray("tracks");
                LinearLayout dailyRow=row();
                TextView listen=sheetAction("▶ "+playlist.optString("name")+" · "+playlist.optInt("count")+" треков",()->{
                    if(tracks!=null&&tracks.length()>0)play(tracks.optJSONObject(0),tracks,false);
                    else status.setText("В подборке пока нет музыки");
                });
                dailyRow.addView(listen,new LinearLayout.LayoutParams(0,-2,1));
                final TextView[] saveRef=new TextView[1];
                TextView save=iconButton(playlist.optBoolean("saved")?"♥":"♡",()->{
                    if(playlist.optBoolean("saved"))return;
                    JSONArray trackIDs=new JSONArray();
                    if(tracks!=null)for(int k=0;k<tracks.length();k++){
                        JSONObject item=tracks.optJSONObject(k);if(item!=null)trackIDs.put(item.optString("id"));
                    }
                    final String savedOwner=user;
                    task(()->api.request("api/daily-public-playlists/"+
                       Uri.encode(playlist.optString("id"))+"/save","POST",
                       new JSONObject().put("track_ids",trackIDs)),result->{
                        if(!savedOwner.equals(user))return;
                        saveRef[0].setText("♥");saveRef[0].setContentDescription("Сохранено в плейлисты с датой");
                        playlist.remove("saved");
                        try{playlist.put("saved",true);}catch(Exception ignored){}
                        status.setText("Сохранено в плейлисты: "+result.optString("name"));
                        loadLibrary(user);
                    });
                });
                saveRef[0]=save;
                save.setContentDescription(playlist.optBoolean("saved")?"Сохранено в плейлисты":"Сохранить подборку в плейлисты");
                dailyRow.addView(save,new LinearLayout.LayoutParams(dp(52),dp(56)));
                panel.addView(dailyRow);
            }
            featureDialog("Подборки дня",outer);
        });
    }
    void smartPanel(){String owner=user;task(()->api.request("api/premium/smart-playlists"),data->{if(!owner.equals(user))return;LinearLayout outer=column(),panel=premiumCard(outer,"Ваши подборки");panel.addView(text("Состав пересчитывается при открытии. История — за последние 90 дней.",14));JSONArray rules=data.optJSONArray("playlists");for(int i=0;rules!=null&&i<rules.length();i++){JSONObject rule=rules.optJSONObject(i);String id=rule.optString("id");panel.addView(sheetAction("▶ "+rule.optString("name"),()->task(()->api.request("api/premium/smart-playlists/"+Uri.encode(id)+"/tracks"),result->{if(!owner.equals(user))return;JSONArray items=result.optJSONArray("tracks");if(items!=null&&items.length()>0){play(items.optJSONObject(0),items,false);}else status.setText("Пока нет подходящих треков");})));panel.addView(sheetAction("Удалить «"+rule.optString("name")+"»",()->task(()->api.request("api/premium/smart-playlists/"+Uri.encode(id),"DELETE",null),v->smartPanel())));}
        EditText name=new EditText(this);name.setHint("Название подборки");name.setTextColor(Color.WHITE);name.setFilters(new InputFilter[]{new InputFilter.LengthFilter(60)});panel.addView(name);Spinner kind=new NightwellPicker(this);kind.setAdapter(new ArrayAdapter<>(this,android.R.layout.simple_spinner_dropdown_item,new String[]{"Избранное","Недавно добавленные","Не слушал 14 дней"}));panel.addView(kind);panel.addView(sheetAction("Создать умный плейлист",()->{if(name.getText().toString().trim().isEmpty())return;String ruleTitle=name.getText().toString().trim(),ruleType=new String[]{"favorites","recently_added","long_unheard"}[kind.getSelectedItemPosition()];task(()->api.request("api/premium/smart-playlists","POST",new JSONObject().put("name",ruleTitle).put("kind",ruleType).put("days",14).put("track_limit",50)),v->smartPanel());}));featureDialog("Умные плейлисты",outer);});}
    private void identityMetric(LinearLayout panel,String label,String value){
        LinearLayout line=row();line.setMinimumHeight(dp(34));TextView key=text(label,14);key.setMaxLines(2);key.setPadding(0,dp(4),dp(10),dp(4));line.addView(key,new LinearLayout.LayoutParams(0,-2,1));TextView amount=text(value,14);amount.setTextColor(0xaaffffff);amount.setGravity(Gravity.RIGHT);line.addView(amount);panel.addView(line);
    }
    private void showIdentityStories(){
        String owner=user,server=origin;JSONArray history=MusicIdentityHistory.snapshot(this,server,owner);
        LinearLayout outer=column(),periods=row(),progress=row(),controls=row();int[] days={7},page={0};IdentityStoryCard[] cards={null};TextView[] periodButtons=new TextView[3];View[] bars=new View[4];
        addWindowBlock(outer,periods,-2,10);addWindowBlock(outer,progress,9,8);
        IdentityStoryCard card=new IdentityStoryCard(this);cards[0]=card;card.setContentDescription("Music Identity Stories");card.setMinimumHeight(dp(280));int h=Math.max(dp(280),Math.min(dp(510),getResources().getDisplayMetrics().heightPixels-dp(330)));LinearLayout.LayoutParams storyParams=new LinearLayout.LayoutParams(-1,h);storyParams.bottomMargin=dp(10);outer.addView(card,storyParams);
        String[] periodNames={"Неделя","Месяц","Год"};int[] values={7,30,365};Runnable[] render={null};
        TextView back=action("‹",()->{page[0]=Math.max(0,page[0]-1);render[0].run();}),next=action("›",()->{page[0]=Math.min(3,page[0]+1);render[0].run();});
        render[0]=()->{IdentityStoryCard.Data data=IdentityStoryCard.summarize(history,days[0]);card.setData(data,page[0],appearanceTheme());for(int i=0;i<bars.length;i++){GradientDrawable line=new GradientDrawable();line.setCornerRadius(dp(3));line.setColor(i<=page[0]?NightwellMaterial.progress(this):0x40ffffff);bars[i].setBackground(line);}for(int i=0;i<3;i++){periodButtons[i].setTextColor(values[i]==days[0]?NightwellMaterial.accent(this):0x99ffffff);periodButtons[i].setBackground(fieldSurface(values[i]==days[0]?0x40ffffff:0x10ffffff,18));}back.setEnabled(page[0]>0);back.setAlpha(page[0]>0?1:.35f);next.setEnabled(page[0]<3);next.setAlpha(page[0]<3?1:.35f);};
        for(int i=0;i<3;i++){final int index=i;periodButtons[i]=sheetAction(periodNames[i],()->{days[0]=values[index];page[0]=0;render[0].run();});periodButtons[i].setGravity(Gravity.CENTER);addWindowSegment(periods,periodButtons[i],44);}
        for(int i=0;i<4;i++){bars[i]=new View(this);LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(0,dp(3),1);lp.setMargins(dp(2),dp(3),dp(2),0);progress.addView(bars[i],lp);}
        controls.addView(back,new LinearLayout.LayoutParams(dp(48),dp(48)));TextView shareButton=sheetAction("Поделиться",()->chooseIdentityCards(IdentityStoryCard.summarize(history,days[0]),page[0],owner,server));shareButton.setGravity(Gravity.CENTER);addWindowSegment(controls,shareButton,48);LinearLayout.LayoutParams nextParams=new LinearLayout.LayoutParams(dp(48),dp(48));nextParams.leftMargin=dp(8);controls.addView(next,nextParams);addWindowBlock(outer,controls,-2,10);
        final float[] touch={0};card.setOnTouchListener((v,event)->{if(event.getActionMasked()==android.view.MotionEvent.ACTION_DOWN){touch[0]=event.getX();return true;}if(event.getActionMasked()==android.view.MotionEvent.ACTION_UP){float delta=event.getX()-touch[0];if(Math.abs(delta)>dp(35)){page[0]=Math.max(0,Math.min(3,page[0]+(delta<0?1:-1)));render[0].run();}return true;}return true;});
        TextView note=text("По истории прослушиваний этого устройства",12);note.setGravity(Gravity.CENTER);note.setTextColor(0x99ffffff);outer.addView(note);render[0].run();featureDialog("Music Identity Stories",outer);
    }
    private void chooseIdentityCards(IdentityStoryCard.Data data,int page,String owner,String server){
        LinearLayout panel=column();boolean[] selected={false,false,false,false};selected[page]=true;
        android.app.Dialog dialog=premiumSheet("Выбрать карточки",panel,true,null);TextView[] rows=new TextView[4];TextView[] send={null};
        Runnable refresh=()->{int count=0;for(int i=0;i<4;i++){if(selected[i])count++;rows[i].setText((selected[i]?"✓  ":"○  ")+IdentityStoryCard.TITLES[i]+"\n"+data.values[i]);}send[0].setText("Поделиться · "+count);send[0].setEnabled(count>0);send[0].setAlpha(count>0?1:.4f);};
        TextView all=sheetAction("Выбрать все / снять выбор",()->{boolean every=true;for(boolean v:selected)every&=v;java.util.Arrays.fill(selected,!every);refresh.run();});panel.addView(all);
        for(int i=0;i<4;i++){final int index=i;rows[i]=sheetAction("",()->{selected[index]=!selected[index];refresh.run();});panel.addView(rows[i]);}
        send[0]=sheetAction("Поделиться",()->{if(!owner.equals(user)||!server.equals(origin))return;boolean[] copy=selected.clone();dialog.dismiss();exportIdentityCards(data,copy,appearanceTheme(),owner,server);});send[0].setGravity(Gravity.CENTER);panel.addView(send[0]);panel.addView(text("Каждая карточка отправляется отдельным изображением.",12));refresh.run();dialog.show();
    }
    private static void deleteIdentityExport(java.io.File directory){java.io.File[] files=directory.listFiles();if(files!=null)for(java.io.File file:files)if(file.isFile())file.delete();directory.delete();}
    private static void pruneIdentityExports(java.io.File parent){if(parent==null)return;java.io.File[] files=parent.listFiles();if(files!=null)for(java.io.File file:files)if(file.isDirectory()&&System.currentTimeMillis()-file.lastModified()>24L*60*60*1000)deleteIdentityExport(file);}
    private void exportIdentityCards(IdentityStoryCard.Data data,boolean[] selected,String theme,String owner,String server){
        io.execute(()->{java.io.File directory=new java.io.File(getCacheDir(),"identity-stories/"+java.util.UUID.randomUUID());try{
            pruneIdentityExports(directory.getParentFile());if(!directory.mkdirs())throw new java.io.IOException("cache");java.util.ArrayList<android.net.Uri> uris=new java.util.ArrayList<>();
            for(int i=0;i<4;i++)if(selected[i]){
                java.io.File file=new java.io.File(directory,"Nightwell-Music-Identity-"+(i+1)+".png");Bitmap bitmap=Bitmap.createBitmap(1080,1920,Bitmap.Config.ARGB_8888);
                try(java.io.FileOutputStream stream=new java.io.FileOutputStream(file)){IdentityStoryCard.drawCard(new android.graphics.Canvas(bitmap),1080,1920,data,i,theme);if(!bitmap.compress(Bitmap.CompressFormat.PNG,100,stream))throw new java.io.IOException("png");}finally{bitmap.recycle();}
                uris.add(androidx.core.content.FileProvider.getUriForFile(this,getPackageName()+".storyfiles",file));
            }
            ui.post(()->{if(isDestroyed()||!owner.equals(user)||!server.equals(origin)||uris.isEmpty())return;Intent share=new Intent(uris.size()==1?Intent.ACTION_SEND:Intent.ACTION_SEND_MULTIPLE);share.setType("image/png");if(uris.size()==1)share.putExtra(Intent.EXTRA_STREAM,uris.get(0));else share.putParcelableArrayListExtra(Intent.EXTRA_STREAM,uris);android.content.ClipData clips=android.content.ClipData.newUri(getContentResolver(),"Music Identity",uris.get(0));for(int i=1;i<uris.size();i++)clips.addItem(new android.content.ClipData.Item(uris.get(i)));share.setClipData(clips);share.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);startActivity(Intent.createChooser(share,"Music Identity"));});
        }catch(Exception e){deleteIdentityExport(directory);ui.post(()->{if(!isDestroyed())status.setText("Не удалось создать изображения Music Identity.");});}
        });
    }
    private void musicIdentity(){
        LinearLayout outer=column(),scope=row(),periodRow=row(),content=column();addWindowBlock(outer,scope,-2,10);addWindowBlock(outer,periodRow,-2,12);outer.addView(content);if(user.isEmpty())scope.setVisibility(View.GONE);
        int[] period={0};boolean[] account={false};int[] generation={0};final String owner=user,server=origin;
        Runnable[] render={null};
        render[0]=()->{
            int ticket=++generation[0];content.removeAllViews();periodRow.setVisibility(account[0]?View.GONE:View.VISIBLE);
            if(account[0]){
                TextView note=text("Загружаем историю аккаунта…",14);content.addView(note);
                loadPremium(()->{if(ticket!=generation[0]||!owner.equals(user)||!server.equals(origin))return;
                    if(!premiumAllowed()){note.setText("История аккаунта доступна с подтверждённым Premium. Статистика устройства доступна бесплатно.");return;}
                    io.execute(()->{try{
                        JSONObject data=api.request("api/premium/statistics");
                        ui.post(()->{if(isDestroyed()||ticket!=generation[0]||!owner.equals(user)||!server.equals(origin)||!premiumAllowed())return;content.removeAllViews();
                            LinearLayout summary=premiumCard(content,"Последние 90 дней · аккаунт");identityMetric(summary,"Время",String.format(new java.util.Locale("ru"),"%.1f ч",data.optDouble("seconds")/3600));identityMetric(summary,"Сессии",String.valueOf(data.optInt("sessions")));
                            String[] keys={"months","artists","tracks"},titles={"По месяцам","Любимые исполнители","Любимые треки"},labels={"month","artist","title"};
                            for(int i=0;i<keys.length;i++){LinearLayout panel=premiumCard(content,titles[i]);JSONArray rows=data.optJSONArray(keys[i]);for(int j=0;rows!=null&&j<rows.length();j++){JSONObject item=rows.optJSONObject(j);if(item!=null)identityMetric(panel,item.optString(labels[i]),Math.round(item.optDouble("seconds")/60)+" мин");}}
                        });
                    }catch(Exception e){ui.post(()->{if(ticket==generation[0])note.setText("Не удалось загрузить историю. Повторите попытку.");});}});
                });return;
            }
            TextView stories=sheetAction("Music Identity Stories  ›\nТвои музыкальные итоги",()->showIdentityStories());addSpacedAction(content,stories,12);
            JSONArray history=MusicIdentityHistory.snapshot(this,server,owner);
            java.util.Calendar cutoff=java.util.Calendar.getInstance();if(period[0]==1)cutoff.add(java.util.Calendar.MONTH,-1);else if(period[0]==2)cutoff.add(java.util.Calendar.YEAR,-1);
            cutoff.set(java.util.Calendar.HOUR_OF_DAY,0);cutoff.set(java.util.Calendar.MINUTE,0);cutoff.set(java.util.Calendar.SECOND,0);cutoff.set(java.util.Calendar.MILLISECOND,0);
            long start=period[0]==0?0:cutoff.getTimeInMillis();double seconds=0;int plays=0;
            java.util.HashMap<String,Double> artists=new java.util.HashMap<>(),tracks=new java.util.HashMap<>();
            java.util.HashMap<String,JSONObject> metadata=new java.util.HashMap<>();
            java.util.HashMap<Long,Double> days=new java.util.HashMap<>();
            for(int i=0;i<history.length();i++){JSONObject item=history.optJSONObject(i);if(item==null||item.optLong("day")<start)continue;double amount=item.optDouble("seconds",0);String id=item.optString("trackID"),artist=item.optString("artist","Неизвестный исполнитель");seconds+=amount;plays+=item.optInt("plays");artists.put(artist,artists.getOrDefault(artist,0d)+amount);tracks.put(id,tracks.getOrDefault(id,0d)+amount);metadata.put(id,item);long day=item.optLong("day");days.put(day,days.getOrDefault(day,0d)+amount);}
            LinearLayout summary=premiumCard(content,"Твоя музыка");identityMetric(summary,"Время",String.format(new java.util.Locale("ru"),"%.1f ч",seconds/3600));identityMetric(summary,"Прослушивания",String.valueOf(plays));identityMetric(summary,"Разные треки",String.valueOf(tracks.size()));
            LinearLayout activity=premiumCard(content,"Активность за последние 7 дней");java.text.SimpleDateFormat dayName=new java.text.SimpleDateFormat("EEE",new java.util.Locale("ru","RU"));
            for(int i=6;i>=0;i--){java.util.Calendar day=java.util.Calendar.getInstance();day.setTimeInMillis(MusicIdentityHistory.dayStart(System.currentTimeMillis()));day.add(java.util.Calendar.DAY_OF_YEAR,-i);double amount=days.getOrDefault(day.getTimeInMillis(),0d);LinearLayout line=row();TextView name=text(dayName.format(day.getTime()),13);line.addView(name,new LinearLayout.LayoutParams(dp(42),dp(30)));name.setGravity(Gravity.CENTER_VERTICAL);FrameLayout bar=new FrameLayout(this);GradientDrawable bg=new GradientDrawable();bg.setColor(0x22ffffff);bg.setCornerRadius(dp(4));bar.setBackground(bg);View progress=new View(this);GradientDrawable fill=new GradientDrawable();fill.setColor(Color.WHITE);fill.setCornerRadius(dp(4));progress.setBackground(fill);bar.addView(progress,new FrameLayout.LayoutParams(0,-1));bar.post(()->{progress.getLayoutParams().width=(int)(bar.getWidth()*Math.min(1,amount/3600));progress.requestLayout();});line.addView(bar,new LinearLayout.LayoutParams(0,dp(7),1));TextView min=text((int)(amount/60)+" мин",12);min.setGravity(Gravity.RIGHT|Gravity.CENTER_VERTICAL);line.addView(min,new LinearLayout.LayoutParams(dp(62),dp(30)));activity.addView(line);}
            java.util.ArrayList<String> ranking=new java.util.ArrayList<>(artists.keySet());ranking.sort((x,y)->Double.compare(artists.get(y),artists.get(x)));LinearLayout top=premiumCard(content,"Любимые исполнители");if(ranking.isEmpty())top.addView(text("Пока нет данных",14));for(int i=0;i<Math.min(10,ranking.size());i++){String key=ranking.get(i);identityMetric(top,key,(int)(artists.get(key)/60)+" мин");}
            ranking=new java.util.ArrayList<>(tracks.keySet());ranking.sort((x,y)->Double.compare(tracks.get(y),tracks.get(x)));LinearLayout topTracks=premiumCard(content,"Любимые треки");for(int i=0;i<Math.min(10,ranking.size());i++){String key=ranking.get(i);JSONObject item=metadata.get(key);identityMetric(topTracks,item.optString("title")+" · "+item.optString("artist"),(int)(tracks.get(key)/60)+" мин");}
            LinearLayout awards=premiumCard(content,"Достижения");identityMetric(awards,"Первый час",seconds>=3600?"Открыто":"Закрыто");identityMetric(awards,"100 треков",tracks.size()>=100?"Открыто":"Закрыто");
            TextView note=text("История этого устройства, включая офлайн. Не суммируется с историей аккаунта.",12);note.setTextColor(0x99ffffff);content.addView(note);
        };
        if(!user.isEmpty()){for(int i=0;i<2;i++){final boolean selected=i==1;TextView b=sheetAction(i==0?"На устройстве":"Аккаунт",()->{account[0]=selected;render[0].run();});b.setGravity(Gravity.CENTER);addWindowSegment(scope,b,44);}}
        String[] periods={"Всё время","Месяц","Год"};for(int i=0;i<periods.length;i++){final int index=i;TextView b=sheetAction(periods[i],()->{period[0]=index;render[0].run();});b.setGravity(Gravity.CENTER);addWindowSegment(periodRow,b,44);}
        render[0].run();featureDialog("Music Identity",outer);
    }
    void statisticsPanel(){String owner=user;task(()->api.request("api/premium/statistics"),data->{if(!owner.equals(user))return;LinearLayout outer=column(),panel=premiumCard(outer,"Последние 90 дней");panel.addView(text("Прослушано: "+Math.round(data.optDouble("seconds")/60)+" мин. · Сессий: "+data.optInt("sessions")+"\nПоследние 90 дней. Месяцы по UTC.",17));String[] keys={"months","artists","tracks"},titles={"По месяцам","Любимые исполнители","Любимые треки"},labels={"month","artist","title"};for(int i=0;i<3;i++){panel=premiumCard(outer,titles[i]);JSONArray rows=data.optJSONArray(keys[i]);for(int k=0;rows!=null&&k<rows.length();k++){JSONObject row=rows.optJSONObject(k);panel.addView(text(row.optString(labels[i])+" · "+Math.round(row.optDouble("seconds")/60)+" мин.",15));}}featureDialog("Music Identity",outer);});}

    private Runnable premiumRefresh;
    void premium(){
        LinearLayout panel=column();panel.setPadding(dp(20),dp(14),dp(20),dp(20));
        TextView summary=text("150 ₽ за 30 дней. Автопродление зависит от условий Lava.\nМузыку можно слушать бесплатно. Premium открывает скачивания, эквалайзер с пресетами, оформление, умные плейлисты и статистику. Эквалайзер — в настройках воспроизведения; оформление — в настройках; умные подборки — в плейлистах; статистика — в меню.",16);panel.addView(summary);
        LinearLayout active=column();active.setGravity(Gravity.CENTER_HORIZONTAL);active.setVisibility(View.GONE);panel.addView(active);
        TextView checkmark=text("✓",56);checkmark.setTextColor(0xff101d13);checkmark.setGravity(Gravity.CENTER);GradientDrawable medallion=new GradientDrawable(GradientDrawable.Orientation.TL_BR,new int[]{0xff90ffc0,0xff29c76c});medallion.setShape(GradientDrawable.OVAL);checkmark.setBackground(medallion);checkmark.setElevation(dp(10));LinearLayout.LayoutParams checkParams=new LinearLayout.LayoutParams(dp(80),dp(80));checkParams.gravity=Gravity.CENTER_HORIZONTAL;checkParams.bottomMargin=dp(10);active.addView(checkmark,checkParams);
        TextView activeTitle=text("Подписка активна",27);activeTitle.setGravity(Gravity.CENTER);active.addView(activeTitle);
        TextView activeDate=text("",17);activeDate.setGravity(Gravity.CENTER);active.addView(activeDate);
        LinearLayout hints=column();hints.setVisibility(View.GONE);
        TextView features=premiumAction("Функции Premium  ▾",()->{android.animation.LayoutTransition transition=new android.animation.LayoutTransition();transition.setDuration(260);active.setLayoutTransition(transition);hints.setVisibility(hints.getVisibility()==View.VISIBLE?View.GONE:View.VISIBLE);});active.addView(features);active.addView(hints);
        String[][] items={{"Скачивания","Меню трека → Скачать"},{"Эквалайзер","Настройки → Воспроизведение"},{"Оформление","Меню приложения → Настройки"},{"Умные плейлисты","Плейлисты → Умные плейлисты"},{"Music Identity","Меню приложения → Music Identity"}};
        for(String[] item:items){LinearLayout itemView=premiumCard(hints,item[0]);TextView hint=text(item[1],14);hint.setTextColor(0xffaab4c7);itemView.addView(hint);}
        TextView renewalNote=text("",14);active.addView(renewalNote);
        TextView renewalCancel=premiumAction("Отключить автопродление",()->{});renewalCancel.setVisibility(View.GONE);active.addView(renewalCancel);
        TextView note=text("Проверяем подписку…",15);panel.addView(note);
        TextView terms=text(PremiumTerms.TEXT,15);terms.setTextIsSelectable(true);terms.setVisibility(View.GONE);
        TextView read=sheetAction("Условия подписки",()->terms.setVisibility(terms.getVisibility()==View.VISIBLE?View.GONE:View.VISIBLE));panel.addView(read);panel.addView(terms);
        // Seller details remain available in the expandable Premium terms, not in the purchase sheet.
        CheckBox consent=new CheckBox(this);consent.setText("Я ознакомился с условиями Premium и согласен с оплатой на указанный срок");consent.setTextColor(0xfff3f3f5);consent.setMinHeight(dp(48));panel.addView(consent);
        panel.addView(text("Оплата откроется в браузере. Войдите на сайте в тот же аккаунт, что и в приложении, и подтвердите актуальные условия. Доступность оплаты проверяется на сайте.",14));
        Button pay=new Button(this);pay.setText("Перейти к оплате на сайте");pay.setEnabled(false);panel.addView(pay);
        consent.setOnCheckedChangeListener((button,checked)->pay.setEnabled(checked&&BuildConfig.EXTERNAL_PREMIUM_PAYMENTS));
        if(!BuildConfig.EXTERNAL_PREMIUM_PAYMENTS)panel.addView(text("Внешняя оплата отключена в этой сборке.",14));
        pay.setOnClickListener(v->{if(!consent.isChecked()||!BuildConfig.EXTERNAL_PREMIUM_PAYMENTS)return;Uri url=Uri.parse(origin).buildUpon().path("/premium.html").clearQuery().fragment(null).build();if(!"https".equals(url.getScheme()))return;try{startActivity(new Intent(Intent.ACTION_VIEW,url));}catch(ActivityNotFoundException e){note.setText("Установите браузер для открытия страницы.");}});
        TextView refresh=premiumAction("Проверить оплату",()->{});panel.addView(refresh);
        panel.addView(text("Возврат из браузера сам по себе не подтверждает оплату. Статус проверяет сервер.",14));
        ScrollView scroll=new ScrollView(this);scroll.addView(panel);
        scroll.removeView(panel);Dialog dialog=premiumSheet("Nightwell Premium",panel,true,null);
        final boolean[] checking={false};
        renewalCancel.setOnClickListener(v->new NightwellDialog.Builder(this).setTitle("Отключить автопродление?").setMessage("Оплаченный Premium останется активным до конца срока.").setNegativeButton("Назад",null).setPositiveButton("Отключить",(d,w)->{
            renewalCancel.setEnabled(false);String owner=user;
            io.execute(()->{boolean ok=false;try{JSONObject result=api.request("api/premium/lava/cancel-renewal","POST",new JSONObject());ok="disabled".equals(result.optString("auto_renewal"));}catch(Exception ignored){}
                final boolean confirmed=ok;ui.post(()->{if(isDestroyed()||!dialog.isShowing()||!owner.equals(user))return;renewalCancel.setEnabled(true);renewalNote.setText(confirmed?"Автопродление отключено. Оплаченный срок сохранён.":"Lava не подтвердила отмену.");if(confirmed)renewalCancel.setVisibility(View.GONE);});});
        }).show());
        Runnable check=()->{if(checking[0]||!dialog.isShowing())return;checking[0]=true;refresh.setEnabled(false);String owner=user;io.execute(()->{
            String message,renewalText="";long expiry=0;boolean allowCancel=false;try{JSONObject value=api.request("api/premium/me");expiry=value.optBoolean("premium")?(long)(value.optDouble("expires_at",0)*1000):0;message=expiry>System.currentTimeMillis()?"":value.optBoolean("test_premium")?"Тестовый платёж подтверждён; платная подписка не активирована.":"Активной подписки нет.";if(expiry>System.currentTimeMillis())try{JSONObject renewal=api.request("api/premium/lava/renewal");boolean subscribed=renewal.optBoolean("has_lava_subscription"),disabled="disabled".equals(renewal.optString("auto_renewal"));allowCancel=subscribed&&!disabled;renewalText=disabled?"Автопродление отключено":subscribed?"Статус автопродления не подтверждён":"Автопродление не требуется";}catch(Exception e){renewalText="Статус автопродления недоступен";}}catch(Exception e){message="Статус недоступен. Войдите в аккаунт и проверьте соединение.";}
            final String result=message,renewalLabel=renewalText;final long until=expiry;final boolean showCancel=allowCancel;ui.post(()->{checking[0]=false;if(isDestroyed()||!dialog.isShowing())return;refresh.setEnabled(true);if(!owner.equals(user)){consent.setChecked(false);note.setText("Аккаунт изменился. Откройте Premium заново.");return;}boolean enabled=until>System.currentTimeMillis();active.setVisibility(enabled?View.VISIBLE:View.GONE);summary.setVisibility(enabled?View.GONE:View.VISIBLE);read.setVisibility(enabled?View.GONE:View.VISIBLE);terms.setVisibility(View.GONE);consent.setVisibility(enabled?View.GONE:View.VISIBLE);pay.setVisibility(enabled?View.GONE:View.VISIBLE);refresh.setText(enabled?"Обновить статус":"Проверить оплату");for(int i=0;i<panel.getChildCount();i++){View child=panel.getChildAt(i);if(child!=active&&child!=note&&child!=refresh)child.setVisibility(enabled?View.GONE:View.VISIBLE);}terms.setVisibility(View.GONE);renewalNote.setText(enabled?renewalLabel:"");renewalCancel.setVisibility(enabled&&showCancel?View.VISIBLE:View.GONE);activeDate.setText(enabled?"Активна до "+java.text.DateFormat.getDateInstance(java.text.DateFormat.LONG,new java.util.Locale("ru","RU")).format(new java.util.Date(until)):"");if(enabled){checkmark.setScaleX(.45f);checkmark.setScaleY(.45f);checkmark.setAlpha(0f);checkmark.animate().scaleX(1f).scaleY(1f).alpha(1f).setDuration(420).start();}note.setText(result);});
        });};
        refresh.setOnClickListener(v->check.run());premiumRefresh=check;dialog.setOnDismissListener(d->{if(premiumRefresh==check)premiumRefresh=null;});dialog.show();check.run();
    }
    private NightwellDialog activeAuthDialog;
    void auth(){
        if(activeAuthDialog!=null&&activeAuthDialog.isShowing())return;
        LinearLayout form=column();form.setPadding(dp(20),dp(4),dp(20),dp(8));
        TextView caption=text("Войди в аккаунт Nightwell Music или создай новый.",14);caption.setTextColor(0xff9fa6b8);caption.setPadding(0,0,0,dp(10));form.addView(caption);
        EditText email=new EditText(this),password=new EditText(this);
        email.setHint("Email");email.setInputType(33);password.setHint("Пароль");password.setInputType(129);
        styleField(email);styleField(password);
        LinearLayout.LayoutParams field=new LinearLayout.LayoutParams(-1,-2);field.bottomMargin=dp(10);
        form.addView(email,field);form.addView(password);
        TextView feedback=text("",13);feedback.setTextColor(0xffffb1b1);feedback.setPadding(0,dp(8),0,dp(4));feedback.setVisibility(View.GONE);form.addView(feedback);
        NightwellDialog dialog=new NightwellDialog.Builder(this).setTitle("Вход").setView(form)
            .setPositiveButton("Войти",null).setNeutralButton("Регистрация",null)
            .setNegativeButton("Отмена",null).create();
        styleSheet(dialog);dialog.setOnDismissListener(d->{if(activeAuthDialog==dialog)activeAuthDialog=null;});
        activeAuthDialog=dialog;dialog.show();
        dialog.getButton(NightwellDialog.BUTTON_POSITIVE).setOnClickListener(v->loginFromDialog(dialog,email,password,feedback,false));
        dialog.getButton(NightwellDialog.BUTTON_NEUTRAL).setOnClickListener(v->loginFromDialog(dialog,email,password,feedback,true));
    }
    void loginFromDialog(NightwellDialog dialog,EditText email,EditText password,TextView feedback,boolean register){
        String address=email.getText().toString().trim(),secret=password.getText().toString();
        if(address.isEmpty()||secret.isEmpty()){feedback.setText("Введи email и пароль.");feedback.setVisibility(View.VISIBLE);return;}
        feedback.setText(register?"Регистрируем аккаунт…":"Выполняем вход…");feedback.setTextColor(0xffdddddd);feedback.setVisibility(View.VISIBLE);
        Button accept=dialog.getButton(NightwellDialog.BUTTON_POSITIVE),signup=dialog.getButton(NightwellDialog.BUTTON_NEUTRAL);
        accept.setEnabled(false);signup.setEnabled(false);
        final boolean[] pending={true};
        ui.postDelayed(()->{if(!pending[0]||isDestroyed()||!dialog.isShowing())return;pending[0]=false;accept.setEnabled(true);signup.setEnabled(true);feedback.setTextColor(0xffffb1b1);feedback.setText("Вход не завершился за 35 секунд. Сервер не отвечает приложению. Попробуй снова.");},35000);
        io.execute(()->{
            try{
                JSONObject response=api.request(register?"api/register":"api/login","POST",
                    new JSONObject().put("email",address).put("password",secret));
                ui.post(()->{
                    if(!pending[0]||isDestroyed()||!dialog.isShowing())return;
                    pending[0]=false;accept.setEnabled(true);signup.setEnabled(true);
                    api.updateCSRF(response.optString("csrf"));
                    feedback.setText("Вход выполнен. Загружаем аккаунт…");
                    dialog.dismiss();
                    load();
                });
            }catch(Exception error){
                ui.post(()->{
                    if(!pending[0]||isDestroyed()||!dialog.isShowing())return;
                    pending[0]=false;accept.setEnabled(true);signup.setEnabled(true);
                    feedback.setTextColor(0xffffb1b1);
                    feedback.setText("Не удалось войти: "+friendly(error));
                    feedback.setVisibility(View.VISIBLE);
                });
            }
        });
    }
    android.view.GestureDetector gestures(boolean expanded){return new android.view.GestureDetector(this,new android.view.GestureDetector.SimpleOnGestureListener(){public boolean onDown(android.view.MotionEvent e){return true;}public boolean onSingleTapUp(android.view.MotionEvent e){if(!expanded)openPlayer();return true;}public boolean onFling(android.view.MotionEvent start,android.view.MotionEvent end,float vx,float vy){if(start==null||end==null)return false;float dx=end.getX()-start.getX(),dy=end.getY()-start.getY();if(Math.abs(dx)>dp(65)&&Math.abs(dx)>Math.abs(dy)*1.25f){if(playback==null)return false;if(dx<0)nextTrack();else previous();return true;}if(expanded&&dy>dp(90)&&dy>Math.abs(dx)*1.35f){closePlayer();return true;}return false;}});}
    @Override public void onBackPressed(){if(homeCoach!=null){finishHomeCoach(false);return;}if(backgroundOnly){backgroundOnly=false;build();}else if(full){closePlayer();}else if(isCollectionScreen()&&!"Медиатека".equals(screen))backFromLibrary();else if(!screen.equals("Главная"))navigate("Главная");else super.onBackPressed();}
    void importFiles(){Intent i=new Intent(Intent.ACTION_OPEN_DOCUMENT).setType("audio/*").addCategory(Intent.CATEGORY_OPENABLE).putExtra(Intent.EXTRA_ALLOW_MULTIPLE,true);startActivityForResult(i,72);}
    void handleAudioImportResult(int request,int result,Intent data){if(request!=72||result!=RESULT_OK||data==null)return;ArrayList<Uri> uris=new ArrayList<>();if(data.getClipData()!=null)for(int i=0;i<data.getClipData().getItemCount();i++)uris.add(data.getClipData().getItemAt(i).getUri());else if(data.getData()!=null)uris.add(data.getData());io.execute(()->{for(Uri uri:uris)try{OfflineStore.importFile(this,origin,uri);}catch(Exception ex){ui.post(()->status.setText("Не удалось импортировать файл"));}ui.post(()->navigate("Офлайн"));});}
    // All four library screens use the same recyclable cover-first row.
    // Bind cover requests to the track identity to avoid showing stale art
    // while ListView reuses views during fast scrolling.
    final class TrackAdapter extends BaseAdapter {
        final class TrackRow {
            ImageView cover;
            TextView title, artist, more;
            PlayingIndicator indicator;
        }
        public int getCount(){return shown==null?0:shown.length();}
        public Object getItem(int p){return shown.optJSONObject(p);}
        public long getItemId(int p){return p;}
        public View getView(int position,View recycled,ViewGroup parent){
            LinearLayout rowView;
            TrackRow holder;
            if(recycled instanceof LinearLayout &&
                ((LinearLayout)recycled).getTag() instanceof TrackRow){
                rowView=(LinearLayout)recycled;
                holder=(TrackRow)rowView.getTag();
            }else{
                rowView=row();
                rowView.setGravity(Gravity.CENTER_VERTICAL);
                rowView.setPadding(dp(12),dp(8),dp(8),dp(8));
                rowView.setMinimumHeight(dp(72));
                holder=new TrackRow();
                holder.cover=new ImageView(MainActivity.this);
                holder.cover.setScaleType(ImageView.ScaleType.CENTER_CROP);
                GradientDrawable placeholder=new GradientDrawable(
                    GradientDrawable.Orientation.TL_BR,
                    new int[]{0xff454751,0xff202127});
                placeholder.setCornerRadius(dp(12));
                holder.cover.setBackground(placeholder);
                holder.cover.setClipToOutline(true);
                holder.cover.setContentDescription("Обложка трека");
                LinearLayout.LayoutParams art=new LinearLayout.LayoutParams(dp(46),dp(46));
                art.rightMargin=dp(12);
                rowView.addView(holder.cover,art);
                LinearLayout labels=column();
                labels.setGravity(Gravity.CENTER_VERTICAL);
                holder.title=text("",15);
                scrollLabel(holder.title);
                holder.title.setTypeface(android.graphics.Typeface.create(
                    "sans-serif-medium",0));
                holder.artist=text("",12);
                holder.artist.setTextColor(0xa6ffffff);
                scrollLabel(holder.artist);
                holder.artist.setPadding(0,dp(4),0,0);
                labels.addView(holder.title);
                labels.addView(holder.artist);
                rowView.addView(labels,new LinearLayout.LayoutParams(0,-2,1));
                holder.indicator=new PlayingIndicator(MainActivity.this);
                rowView.addView(holder.indicator,
                    new LinearLayout.LayoutParams(dp(20),dp(20)));
                holder.more=action("⋯",()->{});
                rowView.addView(holder.more,
                    new LinearLayout.LayoutParams(dp(44),dp(54)));
                holder.more.setBackground(null);holder.more.setTextSize(19);holder.more.setTextColor(0xc7ffffff);holder.more.setPadding(0,0,0,0);holder.more.setContentDescription("Действия с треком");
                rowView.setTag(holder);
            }
            JSONObject track=shown.optJSONObject(position);
            if(track==null)return rowView;
            holder.title.setText(catalogDisplayTitle(track, "Без названия"));
            holder.artist.setText(track.optString("artist",""));
            holder.title.setSelected(android.animation.ValueAnimator.areAnimatorsEnabled());holder.artist.setSelected(android.animation.ValueAnimator.areAnimatorsEnabled());
            if(TerminalAppearance.enabled(MainActivity.this))TerminalAppearance.typography(rowView);
            boolean active=currentID.equals(track.optString("id"));
            holder.indicator.setVisibility(View.GONE);
            holder.indicator.playing(lastPlaying);
            // ArtworkCache uses the target ImageView tag to discard stale
            // asynchronous results after a row has been recycled.
            if(artworkCache!=null)
                artworkCache.load(holder.cover,origin,track.optString("cover_url"));
            else holder.cover.setImageDrawable(null);
            holder.cover.setContentDescription("Обложка: "+
                track.optString("title","трек"));
            holder.artist.setOnClickListener(v->{
                if(track.optBoolean("_favoriteMissing")){
                    status.setText("Загружаем сведения о треке");
                    recoverMissingFavoriteTracks();
                }else play(track,shown,false);
            });
            holder.more.setOnClickListener(v->trackMenu(track));
            rowView.setOnClickListener(v->{
                if(track.optBoolean("_favoriteMissing")){
                    status.setText("Загружаем сведения о треке");
                    recoverMissingFavoriteTracks();
                }else play(track,shown,false);
            });
            rowView.setContentDescription("Воспроизвести "+
                track.optString("title"));
            rowView.setBackground(NightwellMaterial.trackRow(MainActivity.this,active));
            return rowView;
        }
    }
    private String favoriteOrder="recent";
    private void favoriteSortMenu(){
        loadPremium(()->{
            if(!premiumAllowed()){premium();return;}
            String[] variants={"Недавние","По названию","По исполнителю"};
            nightwellOptions(premiumFeatureLabel("Сортировка"),variants,index->{favoriteOrder=new String[]{"recent","title","artist"}[index];selectMenu("Избранное");});
        });
    }
    private JSONArray sortedFavorites(JSONArray items){
        if(!premiumAllowed()||favoriteOrder.equals("recent"))return items;
        ArrayList<JSONObject> result=new ArrayList<>();
        for(int i=0;i<items.length();i++){JSONObject item=items.optJSONObject(i);if(item!=null)result.add(item);}
        String column=favoriteOrder.equals("title")?"title":"artist";
        result.sort((a,b)->java.text.Collator.getInstance(new java.util.Locale("ru")).compare(a.optString(column),b.optString(column)));
        JSONArray sorted=new JSONArray();for(JSONObject item:result)sorted.put(item);return sorted;
    }
    void choosePlaylistDocument(){
        Intent choose=new Intent(Intent.ACTION_OPEN_DOCUMENT).setType("*/*").addCategory(Intent.CATEGORY_OPENABLE).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
        try{startActivityForResult(choose,PLAYLIST_DOCUMENT);}catch(ActivityNotFoundException ex){if(transferNote!=null)transferNote.setText("На устройстве недоступен выбор файлов. Можно вставить список треков в поле ниже.");}
    }
    void handlePlaylistDocument(int result,Intent data){
        if(result!=RESULT_OK||data==null||data.getData()==null||transferDialog==null||!transferDialog.isShowing())return;
        final Uri uri=data.getData();final NightwellDialog dialog=transferDialog;final EditText target=transferInput;final TextView note=transferNote;final int ticket=++transferReadGeneration;
        note.setText("Читаем файл…");dialog.getButton(NightwellDialog.BUTTON_NEUTRAL).setEnabled(false);
        io.execute(()->{
            try{
                String name="Список треков";
                try(android.database.Cursor cursor=getContentResolver().query(uri,new String[]{android.provider.OpenableColumns.DISPLAY_NAME},null,null,null)){if(cursor!=null&&cursor.moveToFirst()&&!cursor.isNull(0))name=cursor.getString(0);}
                final String fileName=name;final String text;
                try(java.io.InputStream stream=getContentResolver().openInputStream(uri)){text=PlaylistImportFile.read(stream);}
                ui.post(()->{if(transferDialog!=dialog||!dialog.isShowing()||ticket!=transferReadGeneration)return;target.setText(text);note.setText("Выбран файл: "+fileName);dialog.getButton(NightwellDialog.BUTTON_NEUTRAL).setEnabled(true);});
            }catch(Exception ex){ui.post(()->{if(transferDialog!=dialog||!dialog.isShowing()||ticket!=transferReadGeneration)return;note.setText(ex.getMessage()==null?"Не удалось прочитать файл":ex.getMessage());dialog.getButton(NightwellDialog.BUTTON_NEUTRAL).setEnabled(true);});}
        });
    }
    // Neural transfer is optional and runs locally; the standard path remains the default.
    private String transferMissingReport="";
    private Button transferMissingButton;
    private boolean transferBusy;
    private volatile int transferGeneration;
    private JSONArray transferMatches=new JSONArray();
    private String transferPlaylistID="";
    private String transferRequestID="";
    private JSONObject transferCommitPayload;
    private final java.util.Set<String> transferSavedIDs=new java.util.HashSet<>();

    private String transferDraftKey(){return origin+"|"+user;}
    private void saveTransferDraft(EditText title,EditText input,String key){
        if(title==null||input==null)return;
        String raw=input.getText().toString();
        if(raw.length()>1024*1024)return;
        getSharedPreferences("transfer-draft",MODE_PRIVATE).edit().putString(key+"|text",raw)
            .putString(key+"|title",title.getText().toString()).apply();
    }
    void nativeTransfer(){
        if(transferDialog!=null&&transferDialog.isShowing())transferDialog.dismiss();
        final String draftKey=transferDraftKey();
        transferGeneration++;transferBusy=false;transferMissingReport="";
        transferMatches=new JSONArray();transferSavedIDs.clear();transferPlaylistID="";transferRequestID=java.util.UUID.randomUUID().toString();transferCommitPayload=null;
        LinearLayout panel=column();panel.setPadding(dp(16),dp(10),dp(16),dp(8));
        EditText title=new EditText(this);title.setSingleLine(true);title.setText(getSharedPreferences("transfer-draft",MODE_PRIVATE).getString(draftKey+"|title","Перенос музыки"));title.setHint("Название плейлиста");title.setFilters(new InputFilter[]{new InputFilter.LengthFilter(80)});styleField(title);panel.addView(title);transferTitle=title;
        TextView methodLabel=text("Способ переноса",14);methodLabel.setPadding(0,dp(12),0,dp(4));panel.addView(methodLabel);
        Spinner method=new NightwellPicker(this);
        method.setAdapter(new ArrayAdapter<String>(this,android.R.layout.simple_spinner_dropdown_item,
            new String[]{"Обычный, экономит заряд","С нейросетью на устройстве"}));
        method.setSelection(0);panel.addView(method);transferMethod=method;
        TextView warning=text("⚠ Нейросеть обучается на телефоне. Возможен сильный расход заряда батареи, нагрев и долгий перенос. Рекомендуется на ПК.",12);
        warning.setTextColor(0xffffbd70);
        warning.setPadding(0,dp(7),0,dp(9));warning.setVisibility(View.GONE);panel.addView(warning);
        method.setOnItemSelectedListener(new android.widget.AdapterView.OnItemSelectedListener(){
            @Override public void onItemSelected(android.widget.AdapterView<?> parent,View selected,int position,long id){
                warning.setVisibility(position==1?View.VISIBLE:View.GONE);
            }
            @Override public void onNothingSelected(android.widget.AdapterView<?> parent){}
        });
        TextView searchLabel=text("Точность совпадений",13);searchLabel.setPadding(0,dp(8),0,dp(4));panel.addView(searchLabel);
        Spinner modes=new NightwellPicker(this);String[] modeNames={"Точный","Умный","Максимальный"};modes.setAdapter(new ArrayAdapter<String>(this,android.R.layout.simple_spinner_dropdown_item,modeNames));modes.setSelection(1);panel.addView(modes);transferMode=modes;
        TextView info=text("JSON, CSV или TXT до 1 МБ. Каталог и сопоставление на устройстве. Сервер сохраняет плейлист одним запросом.",12);
        info.setPadding(0,dp(8),0,dp(8));panel.addView(info);panel.addView(sheetAction("Выбрать файл",this::choosePlaylistDocument));
        EditText input=new EditText(this);input.setMinLines(3);input.setMaxLines(5);input.setGravity(Gravity.TOP);input.setHint("Список треков");styleField(input);input.setSaveEnabled(false);input.setText(getSharedPreferences("transfer-draft",MODE_PRIVATE).getString(draftKey+"|text",""));panel.addView(input);transferInput=input;
        android.widget.CheckBox extraSearch=new android.widget.CheckBox(this);extraSearch.setText("Дополнительный поиск в источниках (до 10 треков)");extraSearch.setChecked(false);panel.addView(extraSearch);
        TextView result=text("Разбор и сопоставление выполняются на Android.",13);panel.addView(result);transferNote=result;
        Button missing=new Button(this);missing.setAllCaps(false);missing.setText("Показать ненайденные треки");missing.setVisibility(View.GONE);
        missing.setOnClickListener(v->{
            if(transferMissingReport.isEmpty())return;
            final String report=transferMissingReport;
            String preview=report.length()>14000?report.substring(0,14000)+"\n…":report;
            new NightwellDialog.Builder(this).setTitle("Ненайденные треки").setMessage(preview)
                .setNegativeButton("Закрыть",null)
                .setPositiveButton("Поделиться",(d,which)->{
                    Intent intent=new Intent(Intent.ACTION_SEND);intent.setType("text/plain");
                    intent.putExtra(Intent.EXTRA_TEXT,report);
                    startActivity(Intent.createChooser(intent,"Список ненайденных"));
                }).show();
        });
        transferMissingButton=missing;panel.addView(missing);
        TextView resolveMissing=sheetAction("Исправить ненайденные треки вручную",()->editMissingTransferTrack());
        resolveMissing.setVisibility(View.GONE);panel.addView(resolveMissing);
        ScrollView form=new ScrollView(this);form.addView(panel);
        NightwellDialog dialog=new NightwellDialog.Builder(this).setTitle("Перенести музыку").setView(form)
            .setNegativeButton("Закрыть",null).setNeutralButton("Найти треки",null).setPositiveButton("Добавить",null).create();
        transferDialog=dialog;
        dialog.setOnDismissListener(ignored->{
            if(transferPlaylistID.isEmpty())saveTransferDraft(title,input,draftKey);
            transferGeneration++;
            if(transferDialog==dialog){transferReadGeneration++;transferDialog=null;transferInput=null;transferTitle=null;transferMode=null;transferNote=null;}
        });
        styleSheet(dialog);dialog.show();
        dialog.getButton(NightwellDialog.BUTTON_POSITIVE).setEnabled(false);
        dialog.getButton(NightwellDialog.BUTTON_NEUTRAL).setOnClickListener(v->{
            if(transferBusy)return;
            String raw=input.getText().toString(),titleText=title.getText().toString().trim();
            if(raw.trim().isEmpty()||titleText.isEmpty()){result.setText("Укажи название плейлиста и список треков");return;}
            saveTransferDraft(title,input,draftKey);
            transferBusy=true;final int ticket=++transferGeneration;
            resolveMissing.setVisibility(View.GONE);missing.setVisibility(View.GONE);
            transferRequestID=java.util.UUID.randomUUID().toString();transferCommitPayload=null;
            final boolean remoteEnabled=extraSearch.isChecked();
            final String mode=new String[]{"safe","balanced","wide"}[modes.getSelectedItemPosition()];
            final boolean neural=method.getSelectedItemPosition()==1;
            final NativeAPI client=api;final String owner=user;
            dialog.getButton(NightwellDialog.BUTTON_NEUTRAL).setEnabled(false);
            dialog.getButton(NightwellDialog.BUTTON_POSITIVE).setEnabled(false);
            result.setText(neural?"Обучаем нейросеть и сопоставляем на телефоне…":"Разбираем список и сопоставляем на устройстве…");
            io.execute(()->{
                try{
                    JSONArray prepared=TransferPreparation.parse(raw);
                    JSONArray index=TransferCatalogV2.load(client,owner);
                    if(ticket!=transferGeneration||client!=api||!owner.equals(user))return;
                    JSONArray rows=neural
                        ?DeviceNeuralTransferMatcher.match(prepared,index,mode,
                            ()->ticket!=transferGeneration||Thread.currentThread().isInterrupted())
                        :DeviceTransferMatcher.match(prepared,index,mode);
                    int remoteCount=0;
                    for(int i=0;remoteEnabled&&i<rows.length()&&remoteCount<10;i++){
                        if(ticket!=transferGeneration||Thread.currentThread().isInterrupted()||client!=api||!owner.equals(user))return;
                        JSONObject item=rows.optJSONObject(i);
                        if(item==null||!item.isNull("track_id")||item.optBoolean("match_ambiguous"))continue;
                        remoteCount++;
                        JSONArray candidates=new JSONArray();
                        java.util.HashSet<String> seen=new java.util.HashSet<>();
                        int requests=0;
                        boolean incomplete=false;
                        for(String query:TransferPreparation.searchQueries(item.optString("title"),item.optString("artist"))){
                            if(++requests>2)break;
                            if(ticket!=transferGeneration||Thread.currentThread().isInterrupted())return;
                            try{
                                JSONObject search=client.request("api/tracks?q="+java.net.URLEncoder.encode(query,"UTF-8"));
                                if(search.optBoolean("search_pending",false)){incomplete=true;continue;}
                                JSONArray list=search.optJSONArray("tracks");
                                if(list!=null)for(int k=0;k<Math.min(500,list.length());k++){
                                    JSONObject row=list.optJSONObject(k);
                                    if(row!=null&&seen.add(row.optString("id")))candidates.put(row);
                                }
                            }catch(Exception ignored){incomplete=true;}
                        }
                        if(!incomplete&&candidates.length()>0){
                            JSONObject match=DeviceTransferMatcher.match(new JSONArray().put(item),candidates,mode).optJSONObject(0);
                            if(match!=null&&!match.isNull("track_id"))rows.put(i,match);
                        }
                        final int checked=remoteCount;
                        ui.post(()->{if(ticket==transferGeneration&&transferDialog==dialog&&dialog.isShowing())result.setText("Дополнительный поиск: "+checked+"/10");});
                    }
                    if(ticket!=transferGeneration)return;
                    int matched=0;StringBuilder unfound=new StringBuilder();int missingCount=0;
                    for(int i=0;i<rows.length();i++){
                        JSONObject item=rows.optJSONObject(i);if(item==null)continue;
                        if(!item.isNull("track_id"))matched++;
                        else{
                            missingCount++;
                            unfound.append(missingCount).append(". ").append(item.optString("artist"))
                                .append(" — ").append(item.optString("title")).append(" (").append(item.optString("reason","Не найден")).append(")\n");
                        }
                    }
                    final int ready=matched,missingTotal=missingCount;final String report=unfound.toString();
                    ui.post(()->{
                        if(ticket!=transferGeneration||transferDialog!=dialog||!dialog.isShowing()||client!=api||!owner.equals(user))return;
                        transferBusy=false;transferMatches=rows;transferMissingReport=report;
                        missing.setText("Не найдено: "+missingTotal+" · Показать список");
                        missing.setVisibility(missingTotal>0?View.VISIBLE:View.GONE);
                        resolveMissing.setVisibility(missingTotal>0?View.VISIBLE:View.GONE);
                        result.setText("Найдено "+ready+" из "+rows.length()+" · "+(neural?"нейросеть":"обычный поиск")+" на телефоне");
                        dialog.getButton(NightwellDialog.BUTTON_NEUTRAL).setEnabled(true);
                        dialog.getButton(NightwellDialog.BUTTON_POSITIVE).setEnabled(ready>0);
                    });
                }catch(Exception ex){
                    ui.post(()->{
                        if(ticket!=transferGeneration||transferDialog!=dialog||!dialog.isShowing())return;
                        transferBusy=false;result.setText(friendly(ex));
                        dialog.getButton(NightwellDialog.BUTTON_NEUTRAL).setEnabled(true);
                    });
                }
            });
        });
        dialog.getButton(NightwellDialog.BUTTON_POSITIVE).setOnClickListener(v->{
            if(transferBusy||transferMatches.length()==0)return;
            transferBusy=true;final int ticket=++transferGeneration;final NativeAPI client=api;final String owner=user;
            final String titleText=title.getText().toString().trim();final JSONArray rows=transferMatches;
            dialog.getButton(NightwellDialog.BUTTON_POSITIVE).setEnabled(false);
            dialog.getButton(NightwellDialog.BUTTON_NEUTRAL).setEnabled(false);
            result.setText("Сохраняем плейлист с телефона…");
            io.execute(()->{
                try{
                    if(ticket!=transferGeneration||client!=api||!owner.equals(user))return;
                    JSONObject payload=transferCommitPayload;
                    if(payload==null){
                        java.util.LinkedHashSet<String> ids=new java.util.LinkedHashSet<>();
                        for(int i=0;i<rows.length();i++){
                            JSONObject row=rows.optJSONObject(i);
                            if(row!=null&&!row.isNull("track_id"))ids.add(row.optString("track_id"));
                        }
                        if(ids.isEmpty())throw new java.io.IOException("Нет найденных треков");
                        payload=new JSONObject().put("name",titleText).put("request_id",transferRequestID).put("track_ids",new JSONArray(ids));
                        transferCommitPayload=payload;
                    }
                    JSONObject committed=client.request("api/v2/transfer/commit","POST",payload);
                    final int count=committed.getInt("saved");
                    final JSONArray rejected=committed.getJSONArray("rejected");
                    transferPlaylistID=committed.getString("id");
                    ui.post(()->{
                        if(ticket!=transferGeneration||transferDialog!=dialog||!dialog.isShowing()||client!=api||!owner.equals(user))return;
                        transferBusy=false;
                        getSharedPreferences("transfer-draft",MODE_PRIVATE).edit().remove(draftKey+"|text").remove(draftKey+"|title").apply();
                        resolveMissing.setVisibility(View.GONE);missing.setVisibility(View.GONE);
                        result.setText("Плейлист готов: "+count+" треков. Недоступно: "+rejected.length());
                        dialog.getButton(NightwellDialog.BUTTON_POSITIVE).setEnabled(false);
                        dialog.getButton(NightwellDialog.BUTTON_NEUTRAL).setEnabled(false);
                        load();
                    });
                }catch(Exception e){
                    ui.post(()->{
                        if(ticket!=transferGeneration||transferDialog!=dialog||!dialog.isShowing())return;
                        transferBusy=false;result.setText(friendly(e)+"\nМожно повторить сохранение.");
                        dialog.getButton(NightwellDialog.BUTTON_POSITIVE).setEnabled(true);
                    });
                }
            });
        });
    }


    private void editMissingTransferTrack(){
        if(transferBusy||transferDialog==null||!transferDialog.isShowing()||!transferPlaylistID.isEmpty()||transferCommitPayload!=null)return;
        final NightwellDialog parent=transferDialog;
        final int generation=transferGeneration;
        final NativeAPI client=api;final String owner=user;
        java.util.ArrayList<Integer> positions=new java.util.ArrayList<>();
        java.util.ArrayList<String> labels=new java.util.ArrayList<>();
        for(int i=0;i<transferMatches.length()&&positions.size()<40;i++){
            JSONObject row=transferMatches.optJSONObject(i);
            if(row!=null&&row.isNull("track_id")){
                positions.add(i);labels.add(row.optString("artist")+" — "+row.optString("title"));
            }
        }
        if(positions.isEmpty()){if(transferNote!=null)transferNote.setText("Все треки найдены");return;}
        nightwellOptions("Выбрать ненайденный трек",labels.toArray(new String[0]),choice->{
            if(transferDialog!=parent||generation!=transferGeneration||client!=api||!owner.equals(user)||transferBusy)return;
            final int index=positions.get(choice);
            final EditText query=new EditText(this);
            styleField(query);query.setSingleLine(true);query.setText(labels.get(choice));
            new NightwellDialog.Builder(this).setTitle("Изменить поисковый запрос").setView(query)
                .setNegativeButton("Отмена",null).setPositiveButton("Найти",(d,w)->{
                    String term=query.getText().toString().trim();
                    if(term.isEmpty()||transferDialog!=parent||generation!=transferGeneration||client!=api||!owner.equals(user)||transferBusy)return;
                    transferBusy=true;parent.getButton(NightwellDialog.BUTTON_POSITIVE).setEnabled(false);
                    parent.getButton(NightwellDialog.BUTTON_NEUTRAL).setEnabled(false);
                    if(transferNote!=null)transferNote.setText("Ищем варианты…");
                    io.execute(()->{
                        JSONArray found=new JSONArray();String error="";
                        try{
                            JSONObject response=client.request("api/tracks?q="+java.net.URLEncoder.encode(term,"UTF-8"));
                            JSONArray tracks=response.optJSONArray("tracks");
                            if(tracks!=null)for(int j=0;j<tracks.length()&&found.length()<30;j++){
                                JSONObject item=tracks.optJSONObject(j);
                                if(item!=null&&!item.optString("id").isEmpty())found.put(item);
                            }
                        }catch(Exception e){error=friendly(e);}
                        final JSONArray candidates=found;final String failure=error;
                        ui.post(()->{
                            if(isDestroyed()||transferDialog!=parent||!parent.isShowing()||generation!=transferGeneration||client!=api||!owner.equals(user))return;
                            transferBusy=false;refreshTransferResolution();
                            if(!failure.isEmpty()||candidates.length()==0){
                                if(transferNote!=null)transferNote.setText(failure.isEmpty()?"Ничего не найдено. Измени запрос.":failure);
                                return;
                            }
                            String[] options=new String[candidates.length()];
                            for(int j=0;j<options.length;j++){JSONObject item=candidates.optJSONObject(j);options[j]=item.optString("artist")+" — "+item.optString("title");}
                            nightwellOptions("Выбрать нужную запись",options,selected->{
                                if(transferBusy||transferDialog!=parent||generation!=transferGeneration||client!=api||!owner.equals(user)||transferCommitPayload!=null)return;
                                JSONObject row=transferMatches.optJSONObject(index),item=candidates.optJSONObject(selected);
                                if(row==null||item==null||!row.isNull("track_id"))return;
                                try{row.put("track_id",item.optString("id"));row.put("found_title",item.optString("title"));
                                    row.put("found_artist",item.optString("artist"));row.put("match_ambiguous",false);row.put("reason","");
                                }catch(Exception ignored){}
                                refreshTransferResolution();
                            });
                        });
                    });
                }).show();
        });
    }
    private void refreshTransferResolution(){
        if(transferDialog==null||!transferDialog.isShowing())return;
        int ready=0,missing=0;
        StringBuilder report=new StringBuilder();
        for(int i=0;i<transferMatches.length();i++){
            JSONObject row=transferMatches.optJSONObject(i);
            if(row==null)continue;
            if(row.isNull("track_id"))report.append(++missing).append(". ").append(row.optString("artist")).append(" — ").append(row.optString("title")).append(" (").append(row.optString("reason","Не найден")).append(")\n");
            else if(!row.optString("track_id").isEmpty())ready++;
        }
        transferMissingReport=report.toString();
        if(transferMissingButton!=null){transferMissingButton.setText("Не найдено: "+missing+" · Показать список");transferMissingButton.setVisibility(missing>0?View.VISIBLE:View.GONE);}
        if(transferNote!=null)transferNote.setText("Найдено "+ready+" из "+transferMatches.length());
        transferDialog.getButton(NightwellDialog.BUTTON_NEUTRAL).setEnabled(!transferBusy);
        transferDialog.getButton(NightwellDialog.BUTTON_POSITIVE).setEnabled(!transferBusy&&ready>0);
    }

    private static String catalogDisplayTitle(JSONObject track, String fallback) {
        String title = track.optString("title", fallback);
        return track.optBoolean("explicit", false) ? title + " \uD83C\uDD74" : title;
    }

    private void addCatalogExplicitPreference(LinearLayout panel) {
        android.widget.Switch choice = new android.widget.Switch(this);
        choice.setText("Исключать Explicit из рекомендаций");
        styleSwitch(choice); choice.setEnabled(false); panel.addView(choice);
        TextView hint = text("Не влияет на избранное, плейлисты и ручной поиск.", 12); panel.addView(hint);
        final NativeAPI client = api; final String owner = user, server = origin;
        if(client == null || owner == null || owner.isEmpty()){hint.setText("Войди в аккаунт");return;}
        new Thread(()->{
            try {
                boolean saved = client.request("api/catalog-cms/preferences").optBoolean("exclude_explicit",false);
                ui.post(()->{
                    if(!java.util.Objects.equals(owner,user)||!java.util.Objects.equals(server,origin))return;
                    choice.setChecked(saved); choice.setEnabled(true);
                    choice.setOnCheckedChangeListener((button,enabled)->{
                        choice.setEnabled(false);
                        new Thread(()->{
                            try {
                                boolean actual = client.request("api/catalog-cms/preferences","PUT",new JSONObject().put("exclude_explicit",enabled)).optBoolean("exclude_explicit",enabled);
                                ui.post(()->{if(!java.util.Objects.equals(owner,user)||!java.util.Objects.equals(server,origin))return; if(actual!=choice.isChecked()){choice.setOnCheckedChangeListener(null);choice.setChecked(actual);hint.setText("Обнови настройки для изменения");}else choice.setEnabled(true);});
                            } catch(Exception error){ui.post(()->{choice.setOnCheckedChangeListener(null);choice.setChecked(!enabled);hint.setText("Не удалось сохранить. Открой настройки снова.");});}
                        }).start();
                    });
                });
            }catch(Exception error){ui.post(()->hint.setText("Настройка недоступна на сервере"));}
        }).start();
    }

    private TextView playerExplicitBadge(){
        TextView badge=text("E",9);badge.setTextColor(Color.WHITE);
        badge.setTypeface(android.graphics.Typeface.DEFAULT,android.graphics.Typeface.BOLD);
        badge.setPadding(dp(4),dp(2),dp(4),dp(2));badge.setGravity(Gravity.CENTER);
        GradientDrawable bg=new GradientDrawable();bg.setColor(0x33ffffff);bg.setCornerRadius(dp(3));badge.setBackground(bg);
        LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(-2,-2);lp.leftMargin=dp(5);badge.setLayoutParams(lp);
        badge.setContentDescription("Explicit");return badge;
    }
}
