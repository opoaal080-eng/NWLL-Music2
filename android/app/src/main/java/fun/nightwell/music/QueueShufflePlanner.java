package fun.nightwell.music;

import java.util.HashMap;
import java.util.List;
import java.util.Random;

final class QueueShufflePlanner {
    static int[] plan(List<String> artists, int count, int current, Random random) {
        if (count <= 0) return new int[0];
        // Zero represents unknown artists, which carry no repeat penalty.
        HashMap<String, Integer> ids = new HashMap<>();
        int[] keys = new int[count];
        int i = 0;
        for (String name : artists) {
            if (i == count) break;
            if (name != null && !name.isEmpty()) {
                keys[i] = ids.computeIfAbsent(name, unused -> ids.size() + 1);
            }
            i++;
        }
        return RustCore.shuffle(keys, current, random.nextLong());
    }
}
