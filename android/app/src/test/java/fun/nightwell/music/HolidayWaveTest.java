package fun.nightwell.music;
import org.junit.Test;
import static org.junit.Assert.*;
import org.json.JSONObject;
public class HolidayWaveTest {
 @Test public void acceptsSeasonalTitles(){assertTrue(HolidayWave.matches("Happy New Year","ABBA"));assertTrue(HolidayWave.matches("В лесу родилась ёлочка",""));assertTrue(HolidayWave.matches("Пять минут","Людмила Гурченко"));assertTrue(HolidayWave.matches("Last Christmas","Wham!"));}
 @Test public void rejectsUnrelatedTitles(){assertFalse(HolidayWave.matches("Snow","Christmas Album"));assertFalse(HolidayWave.matches("Love Song","Santa Claus"));assertFalse(HolidayWave.matches("Пять минут","Другой исполнитель"));}
 @Test public void settingsRoundTrip()throws Exception{WaveSettings s=new WaveSettings(new JSONObject().put("holiday",true));assertTrue(s.holiday);assertTrue(new WaveSettings(s.json()).holiday);assertFalse(new WaveSettings(new JSONObject()).holiday);assertFalse(s.query().contains("holiday"));}
}
