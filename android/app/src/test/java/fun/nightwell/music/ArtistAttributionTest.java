package fun.nightwell.music;
import org.junit.Test;
import static org.junit.Assert.*;
public class ArtistAttributionTest {
    @Test public void metadataOverridesInvertedFields(){
        ArtistAttribution.Result r=ArtistAttribution.resolve("Artist","Song","cloud","",true,"","","Artist","Song","");
        assertEquals("Artist",r.artist);assertEquals("Song",r.title);
    }
    @Test public void featureCreditsAndRecordingVariantPreserved(){
        ArtistAttribution.Result r=ArtistAttribution.resolve("Song (feat. Guest) (8D Audio).mp3","Artist","local","",false,"","");
        assertEquals("Artist, Guest",r.artist);assertEquals("Song (8D Audio)",r.title);
    }
    @Test public void uploaderNotInventedFromActualArtist(){
        ArtistAttribution.Result r=ArtistAttribution.resolve("Song","Real artist","cloud","",true,"","");
        assertEquals("Real artist",r.artist);assertNull(r.uploader);
    }
    @Test public void tightHyphenAndMixNotArtist(){
        assertNull(ArtistAttribution.titleCredit("Spider-Man"));
        assertNull(ArtistAttribution.titleCredit("Song - Remix"));
        assertArrayEquals(new String[]{"Artist","Song"},ArtistAttribution.titleCredit("Artist — Song"));
    }
    @Test public void explicitlyLabelledBracket(){
        ArtistAttribution.Result r=ArtistAttribution.resolve("Song (artist: Real artist)","Uploader","cloud","",true,"","");
        assertEquals("Song",r.title);assertEquals("Real artist",r.artist);assertEquals("Uploader",r.uploader);
    }
}
