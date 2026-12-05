package fun.nightwell.music;
import org.junit.Test;
import static org.junit.Assert.*;
import java.util.Collections;
public class ChildPlaybackPolicyTest{
 @Test public void restrictsUnapprovedAndOtherAccounts(){ChildPlaybackPolicy p=new ChildPlaybackPolicy(true,"https://a/","owner",Collections.singleton("song"));assertTrue(p.allows("https://a/","owner","song"));assertFalse(p.allows("https://a/","owner","other"));assertFalse(p.allows("https://a/","other","song"));assertFalse(p.allows("https://b/","owner","song"));}
 @Test public void disabledAllowsPlayback(){assertTrue(new ChildPlaybackPolicy().allows("","", "song"));}
}
