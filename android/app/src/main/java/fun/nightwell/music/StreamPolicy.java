package fun.nightwell.music;

import java.net.URI;
import java.util.Locale;

final class StreamPolicy {
    // Native Media3 FILE playback issues HTTP Range requests as needed.
    // Always prefer the NAS FILE route, even for remote catalogue tracks.
    static String primary(String base, String id) {
        return base + "api/stream/" + id + "?cache=1&nas=2&format=file";
    }
    static String next(String base, String id, String current, String quality) {
        String primary = primary(base, id);
        String file = base + "api/stream/" + id + "?cache=1&format=file";
        String hls = base + "api/stream/" + id + "?cache=1&format=hls";
        String qualityHls = ("economy".equals(quality) || "high".equals(quality))
            ? base + "api/audio-quality/stream/" + id + "?quality=" + quality + "&format=hls" : hls;
        if (primary.equals(current)) return file;
        if (file.equals(current)) return qualityHls;
        if (!qualityHls.equals(hls) && qualityHls.equals(current)) return hls;
        return null;
    }
    // Restored/catalogue tracks may explicitly contain is_remote=false even
    // though their source is remote. That default must not force a full file.
    static boolean usesHls(boolean remote, String source, String sourceURL) {
        if (remote || "soundcloud".equalsIgnoreCase(source)) return true;
        try {
            String host = new URI(sourceURL).getHost();
            if (host == null) return false;
            host = host.toLowerCase(Locale.ROOT);
            return host.equals("soundcloud.com") || host.endsWith(".soundcloud.com");
        } catch (Exception ignored) { return false; }
    }
}
