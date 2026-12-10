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
  var artLayer=new Grid{IsHitTestVisible=false,ClipToBounds=true};
  artistPhoto=new Image{Stretch=Stretch.UniformToFill,Visibility=Visibility.Collapsed};
  artLayer.Children.Add(artistPhoto);
  var shade=new Border{Background=new LinearGradientBrush{StartPoint=new Point(0,0),EndPoint=new Point(0,1),GradientStops=new GradientStopCollection{new GradientStop(Color.FromArgb(0,0,0,0),0),new GradientStop(Color.FromArgb(80,0,0,0),.5),new GradientStop(Color.FromArgb(220,0,0,0),1)}}};
  shade.SetBinding(VisibilityProperty,new System.Windows.Data.Binding("Visibility"){Source=artistPhoto});artLayer.Children.Add(shade);artistHero.Children.Add(artLayer);
  var header=new StackPanel{VerticalAlignment=VerticalAlignment.Bottom,Margin=new Thickness(16,12,16,16)};
  artistName=new TextBlock{FontSize=40,FontWeight=FontWeights.Bold,TextWrapping=TextWrapping.Wrap};
  artistMeta=new TextBlock{FontSize=13,Foreground=SecondaryText,Margin=new Thickness(0,5,0,10)};
  header.Children.Add(artistName);header.Children.Add(artistMeta);
  var actions=new StackPanel{Orientation=Orientation.Horizontal};
  Button Icon(string icon,string tip,Action run){var button=new Button{Content=NightwellIcons.Draw(icon,22),Style=(Style)FindResource("IconButton"),ToolTip=tip,Margin=new Thickness(0,0,12,0)};button.Click+=(_,_)=>run();return button;}
  artistSave=Icon("heart","Добавить в коллекцию",()=>_=Guard(async()=>{string name=artistPageName;await ToggleDesktopArtist(name);if(artistPageName==name)UpdateArtistHeart();}));
  artistShuffle=Icon("shuffle","Перемешать",()=>PlayArtistTracks(true));artistPlay=Icon("play","Слушать всё",()=>PlayArtistTracks(false));
  actions.Children.Add(artistSave);actions.Children.Add(artistShuffle);actions.Children.Add(artistPlay);header.Children.Add(actions);artistHero.Children.Add(header);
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
  artistGeneration++;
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
 async Task OpenArtistWorkspace(string name){
  if(screen!="Исполнитель")artistPrevious=screen=="Главная"?"Главная":screen=="Поиск"?"Поиск":screen=="Исполнители"?"Исполнители":"Медиатека";
  Show("Исполнитель");long generation=artistGeneration;string owner=account;artistPageName=name;artistTracks.Clear();shown=[];Tracks.ItemsSource=shown;
  artistName!.Text=name;Heading.Text=name;LibraryEyebrow.Text="ИСПОЛНИТЕЛЬ";CollectionActions.Visibility=Visibility.Collapsed;
  artistPhoto!.Source=null;artistPhoto.Visibility=Visibility.Collapsed;artistHero!.RowDefinitions[0].Height=GridLength.Auto;artistMeta!.Text="";artistStatus!.Text="Загружаем треки…";artistFilter!.Clear();artistPlay!.IsEnabled=artistShuffle!.IsEnabled=false;UpdateArtistHeart();
  bool Valid()=>artistGeneration==generation&&screen=="Исполнитель"&&account==owner;
  try{
   var data=await api.Request("api/artists/profile?name="+Uri.EscapeDataString(name));if(!Valid())return;
   artistTracks=ParseTracks(data);FilterArtistTracks();artistMeta.Text=artistTracks.Count+" треков";artistStatus.Text=artistTracks.Count==0?"Треки пока не найдены":"";artistPlay.IsEnabled=artistShuffle.IsEnabled=artistTracks.Count>0;
   var art=await LoadDesktopArtistPhoto(name,PhotoUrl(data));if(!Valid()||art==null)return;
   artistPhoto.Source=art;artistPhoto.Visibility=Visibility.Visible;artistHero.RowDefinitions[0].Height=new GridLength(250);DesktopMotion.Reveal(artistPhoto,280);
  }catch(Exception){if(Valid())artistStatus.Text="Не удалось загрузить исполнителя. Попробуй открыть страницу ещё раз.";}
 }
 static string? PhotoUrl(JsonElement data){
  if(data.TryGetProperty("artist",out var artist)&&artist.ValueKind==JsonValueKind.Object){foreach(var key in new[]{"banner_url","image_url"})if(artist.TryGetProperty(key,out var v)&&v.ValueKind==JsonValueKind.String&&!string.IsNullOrWhiteSpace(v.GetString()))return v.GetString();}
  return null;
 }
 async Task<BitmapSource?> LoadDesktopArtistPhoto(string name,string? raw){
  string key=origin+"|"+ArtistKey(name);
  if(artistPhotos.TryGetValue(key,out var cached))return cached;
  await artistPhotoGate.WaitAsync(lifetime.Token);
  try{
   if(artistPhotos.TryGetValue(key,out cached))return cached;
   if(raw==null){var value=await api.Request("api/artists/profile?name="+Uri.EscapeDataString(name));raw=PhotoUrl(value);}
   if(string.IsNullOrWhiteSpace(raw)||!Uri.TryCreate(api.Origin,raw,out var uri)||uri.Scheme!="https")return null;
   var bytes=await (uri.Authority==api.Origin.Authority?api.HTTP:artworkHTTP).GetByteArrayAsync(uri,lifetime.Token);
   if(bytes.Length>15*1024*1024)return null;
   var image=await Task.Run(()=>{using var stream=new MemoryStream(bytes);var bmp=new BitmapImage();bmp.BeginInit();bmp.CacheOption=BitmapCacheOption.OnLoad;bmp.DecodePixelWidth=900;bmp.StreamSource=stream;bmp.EndInit();bmp.Freeze();return bmp;});
   if(artistPhotos.Count>=80)artistPhotos.Clear();artistPhotos[key]=image;return image;
  }catch{return null;}finally{artistPhotoGate.Release();}
 }
 void RenderArtistDirectory(List<string> names){
  if(artistCards==null)return;
  artistCards.Children.Clear();CollectionActions.Visibility=Visibility.Collapsed;LibraryCount.Visibility=Visibility.Collapsed;
  if(names.Count==0){artistCards.Children.Add(new TextBlock{Text="Нет исполнителей. Добавь артиста на его странице.",Foreground=SecondaryText,Margin=new Thickness(0,16,0,0)});return;}
  long generation=artistGeneration;
  foreach(string name in names){
   var card=new StackPanel{Width=166,Margin=new Thickness(0,0,16,18)};
   var image=new Image{Width=166,Height=166,Stretch=Stretch.UniformToFill,Visibility=Visibility.Collapsed,Clip=new RectangleGeometry(new Rect(0,0,166,166),14,14)};
   card.Children.Add(image);card.Children.Add(new TextBlock{Text=name,FontSize=17,FontWeight=FontWeights.SemiBold,TextWrapping=TextWrapping.Wrap,Margin=new Thickness(0,8,0,0)});
   var button=new Button{Content=card,Style=(Style)FindResource("QuietButton"),Padding=new Thickness(0),HorizontalContentAlignment=HorizontalAlignment.Left,VerticalContentAlignment=VerticalAlignment.Top,ToolTip=name};
   button.Click+=(_,_)=>_=Guard(()=>ArtistProfile(name));var menu=new ContextMenu();AddDesktopMenuAction(menu,"heart","Убрать из коллекции",()=>_=Guard(async()=>{await ToggleDesktopArtist(name);if(screen=="Исполнители")RenderArtistDirectory(desktopArtists.ToList());}));button.ContextMenu=menu;artistCards.Children.Add(button);
   _=FillArtistCard(name,image,generation);
  }
 }
 async Task FillArtistCard(string name,Image target,long generation){try{var image=await LoadDesktopArtistPhoto(name,null);if(generation!=artistGeneration||screen!="Исполнители"||image==null)return;target.Source=image;target.Visibility=Visibility.Visible;DesktopMotion.Reveal(target,250);}catch{}}
}
