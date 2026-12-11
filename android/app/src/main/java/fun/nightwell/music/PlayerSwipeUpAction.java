package fun.nightwell.music;
/** Persistent, platform-native actions shared by settings and the cover gesture. */
enum PlayerSwipeUpAction {
    SHARE("share","Поделиться"), QUEUE("queue","Очередь"), LYRICS("lyrics","Текст песни"),
    FAVORITE("favorite","В избранное / убрать"), SOUND("sound","Звук трека"), SLEEP_TIMER("sleepTimer","Таймер сна"), DISABLED("disabled","Ничего не делать");
    static final String KEY="nw-player-swipe-up-action";
    final String code,title;
    PlayerSwipeUpAction(String code,String title){this.code=code;this.title=title;}
    static PlayerSwipeUpAction resolve(String code){for(PlayerSwipeUpAction a:values())if(a.code.equals(code))return a;return SHARE;}
    static int vertical(double x,double y,boolean blocked){
        if(blocked||!Double.isFinite(x)||!Double.isFinite(y)||Math.abs(y)<=95||Math.abs(y)<=Math.abs(x)*1.45)return 0;
        return y<0?-1:1;
    }
}
