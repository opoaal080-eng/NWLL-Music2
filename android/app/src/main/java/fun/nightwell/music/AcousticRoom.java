package fun.nightwell.music;

import java.util.Arrays;

/** Large-room reverb: damped parallel feedback delays and serial diffusers.
 * No extra decoder, network calls, or per-sample allocations. */
final class AcousticRoom {
    private static final double[] COMB_MS={29.7,37.1,41.1,43.7,53.1,61.7};
    private static final double[] DIFFUSE_MS={5.1,12.7};
    private final Channel[] channels;
    AcousticRoom(int rate,int count){
        channels=new Channel[count];
        for(int ch=0;ch<count;ch++)channels[ch]=new Channel(rate,ch);
    }
    void reset(){for(Channel channel:channels)channel.reset();}
    double sample(double input,int channel,double wet){
        if(wet<=0)return input;
        double reflected=channels[channel].process(input);
        return Math.max(-1,Math.min(32767.0/32768.0,input*(1-.55*wet)+reflected*wet));
    }
    private static int frames(int rate,double ms){return Math.max(1,(int)Math.round(rate*ms/1000));}
    private static final class Delay {
        final double[] data;int cursor;double damped;
        Delay(int size){data=new double[size];}
        double comb(double x,double feedback){
            double old=data[cursor];damped=.72*old+.28*damped;
            data[cursor]=x+feedback*damped;
            if(++cursor==data.length)cursor=0;
            return old;
        }
        double diffuse(double x){
            double old=data[cursor],out=old-.55*x;
            data[cursor]=x+.55*out;
            if(++cursor==data.length)cursor=0;
            return out;
        }
        void reset(){Arrays.fill(data,0);cursor=0;damped=0;}
    }
    private static final class Channel {
        final Delay[] combs=new Delay[COMB_MS.length],diffusers=new Delay[DIFFUSE_MS.length];
        final double[] feedback=new double[COMB_MS.length];
        Channel(int rate,int ch){
            double spread=(ch%2)*1.3;
            for(int i=0;i<combs.length;i++){
                double ms=COMB_MS[i]+spread;
                combs[i]=new Delay(frames(rate,ms));
                feedback[i]=Math.pow(.001,ms/3200.0);
            }
            for(int i=0;i<diffusers.length;i++)diffusers[i]=new Delay(frames(rate,DIFFUSE_MS[i]+spread*.4));
        }
        double process(double x){
            double sum=0;
            for(int i=0;i<combs.length;i++)sum+=combs[i].comb(x*.32,feedback[i]);
            double y=sum/combs.length;
            for(Delay diffuser:diffusers)y=diffuser.diffuse(y);
            return y;
        }
        void reset(){for(Delay d:combs)d.reset();for(Delay d:diffusers)d.reset();}
    }
}
