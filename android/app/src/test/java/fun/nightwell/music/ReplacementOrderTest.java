package fun.nightwell.music;
import org.junit.Test;
import org.json.JSONArray;
import static org.junit.Assert.*;
public class ReplacementOrderTest{
 @Test public void keepsOriginalSlot()throws Exception{assertEquals("[\"a\",\"new\",\"z\"]",ReplacementOrder.replace(new JSONArray("[\"a\",\"old\",\"z\",\"new\"]"),"old","new").toString());}
 @Test public void retainsServerMembership()throws Exception{assertEquals("[\"fresh\",\"a\",\"new\",\"z\"]",ReplacementOrder.merge(new JSONArray("[\"new\",\"fresh\",\"a\",\"z\"]"),new JSONArray("[\"a\",\"new\",\"z\"]"),true).toString());}
}
