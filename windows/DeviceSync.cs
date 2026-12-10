using System.Text.Json;
using System.IO;
using System.Windows;
using System.Windows.Threading;

namespace Nightwell.Native;
public partial class MainWindow {
 bool liveOwner,liveBusy,liveTakeoverPending;
 CancellationTokenSource? liveCancellation;
 readonly string deviceID=LoadLiveDeviceID();
 string liveSyncAccount="";
 JsonElement? liveRemote;
 long lastLiveRevision=-1,remoteAppearedAt;
 readonly DispatcherTimer remoteCollapseTimer=new(){Interval=TimeSpan.FromSeconds(8)};
 static string LoadLiveDeviceID(){
  string fresh="windows-"+Guid.NewGuid().ToString("N");
  try{
   string file=Path.Combine(NativeAPI.Storage,"live-sync-device.txt");
   if(File.Exists(file)){string saved=File.ReadAllText(file).Trim();if(System.Text.RegularExpressions.Regex.IsMatch(saved,@"^[A-Za-z0-9_-]{8,100}$"))return saved;}
   Directory.CreateDirectory(NativeAPI.Storage);File.WriteAllText(file,fresh);
  }catch{}
  return fresh;
 }
 void SetupRemoteHandoff(){
  remoteCollapseTimer.Tick+=(_,_)=>{remoteCollapseTimer.Stop();RefreshRemoteHandoff();};
  RefreshRemoteHandoff();
 }
 static bool IsRemotePlayback(JsonElement state,string localDevice){
  return state.ValueKind==JsonValueKind.Object&&state.TryGetProperty("device_id",out var device)&&device.ValueKind==JsonValueKind.String&&!string.IsNullOrEmpty(device.GetString())&&device.GetString()!=localDevice&&state.TryGetProperty("track_id",out var track)&&track.ValueKind==JsonValueKind.String&&!string.IsNullOrEmpty(track.GetString());
 }
 void SetRemotePlayback(JsonElement? state){
  bool had=liveRemote.HasValue;
  liveRemote=state;
  if(!state.HasValue){remoteCollapseTimer.Stop();remoteAppearedAt=0;}
  else if(!had){remoteAppearedAt=Environment.TickCount64;remoteCollapseTimer.Stop();remoteCollapseTimer.Start();}
  RefreshRemoteHandoff();
 }
 void RefreshRemoteHandoff(){
  if(RemoteContinueBanner==null||CompactContinueButton==null)return;
  bool show=account.Length>0&&liveRemote.HasValue&&roomCode.Length==0&&!backgroundOnly&&PlayerPage.Visibility!=Visibility.Visible;
  bool banner=show&&Home.Visibility==Visibility.Visible&&DesktopContentArea.Visibility==Visibility.Visible&&Environment.TickCount64-remoteAppearedAt<8000;
  RemoteContinueBanner.Visibility=banner?Visibility.Visible:Visibility.Collapsed;
  CompactContinueButton.Visibility=show&&!banner?Visibility.Visible:Visibility.Collapsed;
 }
 void StopDeviceSync(){
  liveCancellation?.Cancel();liveCancellation=null;liveSyncAccount="";liveBusy=false;liveOwner=false;liveTakeoverPending=false;lastLiveRevision=-1;SetRemotePlayback(null);
 }
 void EnsureDeviceSync(){
  if(account.Length==0||IsDesignPreview)return;
  if(liveCancellation!=null&&liveSyncAccount==account&&!liveCancellation.IsCancellationRequested)return;
  StopDeviceSync();liveSyncAccount=account;liveCancellation=CancellationTokenSource.CreateLinkedTokenSource(lifetime.Token);_=DeviceSyncLoop(account,liveCancellation.Token);
 }
 async Task DeviceSyncLoop(string expectedAccount,CancellationToken token){
  while(!token.IsCancellationRequested&&account==expectedAccount){
   try{
    if(roomCode.Length>0){SetRemotePlayback(null);}
    else if(!liveBusy){
     liveBusy=true;
     try{
      var remote=await api.Request("api/playback/state",cancellation:token);
      if(token.IsCancellationRequested||account!=expectedAccount)return;
      string owner=remote.GetProperty("device_id").GetString()??"";
      long revision=remote.GetProperty("revision").GetInt64();
      bool mine=owner==deviceID;
      if(!liveTakeoverPending){
       if(liveOwner&&!mine&&audioPlaying)await AudioCommand(()=>player.SetPause(true));
       if(token.IsCancellationRequested||account!=expectedAccount)return;
       liveOwner=mine;
       SetRemotePlayback(IsRemotePlayback(remote,deviceID)?remote:null);
      }
      lastLiveRevision=revision;
      var current=Current;
      if((liveOwner||liveTakeoverPending)&&current!=null&&current.LocalPath==null){
       var ids=queue.Where(t=>t.LocalPath==null).Take(950).Select(t=>t.id).ToArray();
       if(ids.Contains(current.id)){
        bool takeover=liveTakeoverPending;
        var body=new{device_id=deviceID,revision,takeover,track_id=current.id,queue=ids,position=Math.Max(0,audioTime/1000.0),playing=audioPlaying,repeat,shuffle,wave,holiday_wave=holidayWaveActive};
        var result=await api.Request("api/playback/state","PUT",body,token);
        if(token.IsCancellationRequested||account!=expectedAccount)return;
        lastLiveRevision=result.GetProperty("revision").GetInt64();liveOwner=true;liveTakeoverPending=false;SetRemotePlayback(null);
       }
      }
     }finally{if(!token.IsCancellationRequested&&account==expectedAccount)liveBusy=false;}
    }
    await Task.Delay(5000,token);
   }catch(OperationCanceledException){return;}catch{
    if(token.IsCancellationRequested||account!=expectedAccount)return;
    liveBusy=false;
    try{await Task.Delay(5000,token);}catch(OperationCanceledException){return;}
   }
  }
 }
 void TakePlaybackHere(){liveOwner=true;liveTakeoverPending=true;lastLiveRevision=-1;SetRemotePlayback(null);}
}
