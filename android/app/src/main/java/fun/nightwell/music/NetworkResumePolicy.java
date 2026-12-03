package fun.nightwell.music;
final class NetworkResumePolicy{
    private String track="";private long position=-1;
    void waitFor(String id,long ms){if(id==null||id.isEmpty())return;track=id;position=Math.max(0,ms);}
    long take(String id,boolean playing){if(!playing||!track.equals(id)){cancel();return -1;}long saved=position;cancel();return saved;}
    void cancel(){track="";position=-1;}
}
