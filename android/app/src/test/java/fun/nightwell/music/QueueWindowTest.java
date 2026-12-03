package fun.nightwell.music;
import org.junit.Test;
import static org.junit.Assert.*;
public class QueueWindowTest {
 @Test public void keepsNormalCollectionsUnchanged(){assertEquals(0,QueueWindow.start(983,982,1000));}
 @Test public void containsEverySelectedTrackInLargeCollection(){for(int i=0;i<5000;i++){int start=QueueWindow.start(5000,i,1000);assertTrue(start<=i&&i<start+1000);assertTrue(start>=0&&start+1000<=5000);}}
 @Test public void includesLastTrack(){assertEquals(4000,QueueWindow.start(5000,4999,1000));}
 @Test public void handlesAbsentTrack(){assertEquals(0,QueueWindow.start(5000,-1,1000));}
}
