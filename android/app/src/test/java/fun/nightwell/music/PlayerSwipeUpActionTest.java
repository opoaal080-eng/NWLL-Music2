package fun.nightwell.music;
import org.junit.Test;
import static org.junit.Assert.*;
public class PlayerSwipeUpActionTest {
    @Test public void defaultsAndPersistence(){
        assertEquals(PlayerSwipeUpAction.SHARE,PlayerSwipeUpAction.resolve(null));
        assertEquals(PlayerSwipeUpAction.SHARE,PlayerSwipeUpAction.resolve("invalid"));
        for(PlayerSwipeUpAction a:PlayerSwipeUpAction.values())assertEquals(a,PlayerSwipeUpAction.resolve(a.code));
    }
    @Test public void verticalDoesNotStealHorizontalOrBlocked(){
        assertEquals(-1,PlayerSwipeUpAction.vertical(12,-110,false));
        assertEquals(1,PlayerSwipeUpAction.vertical(12,110,false));
        assertEquals(0,PlayerSwipeUpAction.vertical(180,-110,false));
        assertEquals(0,PlayerSwipeUpAction.vertical(0,-90,false));
        assertEquals(0,PlayerSwipeUpAction.vertical(0,-150,true));
        assertEquals(0,PlayerSwipeUpAction.vertical(Double.NaN,-150,false));
    }
}
