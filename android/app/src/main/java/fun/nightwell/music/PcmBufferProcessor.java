package fun.nightwell.music;

import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import androidx.media3.common.audio.AudioProcessor;

/** Owns output per audio sink. Never clears or writes into the current input
 * ByteBuffer, even if a pipeline re-feeds a previously returned output. */
@androidx.annotation.OptIn(markerClass=androidx.media3.common.util.UnstableApi.class)
abstract class PcmBufferProcessor implements AudioProcessor {
    private AudioFormat pending=AudioFormat.NOT_SET, active=AudioFormat.NOT_SET;
    private ByteBuffer first=EMPTY_BUFFER, second=EMPTY_BUFFER, output=EMPTY_BUFFER;
    private boolean ended;
    @Override public final AudioFormat configure(AudioFormat input) throws UnhandledAudioFormatException {
        pending=onConfigure(input);
        return pending;
    }
    protected abstract AudioFormat onConfigure(AudioFormat input) throws UnhandledAudioFormatException;
    @Override public final boolean isActive(){return pending!=AudioFormat.NOT_SET;}
    protected final ByteBuffer outputFor(ByteBuffer input){
        int size=input.remaining();
        if(input==first){
            if(second==EMPTY_BUFFER||second.capacity()<size)second=ByteBuffer.allocateDirect(size).order(ByteOrder.nativeOrder());
            output=second;
        }else{
            if(first==EMPTY_BUFFER||first.capacity()<size)first=ByteBuffer.allocateDirect(size).order(ByteOrder.nativeOrder());
            output=first;
        }
        output.clear();
        output.limit(size);
        return output;
    }
    @Override public final ByteBuffer getOutput(){
        ByteBuffer result=output;output=EMPTY_BUFFER;return result;
    }
    @Override public final void queueEndOfStream(){ended=true;}
    @Override public final boolean isEnded(){return ended&&!output.hasRemaining();}
    @Override public final void flush(){output=EMPTY_BUFFER;ended=false;active=pending;onFlush();}
    @Override public final void reset(){flush();first=second=EMPTY_BUFFER;pending=active=AudioFormat.NOT_SET;onReset();}
    protected void onFlush(){}
    protected void onReset(){}
}
