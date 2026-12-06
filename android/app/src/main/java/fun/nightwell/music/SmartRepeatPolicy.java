package fun.nightwell.music;

/** The requested total includes the current play; count is scoped to one track. */
final class SmartRepeatPolicy {
    private String track="";
    private int remaining;
    void start(String id,int total){track=id==null?"":id;remaining=track.isEmpty()?0:Math.max(1,Math.min(999,total));}
    boolean active(){return remaining>0&&!track.isEmpty();}
    boolean matches(String id){return active()&&track.equals(id);}
    int count(String id){return matches(id)?remaining:0;}
    void replayed(String id){if(matches(id)&&remaining>1)remaining--;}
    void clear(){track="";remaining=0;}
}
