package fun.nightwell.music;

import android.app.*;
import android.appwidget.*;
import android.content.*;
import android.media.session.MediaSession;
import android.os.IBinder;

// Android instantiates components by class name. Forward callbacks to Rust;
// no playback, account, network or presentation state lives in these classes.
public final class Host extends NativeActivity {
    static { System.loadLibrary("nightwell_android"); }
    private static native void result(int request, int status, Intent data);
    private static native void navigate(Intent data);
    private static native void command(String action, long value);
    private static native void promote(Service host, Intent data);
    private static native void update(Context context);
    @Override protected void onActivityResult(int request, int status, Intent data) {
        super.onActivityResult(request, status, data);
        result(request, status, data);
    }
    @Override protected void onNewIntent(Intent data) {
        super.onNewIntent(data);
        navigate(data);
    }
    public static final class Controls extends MediaSession.Callback {
        @Override public void onPlay() { command("play", 0); }
        @Override public void onPause() { command("pause", 0); }
        @Override public void onSkipToNext() { command("next", 0); }
        @Override public void onSkipToPrevious() { command("prev", 0); }
        @Override public void onSeekTo(long ms) { command("seek", ms); }
        @Override public void onStop() { command("stop", 0); }
    }
    public static final class Playback extends Service {
        @Override public IBinder onBind(Intent intent) { return null; }
        @Override public int onStartCommand(Intent intent, int flags, int id) {
            promote(this, intent);
            return START_NOT_STICKY;
        }
    }
    public static class Now extends AppWidgetProvider {
        @Override public void onUpdate(Context ctx, AppWidgetManager manager, int[] ids) { update(ctx); }
    }
    public static final class Quick extends Now {}
}
