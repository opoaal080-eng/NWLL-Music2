package fun.nightwell.music;

import org.junit.Test;
import java.util.*;
import static org.junit.Assert.*;

public class RecommendationOrderTest {
    private static class Song {
        final String id, title, artist;
        Song(String id, String title, String artist) { this.id=id; this.title=title; this.artist=artist; }
    }
    @Test public void shortSkipFeedbackExpires() {
        int first=SkipFeedback.next(0,0,1000);
        assertEquals(1,first);
        assertFalse(SkipFeedback.blocked(first,1000,1000));
        int second=SkipFeedback.next(first,1000,2000);
        assertEquals(2,second);
        assertTrue(SkipFeedback.blocked(second,2000,2000));
        assertFalse(SkipFeedback.blocked(second,2000,2000+SkipFeedback.COOLDOWN));
        assertEquals(1,SkipFeedback.next(second,2000,2000+SkipFeedback.WEEK+100));
    }
    @Test public void originalBeatsUnrequestedRemixButRemixCanBeRequested() {
        List<Song> candidates=Arrays.asList(
            new Song("remix","Night Song Remix","Artist"),
            new Song("original","Night Song","Artist"),
            new Song("live","Night Song Live","Artist")
        );
        assertEquals("original",RecommendationOrder.rankSearch(candidates,"Night Song",s->s.title,s->s.artist).get(0).id);
        assertEquals("remix",RecommendationOrder.rankSearch(candidates,"Night Song Remix",s->s.title,s->s.artist).get(0).id);
        List<Song> filtered=RecommendationOrder.arrange(candidates,Collections.emptySet(),Collections.singleton("original"),"",s->s.id,s->s.title,s->s.artist);
        assertEquals(2,filtered.size());
        assertFalse(filtered.stream().anyMatch(s->s.id.equals("original")));
        List<Song> withoutArtist=RecommendationOrder.arrange(candidates,Collections.emptySet(),
            Collections.emptySet(),Collections.singleton("artist"),"",s->s.id,s->s.title,s->s.artist);
        assertTrue(withoutArtist.isEmpty());
    }
    @Test public void searchStopsAfterCompletedExactMatch(){
        SearchRequestPlan p=new SearchRequestPlan(java.util.Arrays.asList("грустный дэнс","grustnyy dens"));
        SearchRequestPlan.Request r=p.next(0);
        assertNotNull(r);
        p.received(r,false,true,0,0);
        assertTrue(p.isComplete());assertNull(p.next(0));
    }
    @Test public void searchSupportsLayoutAndOriginalTitle(){
        assertTrue(RecommendationOrder.searchScore("ghbdtn","привет","")>=9000);
        assertTrue(RecommendationOrder.searchScore("Грустный дэнс","Грустный дэнс","Artist")>RecommendationOrder.searchScore("Грустный дэнс","Грустный дэнс remix","Artist"));
        assertTrue(RecommendationOrder.searchQueries("Грустный дэнс").stream().anyMatch(s->s.equals("grustny dens")));
        assertEquals(0,RecommendationOrder.searchScore("грустный дэнс","completely unrelated","Other"));
    }
    @Test public void searchRequiresAllWordsInOriginalQuery(){
        List<Song> rows=Arrays.asList(
            new Song("otherSong","Cadillac","MORGENSHTERN"),
            new Song("otherArtist","LOCATION","Other"),
            new Song("wanted","LOCATION","MORGENSHTERN"));
        for(String q:Arrays.asList("LOCATION MORGENSHTERN","MORGENSHTERN LOCATION","LOCATION MORGEN")){
            List<Song> found=RecommendationOrder.rankSearch(rows,q,v->v.title,v->v.artist);
            assertEquals(1,found.size());assertEquals("wanted",found.get(0).id);
        }
        assertEquals(0,RecommendationOrder.searchScore("UNKNOWN MORGENSHTERN","Cadillac","MORGENSHTERN"));
        assertTrue(RecommendationOrder.searchScore("MORGENSHTERN","Cadillac","MORGENSHTERN")>0);
        assertEquals(0,RecommendationOrder.searchScore("cat music","Cathedral","Music"));
    }
}
