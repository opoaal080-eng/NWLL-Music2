package fun.nightwell.music;

/** A bounded playback window must always contain the explicitly selected track. */
final class QueueWindow {
    private QueueWindow(){}
    static int start(int count,int selected,int limit){
        if(count<0||limit<=0)throw new IllegalArgumentException();
        if(selected<limit||count<=limit)return 0;
        return Math.min(Math.max(0,selected-Math.min(100,limit/2)),Math.max(0,count-limit));
    }
}
