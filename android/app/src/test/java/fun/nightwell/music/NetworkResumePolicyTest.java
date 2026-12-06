package fun.nightwell.music;
import org.junit.Test;
import static org.junit.Assert.*;
public class NetworkResumePolicyTest{
 @Test public void resumeOnlyOnce(){NetworkResumePolicy p=new NetworkResumePolicy();p.waitFor("a",12000);assertEquals(12000,p.take("a",true));assertEquals(-1,p.take("a",true));}
 @Test public void pauseAndTrackChangeCancel(){NetworkResumePolicy p=new NetworkResumePolicy();p.waitFor("a",12);assertEquals(-1,p.take("a",false));p.waitFor("a",20);assertEquals(-1,p.take("b",true));p.waitFor("a",40);p.cancel();assertEquals(-1,p.take("a",true));}
}
