package fun.nightwell.music;
/** Same reversible swipe thresholds as iOS, expressed in dp. */
final class TrackSwipeInteraction{
    private boolean tracking;
    boolean isTracking(){return tracking;}
    void reset(){tracking=false;}
    Double update(double x,double y,double width,double gap,boolean previous,boolean next){
        if(!Double.isFinite(x)||!Double.isFinite(y)||!Double.isFinite(width)||width<=0||!Double.isFinite(gap)||gap<0||!Double.isFinite(width+gap)){reset();return null;}
        if(!tracking){if(Math.abs(x)<=Math.abs(y)*1.12)return null;tracking=true;}
        double offset=Math.max(-width-gap,Math.min(width+gap,x));return (x<0?next:previous)?offset:offset*.16;
    }
    int finish(double x,double predicted,double width,boolean previous,boolean next){
        boolean was=tracking;reset();if(!was||!Double.isFinite(x)||!Double.isFinite(predicted)||!Double.isFinite(width)||width<=0||x==0)return 0;
        int direction=x<0?1:-1;if(direction>0?!next:!previous)return 0;
        double distance=Math.abs(x);boolean flick=distance>Math.max(25,width*.10)&&Math.abs(predicted)>width*.53&&(x<0)==(predicted<0);
        return distance>=Math.max(48,width*.24)||flick?direction:0;
    }
}
