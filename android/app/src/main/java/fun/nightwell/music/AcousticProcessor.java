package fun.nightwell.music;

import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import androidx.media3.common.C;
import androidx.media3.common.audio.AudioProcessor;

/** Always configured on the existing PCM path; zero mix passes PCM unchanged. */
@androidx.annotation.OptIn(markerClass=androidx.media3.common.util.UnstableApi.class)
final class AcousticProcessor extends PcmBufferProcessor {
    private static final class Settings {
        final String key;final double wet;
        Settings(String key,double wet){this.key=key;this.wet=wet;}
    }
    private volatile Settings requested=new Settings("",0);
    private final AcousticProcessor settings;
    AcousticProcessor(){settings=this;}
    AcousticProcessor(AcousticProcessor controller){settings=controller;}
    private String appliedKey="";
    private double appliedWet;
    private AcousticRoom room;
    private int rate,channels,channel;
    void set(String key,double mix){
        double wet=TrackSoundProfile.safe(mix,0,70,0)/100.0;
        Settings old=requested;
        if(!old.key.equals(key)||old.wet!=wet)requested=new Settings(key,wet);
    }
    @Override protected AudioFormat onConfigure(AudioFormat f)throws AudioProcessor.UnhandledAudioFormatException{
        if(f.encoding!=C.ENCODING_PCM_16BIT)throw new AudioProcessor.UnhandledAudioFormatException(f);
        rate=f.sampleRate;channels=f.channelCount;room=null;channel=0;
        return f;
    }
    @Override public void queueInput(ByteBuffer input){
        Settings next=settings.requested;
        if(!appliedKey.equals(next.key)||(appliedWet>0&&next.wet==0)){
            if(room!=null)room.reset();
            appliedKey=next.key;
        }
        appliedWet=next.wet;
        input.order(ByteOrder.LITTLE_ENDIAN);
        ByteBuffer output=outputFor(input).order(ByteOrder.LITTLE_ENDIAN);
        if(appliedWet==0){
            channel=(channel+input.remaining()/2)%channels;
            output.put(input);output.flip();return;
        }
        if(room==null)room=new AcousticRoom(rate,channels);
        while(input.remaining()>=2){
            double x=room.sample(input.getShort()/32768.0,channel,appliedWet);
            output.putShort((short)Math.round(x*32768));
            channel=(channel+1)%channels;
        }
        output.flip();
    }
    @Override protected void onFlush(){if(room!=null)room.reset();channel=0;}
    @Override protected void onReset(){room=null;channel=0;}
}
