using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Threading;
using System.Windows.Media.Animation;
using System.Text.Json;
using System.IO;
using System.Diagnostics;
using LibVLCSharp.Shared;
using Microsoft.Win32;

namespace Nightwell.Native;
public partial class MainWindow:Window {
 NativeAPI api=null!;StreamProxy proxy=null!;LibVLC vlc=null!;LibVLCSharp.Shared.MediaPlayer player=null!;
 readonly DispatcherTimer timer=new(DispatcherPriority.Background){Interval=TimeSpan.FromMilliseconds(400)};
 int savePending;
 int normalization=0;
 bool playerAmbientAVisible;
 double userVolume=1.0;
 long pausedAtMs;
 bool volumeSettingReady;
 CancellationTokenSource? searchCancellation;List<Track> catalog=[],shown=[],queue=[];List<Playlist> playlists=[];HashSet<string> likes=[];List<string> likeOrder=[];
 string favoriteOrder="recent";bool premiumSortAllowed=false;
 string account="",screen="Главная",playlist="",currentID="";int index,repeat;bool wave,refilling,downloading,scrubbing,shuffle,mixing;readonly Queue<string> mixRecent=new();double transition=.8;long lastPrevious;string previousID="";
 CancellationTokenSource? lyricsCancellation;JsonElement? currentLyrics;string lyricsID="";int renderedLyric=int.MinValue;long savedAt;double? pendingSeek;bool restorePaused;
 sealed record PlaybackState(string Origin,string Account,List<Track> Queue,string ID,double Position,int Repeat,bool Shuffle,bool Wave,bool Holiday=false,bool Offline=false);
 string ResumeFile=>Path.Combine(NativeAPI.Storage,"resume.json");
 PlaybackState? CapturePlayback()=>Current==null?null:new PlaybackState(origin,account,queue.ToList(),currentID,Math.Max(0,audioTime/1000.0),repeat,shuffle,wave,holidayWaveActive,offlineRhythm);
 void WritePlayback(PlaybackState state){try{
   var directory=Path.GetDirectoryName(ResumeFile)!;
   Directory.CreateDirectory(directory);
   string temp=ResumeFile+"."+Guid.NewGuid().ToString("N")+".tmp";
   try {File.WriteAllText(temp,JsonSerializer.Serialize(state));File.Move(temp,ResumeFile,true);}
   finally {if(File.Exists(temp))File.Delete(temp);}
 }catch{}}
 void SavePlayback(){var state=CapturePlayback();if(state!=null)WritePlayback(state);}
 void QueueSavePlayback(){
   if(System.Threading.Interlocked.CompareExchange(ref savePending,1,0)!=0)return;
   var state=CapturePlayback();
   if(state==null){System.Threading.Interlocked.Exchange(ref savePending,0);return;}
   _=Task.Run(()=>{try{WritePlayback(state);}finally{System.Threading.Interlocked.Exchange(ref savePending,0);}});
 }
 async Task RestorePlaybackAsync(){
  if(Current!=null)return;
  try {
    var restored=await Task.Run(()=>{
      if(!File.Exists(ResumeFile))return (state:(PlaybackState?)null,local:new Dictionary<string,Track>());
      var state=JsonSerializer.Deserialize<PlaybackState>(File.ReadAllText(ResumeFile));
      var local=ReadOffline().ToDictionary(t=>t.id);
      return (state,local);
    });
    var state=restored.state;
    if(state==null||state.Origin!=origin)return;
    queue=state.Queue.Where(t=>state.Account==account&&account.Length>0||restored.local.ContainsKey(t.id))
       .Select(t=>restored.local.GetValueOrDefault(t.id,t)).ToList();
    index=queue.FindIndex(t=>t.id==state.ID);if(index<0){queue=[];return;}
    repeat=state.Repeat;shuffle=state.Shuffle;wave=state.Wave;holidayWaveActive=state.Holiday;offlineRhythm=state.Offline;
    pendingSeek=state.Position;restorePaused=true;PlayCurrent();
  }catch{}
}
 Track? Current=>queue.Count>0&&index>=0&&index<queue.Count?queue[index]:null;
 string origin="https://music.nightwell.fun/";
 public MainWindow(){InitializeComponent();LoadReplacementOrder();LoadEqualizer();SetupPalmFoliage();SetupDesktopLayout();NightwellChrome.Attach(this,true);InitializeVisualTheme();IsEnabled=false;try{
 var prefs=JsonDocument.Parse(File.ReadAllText(Path.Combine(NativeAPI.Storage,"settings.json"))).RootElement;
 if(prefs.TryGetProperty("transition",out var tr))transition=tr.GetDouble();
 if(prefs.TryGetProperty("normalization",out var nl))normalization=Math.Clamp(nl.GetInt32(),0,100);
 if(prefs.TryGetProperty("volume",out var vu)&&vu.TryGetDouble(out var v))userVolume=Math.Clamp(v,0,1);
}catch{}
Loaded+=async(_,_)=>{try{if(IsDesignPreview){IsEnabled=true;await CaptureDesignPreviews();Close();return;}_=StudioSplash();await Task.Run(()=>{api=new NativeAPI(origin);proxy=new StreamProxy(api);Core.Initialize();
var audioArgs=new List<string>{"--no-video","--no-xlib","--http-reconnect"};
if(normalization>0){
 // VLC's native PCM volume normalizer avoids a second decoder and works on HLS and files.
 audioArgs.Add("--audio-filter=normvol");
 audioArgs.Add("--norm-buff-size=20");
 audioArgs.Add("--norm-max-level="+(2.0-1.3*normalization/100.0).ToString(System.Globalization.CultureInfo.InvariantCulture));
}
vlc=new LibVLC(audioArgs.ToArray());player=new LibVLCSharp.Shared.MediaPlayer(vlc);
});IsEnabled=true;
VolumeSlider.Value=FullVolumeSlider.Value=userVolume*100;
MiniVolumeValue.Text=FullVolumeValue.Text=Math.Round(userVolume*100).ToString("0")+"%";
volumeSettingReady=true;
player.Volume=(int)Math.Round(userVolume*100);player.EndReached+=(_,_)=>Dispatcher.InvokeAsync(()=>Advance());player.EncounteredError+=(_,_)=>Dispatcher.InvokeAsync(()=>Status.Text="Не удалось воспроизвести трек. Проверь подключение и повтори попытку.");timer.Tick+=(_,_)=>Tick();timer.Start();StartResponsivenessMonitor();StartOfflineRhythmMonitor();_=RefreshDownloadBadges();
 if(Environment.GetCommandLineArgs().Contains("--native-smoke")){
  await Task.Delay(1200);var bitmap=new RenderTargetBitmap((int)ActualWidth,(int)ActualHeight,96,96,PixelFormats.Pbgra32);bitmap.Render(this);var encoder=new PngBitmapEncoder();encoder.Frames.Add(BitmapFrame.Create(bitmap));using(var file=File.Create("windows-native-smoke.png"))encoder.Save(file);Close();
 }else {await LoadAccount();await RestorePlaybackAsync();await InitializeMobileFeatures();if(!Application.Current.Windows.OfType<Window>().Any(w=>w!=this&&w.IsVisible))ShowStartupHints();}
}catch(Exception ex){Status.Text="Не удалось запустить плеер: "+ex.Message;if(IsDesignPreview||Environment.GetCommandLineArgs().Contains("--native-smoke")){File.WriteAllText("ui-preview-error.txt",ex.ToString());Environment.ExitCode=1;Close();}}};Closed+=(_,_)=>{if(!IsDesignPreview){CaptureIdentity();QueueSavePlayback();}timer.Stop();searchCancellation?.Cancel();lyricsCancellation?.Cancel();lifetime.Cancel();_ = Task.Run(()=>{player?.Stop();player?.Dispose();vlc?.Dispose();proxy?.Dispose();api?.Dispose();});};}
 async Task Guard(Func<Task> action){try{await action();}catch(OperationCanceledException){}catch(Exception e){Status.Text=e.Message;}}
 List<Track> ParseTracks(JsonElement json)=>json.GetProperty("tracks").Deserialize<List<Track>>()??[];
 // Only display a local snapshot after the server confirms the account and device.
 sealed record LibrarySnapshot(string Scope,DateTimeOffset SavedAt,List<Track> Tracks,List<string> Likes,List<Playlist> Playlists);
 long libraryLoadGeneration,lastCatalogRefreshAt=-1;
 string lastCatalogRefreshScope="";
 string LibraryScope(string owner)=>origin+"|"+owner;
 string LibraryCachePath(string scope)=>Path.Combine(NativeAPI.Storage,"library-"+Convert.ToHexString(
   System.Security.Cryptography.SHA256.HashData(System.Text.Encoding.UTF8.GetBytes(scope)))+".bin");
 LibrarySnapshot? ReadLibrarySnapshot(string scope){
  LibrarySnapshot? Decode(byte[]? encrypted){
   if(encrypted==null||encrypted.Length>16*1024*1024)return null;
   try{
    var bytes=System.Security.Cryptography.ProtectedData.Unprotect(encrypted,null,
     System.Security.Cryptography.DataProtectionScope.CurrentUser);
    var data=JsonSerializer.Deserialize<LibrarySnapshot>(bytes);
    return data!=null&&data.Scope==scope&&data.SavedAt>DateTimeOffset.UtcNow.AddDays(-365)&&
      data.SavedAt<DateTimeOffset.UtcNow.AddMinutes(5)?data:null;
   }catch{return null;}
  }
  var current=Decode(LocalFirstCache.Read(scope));
  try{
   string file=LibraryCachePath(scope);
   if(File.Exists(file)&&new FileInfo(file).Length<=16*1024*1024){
    var legacy=Decode(File.ReadAllBytes(file));
    if(legacy!=null&&(current==null||legacy.SavedAt>current.SavedAt))return legacy;
   }
  }catch{}
  return current;
 }
 void WriteLibrarySnapshot(LibrarySnapshot data){
  string file=LibraryCachePath(data.Scope),temp=file+"."+Guid.NewGuid().ToString("N")+".tmp";
  try{
   var bytes=JsonSerializer.SerializeToUtf8Bytes(data);
   if(bytes.Length>15*1024*1024)return;
   Directory.CreateDirectory(NativeAPI.Storage);
   var encrypted=System.Security.Cryptography.ProtectedData.Protect(bytes,null,
     System.Security.Cryptography.DataProtectionScope.CurrentUser);
   if(LocalFirstCache.Write(data.Scope,encrypted)){
    try{if(File.Exists(file))File.Delete(file);}catch{}
    return;
   }
   File.WriteAllBytes(temp,encrypted);
   File.Move(temp,file,true);
  }catch{}finally{try{if(File.Exists(temp))File.Delete(temp);}catch{}}
 }
 void InvalidateLibraryLoad(){
  searchCancellation?.Cancel();completedSearch.Clear();
  libraryLoadGeneration++;
  lastCatalogRefreshAt=-1;lastCatalogRefreshScope="";
 }
 void ClearLibraryData(){catalog=[];likeOrder=[];likes=[];playlists=[];shown=[];ClearSavedArtistView();Tracks.ItemsSource=shown;}
 async Task LoadAccount(){
  long generation=++libraryLoadGeneration;
  await Guard(async()=>{
   var client=api;
   bool CurrentLoad()=>generation==libraryLoadGeneration&&ReferenceEquals(client,api)&&!lifetime.IsCancellationRequested;
   var me=await client.Request("api/me");
   if(!CurrentLoad())return;
   client.Csrf=me.GetProperty("csrf").GetString()??"";
   string owner=me.GetProperty("user").ValueKind==JsonValueKind.Object?me.GetProperty("user").GetProperty("id").GetString()??"":"";
   if(account!=owner){StopDeviceSync();ClearLibraryData();lastCatalogRefreshAt=-1;lastCatalogRefreshScope="";}
   account=owner;client.SetDeviceAccount(owner);
   if(owner.Length==0){ClearLibraryData();Status.Text="Войди в аккаунт или открой офлайн-файлы";return;}
   try{await client.RegisterWindowsDevice();}
   catch{if(CurrentLoad()){ClearLibraryData();lastCatalogRefreshAt=-1;lastCatalogRefreshScope="";}throw;}
   if(!CurrentLoad()||account!=owner)return;
   EnsureDeviceSync();
   string scope=LibraryScope(owner);
   if(catalog.Count==0&&playlists.Count==0&&likes.Count==0){
    var saved=await Task.Run(()=>ReadLibrarySnapshot(scope));
    if(!CurrentLoad()||account!=owner)return;
    if(saved!=null&&saved.Tracks!=null&&saved.Likes!=null&&saved.Playlists!=null){
     catalog=saved.Tracks;likeOrder=saved.Likes;likes=likeOrder.ToHashSet();playlists=saved.Playlists;
     if(screen!="Поиск")Show(screen);
    }
   }
   bool fresh=catalog.Count>0&&lastCatalogRefreshScope==scope&&lastCatalogRefreshAt>=0&&
     Environment.TickCount64-lastCatalogRefreshAt<300000;
   var originalLikes=likeOrder;
   var tracksTask=fresh?Task.FromResult(default(JsonElement)):client.Request("api/tracks");
   var artistTask=SyncDesktopArtists();
   var nas=await client.ReadLibraryDelta(owner,lifetime.Token);
   if(!CurrentLoad()||account!=owner)return;
   var likesTask=nas==null?client.Request("api/likes"):Task.FromResult(default(JsonElement));
   var playlistsTask=nas==null?client.Request("api/playlists"):Task.FromResult(default(JsonElement));
   await Task.WhenAll(tracksTask,likesTask,playlistsTask,artistTask);
   if(!CurrentLoad()||account!=owner)return;
   if(!fresh){
    catalog=ParseTracks(await tracksTask);lastCatalogRefreshScope=scope;lastCatalogRefreshAt=Environment.TickCount64;
   }
   if(ReferenceEquals(originalLikes,likeOrder)){
    likeOrder=nas!=null?nas.Favorites.ToList():(await likesTask).GetProperty("ids").Deserialize<List<string>>()??[];likes=likeOrder.ToHashSet();
   }
   playlists=nas!=null?nas.Playlists.ToList():(await playlistsTask).GetProperty("playlists").Deserialize<List<Playlist>>()??[];
   Status.Text="";if(screen!="Поиск")Show(screen);
   var snapshot=new LibrarySnapshot(scope,DateTimeOffset.UtcNow,catalog.ToList(),likeOrder.ToList(),playlists.ToList());
   await Task.Run(()=>WriteLibrarySnapshot(snapshot));
  });
 }
 void Show(string next){if(backgroundOnly)LeaveBackgroundMode();CloseDesktopPanes();SetKaraoke(false);LyricsPanel.Visibility=Visibility.Collapsed;Cover.Visibility=Visibility.Visible;lyricsCancellation?.Cancel();searchCancellation?.Cancel();if(next!=screen)playlist="";screen=next;Dock.Visibility=Visibility.Visible;Home.Visibility=next=="Главная"?Visibility.Visible:Visibility.Collapsed;Library.Visibility=next=="Главная"?Visibility.Collapsed:Visibility.Visible;PlayerPage.Visibility=Visibility.Collapsed;Heading.Text=next;Ribbon.Visibility=Visibility.Visible;Ribbon.EdgeOnly=next!="Главная";Ribbon.Focused=false;LibraryEyebrow.Text=next=="Поиск"?"НАХОДИ НОВОЕ":"ТВОЯ МУЗЫКА";EmptyStateTitle.Text=next=="Поиск"?"Найди свою музыку":next=="Офлайн"?"Музыка всегда с тобой":"Твоя музыка будет здесь";EmptyStateBody.Text=next=="Поиск"?"Введи название трека или имя исполнителя":next=="Офлайн"?"Скачай треки или добавь файлы с компьютера":"Добавляй любимые треки и возвращайся к ним";SearchOptions.Visibility=SearchBox.Visibility=next=="Поиск"?Visibility.Visible:Visibility.Collapsed;CollectionActions.Visibility=next=="Поиск"?Visibility.Collapsed:Visibility.Visible;if(next=="Поиск"){SearchBox.Focus();shown=[];if(SearchBox.Text.Trim().Length>0)SearchChanged(SearchBox,null!);}else if(next=="Медиатека"){shown=[];}else if(next=="Избранное"){shown=catalog.Where(t=>likes.Contains(t.id)).ToList();if(premiumSortAllowed&&favoriteOrder=="title")shown=shown.OrderBy(t=>t.title,StringComparer.CurrentCultureIgnoreCase).ToList();else if(premiumSortAllowed&&favoriteOrder=="artist")shown=shown.OrderBy(t=>t.artist,StringComparer.CurrentCultureIgnoreCase).ToList();else{var rank=OrderedIds(likeOrder,"favorites",true).Select((id,i)=>(id,i)).ToDictionary(t=>t.id,t=>t.i);shown=shown.OrderBy(t=>rank.GetValueOrDefault(t.id,int.MaxValue)).ToList();}}else if(next=="Офлайн"){shown=[];_=LoadOfflineTracksAsync();}Tracks.ItemsSource=shown;AfterDesktopNavigation(next);if(next=="Главная"){DesktopRecentTracks.Children.Clear();DesktopRecentSection.Visibility=Visibility.Collapsed;_=RefreshDesktopRecent();}}
 async Task LoadOfflineTracksAsync(){try{
  var local=await Task.Run(ReadOffline);
  if(screen!="Офлайн")return;
  shown=local;Tracks.ItemsSource=local;
 }catch(Exception ex){if(screen=="Офлайн")Status.Text="Не удалось открыть офлайн-файлы: "+ex.Message;}}
 void SearchClick(object sender,RoutedEventArgs e)=>Show("Поиск");
 readonly Dictionary<string,(long Timestamp,List<Track> Tracks)> completedSearch=new();
 async void SearchChanged(object sender,TextChangedEventArgs e){
  if(screen!="Поиск")return;
  searchCancellation?.Cancel();searchCancellation=new();
  var cancellation=searchCancellation.Token;string query=SearchBox.Text.Trim();
  if(query.Length<2){shown=[];Tracks.ItemsSource=shown;Status.Text="";return;}
  string owner=account,provider=searchProvider,scope=LibraryScope(owner)+"|"+provider+"|"+query.ToUpperInvariant();
  var client=api;var source=catalog;
  bool CurrentSearch()=>!cancellation.IsCancellationRequested&&screen=="Поиск"&&account==owner&&ReferenceEquals(client,api)&&searchProvider==provider;
  await Guard(async()=>{
   await Task.Delay(250,cancellation);
   var local=await Task.Run(()=>source.Where(t=>SearchProviderMatches(t)&&(t.title+" "+t.artist).Contains(query,StringComparison.OrdinalIgnoreCase)).ToList(),cancellation);
   if(!CurrentSearch())return;
   if(completedSearch.TryGetValue(scope,out var cached)&&Environment.TickCount64-cached.Timestamp<600000&&cached.Tracks.Count>0){
    shown=local.Concat(cached.Tracks).DistinctBy(t=>t.id).ToList();Tracks.ItemsSource=shown;Status.Text="";return;
   }
   shown=local;Tracks.ItemsSource=shown;Status.Text="Ищем полные версии…";
   for(int i=0;i<30;i++){
    var result=await client.Request("api/tracks?q="+Uri.EscapeDataString(query)+(provider=="all"?"":"&provider="+provider),cancellation:cancellation);
    if(!CurrentSearch())return;
    var latest=await Task.Run(()=>local.Concat(ParseTracks(result).Where(SearchProviderMatches)).DistinctBy(t=>t.id).ToList(),cancellation);
    if(!CurrentSearch())return;
    if(latest.Count!=shown.Count||!latest.Select(t=>(t.id,t.title,t.artist,t.Explicit)).SequenceEqual(shown.Select(t=>(t.id,t.title,t.artist,t.Explicit)))){
     shown=latest;Tracks.ItemsSource=shown;
    }
    Status.Text=result.TryGetProperty("search_message",out var message)?message.GetString():"";
    if(!result.TryGetProperty("search_pending",out var pending)||!pending.GetBoolean()){
     if(completedSearch.Count>=64)completedSearch.Remove(completedSearch.MinBy(pair=>pair.Value.Timestamp).Key);
     completedSearch[scope]=(Environment.TickCount64,latest);
     break;
    }
    await Task.Delay(2000,cancellation);
   }
  });
 }

 async Task SortFavorites(){
  await Guard(async()=>{
   var status=await api.Request("api/premium/me");
   premiumSortAllowed=status.TryGetProperty("premium",out var premium)&&premium.GetBoolean();
   if(!premiumSortAllowed){Status.Text="Сортировка доступна с Nightwell Premium";return;}
   var menu=new ContextMenu();
   foreach(var option in new[]{("Недавние","recent"),("По названию","title"),("По исполнителю","artist")}){
    var item=new MenuItem{Header=option.Item1};string selected=option.Item2;
    item.Click+=(_,_)=>{favoriteOrder=selected;Show("Избранное");};
    menu.Items.Add(item);
   }
   menu.PlacementTarget=this;menu.IsOpen=true;
  });
 }
 void NativeTransfer(){
  if(account.Length==0){Login();return;}
  var client=api;var owner=account;
  var lifetime=new CancellationTokenSource();
  bool Current()=>!lifetime.IsCancellationRequested&&ReferenceEquals(client,api)&&owner==account;
  var panel=new StackPanel();
  var window=Sheet("Перенести музыку",panel,680,false);
  window.Closed+=(_,_)=>lifetime.Cancel();
  panel.Children.Add(Label("Локальный перенос музыки"));
  panel.Children.Add(new TextBlock{Text="Каталог и поиск на компьютере. Сервер сохраняет готовый плейлист одним запросом.",TextWrapping=TextWrapping.Wrap,Margin=new Thickness(0,4,0,12)});
  var name=new TextBox{Text="Перенос музыки",MaxLength=80,Padding=new Thickness(10)};panel.Children.Add(name);
  panel.Children.Add(Label("Точность поиска"));
  var mode=new ComboBox{ItemsSource=new[]{"Точный","Умный","Максимальный"},SelectedIndex=1};panel.Children.Add(mode);
  var choose=new Button{Content="Открыть JSON, CSV или TXT",Margin=new Thickness(0,12,0,8),Padding=new Thickness(8)};
  var input=new TextBox{AcceptsReturn=true,VerticalContentAlignment=VerticalAlignment.Top,TextWrapping=TextWrapping.Wrap,VerticalScrollBarVisibility=ScrollBarVisibility.Auto,Height=130};
  choose.Click+=(_,_)=>{try{var selected=NightwellChrome.PickFiles(window,false,".json",".csv",".txt");if(selected.Length>0){var file=new FileInfo(selected[0]);if(file.Length>1024*1024){NightwellChrome.Confirm(window,"Максимальный размер файла 1 МБ",false);return;}input.Text=File.ReadAllText(file.FullName);}}catch(Exception ex){NightwellChrome.Confirm(window,ex.Message,false);}};
  panel.Children.Add(choose);panel.Children.Add(input);
  var progress=new TextBlock{Foreground=Brushes.White,Margin=new Thickness(0,14,0,12),TextWrapping=TextWrapping.Wrap};panel.Children.Add(progress);
  var start=new Button{Content="Найти треки",Padding=new Thickness(12)};panel.Children.Add(start);
  var external=new Button{Content="Поиск в источниках (до 10 треков)",Margin=new Thickness(0,8,0,0),IsEnabled=false};panel.Children.Add(external);
  var report=new Button{Content="Скопировать ненайденные",Margin=new Thickness(0,8,0,0),IsEnabled=false};panel.Children.Add(report);
  List<TransferV2.Match> matches=new();string requestId=Guid.NewGuid().ToString();string? saveName=null;string[]? saveIds=null;bool committed=false;
  string selectedMode="balanced";
  void Update(){
   int found=matches.Count(x=>x.Found!=null);
   progress.Text=$"Найдено: {found} из {matches.Count}. Не найдено или сомнительно: {matches.Count-found}.";
   start.Content="Добавить найденные треки";start.IsEnabled=found>0;
   external.IsEnabled=matches.Any(x=>x.Found==null&&!x.Ambiguous);
   report.IsEnabled=found<matches.Count;
  }
  report.Click+=(_,_)=>{Clipboard.SetText(string.Join("\n",matches.Where(x=>x.Found==null).Select(x=>x.Original.Artist+" — "+x.Original.Title+" ("+x.Reason+")")));};
  external.Click+=async(_,_)=>{
   external.IsEnabled=false;start.IsEnabled=false;
   try{
    int count=0;
    for(int i=0;i<matches.Count&&count<10;i++){
     if(!Current())return;
     var row=matches[i];if(row.Found!=null||row.Ambiguous)continue;count++;
     progress.Text=$"Дополнительный поиск: {count}/10";
     var candidates=new Dictionary<string,TransferRecord>();bool incomplete=false;
     foreach(var q in LocalTransferInput.SearchQueries(row.Original).Take(2)){
      try{
       var response=await client.Request("api/tracks?q="+Uri.EscapeDataString(q),cancellation:lifetime.Token);
       if(response.TryGetProperty("search_pending",out var pending)&&pending.ValueKind==JsonValueKind.True){incomplete=true;continue;}
       if(response.TryGetProperty("tracks",out var arr)&&arr.ValueKind==JsonValueKind.Array)
        foreach(var item in arr.Deserialize<List<TransferRecord>>()??new())if(!string.IsNullOrEmpty(item.id))candidates[item.id]=item;
      }catch(OperationCanceledException){throw;}catch{incomplete=true;}
     }
     if(!incomplete&&candidates.Count>0){
      var found=await Task.Run(()=>TransferV2.MatchAll(new(){row.Original},candidates.Values.ToList(),selectedMode,lifetime.Token),lifetime.Token);
      matches[i]=found[0];
     }
    }
    if(Current())Update();
   }catch(Exception ex){if(Current()){Update();progress.Text=ex.Message;}}
  };
  start.Click+=async(_,_)=>{
   if(!Current()||committed)return;start.IsEnabled=false;external.IsEnabled=false;
   try{
    if(matches.Count==0){
     var raw=input.Text;selectedMode=new[]{"safe","balanced","wide"}[Math.Clamp(mode.SelectedIndex,0,2)];
     progress.Text="Обновляем локальный каталог…";
     var originals=await Task.Run(()=>LocalTransferInput.Parse(raw),lifetime.Token);
     var index=await TransferV2.Catalog(client,owner,lifetime.Token);
     if(!Current())return;progress.Text="Сопоставляем на компьютере…";
     matches=await Task.Run(()=>TransferV2.MatchAll(originals,index,selectedMode,lifetime.Token),lifetime.Token);
     if(!Current())return;choose.IsEnabled=false;input.IsReadOnly=true;mode.IsEnabled=false;Update();return;
    }
    saveName??=name.Text.Trim();
    if(saveName.Length==0||saveName.Length>80){saveName=null;throw new IOException("Укажи название плейлиста.");}
    saveIds??=matches.Where(x=>x.Found!=null).Select(x=>x.Found!.id).Distinct().ToArray();
    name.IsReadOnly=true;progress.Text="Сохраняем плейлист одним запросом…";
    var result=await client.Request("api/v2/transfer/commit","POST",new{name=saveName,request_id=requestId,track_ids=saveIds},lifetime.Token);
    if(!Current())return;
    committed=true;
    int saved=result.GetProperty("saved").GetInt32(),rejected=result.GetProperty("rejected").GetArrayLength();
    progress.Text=$"Плейлист готов. Добавлено: {saved}. Недоступно: {rejected}.";
    var id=result.GetProperty("id").GetString()??"";
    if(id.Length>0&&!playlists.Any(p=>p.id==id)){playlists.Add(new Playlist{id=id,name=saveName});if(screen=="Плейлисты")Show(screen);}
    start.Content="Готово";
   }catch(OperationCanceledException){}catch(Exception ex){if(Current()){progress.Text=ex.Message;start.IsEnabled=true;if(saveIds==null)external.IsEnabled=matches.Any(x=>x.Found==null&&!x.Ambiguous);}}
  };
  window.Show();
 }

 void MenuClick(object sender,RoutedEventArgs e){if(ActualWidth<1040)OpenCompactNavigationMenu();else ToggleDesktopSidebar();}
 async void WaveClick(object sender,RoutedEventArgs e)=>await NewWave();
 async Task NewWave(){
  if(mixing)return;
  if(account.Length==0||!System.Net.NetworkInformation.NetworkInterface.GetIsNetworkAvailable()){if(await StartOfflineRhythm(false))return;if(account.Length==0&&!holidayEnabled)Login();return;}
  mixing=true;
  HomeWaveButton.IsEnabled=false;
  HomeWaveButton.Content="Подбираем…";
  HomeWaveNote.Text="Подбираем…";
  HomeWaveNote.Visibility=Visibility.Visible;
  try{
   var warmed=TakePreparedRhythm();
   if(holidayEnabled){var festive=warmed is {Count:>0}?warmed:await SeasonalTracks(new[]{currentID},true);if(festive.Count==0){HomeWaveNote.Text="Новогодние треки пока не найдены.";return;}ResetOfflineRhythm();holidayWaveActive=true;ClearSmartRepeat();queue=festive;index=0;wave=true;TakePlaybackHere();PlayCurrent();HomeWaveNote.Visibility=Visibility.Collapsed;return;}
   var exclude=mixRecent.Concat(queue.Take(8).Select(t=>t.id)).Append(currentID)
     .Where(id=>id.Length>0).Distinct().TakeLast(200);
   string nonce=Guid.NewGuid().ToString("N");
   var next=warmed??new List<Track>();
   if(next.Count==0){var response=await api.Request(WaveRoute+"?mix="+nonce+WaveQuery+
      "&exclude="+Uri.EscapeDataString(string.Join(',',exclude)));
      next=ParseTracks(response).Where(t=>t.id!=currentID&&!hiddenTracks.Contains(t.id)).ToList();}
   if(next.Count==0 && currentID.Length>0){
    var response=await api.Request(WaveRoute+"?mix="+nonce+WaveQuery+
       "&exclude="+Uri.EscapeDataString(currentID));
    next=ParseTracks(response).Where(t=>t.id!=currentID).ToList();
   }
   if(next.Count==0){
    HomeWaveNote.Text="Новых треков пока нет. Попробуй чуть позже.";
    HomeWaveNote.Visibility=Visibility.Visible;
    return;
   }
   ResetOfflineRhythm();holidayWaveActive=false;ClearSmartRepeat();queue=next;index=0;wave=true;TakePlaybackHere();PlayCurrent();HomeWaveNote.Visibility=Visibility.Collapsed;
  }catch(Exception ex){
   HomeWaveNote.Text=ex.Message;
   HomeWaveNote.Visibility=Visibility.Visible;
  }finally{
   mixing=false;
   HomeWaveButton.Content="Новая подборка";
   HomeWaveButton.IsEnabled=true;
  }
 }

 void VolumeChanged(object sender,RoutedPropertyChangedEventArgs<double> e){
    if(!volumeSettingReady || player==null || sender is not Slider slider)return;
    userVolume=Math.Clamp(slider.Value/100.0,0,1);
    if(!ReferenceEquals(slider,VolumeSlider))VolumeSlider.Value=userVolume*100;
    if(!ReferenceEquals(slider,FullVolumeSlider))FullVolumeSlider.Value=userVolume*100;
    MiniVolumeValue.Text=FullVolumeValue.Text=Math.Round(userVolume*100).ToString("0")+"%";
    ScheduleVolumeUpdate();
    SaveSettings();
 }

 async void ToggleClick(object sender,RoutedEventArgs e){if(ReferenceEquals(sender,HomePlay)&&homeHoldConsumed){homeHoldConsumed=false;return;}if(Current==null){await NewWave();return;}if(roomCode.Length>0){await Guard(()=>RoomCommand(audioPlaying?"pause":"play"));return;}TakePlaybackHere();await ToggleWithFade();}
 async void TrackDoubleClick(object sender,MouseButtonEventArgs e){if(e.ClickCount==1&&DesktopMotion.ClickedItem(Tracks,e.OriginalSource) is Track t){if(roomCode.Length>0){await Guard(()=>RoomCommand("track",t.id));return;}ClearSmartRepeat();ResetOfflineRhythm();holidayWaveActive=false;TakePlaybackHere();queue=shown.ToList();index=queue.FindIndex(v=>v.id==t.id);wave=false;PlayCurrent();}}
 void PlayCurrent(){ResetTransportRamp();nextCancellation?.Cancel();var t=Current;if(t==null)return;pausedAtMs=0;var local=LocalAudioPath(t);if(local==null&&account.Length==0){Login();return;}string path=local??StreamPath(t);var sound=EqualizerFor(t.id);_=AudioCommand(()=>{ApplyEqualizer(player,sound);using var media=new Media(vlc,path,local==null?FromType.FromLocation:FromType.FromPath);player.Play(media);});lyricsCancellation?.Cancel();currentLyrics=null;lyricsID="";renderedLyric=int.MinValue;currentID=t.id;ActiveArtwork=null;PlayingTrackId=t.id;UpdatePlaybackChrome();mixRecent.Enqueue(t.id);while(mixRecent.Count>120)mixRecent.Dequeue();MiniTitle.Text=FullTitle.Text=t.title;MiniTitleExplicit.Visibility=FullTitleExplicit.Visibility=t.Explicit==true?Visibility.Visible:Visibility.Collapsed;MiniArtist.Text=FullArtist.Text=t.artist;LyricsText.Text="";RefreshLyricsAfterTrackChange(t);if(Uri.TryCreate(api.Origin,t.cover_url??("api/covers/"+t.id),out var coverURI)&&coverURI.Scheme=="https")_=LoadCover(coverURI,t.id);else {Cover.Source=MiniCover.Source=null;SetDesktopArtworkGradient(null);}RecordTrackStart();if(!IsDesignPreview){DesktopMotion.Reveal(MiniTitle,200);DesktopMotion.Reveal(FullTitle,220);}}
 // Make an iPhone-like 6x6 artwork colour map, off the UI thread.
 static BitmapSource ArtworkAmbient(BitmapSource source){
  const int size=6;
  var converted=new FormatConvertedBitmap(source,PixelFormats.Bgra32,null,0);
  int w=converted.PixelWidth,h=converted.PixelHeight,stride=checked(w*4);
  var pixels=new byte[checked(stride*h)];converted.CopyPixels(pixels,stride,0);
  var sums=new long[size*size*3];var counts=new int[size*size];
  for(int y=0;y<h;y++)for(int x=0;x<w;x++){
   int cell=Math.Min(size-1,y*size/h)*size+Math.Min(size-1,x*size/w);
   int p=y*stride+x*4;counts[cell]++;
   sums[cell*3]+=pixels[p];sums[cell*3+1]+=pixels[p+1];sums[cell*3+2]+=pixels[p+2];
  }
  var grid=new byte[size*size*4];
  for(int i=0;i<size*size;i++){
   int d=i*4,n=Math.Max(1,counts[i]);
   grid[d]=(byte)(sums[i*3]/n);grid[d+1]=(byte)(sums[i*3+1]/n);grid[d+2]=(byte)(sums[i*3+2]/n);grid[d+3]=255;
  }
  var palette=BitmapSource.Create(size,size,96,96,PixelFormats.Bgra32,null,grid,size*4);
  palette.Freeze();return palette;
 }
 void SetPlayerAmbient(BitmapSource? palette){
  var fade=TimeSpan.FromMilliseconds(850);
  var ease=new QuadraticEase{EasingMode=EasingMode.EaseInOut};
  if(palette==null){
   PlayerAmbientA.BeginAnimation(OpacityProperty,new DoubleAnimation(0,TimeSpan.FromMilliseconds(330)));
   PlayerAmbientB.BeginAnimation(OpacityProperty,new DoubleAnimation(0,TimeSpan.FromMilliseconds(330)));
   playerAmbientAVisible=false;
   return;
  }
  bool nextA=!playerAmbientAVisible;
  var incoming=nextA?PlayerAmbientA:PlayerAmbientB;
  var outgoing=nextA?PlayerAmbientB:PlayerAmbientA;
  incoming.BeginAnimation(OpacityProperty,null);
  incoming.Opacity=0;
  incoming.Source=palette;
  incoming.BeginAnimation(OpacityProperty,new DoubleAnimation(0,.92,fade){EasingFunction=ease});
  outgoing.BeginAnimation(OpacityProperty,new DoubleAnimation(0,fade){EasingFunction=ease});
  playerAmbientAVisible=nextA;
 }
 async Task LoadCover(Uri uri,string id){
  try{
   var bytes=await (uri.Authority==api.Origin.Authority?api.HTTP:artworkHTTP).GetByteArrayAsync(uri,lifetime.Token);
   if(bytes.Length>5*1024*1024||currentID!=id)return;
   var result=await Task.Run(()=>{
    using var stream=new MemoryStream(bytes);
    var bitmap=new BitmapImage();
    bitmap.BeginInit();bitmap.CacheOption=BitmapCacheOption.OnLoad;
    bitmap.DecodePixelWidth=650;bitmap.StreamSource=stream;
    bitmap.EndInit();bitmap.Freeze();
    return (cover:bitmap,colors:ArtworkPalette(bitmap));
   },lifetime.Token);
   if(currentID!=id||lifetime.IsCancellationRequested)return;
   Cover.Source=MiniCover.Source=ActiveArtwork=result.cover;if(!IsDesignPreview){DesktopMotion.Reveal(Cover,300);DesktopMotion.Reveal(MiniCover,250);}
   Ribbon.SetPalette(result.colors.Item1,result.colors.Item2);
   SetDesktopArtworkGradient(result.cover);
  }catch(OperationCanceledException){}catch{
   if(currentID==id)SetDesktopArtworkGradient(null);
  }
 }
 async void NextClick(object sender,RoutedEventArgs e){if(nextRequestBusy)return;ClearSmartRepeat();ResetTransportRamp();nextRequestBusy=true;try{await Guard(SafeNext);}finally{nextRequestBusy=false;}}
 async void PreviousClick(object sender,RoutedEventArgs e){ClearSmartRepeat();ResetTransportRamp();if(roomCode.Length>0){await Guard(()=>RoomCommand("previous"));return;}if(Current==null)return;long now=Environment.TickCount64;if(audioTime>3000&&!(previousID==currentID&&now-lastPrevious<3000)){lastPrevious=now;previousID=currentID;_=AudioCommand(()=>player.Time=0);return;}previousID="";index=(index-1+queue.Count)%queue.Count;PlayCurrent();}
 void Advance(){if(nextPreparing||queue.Count==0)return;if(ConsumeSmartRepeat()||repeat==2){PlayCurrent();return;}if(offlineRhythm&&index+1>=queue.Count){index=0;PlayCurrent();return;}if(wave&&index+1>=queue.Count){_=Refill(true);return;}if(shuffle&&queue.Count>1)index=(index+Random.Shared.Next(1,queue.Count))%queue.Count;else if(index+1<queue.Count)index++;else if(repeat==1)index=0;else return;PlayCurrent();}
 long lastRefillAt;
 async Task Refill(bool advanceIfWaiting=false){if(!advanceIfWaiting&&Environment.TickCount64-lastRefillAt<6000)return;if(refilling||!wave||offlineRhythm||(account.Length==0&&!holidayWaveActive))return;refilling=true;lastRefillAt=Environment.TickCount64;var expectedQueue=queue;await Guard(async()=>{if(holidayWaveActive){var festiveFresh=await SeasonalTracks(queue.Select(t=>t.id),false);if(!ReferenceEquals(queue,expectedQueue)||!wave||offlineRhythm)return;queue.AddRange(festiveFresh);if(advanceIfWaiting&&!nextPreparing&&index+1<queue.Count){index++;PlayCurrent();}else if(festiveFresh.Count==0)Status.Text="Новые новогодние треки пока не найдены.";return;}var exclude=string.Join(',',queue.TakeLast(150).Select(t=>t.id));var value=await api.Request(WaveRoute+"?"+WaveQuery.TrimStart('&')+"&exclude="+Uri.EscapeDataString(exclude));var ids=queue.Select(t=>t.id).ToHashSet();var fresh=ParseTracks(value).Where(t=>!ids.Contains(t.id)).ToList();if(!ReferenceEquals(queue,expectedQueue)||!wave||offlineRhythm)return;queue.AddRange(fresh);if(advanceIfWaiting&&!nextPreparing&&index+1<queue.Count){index++;PlayCurrent();}});refilling=false;}
 async void Tick(){
  if(Current==null||sampleBusy || !await audioGate.WaitAsync(0))return;
  sampleBusy=true;
  try {
   // A playback switch, seek, and timer sample cannot enter native VLC together.
   var sample=await Task.Run(()=>{
    var active=player;
    return (IsPlaying:active.IsPlaying,Time:active.Time,Length:active.Length);
   },lifetime.Token);
   audioPlaying=sample.IsPlaying;audioTime=sample.Time;audioLength=sample.Length;
  }catch(OperationCanceledException){}catch{}
  finally{audioGate.Release();sampleBusy=false;}
  if(!lifetime.IsCancellationRequested)RefreshPlaybackUI();
 }
 void RefreshPlaybackUI(){
  if(Environment.TickCount64-savedAt>15000){savedAt=Environment.TickCount64;QueueSavePlayback();}
  if(pendingSeek.HasValue&&audioLength>0){
    var target=(long)(Math.Clamp(pendingSeek.Value,0,Math.Max(0,audioLength/1000.0-.2))*1000);
    _=AudioCommand(()=>player.Time=target);pausedAtMs=target;pendingSeek=null;
    if(restorePaused){restorePaused=false;_=AudioCommand(()=>{player.SetPause(true);player.Mute=false;});}
  }
  bool playing=audioPlaying;
  long positionMs=Math.Max(0,audioTime);
  if(playing&&positionMs>0)pausedAtMs=positionMs;
  if(!playing&&positionMs==0&&pausedAtMs>0&&audioLength>0)positionMs=pausedAtMs;
  double duration=Math.Max(1,audioLength/1000.0),position=positionMs/1000.0;
  SyncLyrics();
  SetHeartVector(likes.Contains(currentID));
  MiniProgress.Width=Math.Max(0,Dock.ActualWidth-32)*Math.Clamp(positionMs/(double)Math.Max(1,audioLength),0,1);
  SetPlayVector(MiniPlay,playing);SetPlayVector(HomePlay,playing);SetPlayVector(FullPlay,playing);
  UpdatePlaybackChrome();
  if(!scrubbing){FullSeek.Maximum=duration;FullSeek.Value=Math.Min(duration,position);}
  FullTime.Text=Time(position);FullRemaining.Text="−"+Time(Math.Max(0,duration-position));
  UpdateDesktopSeek(position,duration);
  ScheduleVolumeUpdate();
  if(wave&&queue.Count-index<8&&!refilling)_=Refill();
  _=PrepareRhythm();
  UpdateListening();
  if(playing&&audioTime>400&&Environment.TickCount64-lastPrefetch>12000){lastPrefetch=Environment.TickCount64;_=Prefetch();}
 }
 string Time(double s)=>$"{(int)s/60}:{(int)s%60:00}";
 void SeekStart(object sender,MouseButtonEventArgs e)=>scrubbing=true;
 async void SeekEnd(object sender,MouseButtonEventArgs e){scrubbing=false;await CommitDesktopSeek(FullSeek.Value);}
 void ShuffleClick(object sender,RoutedEventArgs e){shuffle=!shuffle;Status.Text=shuffle?"Перемешивание включено":"Перемешивание выключено";UpdatePlaybackChrome();}
 void RepeatClick(object sender,RoutedEventArgs e){if(repeatHoldConsumed){repeatHoldConsumed=false;return;}ClearSmartRepeat();repeat=(repeat+1)%3;Status.Text=new[]{"Повтор выключен","Повтор очереди","Повтор трека"}[repeat];UpdatePlaybackChrome();}
 void OpenPlayerClick(object sender,MouseButtonEventArgs e){if(Current==null)return;CloseDesktopPanes();Home.Visibility=Library.Visibility=Dock.Visibility=Visibility.Collapsed;PlayerPage.Visibility=Visibility.Visible;Ribbon.Visibility=Visibility.Visible;Ribbon.EdgeOnly=false;Ribbon.Focused=true;}
 void ClosePlayerClick(object sender,RoutedEventArgs e)=>ReturnFromDesktopPlayer();
 void CurrentMenuClick(object sender,RoutedEventArgs e){if(Current!=null)TrackMenu(Current,(UIElement)sender);}
 void TrackMenuClick(object sender,RoutedEventArgs e){if(sender is Button b&&b.Tag is Track t)TrackMenu(t,b);}
 void TrackMenu(Track t,UIElement owner){
  var menu=new ContextMenu();
  void Add(string icon,string label,Func<Task> run)=>AddDesktopMenuAction(menu,icon,label,()=>_=Guard(run));
  if(Current?.id!=t.id){Add("next","Воспроизвести следующим",()=>DesktopQueueTrack(t,true));Add("queue","Добавить в конец очереди",()=>DesktopQueueTrack(t,false));}
  Add("heart",likes.Contains(t.id)?"Убрать из избранного":"В избранное",()=>Like(t));
  var lists=new MenuItem{Header="Добавить в плейлист",Icon=NightwellIcons.Draw("playlist",18)};
  foreach(var entry in playlists){var item=new MenuItem{Header=entry.name,Icon=NightwellIcons.Draw("playlist",18)};item.Click+=async(_,_)=>await Guard(async()=>{await api.Request("api/playlists/"+entry.id+"/tracks/"+t.id,"POST");});lists.Items.Add(item);}
  if(lists.Items.Count==0)lists.Items.Add(new MenuItem{Header="Нет плейлистов",IsEnabled=false});menu.Items.Add(lists);
  if(LocalAudioPath(t)!=null)Add("download","Удалить загрузку",()=>RemoveDownload(t));else Add("download","Скачать",()=>Download([t]));
  Add("upload","Поделиться",()=>{Clipboard.SetText(new Uri(api.Origin,"track/"+t.id).AbsoluteUri);Status.Text="Ссылка скопирована";return Task.CompletedTask;});
  menu.Items.Add(new Separator());
  Add("lyrics","Текст песни",()=>Current?.id==t.id?Lyrics(t):PreviewTrackLyrics(t));Add("user","Открыть исполнителя",()=>ArtistProfile(t.artist));
  if(screen=="Избранное"||playlist.Length>0)Add("repeat","Заменить версию трека",()=>ReplaceTrackDialog(t));
  if(Current?.id==t.id){Add("sliders","Качество звука",()=>{QualityMenu(owner);return Task.CompletedTask;});AddDesktopMenuAction(menu,"together","Слушать вместе",TogetherWindow);}
  Add("close","Больше не предлагать",()=>{hiddenTracks.Add(t.id);SaveMobileSettings();return Task.CompletedTask;});
  OpenDesktopMenu(menu,owner);
 }
 async void LikeClick(object sender,RoutedEventArgs e){if(Current!=null)await Guard(()=>Like(Current));}
 async Task Like(Track t){
  if(account.Length==0){Login();return;}
  bool remove=likes.Contains(t.id);
  await api.Request("api/likes/"+t.id,remove?"DELETE":"POST");
  var result=await api.Request("api/likes");
  likeOrder=result.GetProperty("ids").Deserialize<List<string>>()??[];
  likes=likeOrder.ToHashSet();
  if(!remove&&autoDownload)_=Download([t]);
  UpdatePlaybackChrome();
  if(screen=="Избранное")Show("Избранное");
 }
 async Task Lyrics(Track t){
  if(PlayerPage.Visibility!=Visibility.Visible)CloseDesktopPanes();lyricsManualScrollUntil=0;Home.Visibility=Library.Visibility=Dock.Visibility=Visibility.Collapsed;PlayerPage.Visibility=LyricsPanel.Visibility=Visibility.Visible;Ribbon.Visibility=Visibility.Visible;Ribbon.EdgeOnly=false;Ribbon.Focused=true;Cover.Visibility=Visibility.Collapsed;
  if(lyricsID==t.id&&currentLyrics.HasValue){SyncLyrics();if(DateTime.UtcNow-lyricsFetchedAt<TimeSpan.FromMinutes(2))return;}
  lyricsCancellation?.Cancel();lyricsCancellation=new();var token=lyricsCancellation.Token;lyricsID=t.id;currentLyrics=null;renderedLyric=int.MinValue;LyricsTimingLabel.Text="Загрузка текста";LyricsText.Text="Ищем подходящий текст…";
  string folder=Path.Combine(NativeAPI.Storage,"lyrics");Directory.CreateDirectory(folder);string cache=Path.Combine(folder,t.id+".json");
  try{
   if(File.Exists(cache)){try{var cached=JsonDocument.Parse(await File.ReadAllTextAsync(cache,token)).RootElement.Clone();if(cached.TryGetProperty("status",out var st)&&st.GetString()=="found"){currentLyrics=cached;SyncLyrics();}}catch(OperationCanceledException){throw;}catch{}}
   for(int round=0;round<20;round++){
    var result=await api.Request("api/lyrics/"+t.id,cancellation:token);if(currentID!=t.id)return;
    string status=result.TryGetProperty("status",out var state)?state.GetString()??"":"";
    if(status is "loading" or "pending" or "unavailable"){double delay=result.TryGetProperty("retry_after",out var retry)?retry.GetDouble():3;await Task.Delay(TimeSpan.FromSeconds(Math.Clamp(delay,2,60)),token);continue;}
    currentLyrics=result;lyricsFetchedAt=DateTime.UtcNow;karaokeKey="";renderedLyric=int.MinValue;SyncLyrics();if(status is "found" or "instrumental")await File.WriteAllTextAsync(cache,result.GetRawText(),token);return;
   }
   if(!currentLyrics.HasValue){LyricsText.Text="Поиск текста временно недоступен. Открой текст ещё раз чуть позже.";lyricsID="";}
  }catch(OperationCanceledException){}catch{if(currentID==t.id&&!currentLyrics.HasValue){lyricsID="";LyricsTimingLabel.Text="Текст недоступен";LyricsText.Text="Не удалось загрузить текст. Повтори позже.";}}
 }
 void SyncLyrics(){
  if(!currentLyrics.HasValue||lyricsID!=currentID||!LyricsPanel.IsVisible)return;
  var result=currentLyrics.Value;
  if((syncLyrics||desktopKaraoke)&&result.TryGetProperty("synced",out var synced)&&synced.GetBoolean()&&result.TryGetProperty("lines",out var lines)){
   RenderDesktopKaraoke(lines,Math.Max(0,audioTime==0&&!audioPlaying?pausedAtMs:audioTime)/1000.0);
  }else{
   var plain=result.TryGetProperty("plain",out var raw)?raw.GetString()??"":"Текст пока не найден";
   LyricsTimingLabel.Text="Текст без синхронизации";
   if(karaokeRows.Count>0||lyricRuns.Count>0||LyricsText.Text!=plain){karaokeKey="";karaokeRows.Clear();lyricRunsKey="";lyricRuns.Clear();LyricsText.Text=plain;}
  }
 }
 void QueueClick(object sender,RoutedEventArgs e)=>ToggleDesktopQueue();
 Window QueueWindow(bool show=true){
  var panel=new StackPanel();panel.Children.Add(Label("Очередь воспроизведения"));
  panel.Children.Add(new TextBlock{Text=$"{queue.Count} треков",Foreground=(Brush)FindResource("SecondaryBrush"),Margin=new Thickness(0,0,0,16)});
  var list=new ListBox{ItemsSource=queue,ItemTemplate=Tracks.ItemTemplate,Height=400};
  panel.Children.Add(list);var window=Sheet("Очередь",panel,570,show);
  list.MouseLeftButtonUp+=async(_,e)=>{if(e.ClickCount==1&&DesktopMotion.ClickedItem(list,e.OriginalSource) is Track t){if(roomCode.Length>0)await Guard(()=>RoomCommand("track",t.id));else{index=queue.IndexOf(t);PlayCurrent();}}};
  return window;
 }
 void BackgroundClick(object sender,RoutedEventArgs e){Show("Главная");HideSidebarForBackground();backgroundOnly=true;Header.Visibility=Dock.Visibility=HomeControls.Visibility=HomeHeading.Visibility=Visibility.Collapsed;PlaybackBadge.Visibility=Status.Visibility=DesktopRecentSection.Visibility=Visibility.Collapsed;HeaderRow.Height=new GridLength(0);MouseDoubleClick-=RestoreBackground;MouseDoubleClick+=RestoreBackground;}
 void RestoreBackground(object sender,MouseButtonEventArgs e){LeaveBackgroundMode();Show("Главная");}
 void ShowPlaylists()=>Show("Плейлисты");
 void CollectionClick(object sender,RoutedEventArgs e){if(screen=="Плейлисты"){var directoryMenu=new ContextMenu();AddDesktopMenuAction(directoryMenu,"playlist","Создать плейлист",CreatePlaylistFromDirectory);AddDesktopMenuAction(directoryMenu,"upload","Перенести музыку",NativeTransfer);OpenDesktopMenu(directoryMenu,(UIElement)sender);return;}var menu=new ContextMenu();if(screen=="Избранное"){var sort=new MenuItem{Header="Сортировка · Premium"};sort.Click+=async(_,_)=>await SortFavorites();menu.Items.Add(sort);}var get=new MenuItem{Header="Скачать всё"};get.Click+=async(_,_)=>await Download(shown.ToList());menu.Items.Add(get);if(playlist.Length>0&&screen!="Избранное"&&screen!="Офлайн"){var publish=new MenuItem{Header="Опубликовать в поиске"};publish.Click+=async(_,_)=>await Guard(async()=>{await api.Request("api/community-playlists/publish","POST",new{playlist_id=playlist});Status.Text="Плейлист опубликован";});menu.Items.Add(publish);var unpublish=new MenuItem{Header="Снять с публикации"};unpublish.Click+=async(_,_)=>await Guard(async()=>{await api.Request("api/community-playlists/publish/"+playlist,"DELETE");Status.Text="Публикация снята";});menu.Items.Add(unpublish);}if(screen=="Офлайн"){var import=new MenuItem{Header="Добавить файлы"};import.Click+=(_,_)=>Import();menu.Items.Add(import);}else{var share=new MenuItem{Header="Поделиться"};share.Click+=async(_,_)=>await Guard(async()=>{var response=await api.Request("api/shares","POST",new{kind=screen=="Избранное"?"likes":"playlist",playlist_id=playlist});Clipboard.SetText(new Uri(api.Origin,response.GetProperty("path").GetString()!).AbsoluteUri);Status.Text="Ссылка скопирована";});menu.Items.Add(share);}OpenDesktopMenu(menu,(UIElement)sender);}
 string OfflineRoot=>Path.Combine(NativeAPI.Storage,"offline");
 string? LocalAudioPath(Track track) {
  if(track.id.Length==0||track.id.Any(c=>!char.IsLetterOrDigit(c)&&c!='_'&&c!='-'))return null;
  string? path=track.LocalPath;
  if(path==null)try{
   var meta=Path.Combine(OfflineRoot,track.id+".json");
   if(File.Exists(meta))path=JsonSerializer.Deserialize<Track>(File.ReadAllText(meta))?.LocalPath;
  }catch{}
  if(path==null||!File.Exists(path))return null;
  var full=Path.GetFullPath(path);
  var root=Path.GetFullPath(OfflineRoot)+Path.DirectorySeparatorChar;
  return full.StartsWith(root,StringComparison.OrdinalIgnoreCase)&&ValidAudio(full)?full:null;
 }
 Task RemoveDownload(Track t) {
  var audio=LocalAudioPath(t);
  if(audio==null){Status.Text="Загрузка уже удалена";return Task.CompletedTask;}
  var meta=Path.Combine(OfflineRoot,t.id+".json");
  if(File.Exists(meta))File.Delete(meta);
  if(File.Exists(audio))File.Delete(audio);
  MarkDownloaded(t.id,false);Status.Text="Загрузка удалена";
  if(screen=="Офлайн")Show("Офлайн");
  return Task.CompletedTask;
 }
 List<Track> ReadOffline(){Directory.CreateDirectory(OfflineRoot);var result=new List<Track>();foreach(var f in Directory.GetFiles(OfflineRoot,"*.json")){try{var t=JsonSerializer.Deserialize<Track>(File.ReadAllText(f));if(t?.LocalPath!=null&&File.Exists(t.LocalPath)&&ValidAudio(t.LocalPath))result.Add(t);}catch{}}return result;}
 async void Import(){var selectedFiles=NightwellChrome.PickFiles(this,true,".mp3",".m4a",".aac",".flac",".wav",".ogg");if(selectedFiles.Length==0)return;await Guard(async()=>{await Task.Run(()=>{Directory.CreateDirectory(OfflineRoot);foreach(var file in selectedFiles){string id="local_"+Guid.NewGuid().ToString("N"),target=Path.Combine(OfflineRoot,id+Path.GetExtension(file));File.Copy(file,target);var t=new Track{id=id,title=Path.GetFileNameWithoutExtension(file),artist="На этом устройстве",LocalPath=target};File.WriteAllText(Path.Combine(OfflineRoot,id+".json"),JsonSerializer.Serialize(t));}});await RefreshDownloadBadges();Show("Офлайн");});}
 async Task Download(List<Track> tracks){if(downloading)return;if(account.Length==0){Login();return;}downloading=true;Directory.CreateDirectory(OfflineRoot);int added=0,skip=0,failed=0;try{foreach(var t in tracks){if(LocalAudioPath(t)!=null){skip++;continue;}if(t.source=="audius"||t.id.StartsWith("audius_",StringComparison.OrdinalIgnoreCase)){failed++;continue;}Status.Text=$"Загрузка {added+skip+failed+1} / {tracks.Count}";try{bool ready=false;for(int attempt=0;attempt<100;attempt++){var preparation=await api.Request("api/offline-export/"+t.id);string state=preparation.GetProperty("status").GetString()??"";if(state=="ready"){ready=true;break;}if(state=="error")throw new IOException(preparation.GetProperty("error").GetString());await Task.Delay(3000);}if(!ready)throw new IOException("Подготовка аудио заняла слишком много времени");using var response=await api.HTTP.GetAsync("api/offline-export/"+t.id+"?download=true",System.Net.Http.HttpCompletionOption.ResponseHeadersRead);response.EnsureSuccessStatusCode();if(response.Content.Headers.ContentType?.MediaType?.Contains("json")==true)throw new IOException("Аудио ещё не готово. Повтори загрузку.");if(response.Content.Headers.ContentLength>32*1024*1024)throw new IOException("Слишком большой файл");string target=Path.Combine(OfflineRoot,t.id+".m4a");await using(var file=File.Create(target+".tmp")){await using var input=await response.Content.ReadAsStreamAsync();byte[] buffer=new byte[16384];int count;long size=0;while((count=await input.ReadAsync(buffer))>0){size+=count;if(size>32*1024*1024)throw new IOException("Слишком большой файл");await file.WriteAsync(buffer.AsMemory(0,count));}}if(!await Task.Run(()=>ValidAudio(target+".tmp")))throw new IOException("Сервер вернул повреждённое аудио");File.Move(target+".tmp",target,true);File.WriteAllText(Path.Combine(OfflineRoot,t.id+".json"),JsonSerializer.Serialize(t with{LocalPath=target}));MarkDownloaded(t.id,true);added++;}catch{failed++;}}Status.Text=failed==0?"Успешно загружено":$"Загрузка завершена · успешно: {added} · ошибок: {failed}";}finally{downloading=false;}}
 void Login(){
  var panel=new StackPanel();panel.Children.Add(Label("Войти в Nightwell"));
  panel.Children.Add(new TextBlock{Text="Твоя музыка на всех устройствах",Foreground=(Brush)FindResource("SecondaryBrush"),Margin=new Thickness(0,0,0,12)});
  panel.Children.Add(Label("Email"));var email=new TextBox{Tag="you@example.com"};panel.Children.Add(email);
  panel.Children.Add(Label("Пароль"));var password=new PasswordBox();panel.Children.Add(password);
  var codeLabel=Label("Код из письма");codeLabel.Visibility=Visibility.Collapsed;panel.Children.Add(codeLabel);
  var code=new TextBox{Visibility=Visibility.Collapsed,Tag="Введи код"};panel.Children.Add(code);
  var note=new TextBlock{TextWrapping=TextWrapping.Wrap,Foreground=(Brush)FindResource("SecondaryBrush"),FontSize=12,Margin=new Thickness(0,12,0,4)};panel.Children.Add(note);
  string challenge="",action="login";var window=Sheet("Войти в Nightwell",panel,580);
  var login=new Button{Content="Войти",Style=(Style)FindResource("PrimaryButton"),Margin=new Thickness(0,12,0,4)};
  var register=new Button{Content="Создать аккаунт",Style=(Style)FindResource("QuietButton")};var resend=new Button{Content="Отправить код ещё раз",Visibility=Visibility.Collapsed,Style=(Style)FindResource("QuietButton")};panel.Children.Add(login);panel.Children.Add(register);panel.Children.Add(resend);
  async Task Submit(bool create,bool repeatCode=false){login.IsEnabled=register.IsEnabled=resend.IsEnabled=false;try{
   if(challenge.Length==0)action=create?"register":"login";
   object body=challenge.Length==0?new{email=email.Text,password=password.Password,supports_email_codes=true}:repeatCode?new{challenge_id=challenge,resend=true}:new{challenge_id=challenge,code=code.Text.Trim()};
   var response=await api.Request("api/"+action,"POST",body);
   if(response.TryGetProperty("challenge",out var next)&&next.ValueKind==JsonValueKind.Object){challenge=next.GetProperty("id").GetString()!;code.Visibility=codeLabel.Visibility=resend.Visibility=Visibility.Visible;register.Visibility=Visibility.Collapsed;email.IsEnabled=password.IsEnabled=false;login.Content="Подтвердить код";note.Text="Введи код из письма";return;}
   if(response.TryGetProperty("csrf",out var csrf))api.Csrf=csrf.GetString()??"";window.Close();await LoadAccount();await InitializeMobileFeatures();
  }catch(Exception ex){note.Text=ex.Message;}finally{login.IsEnabled=register.IsEnabled=resend.IsEnabled=true;}}
  login.Click+=async(_,_)=>await Submit(false);register.Click+=async(_,_)=>await Submit(true);resend.Click+=async(_,_)=>await Submit(false,true);
 }
 Window Settings(bool show=true){
  var panel=new StackPanel();panel.Children.Add(Label("Настройки"));
  panel.Children.Add(new TextBlock{Text="Воспроизведение и твоя медиатека",Foreground=(Brush)FindResource("SecondaryBrush"),Margin=new Thickness(0,0,0,16)});
  var playback=new StackPanel();
  var label=Label($"Переход между треками · {transition:0.0} с");
  var slider=new Slider{Minimum=0,Maximum=5,Value=transition,TickFrequency=.1,IsSnapToTickEnabled=true,Margin=new Thickness(0,4,0,16)};
  slider.ValueChanged+=(_,_)=>{transition=slider.Value;label.Text=$"Переход между треками · {transition:0.0} с";SaveSettings();};playback.Children.Add(label);playback.Children.Add(slider);
  var loudLabel=Label($"Одинаковая громкость · {normalization}%");
  var loud=new Slider{Minimum=0,Maximum=100,Value=normalization,TickFrequency=10,IsSnapToTickEnabled=true,Margin=new Thickness(0,4,0,8)};
  loud.ValueChanged+=(_,_)=>{normalization=(int)loud.Value;loudLabel.Text=$"Одинаковая громкость · {normalization}%";SaveSettings();};playback.Children.Add(loudLabel);playback.Children.Add(loud);
  playback.Children.Add(new TextBlock{Text="Выравнивает тихие и громкие записи. Для применения перезапусти приложение.",TextWrapping=TextWrapping.Wrap,Foreground=(Brush)FindResource("SecondaryBrush"),FontSize=12,LineHeight=19,Margin=new Thickness(0,4,0,4)});
  AddCatalogExplicitPreference(playback);
  panel.Children.Add(SettingsCard(playback));
  panel.Children.Add(Label("ОФОРМЛЕНИЕ"));
  panel.Children.Add(SettingsCard(CreateVisualThemeSelector()));
  var library=new StackPanel();
  var downloadToggle=new CheckBox{Content="Автозагрузка избранного",IsChecked=autoDownload};downloadToggle.Click+=(_,_)=>{autoDownload=downloadToggle.IsChecked==true;SaveMobileSettings();};library.Children.Add(downloadToggle);
  var lyricsToggle=new CheckBox{Content="Текст в такт",IsChecked=syncLyrics};lyricsToggle.Click+=(_,_)=>{syncLyrics=lyricsToggle.IsChecked==true;renderedLyric=int.MinValue;SaveMobileSettings();};library.Children.Add(lyricsToggle);panel.Children.Add(SettingsCard(library));
  var window=Sheet("Настройки",panel,600,false);var done=new Button{Content="Готово",Style=(Style)FindResource("PrimaryButton"),MinWidth=112,HorizontalAlignment=HorizontalAlignment.Right,Margin=new Thickness(0,16,0,0)};done.Click+=(_,_)=>window.Close();panel.Children.Add(done);if(show)window.Show();return window;
 }
 Border SettingsCard(UIElement content)=>new(){Background=Brushes.Transparent,BorderBrush=Brushes.Transparent,BorderThickness=new Thickness(0),Padding=new Thickness(0,12,0,16),Margin=new Thickness(0,4,0,0),Child=content};
 CancellationTokenSource? settingsDebounce;
 void SaveSettings(){
  string data=JsonSerializer.Serialize(new{origin,transition,normalization,volume=userVolume});settingsDebounce?.Cancel();settingsDebounce=new();var token=settingsDebounce.Token;
  _=Task.Run(async()=>{try{await Task.Delay(300,token);await settingsGate.WaitAsync(token);try{Directory.CreateDirectory(NativeAPI.Storage);string file=Path.Combine(NativeAPI.Storage,"settings.json");await File.WriteAllTextAsync(file+".tmp",data,token);token.ThrowIfCancellationRequested();File.Move(file+".tmp",file,true);}finally{settingsGate.Release();}}catch(OperationCanceledException){}catch{}});
 }
 void Prompt(string title,string hint,Func<string,Task> run){
  var panel=new StackPanel();panel.Children.Add(Label(title));panel.Children.Add(Label(hint));var value=new TextBox();panel.Children.Add(value);
  var save=new Button{Content="Сохранить",Style=(Style)FindResource("PrimaryButton"),Margin=new Thickness(0,20,0,0)};panel.Children.Add(save);var window=Sheet(title,panel,310);
  save.Click+=async(_,_)=>{save.IsEnabled=false;try{await Guard(()=>run(value.Text));window.Close();}finally{save.IsEnabled=true;}};
 }

 void AddCatalogExplicitPreference(StackPanel panel) {
    var toggle=new CheckBox{Content="Исключать Explicit из рекомендаций",IsEnabled=false};
    var hint=Label("Не влияет на избранное, плейлисты и ручной поиск.");
    panel.Children.Add(toggle);panel.Children.Add(hint);
    string owner="";NativeAPI? client=null;int revision=0;
    bool SameAccount()=>account==owner&&ReferenceEquals(client,api)&&!string.IsNullOrEmpty(owner);
    async Task Load(){
        int ticket=++revision;owner=account;client=api;
        var active=client;toggle.IsEnabled=false;toggle.IsChecked=false;
        if(string.IsNullOrEmpty(owner)||active==null){hint.Text="Войди в аккаунт";return;}
        try{
            var data=await active.Request("api/catalog-cms/preferences");
            if(ticket!=revision||!SameAccount())return;
            toggle.IsChecked=data.GetProperty("exclude_explicit").GetBoolean();
            hint.Text="Не влияет на избранное, плейлисты и ручной поиск.";toggle.IsEnabled=true;
        }catch{if(ticket==revision)hint.Text="Настройка недоступна на сервере";}
    }
    toggle.IsVisibleChanged+=async(_,_)=>{if(toggle.IsVisible)await Load();else{revision++;toggle.IsEnabled=false;}};
    toggle.Click+=async(_,_)=>{
        bool wanted=toggle.IsChecked==true;toggle.IsEnabled=false;
        if(!SameAccount()){await Load();return;}
        var active=client!;int ticket=++revision;
        try{
            var data=await active.Request("api/catalog-cms/preferences","PUT",new{exclude_explicit=wanted});
            if(ticket!=revision||!SameAccount())return;
            toggle.IsChecked=data.GetProperty("exclude_explicit").GetBoolean();
            hint.Text="Сохранено. Применяется к новым рекомендациям.";toggle.IsEnabled=true;
        }catch{if(ticket==revision&&SameAccount()){toggle.IsChecked=!wanted;hint.Text="Не удалось сохранить настройку";toggle.IsEnabled=true;}}
    };
 }
}
