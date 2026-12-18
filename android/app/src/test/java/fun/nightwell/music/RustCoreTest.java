package fun.nightwell.music;

import java.util.*;
import org.junit.Test;
import static org.junit.Assert.*;

public class RustCoreTest {
    @Test public void searchMatchesStableJavaOrder() {
        Random random = new Random(11);
        int[] scores = new int[10000];
        boolean[] owned = new boolean[scores.length];
        int[] keys = new int[scores.length];
        List<Integer> expected = new ArrayList<>();
        for (int i = 0; i < keys.length; i++) {
            scores[i] = random.nextInt(14) - 2;
            owned[i] = random.nextBoolean();
            keys[i] = RustCore.searchKey(scores[i], owned[i]);
            if (scores[i] > 0) expected.add(i);
        }
        expected.sort((a,b) -> scores[b] != scores[a]
                ? Integer.compare(scores[b], scores[a]) : Boolean.compare(owned[b], owned[a]));
        assertArrayEquals(expected.stream().limit(200).mapToInt(i -> i).toArray(), RustCore.rank(keys, 200));
        assertEquals(0, RustCore.rank(keys, 0).length);
        assertEquals(0, RustCore.rank(new int[0], 200).length);
    }

    @Test public void shuffleHandlesMissingArtistsAndOutOfBoundsSelection() {
        List<String> artists = Arrays.asList(null, "", "one", "one");
        int[] a = QueueShufflePlanner.plan(artists, 10, 12, new Random(7));
        assertEquals(9, a[0]);
        assertArrayEquals(a, QueueShufflePlanner.plan(artists, 10, 12, new Random(7)));
        Arrays.sort(a);
        assertArrayEquals(new int[]{0,1,2,3,4,5,6,7,8,9}, a);
    }
}
