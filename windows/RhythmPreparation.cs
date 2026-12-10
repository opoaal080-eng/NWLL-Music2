using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;

namespace Nightwell.Native;
public partial class MainWindow
{
    string preparedRhythmKey="";
    List<Track>? preparedRhythm;
    long preparedRhythmAt,lastRhythmPreparation;
    bool preparingRhythm;
    string RhythmPreparationKey(){RestoreBlockedArtists();return origin+"|"+account+"|"+WaveRoute+"|"+WaveQuery+"|"+holidayEnabled+"|"+string.Join(",",tasteArtists)+"|"+string.Join(",",hiddenTracks.OrderBy(x=>x))+"|"+string.Join(",",blockedArtistNames.OrderBy(x=>x));}
    List<Track>? TakePreparedRhythm()
    {
        if(preparedRhythmKey!=RhythmPreparationKey()||Environment.TickCount64-preparedRhythmAt>120000){preparedRhythm=null;return null;}
        var ready=preparedRhythm;preparedRhythm=null;lastRhythmPreparation=0;
        var recent=mixRecent.TakeLast(12).Append(currentID).ToHashSet();
        return ready?.Where(t=>!recent.Contains(t.id)&&!hiddenTracks.Contains(t.id)&&!ArtistBlocked(t)).ToList();
    }
    async Task PrepareRhythm()
    {
        if(IsDesignPreview||!volumeSettingReady||api==null||account.Length==0||offlineRhythm||mixing||preparingRhythm||roomCode.Length>0||lifetime.IsCancellationRequested||
           screen!="Главная"||!System.Net.NetworkInformation.NetworkInterface.GetIsNetworkAvailable()||(audioPlaying&&audioTime<3500))return;
        var key=RhythmPreparationKey();long now=Environment.TickCount64;
        if(preparedRhythmKey==key&&preparedRhythm?.Count>0&&now-preparedRhythmAt<120000)return;
        if(now-lastRhythmPreparation<45000)return;
        lastRhythmPreparation=now;preparingRhythm=true;
        using var budget=CancellationTokenSource.CreateLinkedTokenSource(lifetime.Token);budget.CancelAfter(TimeSpan.FromSeconds(15));
        try{
            var exclude=mixRecent.Concat(queue.Skip(index).Take(8).Select(t=>t.id)).Append(currentID).Where(x=>x.Length>0).Distinct().TakeLast(200).ToArray();
            List<Track> ready;
            if(holidayEnabled)ready=await SeasonalTracks(exclude,true);
            else{
                var result=await api.Request(WaveRoute+"?mix="+Guid.NewGuid().ToString("N")+WaveQuery+"&exclude="+Uri.EscapeDataString(string.Join(',',exclude)),cancellation:budget.Token);
                ready=ParseTracks(result).Where(t=>!exclude.Contains(t.id)&&!hiddenTracks.Contains(t.id)&&!ArtistBlocked(t)).ToList();
            }
            if(key!=RhythmPreparationKey()||mixing||offlineRhythm||ready.Count==0)return;
            preparedRhythm=ready;preparedRhythmKey=key;preparedRhythmAt=Environment.TickCount64;
            // Prepare only the first remote stream; keep regular playback responsive.
            var first=ready.FirstOrDefault(t=>t.LocalPath==null);
            if(first!=null&&(!audioPlaying||audioTime>=3500))
                await api.Request("api/preload","POST",new{ids=new[]{first.id},current_id=currentID},budget.Token);
        }catch{}finally{preparingRhythm=false;}
    }
}
