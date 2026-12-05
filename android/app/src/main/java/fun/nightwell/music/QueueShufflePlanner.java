package fun.nightwell.music;
import java.util.*;
/** Linear, bounded-lookahead shuffle. The current item stays first. */
final class QueueShufflePlanner {
    static int[] plan(List<String> artists,int count,int current,Random random){
        if(count<=0)return new int[0];current=Math.max(0,Math.min(count-1,current));
        ArrayList<Integer> remaining=new ArrayList<>();for(int i=0;i<count;i++)if(i!=current)remaining.add(i);
        Collections.shuffle(remaining,random);int[] order=new int[count];order[0]=current;
        ArrayDeque<String> recent=new ArrayDeque<>();recent.add(artist(artists,current));
        for(int position=0;position<remaining.size();position++){
            int chosen=position;double best=Double.NEGATIVE_INFINITY;String last=recent.peekLast();
            for(int j=position;j<Math.min(remaining.size(),position+24);j++){
                String name=artist(artists,remaining.get(j));double score=random.nextDouble()*2;
                if(!name.isEmpty()&&name.equals(last))score-=4;
                if(!name.isEmpty()&&recent.contains(name))score-=1.6;
                if(score>best){best=score;chosen=j;}
            }
            Collections.swap(remaining,position,chosen);int index=remaining.get(position);order[position+1]=index;
            recent.add(artist(artists,index));if(recent.size()>5)recent.removeFirst();
        }
        return order;
    }
    private static String artist(List<String> list,int i){return i<list.size()&&list.get(i)!=null?list.get(i):"";}
}
