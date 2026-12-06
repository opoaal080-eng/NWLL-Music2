package fun.nightwell.music;

import org.junit.Test;
import static org.junit.Assert.*;

public class HttpsStreamRouteTest {
    private static final String BASE="https://music.nightwell.fun/";
    private static final String ID="track_123";

    @Test public void directFileBeforeHls() {
        String primary=StreamPolicy.primary(BASE,ID);
        assertEquals(BASE+"api/stream/"+ID+"?cache=1&nas=2&format=file",primary);
        String file=StreamPolicy.next(BASE,ID,primary,"auto");
        assertEquals(BASE+"api/stream/"+ID+"?cache=1&format=file",file);
        String hls=StreamPolicy.next(BASE,ID,file,"auto");
        assertEquals(BASE+"api/stream/"+ID+"?cache=1&format=hls",hls);
        assertNull(StreamPolicy.next(BASE,ID,hls,"auto"));
    }

    @Test public void explicitQualityIsReservedForFallback() {
        String primary=StreamPolicy.primary(BASE,ID);
        String file=StreamPolicy.next(BASE,ID,primary,"high");
        String quality=StreamPolicy.next(BASE,ID,file,"high");
        assertEquals(BASE+"api/audio-quality/stream/"+ID+"?quality=high&format=hls",quality);
        String hls=StreamPolicy.next(BASE,ID,quality,"high");
        assertEquals(BASE+"api/stream/"+ID+"?cache=1&format=hls",hls);
        assertNull(StreamPolicy.next(BASE,ID,hls,"high"));
    }

    @Test public void foreignAndLocalFilesAreNotRerouted() {
        assertNull(StreamPolicy.next(BASE,ID,"file:///tmp/song.m4a","auto"));
        assertNull(StreamPolicy.next(BASE,ID,"https://other.invalid/song","auto"));
    }
}
