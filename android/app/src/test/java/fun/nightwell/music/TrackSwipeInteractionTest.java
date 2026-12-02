package fun.nightwell.music;
import org.junit.Test;
import static org.junit.Assert.*;
public class TrackSwipeInteractionTest{
 @Test public void reversalReturnsToZeroAndChangesDirection(){TrackSwipeInteraction p=new TrackSwipeInteraction();assertEquals(-100,p.update(-100,0,320,12,true,true),.001);assertEquals(0,p.update(0,90,320,12,true,true),.001);assertEquals(100,p.update(100,90,320,12,true,true),.001);assertEquals(-1,p.finish(100,100,320,true,true));}
 @Test public void shortSwipeCancels(){TrackSwipeInteraction p=new TrackSwipeInteraction();p.update(-30,0,320,12,true,true);assertEquals(0,p.finish(-30,-45,320,true,true));}
 @Test public void unavailableNeighborResistsAndNeverCommits(){TrackSwipeInteraction p=new TrackSwipeInteraction();assertEquals(-16,p.update(-100,0,320,12,true,false),.001);assertEquals(0,p.finish(-100,-300,320,true,false));}
 @Test public void oppositeVelocityDoesNotCommitShortReversal(){TrackSwipeInteraction p=new TrackSwipeInteraction();p.update(-90,0,320,12,true,true);p.update(35,0,320,12,true,true);assertEquals(0,p.finish(35,-200,320,true,true));}
}
