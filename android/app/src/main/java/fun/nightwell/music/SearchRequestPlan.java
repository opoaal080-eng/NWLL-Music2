package fun.nightwell.music;

import java.util.*;

/** One bounded, fair search session. The server owns provider pagination. */
final class SearchRequestPlan {
    static final class Request {
        final String query,provider;
        final int priority;
        final long delay;
        Request(String q,String p,int n,long d){query=q;provider=p;priority=n;delay=d;}
    }
    private final List<String> queries;
    private final ArrayList<Integer> queue=new ArrayList<>();
    private final Set<Integer> complete=new HashSet<>(),strong=new HashSet<>();
    private final Map<Integer,Integer> attempts=new HashMap<>(),failures=new HashMap<>();
    private final Map<Integer,Long> ready=new HashMap<>();
    private final int budget,primaryBudget;
    private int calls,primaryCalls;
    private boolean fallback;
    SearchRequestPlan(List<String> queries){this(queries,12);}
    SearchRequestPlan(List<String> queries,int budget){
        this.queries=new ArrayList<>(queries);this.budget=Math.max(1,budget);
        primaryBudget=Math.max(queries.size(),budget-queries.size());
        for(int i=0;i<queries.size();i++)queue.add(i);
    }
    private boolean all(int offset){for(int i=0;i<queries.size();i++)if(!complete.contains(offset+i))return false;return !queries.isEmpty();}
    boolean isComplete(){return complete.contains(0)&&!strong.isEmpty()||all(0)&&fallback&&all(queries.size());}
    Request next(long now){
        if(queries.isEmpty()||calls>=budget||isComplete())return null;
        if(!fallback&&(queue.isEmpty()||primaryCalls>=primaryBudget)){
            fallback=true;queue.clear();for(int i=0;i<queries.size();i++)queue.add(queries.size()+i);
        }
        if(queue.isEmpty())return null;
        int choice=0;
        for(int i=0;i<queue.size();i++){
            if(ready.getOrDefault(queue.get(i),0L)<=now){choice=i;break;}
            if(ready.getOrDefault(queue.get(i),0L)<ready.getOrDefault(queue.get(choice),0L))choice=i;
        }
        int p=queue.remove(choice);calls++;if(!fallback)primaryCalls++;
        attempts.put(p,attempts.getOrDefault(p,0)+1);
        return new Request(queries.get(p%queries.size()),fallback?"audius":"soundcloud",p,Math.max(0,ready.getOrDefault(p,now)-now));
    }
    void received(Request r,boolean pending,boolean relevant,long retry,long now){
        if(!pending){complete.add(r.priority);if(relevant)strong.add(r.priority);return;}
        if(attempts.getOrDefault(r.priority,0)<5){
            ready.put(r.priority,now+Math.max(1000,Math.min(4000,retry)));queue.add(r.priority);
        }
    }
    void failed(Request r,long now){
        int n=failures.getOrDefault(r.priority,0)+1;failures.put(r.priority,n);
        if(n==1&&attempts.getOrDefault(r.priority,0)<5){ready.put(r.priority,now+1500);queue.add(r.priority);}
    }
}
