package fun.nightwell.music;
import org.junit.Test;
import static org.junit.Assert.*;
public class SmartRepeatPolicyTest {
    @Test public void countsCurrentPlayAndStopsRepetitionAfterLast(){SmartRepeatPolicy policy=new SmartRepeatPolicy();policy.start("a",3);assertEquals(3,policy.count("a"));policy.replayed("a");assertEquals(2,policy.count("a"));policy.replayed("a");assertEquals(1,policy.count("a"));policy.replayed("a");assertEquals(1,policy.count("a"));assertEquals(0,policy.count("b"));policy.clear();assertFalse(policy.active());}
    @Test public void clampsCountAndIgnoresOtherTracks(){SmartRepeatPolicy policy=new SmartRepeatPolicy();policy.start("a",9999);assertEquals(999,policy.count("a"));policy.replayed("b");assertEquals(999,policy.count("a"));policy.start("a",0);assertEquals(1,policy.count("a"));}
}
