using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Net.Http;
using System.Net.NetworkInformation;
using System.Threading;
using System.Threading.Tasks;
using System.Windows.Threading;

namespace Nightwell.Native;
public partial class MainWindow
{
    bool offlineRhythm, networkCheckBusy;
    int networkFailures;
    List<Track> savedOnlineTail=new();
    string savedOnlineOwner="";
    long lastOfflineAttempt;
    DispatcherTimer? networkMonitor;
    void StartOfflineRhythmMonitor()
    {
        if(IsDesignPreview||Environment.GetCommandLineArgs().Contains("--native-smoke"))return;
        networkMonitor=new DispatcherTimer(DispatcherPriority.Background){Interval=TimeSpan.FromSeconds(7)};
        networkMonitor.Tick+=async(_,_)=>await CheckRhythmNetwork();
        networkMonitor.Start();Closed+=(_,_)=>networkMonitor.Stop();
    }
    void ResetOfflineRhythm()
    {
        offlineRhythm=false;savedOnlineTail.Clear();savedOnlineOwner="";networkFailures=0;
    }
    async Task<bool> StartOfflineRhythm(bool preserveOnline)
    {
        if(!preserveOnline){ResetOfflineRhythm();holidayWaveActive=holidayEnabled;}
        var owner=account;var expected=currentID;var originalQueue=queue;
        var local=await Task.Run(ReadOffline);
        if(owner!=account||expected!=currentID||!ReferenceEquals(queue,originalQueue))return false;
        local=local.Where(t=>!hiddenTracks.Contains(t.id)&&!ArtistBlocked(t)&&(!holidayEnabled&&!holidayWaveActive||HolidayMatch(t))).DistinctBy(t=>t.id).OrderBy(_=>Random.Shared.Next()).ToList();
        if(local.Count==0){Status.Text="Нет скачанных треков для офлайн-подборки";return false;}
        if(preserveOnline){savedOnlineTail=queue.Skip(index+1).ToList();savedOnlineOwner=account;}
        offlineRhythm=true;wave=true;holidayWaveActive=holidayEnabled||holidayWaveActive;
        ClearSmartRepeat();nextCancellation?.Cancel();
        var current=Current;
        var matching=current==null?null:local.FirstOrDefault(x=>x.id==current.id);
        if(preserveOnline&&matching!=null&&audioPlaying&&Current?.LocalPath!=null){
            queue=new List<Track>{matching};queue.AddRange(local.Where(x=>x.id!=matching.id));index=0;
        }else{
            queue=local;index=0;PlayCurrent();
        }
        Status.Text="Офлайн-подборка";return true;
    }
    async Task CheckRhythmNetwork()
    {
        if(networkCheckBusy||lifetime.IsCancellationRequested||!wave||roomCode.Length>0||mixing||nextPreparing)return;
        if(!offlineRhythm&&account.Length==0)return;
        networkCheckBusy=true;
        try{
            bool reachable=false;
            if(NetworkInterface.GetIsNetworkAvailable()&&account.Length>0){
                try{
                    using var timeout=CancellationTokenSource.CreateLinkedTokenSource(lifetime.Token);
                    timeout.CancelAfter(TimeSpan.FromSeconds(3));
                    using var response=await api.HTTP.GetAsync("api/me",HttpCompletionOption.ResponseHeadersRead,timeout.Token);
                    reachable=response.IsSuccessStatusCode;
                }catch{}
            }
            if(!wave||roomCode.Length>0||mixing||nextPreparing||lifetime.IsCancellationRequested)return;
            if(!reachable){
                networkFailures++;
                if(!offlineRhythm&&networkFailures>=2&&Environment.TickCount64-lastOfflineAttempt>15000){
                    lastOfflineAttempt=Environment.TickCount64;await StartOfflineRhythm(true);
                }
                return;
            }
            networkFailures=0;
            if(!offlineRhythm)return;
            var expected=currentID;var owner=account;
            var tail=savedOnlineOwner==owner?savedOnlineTail.Where(t=>t.id!=expected).ToList():new();
            if(tail.Count==0){
                using var timeout=CancellationTokenSource.CreateLinkedTokenSource(lifetime.Token);timeout.CancelAfter(TimeSpan.FromSeconds(12));
                if(holidayWaveActive)tail=await SeasonalTracks(new[]{expected},false);
                else tail=ParseTracks(await api.Request(WaveRoute+"?"+WaveQuery.TrimStart('&')+"&exclude="+Uri.EscapeDataString(expected),cancellation:timeout.Token)).Where(t=>t.id!=expected&&!hiddenTracks.Contains(t.id)&&!ArtistBlocked(t)).ToList();
                tail=tail.Where(t=>string.IsNullOrEmpty(t.LocalPath)).ToList();
            }
            if(!offlineRhythm||account!=owner||currentID!=expected||tail.Count==0)return;
            var active=Current;
            if(active==null)return;
            queue=new List<Track>{active};queue.AddRange(tail.DistinctBy(t=>t.id));index=0;
            ResetOfflineRhythm();Status.Text="Интернет восстановлен · онлайн-подборка продолжится после трека";
        }catch{}finally{networkCheckBusy=false;}
    }
}
