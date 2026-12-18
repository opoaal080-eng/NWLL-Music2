package fun.nightwell.music;

final class RustCore {
    static { System.loadLibrary("nightwell_android"); }

    private RustCore() {}

    // Positive search relevance, with the low bit reserved for library ownership.
    static int searchKey(int score, boolean owned) {
        return score <= 0 ? 0 : (score << 1) | (owned ? 1 : 0);
    }

    static native int[] rank(int[] keys, int limit);
    static native int[] shuffle(int[] artists, int current, long seed);
}
