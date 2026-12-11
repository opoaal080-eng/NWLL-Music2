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

    @Test public void unicodeKeyKeepsLettersAndNumbersAndNormalizesYo() {
        assertEquals("елка12",ArtistAttribution.key("Ёлка １２!"));
        assertEquals("ai",ArtistAttribution.key("AⅠ"));
        assertEquals("artist2",ArtistAttribution.key("Artist / 2"));
    }
    @Test public void backgroundReconciliationDoesNotMutateSource() throws Exception {
        JSONObject original=new JSONObject().put("id","edited").put("title","Old").put("artist","Old artist");
        JSONObject fresh=new JSONObject().put("id","edited").put("title","New").put("artist","New artist").put("catalog_revision",2);
        JSONObject records=new JSONObject().put("edited",fresh);
        JSONArray result=CatalogSyncCache.reconciled(new JSONArray().put(original),records);
        assertEquals("New",result.getJSONObject(0).getString("title"));
        assertEquals("Old",original.getString("title"));
        assertEquals("New",fresh.getString("title"));
    }
    @Test public void largeCatalogRetainsExplicitCreditsAndCorrectsReversal() throws Exception {
        JSONArray rows=new JSONArray();
        for(int i=0;i<3000;i++)rows.put(new JSONObject().put("id","t"+i).put("title","Track "+i)
            .put("artist","Artist "+(i%100)).put("metadata_artist","Artist "+(i%100)).put("metadata_title","Track "+i).put("duration",180));
        rows.put(new JSONObject().put("id","reverse").put("title","Artist 1").put("artist","Track 1").put("duration",180));
        ArtistReferenceIndex.correct(rows);
        assertEquals("Artist 1",rows.getJSONObject(3000).getString("artist"));
        assertEquals("Track 1",rows.getJSONObject(3000).getString("title"));
        assertEquals("Track 1",rows.getJSONObject(1).getString("title"));
    }
}
