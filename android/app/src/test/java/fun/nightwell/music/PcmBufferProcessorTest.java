package fun.nightwell.music;

import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import androidx.media3.common.C;
import androidx.media3.common.audio.AudioProcessor;
import org.junit.Test;
import static org.junit.Assert.*;

public class PcmBufferProcessorTest {
    private static ByteBuffer pcm(){
        ByteBuffer bytes=ByteBuffer.allocateDirect(8).order(ByteOrder.LITTLE_ENDIAN);
        bytes.putShort((short)123).putShort((short)-300).putShort((short)32767).putShort((short)-32768).flip();
        return bytes;
    }
    private static void configured(AudioProcessor processor) throws Exception {
        processor.configure(new AudioProcessor.AudioFormat(48000,2,C.ENCODING_PCM_16BIT));
        processor.flush();
    }
    private static void dryRoundTrip(AudioProcessor processor) throws Exception {
        configured(processor);
        ByteBuffer source=pcm();
        for(int i=0;i<5;i++){
            processor.queueInput(source);
            ByteBuffer out=processor.getOutput();
            assertNotSame(source,out);
            assertFalse(source.hasRemaining());
            assertEquals(pcm(),out);
            source=out;
        }
    }
    @Test public void neutralEqualizerCanReceivePreviousOutput() throws Exception {dryRoundTrip(new PremiumEqualizer());}
    @Test public void disabledAcousticCanReceivePreviousOutput() throws Exception {dryRoundTrip(new AcousticProcessor());}
    @Test public void sinksNeverShareProcessorOutput() throws Exception {
        PremiumEqualizer controller=new PremiumEqualizer();
        PremiumEqualizer one=new PremiumEqualizer(controller),two=new PremiumEqualizer(controller);
        configured(one);configured(two);
        one.queueInput(pcm());ByteBuffer first=one.getOutput();
        two.queueInput(pcm());ByteBuffer second=two.getOutput();
        assertNotSame(first,second);
        assertEquals(first,second);
    }
}
