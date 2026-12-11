using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Imaging;

namespace Nightwell.Native;
public partial class MainWindow
{
 Grid? artistHero;
 WrapPanel? artistCards;
 ScrollViewer? artistDirectory;
 Image? artistPhoto;
 Border? artistPortraitFrame;
 CancellationTokenSource? artistPageCancel;
 readonly Dictionary<string,string> artistKnownUrls=new();
 HashSet<string> blockedArtistNames=new();
 string blockedArtistScope="";
 TextBlock? artistName,artistMeta,artistStatus;
 TextBox? artistFilter;
 Button? artistSave,artistPlay,artistShuffle;
 List<Track> artistTracks=new();
 string artistPageName="",artistPrevious="Медиатека";
 long artistGeneration;
 readonly SemaphoreSlim artistPhotoGate=new(4);
 readonly Dictionary<string,BitmapSource> artistPhotos=new();
 void SetupArtistWorkspace(){
  artistHero=new Grid{Visibility=Visibility.Collapsed,Margin=new Thickness(0,0,0,12),ClipToBounds=true};
  artistHero.RowDefinitions.Add(new RowDefinition{Height=GridLength.Auto});
  artistHero.RowDefinitions.Add(new RowDefinition{Height=GridLength.Auto});
  var heroGrid=new Grid{Margin=new Thickness(0,8,0,12)};
  heroGrid.ColumnDefinitions.Add(new ColumnDefinition{Width=GridLength.Auto});
  heroGrid.ColumnDefinitions.Add(new ColumnDefinition{Width=new GridLength(1,GridUnitType.Star)});
  artistPhoto=new Image{Width=156,Height=156,Stretch=Stretch.UniformToFill,Clip=new RectangleGeometry(new Rect(0,0,156,156),16,16)};
  artistPortraitFrame=new Border{Width=156,Height=156,Margin=new Thickness(0,0,22,0),VerticalAlignment=VerticalAlignment.Center,Child=artistPhoto,Visibility=Visibility.Collapsed};
  heroGrid.Children.Add(artistPortraitFrame);
  var header=new StackPanel{VerticalAlignment=VerticalAlignment.Center,Margin=new Thickness(0,8,8,8)};Grid.SetColumn(header,1);heroGrid.Children.Add(header);
  artistHero.Children.Add(heroGrid);
  artistName=new TextBlock{FontSize=32,FontWeight=FontWeights.Bold,TextWrapping=TextWrapping.Wrap};
  artistMeta=new TextBlock{FontSize=13,Foreground=SecondaryText,Margin=new Thickness(0,5,0,10)};
  header.Children.Add(artistName);header.Children.Add(artistMeta);
  var actions=new WrapPanel{Orientation=Orientation.Horizontal};
  Button Icon(string icon,string tip,Action run){var button=new Button{Content=NightwellIcons.Draw(icon,22),Style=(Style)FindResource("IconButton"),ToolTip=tip,Margin=new Thickness(0,0,12,0)};button.Click+=(_,_)=>run();return button;}
  artistSave=Icon("heart","Добавить в коллекцию",()=>_=Guard(async()=>{string name=artistPageName;await ToggleDesktopArtist(name);if(artistPageName==name)UpdateArtistHeart();}));
  artistShuffle=Icon("shuffle","Перемешать",()=>PlayArtistTracks(true));artistPlay=Icon("play","Слушать всё",()=>PlayArtistTracks(false));
  actions.Children.Add(artistSave);actions.Children.Add(artistShuffle);actions.Children.Add(artistPlay);
  var more=Icon("more","Действия с исполнителем",()=>{});more.Click+=(_,_)=>ArtistActions(more);actions.Children.Add(more);header.Children.Add(actions);
  var below=new StackPanel{Margin=new Thickness(0,8,0,0)};Grid.SetRow(below,1);
  artistStatus=new TextBlock{Foreground=SecondaryText,Margin=new Thickness(0,0,0,6),TextWrapping=TextWrapping.Wrap};below.Children.Add(artistStatus);
  artistFilter=new TextBox{Tag="Найти трек исполнителя",Height=36,Margin=new Thickness(0,0,0,6)};artistFilter.TextChanged+=(_,_)=>FilterArtistTracks();below.Children.Add(artistFilter);
  below.Children.Add(new TextBlock{Text="Все треки",FontSize=20,FontWeight=FontWeights.SemiBold});artistHero.Children.Add(below);
  Grid.SetRow(artistHero,1);Library.Children.Add(artistHero);
  artistCards=new WrapPanel();
  artistDirectory=new ScrollViewer{Content=artistCards,Visibility=Visibility.Collapsed,VerticalScrollBarVisibility=ScrollBarVisibility.Auto,HorizontalScrollBarVisibility=ScrollBarVisibility.Disabled};
  Grid.SetRow(artistDirectory,2);Panel.SetZIndex(artistDirectory,10);Library.Children.Add(artistDirectory);
 }
 void UpdateArtistWorkspace(string next){
  artistGeneration++;artistPageCancel?.Cancel();
  if(artistHero!=null)artistHero.Visibility=next=="Исполнитель"?Visibility.Visible:Visibility.Collapsed;
  if(artistDirectory!=null)artistDirectory.Visibility=next=="Исполнители"?Visibility.Visible:Visibility.Collapsed;
  if(next=="Исполнители"&&EmptyStateTitle.Parent is StackPanel empty)empty.Visibility=Visibility.Collapsed;
  Heading.Visibility=next=="Исполнитель"?Visibility.Collapsed:Visibility.Visible;
  if(next=="Исполнитель"||next=="Исполнители")CollectionActions.Visibility=Visibility.Collapsed;
 }
 void ReturnFromArtist(){if(artistPrevious=="Исполнители")_=Guard(OpenDesktopArtists);else Show(artistPrevious);}
 void UpdateArtistHeart(){if(artistSave==null)return;bool saved=IsDesktopArtistSaved(artistPageName);artistSave.Content=NightwellIcons.Draw("heart",22,Brushes.White,saved);artistSave.ToolTip=saved?"Убрать из коллекции":"Добавить в коллекцию";}
 void PlayArtistTracks(bool random){if(artistTracks.Count==0)return;_=Guard(async()=>{if(roomCode.Length>0){await RoomCommand("track",artistTracks[0].id);return;}ClearSmartRepeat();ResetOfflineRhythm();holidayWaveActive=false;wave=false;shuffle=random;queue=artistTracks.ToList();index=random?Random.Shared.Next(queue.Count):0;TakePlaybackHere();PlayCurrent();});}
 void FilterArtistTracks(){if(screen!="Исполнитель"||artistFilter==null)return;string q=artistFilter.Text.Trim();shown=artistTracks.Where(t=>q.Length==0||(t.title+" "+t.artist).Contains(q,StringComparison.CurrentCultureIgnoreCase)).ToList();Tracks.ItemsSource=shown;}
 static IEnumerable<string> ArtistCredits(string credit)=>System.Text.RegularExpressions.Regex.Split(credit??"", @"\s*(?:,|;|&|\s+feat(?:uring)?\.?\s+|\s+ft\.?\s+|\s+[x×/]\s+|\s+при\s+уч(?:астии|аст)?\.?\s+)\s*",System.Text.RegularExpressions.RegexOptions.IgnoreCase).Where(x=>!string.IsNullOrWhiteSpace(x)).Select(x=>x.Trim());
 static bool IncludesArtist(Track t,string name)=>ArtistKey(t.artist)==ArtistKey(name)||ArtistCredits(t.artist).Any(x=>ArtistKey(x)==ArtistKey(name));
 string BlockedPath()=>Path.Combine(NativeAPI.Storage,"blocked-artists-"+Convert.ToHexString(System.Security.Cryptography.SHA256.HashData(System.Text.Encoding.UTF8.GetBytes(origin+"|"+account)))+".json");
 void RestoreBlockedArtists(){var scope=origin+"|"+account;if(scope==blockedArtistScope)return;blockedArtistScope=scope;try{blockedArtistNames=JsonSerializer.Deserialize<HashSet<string>>(File.ReadAllText(BlockedPath()))??new();}catch{blockedArtistNames=new();}}
 bool ArtistBlocked(Track t){RestoreBlockedArtists();return ArtistCredits(t.artist).Any(a=>blockedArtistNames.Contains(ArtistKey(a)));}
 bool IsArtistBlocked(string name){RestoreBlockedArtists();return blockedArtistNames.Contains(ArtistKey(name));}
 void ToggleBlockedArtist(string name){RestoreBlockedArtists();string key=ArtistKey(name);if(!blockedArtistNames.Remove(key))blockedArtistNames.Add(key);try{File.WriteAllText(BlockedPath(),JsonSerializer.Serialize(blockedArtistNames));}catch{}preparedRhythm=null;Status.Text=IsArtistBlocked(name)?"Исполнитель скрыт из рекомендаций":"Исполнитель возвращён в рекомендации";}
 void ArtistActions(UIElement owner){
  string name=artistPageName;var menu=new ContextMenu();
  AddDesktopMenuAction(menu,"play","Подборка по исполнителю",()=>_=Guard(()=>ArtistRhythm(name)));
  AddDesktopMenuAction(menu,"heart",IsDesktopArtistSaved(name)?"Убрать из коллекции":"Добавить в коллекцию",()=>_=Guard(async()=>{await ToggleDesktopArtist(name);if(artistPageName==name)UpdateArtistHeart();}));
  AddDesktopMenuAction(menu,"download","Скачать все треки",()=>_=Guard(()=>Download(artistTracks.ToList())));
  AddDesktopMenuAction(menu,"share","Поделиться",()=>{Clipboard.SetText(name+" · Nightwell Music\n"+origin);Status.Text="Ссылка и имя скопированы";});
  AddDesktopMenuAction(menu,"close",IsArtistBlocked(name)?"Вернуть в рекомендации":"Не нравится",()=>ToggleBlockedArtist(name));
  AddDesktopMenuAction(menu,"flag","Пожаловаться",()=>{var panel=new StackPanel();panel.Children.Add(Label("Исполнитель: "+name));var reason=new TextBox{AcceptsReturn=true,Height=120,TextWrapping=TextWrapping.Wrap};panel.Children.Add(reason);var copy=new Button{Content="Скопировать обращение в поддержку"};panel.Children.Add(copy);var dialog=Sheet("Пожаловаться",panel,340,false);copy.Click+=(_,_)=>{if(string.IsNullOrWhiteSpace(reason.Text))return;Clipboard.SetText("Nightwell Music\nИсполнитель: "+name+"\n"+reason.Text);dialog.Close();Status.Text="Обращение скопировано";};dialog.Show();});
  OpenDesktopMenu(menu,owner);
 }
 async Task ArtistRhythm(string name){
  if(artistTracks.Count==0)return;
  var seeds=artistTracks.ToList();var pool=catalog.Concat(seeds).Concat(queue).DistinctBy(x=>x.id).Where(x=>!hiddenTracks.Contains(x.id)&&!ArtistBlocked(x)).ToList();
  var collaborators=seeds.SelectMany(x=>ArtistCredits(x.artist)).Select(ArtistKey).ToHashSet();
  var genres=seeds.Select(x=>x.genre).Where(x=>!string.IsNullOrWhiteSpace(x)).ToHashSet(StringComparer.OrdinalIgnoreCase);
  var mixed=await Task.Run(()=>pool.Select(t=>(t,score:ArtistCredits(t.artist).Count(a=>collaborators.Contains(ArtistKey(a)))*4+(t.genre!=null&&genres.Contains(t.genre)?3:0))).Where(x=>x.score>0).OrderByDescending(x=>x.score+Random.Shared.NextDouble()*2).Select(x=>x.t).Take(100).ToList());
  if(mixed.Count==0)return;ClearSmartRepeat();ResetOfflineRhythm();holidayWaveActive=false;wave=false;shuffle=false;queue=mixed;index=0;TakePlaybackHere();PlayCurrent();
 }
 async Task OpenArtistWorkspace(string name){
  if(screen!="Исполнитель")artistPrevious=screen=="Главная"?"Главная":screen=="Поиск"?"Поиск":screen=="Исполнители"?"Исполнители":"Медиатека";
  Show("Исполнитель");long generation=artistGeneration;string owner=account;var client=api;artistPageName=name;artistTracks=new();shown=[];Tracks.ItemsSource=shown;
  artistPageCancel=CancellationTokenSource.CreateLinkedTokenSource(lifetime.Token);var token=artistPageCancel.Token;
  artistName!.Text=name;Heading.Text=name;LibraryEyebrow.Text="ИСПОЛНИТЕЛЬ";CollectionActions.Visibility=Visibility.Collapsed;
  artistPhoto!.Source=null;artistPortraitFrame!.Visibility=Visibility.Collapsed;artistMeta!.Text="";artistStatus!.Text="Загружаем треки…";artistFilter!.Clear();artistPlay!.IsEnabled=artistShuffle!.IsEnabled=false;UpdateArtistHeart();
  bool Valid()=>artistGeneration==generation&&screen=="Исполнитель"&&account==owner&&ReferenceEquals(api,client)&&!token.IsCancellationRequested;
  void Merge(IEnumerable<Track> rows){if(!Valid())return;artistTracks=artistTracks.Concat(rows.Where(t=>IncludesArtist(t,name))).DistinctBy(t=>t.id).ToList();FilterArtistTracks();artistMeta.Text=artistTracks.Count+" треков";artistPlay.IsEnabled=artistShuffle.IsEnabled=artistTracks.Count>0;}
  async Task Portrait(string? url){var art=await LoadDesktopArtistPhoto(name,url,token);if(!Valid()||art==null)return;artistPhoto.Source=art;artistPortraitFrame.Visibility=Visibility.Visible;DesktopMotion.Reveal(artistPhoto,220);}
  Merge(catalog.Concat(queue));
  var independent=Portrait(artistKnownUrls.GetValueOrDefault(ArtistKey(name)));
  try{
   var offline=await Task.Run(ReadOffline,token);Merge(CorrectMetadata(offline));
   bool confirmed=false;
   try{using var timeout=CancellationTokenSource.CreateLinkedTokenSource(token);timeout.CancelAfter(TimeSpan.FromSeconds(12));
    var data=await client.Request("api/artists/profile?name="+Uri.EscapeDataString(name),cancellation:timeout.Token);if(!Valid())return;
    if(data.TryGetProperty("artist",out var info)&&info.TryGetProperty("name",out var n)&&ArtistKey(n.GetString()??"")==ArtistKey(name)){
     var url=PhotoUrl(data);if(url!=null){artistKnownUrls[ArtistKey(name)]=url;_=Portrait(url);}
     if(info.TryGetProperty("followers_count",out var followers)&&followers.TryGetInt64(out long fans)&&fans>0)artistMeta.Text=artistTracks.Count+" треков · "+fans.ToString("N0")+" подписчиков";
    }
    var rows=ParseTracks(data).Where(t=>IncludesArtist(t,name)).ToList();Merge(rows);confirmed=rows.Count>0;
   }catch(OperationCanceledException) when(token.IsCancellationRequested){return;}catch{}
   if(!confirmed)for(int attempt=0;attempt<4&&Valid();attempt++){
    using var timeout=CancellationTokenSource.CreateLinkedTokenSource(token);timeout.CancelAfter(TimeSpan.FromSeconds(12));
    var data=await client.Request("api/tracks?q="+Uri.EscapeDataString(name),cancellation:timeout.Token);if(!Valid())return;Merge(ParseTracks(data));
    if(!data.TryGetProperty("search_pending",out var pending)||pending.ValueKind!=JsonValueKind.True)break;await Task.Delay(1500,token);
   }
   if(Valid())artistStatus.Text=artistTracks.Count==0?"Треки пока не найдены.":"";
  }catch(OperationCanceledException){}catch{if(Valid())artistStatus.Text=artistTracks.Count>0?"Не удалось обновить каталог. Локальные треки доступны.":"Не удалось загрузить треки. Открой страницу ещё раз.";}
  await independent;
 }
 static string? PhotoUrl(JsonElement data){
  if(data.TryGetProperty("artist",out var artist)&&artist.ValueKind==JsonValueKind.Object&&artist.TryGetProperty("image_url",out var v)&&v.ValueKind==JsonValueKind.String)return v.GetString();
  return null;
 }
 async Task<BitmapSource?> LoadDesktopArtistPhoto(string name,string? raw,CancellationToken token=default){
  try{await artistPhotoGate.WaitAsync(token);}catch(OperationCanceledException){return null;}
  try{
   var client=api;string owner=account;string candidate=raw??"";
   // Revalidate the server portrait before using the independent provider cache.
   try{
    using var lookup=CancellationTokenSource.CreateLinkedTokenSource(token);lookup.CancelAfter(TimeSpan.FromSeconds(4));
    var reply=await client.Request("api/artists/avatar?name="+Uri.EscapeDataString(name),cancellation:lookup.Token);
    if(reply.TryGetProperty("image_url",out var value))candidate=value.ValueKind==JsonValueKind.String?value.GetString()??"":"";
   }catch(OperationCanceledException) when(token.IsCancellationRequested){return null;}catch{}
   if(token.IsCancellationRequested||!ReferenceEquals(api,client)||owner!=account)return null;
   Uri? known=null;if(!string.IsNullOrWhiteSpace(candidate)&&Uri.TryCreate(client.Origin,candidate,out var uri)&&uri.Scheme=="https"&&uri.UserInfo.Length==0)known=uri;
   if(known!=null){
    string serverKey=client.Origin+"|"+owner+"|"+known.AbsoluteUri;
    if(artistPhotos.TryGetValue(serverKey,out var cached))return cached;
    using var timeout=CancellationTokenSource.CreateLinkedTokenSource(token);timeout.CancelAfter(TimeSpan.FromSeconds(8));
    var approved=await DeviceArtistPhotos.Image(known,timeout.Token,known.Authority==client.Origin.Authority?client.HTTP:null);
    if(approved!=null){if(artistPhotos.Count>=80)artistPhotos.Clear();artistPhotos[serverKey]=approved;return approved;}
   }
   string key="source|"+ArtistKey(name);
   if(artistPhotos.TryGetValue(key,out var fallback))return fallback;
   var direct=await DeviceArtistPhotos.Find(name,token);
   var art=direct==null?null:await DeviceArtistPhotos.Image(direct,token);
   if(art!=null){if(artistPhotos.Count>=80)artistPhotos.Clear();artistPhotos[key]=art;}
   return art;
  }catch{return null;}finally{artistPhotoGate.Release();}
 }

 void RenderArtistDirectory(List<string> names){
  if(artistCards==null)return;
  artistCards.Children.Clear();CollectionActions.Visibility=Visibility.Collapsed;LibraryCount.Visibility=Visibility.Collapsed;
  if(names.Count==0){artistCards.Children.Add(new TextBlock{Text="Нет исполнителей. Добавь артиста на его странице.",Foreground=SecondaryText,Margin=new Thickness(0,16,0,0)});return;}
  long generation=artistGeneration;artistPageCancel?.Cancel();artistPageCancel=CancellationTokenSource.CreateLinkedTokenSource(lifetime.Token);var token=artistPageCancel.Token;
  foreach(string name in names){
   var card=new StackPanel{Width=166,Margin=new Thickness(0,0,16,18),HorizontalAlignment=HorizontalAlignment.Center};
   var image=new Image{Width=166,Height=166,Stretch=Stretch.UniformToFill,Visibility=Visibility.Collapsed,HorizontalAlignment=HorizontalAlignment.Center,Clip=new RectangleGeometry(new Rect(0,0,166,166),14,14)};
   card.Children.Add(image);card.Children.Add(new TextBlock{Text=name,FontSize=17,FontWeight=FontWeights.SemiBold,TextWrapping=TextWrapping.Wrap,TextAlignment=TextAlignment.Center,Margin=new Thickness(0,8,0,0)});
   var button=new Button{Content=card,Style=(Style)FindResource("QuietButton"),Padding=new Thickness(0),HorizontalContentAlignment=HorizontalAlignment.Left,VerticalContentAlignment=VerticalAlignment.Top,ToolTip=name};
   button.Click+=(_,_)=>_=Guard(()=>ArtistProfile(name));var menu=new ContextMenu();AddDesktopMenuAction(menu,"heart","Убрать из коллекции",()=>_=Guard(async()=>{await ToggleDesktopArtist(name);if(screen=="Исполнители")RenderArtistDirectory(desktopArtists.ToList());}));button.ContextMenu=menu;artistCards.Children.Add(button);
   _=FillArtistCard(name,image,generation,token);
  }
 }
 async Task FillArtistCard(string name,Image target,long generation,CancellationToken token){try{var image=await LoadDesktopArtistPhoto(name,artistKnownUrls.GetValueOrDefault(ArtistKey(name)),token);if(generation!=artistGeneration||screen!="Исполнители"||image==null)return;target.Source=image;target.Visibility=Visibility.Visible;DesktopMotion.Reveal(target,250);}catch{}}
}
