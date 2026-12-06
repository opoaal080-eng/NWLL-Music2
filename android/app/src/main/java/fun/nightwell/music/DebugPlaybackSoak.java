package fun.nightwell.music;

import android.os.Handler;
import android.os.Looper;
import android.util.Log;
import android.net.Uri;
import androidx.media3.common.MediaItem;
import androidx.media3.common.MediaMetadata;
import androidx.media3.common.Player;
import androidx.media3.datasource.DefaultDataSource;
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory;
import androidx.media3.exoplayer.source.MediaSource;
import java.io.File;
import java.io.FileOutputStream;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.ArrayList;

/** Debug-only synthetic local audio. No login, network requests or real music. */
final class DebugPlaybackSoak {
    private static final String TAG="NightwellSoak";
    static void start(PlaybackService service){
        if(!BuildConfig.DEBUG)return;
        try{
            File audio=new File(service.getCacheDir(),"soak-tone.wav");
            int rate=16000,samples=rate*6,bytes=samples*2;
            ByteBuffer wav=ByteBuffer.allocate(44+bytes).order(ByteOrder.LITTLE_ENDIAN);
            wav.put(new byte[]{'R','I','F','F'}).putInt(36+bytes).put(new byte[]{'W','A','V','E','f','m','t',' '});
            wav.putInt(16).putShort((short)1).putShort((short)1).putInt(rate).putInt(rate*2).putShort((short)2).putShort((short)16);
            wav.put(new byte[]{'d','a','t','a'}).putInt(bytes);
            // Quiet test tone, using valid PCM rather than a synthetic player state.
            for(int i=0;i<samples;i++)wav.putShort((short)(Math.sin(i*2*Math.PI*440/rate)*64));
            try(FileOutputStream out=new FileOutputStream(audio)){out.write(wav.array());}
            DefaultMediaSourceFactory sources=new DefaultMediaSourceFactory(new DefaultDataSource.Factory(service));
            ArrayList<MediaSource> queue=new ArrayList<>();
            for(int i=0;i<8;i++){
                MediaItem item=new MediaItem.Builder().setMediaId("soak_"+i).setUri(Uri.fromFile(audio)).setMimeType("audio/wav")
                    .setMediaMetadata(new MediaMetadata.Builder().setTitle("Soak "+i).setArtist("Local test").build()).build();
                queue.add(sources.createMediaSource(item));
            }
            Handler handler=new Handler(Looper.getMainLooper());
            service.player.addListener(new Player.Listener(){
                @Override public void onMediaItemTransition(MediaItem item,int reason){if(item!=null&&item.mediaId.startsWith("soak_"))Log.i(TAG,"TRANSITION "+item.mediaId);}
                @Override public void onIsPlayingChanged(boolean playing){if(playing)Log.i(TAG,"AUDIBLE");}
                @Override public void onPlayerError(androidx.media3.common.PlaybackException error){Log.e(TAG,"PLAYBACK_ERROR",error);}
            });
            service.player.setMediaSources(queue,0,0);
            service.player.setRepeatMode(Player.REPEAT_MODE_ALL);
            service.player.prepare();service.player.play();
            Runnable exercise=new Runnable(){int attempts;
                public void run(){
                    if(service.player==null||attempts++>=24)return;
                    MediaItem current=service.player.getCurrentMediaItem();
                    if(current==null||!current.mediaId.startsWith("soak_"))return;
                    if(service.player.isPlaying()){
                        int target=(service.player.getCurrentMediaItemIndex()+3)%service.player.getMediaItemCount();
                        service.debugPreloadLocal(target);
                    }
                    handler.postDelayed(this,8000);
                }
            };
            handler.postDelayed(exercise,8000);
            Log.i(TAG,"START");
        }catch(Exception error){Log.e(TAG,"FIXTURE_ERROR",error);}
    }
}
