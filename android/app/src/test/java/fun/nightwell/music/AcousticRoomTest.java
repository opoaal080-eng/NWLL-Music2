package fun.nightwell.music;
import org.junit.Test;
import static org.junit.Assert.*;
public class AcousticRoomTest {
    @Test public void zeroMixIsDry(){
        AcousticRoom room=new AcousticRoom(48000,2);
        for(int i=0;i<1000;i++){
            double x=Math.sin(i*.1)*.8;
            assertEquals(x,room.sample(x,i%2,0),0);
        }
    }
    @Test public void impulseHasLongTailAndResetClearsIt(){
        AcousticRoom room=new AcousticRoom(48000,2);
        double tail=0,late=0,stereo=0;
        for(int i=0;i<96000;i++){
            double left=room.sample(i==0?.8:0,0,.45);
            double right=room.sample(i==0?.8:0,1,.45);
            assertTrue(Double.isFinite(left)&&Math.abs(left)<=1);
            if(i>4800)tail+=left*left;
            if(i>24000)late+=left*left;
            stereo+=Math.abs(left-right);
        }
        assertTrue(tail>0);assertTrue(late>0);assertTrue(stereo>0);
        room.reset();
        for(int i=0;i<4000;i++)assertEquals(0,room.sample(0,i%2,.45),0);
    }
    @Test public void acousticDoesNotChangeOtherTrackSettings(){
        TrackSoundProfile profile=new TrackSoundProfile();
        profile.speed=.8;profile.pitch=-2;profile.volume=.7;profile.bands[0]=2;
        profile.applyAcoustic();
        assertTrue(profile.enabled);assertTrue(profile.acousticSelected());
        assertEquals(45,profile.acousticAmount(),0);
        assertEquals(.8,profile.speed,0);assertEquals(-2,profile.pitch,0);
        assertEquals(.7,profile.volume,0);assertEquals(2,profile.bands[0],0);
        profile.acousticMix=100;assertEquals(70,profile.acousticAmount(),0);
        profile.acousticMix=Double.NaN;assertFalse(profile.acousticSelected());
    }
}
