package fun.nightwell.music;
import java.util.*;
import org.junit.Test;
import static org.junit.Assert.*;
public class QueueShufflePlannerTest {
 @Test public void keepsAllItemsAndCurrent(){ArrayList<String> names=new ArrayList<>();for(int i=0;i<3500;i++)names.add("artist"+i%17);int[] order=QueueShufflePlanner.plan(names,names.size(),2500,new Random(42));assertEquals(3500,order.length);assertEquals(2500,order[0]);Set<Integer> set=new HashSet<>();for(int i:order){assertTrue(i>=0&&i<3500);assertTrue(set.add(i));}assertEquals(3500,set.size());}
 @Test public void avoidsConsecutiveArtistsWhenPossible(){List<String> names=Arrays.asList("a","a","b","b","c","c");int[] order=QueueShufflePlanner.plan(names,6,0,new Random(5));for(int i=1;i<order.length;i++)assertNotEquals(names.get(order[i-1]),names.get(order[i]));}
 @Test public void handlesEmptyAndSingleton(){assertEquals(0,QueueShufflePlanner.plan(Collections.emptyList(),0,0,new Random()).length);assertArrayEquals(new int[]{0},QueueShufflePlanner.plan(Collections.emptyList(),1,0,new Random()));}
}
