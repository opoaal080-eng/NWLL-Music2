package fun.nightwell.music;
import org.junit.Test;
import org.json.*;
import static org.junit.Assert.*;
public class ArtistReferenceIndexTest {
    @Test public void exactConfirmedReversalPreservesRecordingVariant() throws Exception {
        JSONObject row=new JSONObject().put("id","a").put("title","Asteria (8D Audio)").put("artist","FBM, 6arelyhuman, kets4eki");
        assertTrue(ArtistReferenceIndex.correctConfirmed(row));
        assertEquals("FBM (8D Audio)",row.getString("title"));
        assertEquals("Asteria, 6arelyhuman, kets4eki",row.getString("artist"));
    }
    @Test public void explicitTitleAndArtistAreNeverReversed() throws Exception {
        JSONObject row=new JSONObject().put("id","a").put("title","Asteria (8D Audio)").put("artist","FBM, 6arelyhuman, kets4eki").put("metadata_artist","FBM");
        assertFalse(ArtistReferenceIndex.correctConfirmed(row));
    }
}
