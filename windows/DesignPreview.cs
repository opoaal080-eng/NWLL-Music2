using System.Globalization;
using System.IO;
using System.Text.Json;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Threading;
namespace Nightwell.Native;
public partial class MainWindow {
 bool IsDesignPreview=>Environment.GetCommandLineArgs().Contains("--design-preview");
 async Task CaptureDesignPreviews(){
  Directory.CreateDirectory("ui-previews");Width=1120;Height=800;
  ApplyVisualTheme("vice",false);
  // Guard desktop foliage proportions: full-size portrait silhouettes must
  // never be stretched across a landscape desktop window again.
  if (VicePalmFoliage.Children.Count != 3)
    throw new InvalidOperationException("Vice theme must render three independently moving palm groups");
  foreach (var child in VicePalmFoliage.Children.OfType<Image>())
  {
    if (child.RenderTransform is not TransformGroup group ||
        group.Children.OfType<ScaleTransform>().FirstOrDefault() is not ScaleTransform scale ||
        scale.ScaleX > .67 || scale.ScaleY > .67 || child.Opacity > .85)
      throw new InvalidOperationException("Desktop palm fronds are larger than the intended decorative size");
  }
  // Fail CI before packaging if play/pause is not centered and larger than skip.
  if (Grid.GetColumn(FullPlay)!=2 || FullPlay.Width<=FullNext.Width ||
      MiniPlay.Width<=MiniNext.Width || MiniPlay.Height<=MiniNext.Height ||
      ((Panel)MiniPlay.Parent).Children.IndexOf(MiniPlay)>=((Panel)MiniNext.Parent).Children.IndexOf(MiniNext))
    throw new InvalidOperationException("Play must be centered and larger than skip in both players");
  if (FullLyricsButton.Content is not System.Windows.Shapes.Path ||
      FullQueueButton.Content is not System.Windows.Shapes.Path)
    throw new InvalidOperationException("Player action buttons must use vector icons");
  if(WindowStyle!=WindowStyle.None || iphoneTabs.Count!=3)throw new InvalidOperationException("Branded window chrome or icon tabs are missing");
  Status.Text="";Ribbon.PreviewPhase=1.4;await PreviewWindow(this,"01-home");
  Ribbon.Playing=true;Ribbon.Intensity=.8;Ribbon.PreviewPhase=4.2;await PreviewWindow(this,"12-ambient-playing");
  Ribbon.PreviewPhase=9.4;await PreviewWindow(this,"13-ambient-motion");
  BackgroundClick(this,new RoutedEventArgs());await PreviewWindow(this,"14-background-only");
  LogoHome.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));if(Home.Visibility!=Visibility.Visible||Header.Visibility!=Visibility.Visible||HeaderRow.Height.Value!=56)throw new InvalidOperationException("Logo did not restore the home screen");
  Ribbon.Playing=false;Ribbon.PreviewPhase=1.4;
  var demo=new List<Track>{
   new(){id="preview-1",title="Тихий город",artist="Nightwell Sessions",duration=218},
   new(){id="preview-2",title="Северный свет",artist="Midnight Radio",duration=192},
   new(){id="preview-3",title="Поздний рейс",artist="Nightwell Sessions",duration=246},
   new(){id="preview-4",title="Ещё одна ночь",artist="Nocturne",duration=205},
   new(){id="preview-5",title="Оставаться собой",artist="Midnight Radio",duration=228},
   new(){id="preview-6",title="Пока город спит",artist="Nocturne",duration=184}
  };
  catalog=demo;likes=demo.Select(t=>t.id).ToHashSet();queue=demo;index=0;currentID=demo[0].id;
  MiniTitle.Text=FullTitle.Text=demo[0].title;MiniArtist.Text=FullArtist.Text=demo[0].artist;MiniCover.Source=Cover.Source=ActiveArtwork=PreviewCover();PlayingTrackId=currentID;audioPlaying=true;shuffle=true;repeat=2;UpdatePlaybackChrome();
  Show("Избранное");Tracks.SelectedIndex=1;await PreviewWindow(this,"02-library-selection");
  Show("Поиск");SearchBox.Text="Nightwell";searchCancellation?.Cancel();shown=demo.ToList();Tracks.ItemsSource=shown;await PreviewWindow(this,"03-search");
  Home.Visibility=Library.Visibility=Dock.Visibility=Visibility.Collapsed;PlayerPage.Visibility=Visibility.Visible;Ribbon.Visibility=Visibility.Visible;Ribbon.Focused=true;
  FullSeek.Maximum=218;FullSeek.Value=86;FullTime.Text="1:26";FullRemaining.Text="−2:12";SetPlayVector(FullPlay,true);FullVolumeSlider.Value=VolumeSlider.Value=72;FullVolumeValue.Text=MiniVolumeValue.Text="72%";
  await PreviewWindow(this,"04-player");Width=800;Height=620;await PreviewWindow(this,"05-player-compact");
   // At the minimum usable window size, nothing in the transport area may be
   // cut off by the player's clipping bounds.
   var playerBottom = FullQueueButton.TranslatePoint(
       new Point(0, FullQueueButton.ActualHeight), PlayerPage).Y;
   if (playerBottom > PlayerPage.ActualHeight + 1)
       throw new InvalidOperationException("Compact player clips queue/lyrics controls");
  Width=1120;Height=800;
  using var lyrics=JsonDocument.Parse("{\"plain\":\"Город засыпает, огни не спешат.\\nВ каждом окне свой маленький мир.\\nМузыка рядом, и время звучит.\"}");
  LyricsText.Text=lyrics.RootElement.GetProperty("plain").GetString();LyricsPanel.Visibility=Visibility.Visible;await PreviewWindow(this,"06-lyrics");
  var samplePixels=new byte[32*32*4];for(int i=0;i<samplePixels.Length;i+=4){samplePixels[i]=25;samplePixels[i+1]=15;samplePixels[i+2]=185;samplePixels[i+3]=255;}
  SetDesktopArtworkGradient(BitmapSource.Create(32,32,96,96,PixelFormats.Bgra32,null,samplePixels,128));
  if(desktopAccent.R<=desktopAccent.B)throw new InvalidOperationException("Artwork gradient ignored saturated album colors");
  if(desktopShell?.Background is not LinearGradientBrush smooth||smooth.GradientStops.Count!=5||smooth.ColorInterpolationMode!=ColorInterpolationMode.ScRgbLinearInterpolation||desktopSidebar?.Background!=Brushes.Transparent||glassScene?.Parent!=desktopShell)throw new InvalidOperationException("Desktop gradient must be continuous and smooth");
  if(desktopSidebar.BorderThickness!=new Thickness(0)||Dock.BorderThickness!=new Thickness(0)||DesktopHomeScroll.OpacityMask is not LinearGradientBrush)throw new InvalidOperationException("Desktop seams must fade without hard borders");
  if(LyricsSmallCover.Width<228)throw new InvalidOperationException("Lyrics artwork is too small");
  SetKaraoke(true);
  using(var karaokeDemo=JsonDocument.Parse("[{\"time\":1,\"text\":\"Тихий город\",\"words\":[{\"start\":1,\"text\":\"Тихий \"},{\"start\":2,\"text\":\"город\"}]},{\"time\":4,\"text\":\"Музыка рядом\"}]")){
   RenderDesktopKaraoke(karaokeDemo.RootElement,1.5);
   if(karaokeRows.Count!=2||karaokeActive!=0||karaokeRows[0].Words.Count!=2||karaokeRows[1].Words.Count!=2||!exactLyricRows[0]||exactLyricRows[1])throw new InvalidOperationException("Karaoke timing or line fallback failed");
   if(karaokeRows[0].Words[0].Word.Foreground is not LinearGradientBrush firstFill||firstFill.GradientStops[1].Offset<.45||firstFill.GradientStops[1].Offset>.55||ReferenceEquals(karaokeRows[0].Words[1].Word.Foreground,Brushes.White))throw new InvalidOperationException("Words must fill progressively at different timestamps");
   RenderDesktopKaraoke(karaokeDemo.RootElement,2.1);
   if(!ReferenceEquals(karaokeRows[0].Words[0].Word.Foreground,Brushes.White)||karaokeRows[0].Words[1].Word.Foreground is not LinearGradientBrush)throw new InvalidOperationException("Second word must fill after its timestamp");
   await PreviewWindow(this,"36-desktop-karaoke");
  }
  SetKaraoke(false);LyricsPanel.Visibility=Visibility.Collapsed;
  var settings=Settings(false);settings.Show();await PreviewWindow(settings,"07-settings");settings.Close();
  account="preview";tasteArtists=["Nightwell Sessions","Nocturne"];await TasteSettings();
  var taste=Application.Current.Windows.OfType<Window>().Last(w=>w!=this);await PreviewWindow(taste,"08-taste");
  var scroll=(ScrollViewer)((Grid)taste.Content).Children[1];scroll.ScrollToBottom();await Dispatcher.InvokeAsync(()=>{},DispatcherPriority.Render);
  var combo=((StackPanel)scroll.Content).Children.OfType<ComboBox>().Last();combo.BringIntoView();combo.IsDropDownOpen=true;await Task.Delay(200);taste.UpdateLayout();
  var popup=(Popup)combo.Template.FindName("PART_Popup",combo);if(popup.Child is FrameworkElement drop)await PreviewElement(drop,"09-dropdown");combo.IsDropDownOpen=false;taste.Close();
  var queueWindow=QueueWindow(false);queueWindow.Show();await PreviewWindow(queueWindow,"10-queue");queueWindow.Close();
  LogoHome.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));if(Home.Visibility!=Visibility.Visible||PlayerPage.Visibility!=Visibility.Collapsed||currentID!=demo[0].id)throw new InvalidOperationException("Logo navigation changed playback");
  Ribbon.Visibility=Visibility.Collapsed;await Dispatcher.InvokeAsync(()=>{},DispatcherPriority.Render);long frames=Ribbon.RenderedFrames;await Task.Delay(200);if(Ribbon.RenderedFrames!=frames)throw new InvalidOperationException("Hidden background is still rendering");Ribbon.Visibility=Visibility.Visible;
  Login();var login=Application.Current.Windows.OfType<Window>().Last(w=>w!=this);await PreviewWindow(login,"11-login");login.Close();
  Show("Главная");OpenSettingsPane();await PreviewWindow(this,"15-settings-workspace");CloseDesktopPanes();
  account="preview";OpenProfilePane();await PreviewWindow(this,"16-profile-workspace");CloseDesktopPanes();
  playlists=[new(){id="preview-collection-1",name="Ночная дорога"},new(){id="preview-collection-2",name="Избранные открытия"},new(){id="preview-collection-3",name="После полуночи"}];
  Show("Плейлисты");await PreviewWindow(this,"17-playlists-workspace");
  Show("Главная");ToggleDesktopQueue(true);await PreviewWindow(this,"18-queue-workspace");ToggleDesktopQueue(false);
  // Exercise both palettes with real runtime switches, including compact
  // layout and settings. A theme is only shipped if both render successfully.
  ApplyVisualTheme("standard",false);
  if (ViceSunsetBackdrop.Visibility != Visibility.Collapsed ||
      VicePalmFoliage.Visibility != Visibility.Collapsed)
    throw new InvalidOperationException("Standard theme still exposes Vice artwork");
  Show("Главная");await PreviewWindow(this,"19-standard-home");
  OpenSettingsPane();await PreviewWindow(this,"20-standard-settings");CloseDesktopPanes();
  Home.Visibility=Library.Visibility=Dock.Visibility=Visibility.Collapsed;
  PlayerPage.Visibility=Visibility.Visible;
  await PreviewWindow(this,"21-standard-player");
  Width=800;Height=620;await PreviewWindow(this,"22-standard-player-compact");
  Width=1120;Height=800;
  ApplyVisualTheme("vice",false);
  Show("Главная");await PreviewWindow(this,"23-vice-home");
  OpenSettingsPane();await PreviewWindow(this,"24-vice-settings");CloseDesktopPanes();
  Home.Visibility=Library.Visibility=Dock.Visibility=Visibility.Collapsed;
  PlayerPage.Visibility=Visibility.Visible;await PreviewWindow(this,"25-vice-player");
  ApplyVisualTheme("standard",false);
  var monoAccent=BrushHex("AccentBrush");
  ApplyVisualTheme("vice",false);
  if (monoAccent == BrushHex("AccentBrush"))
    throw new InvalidOperationException("Theme palettes did not switch");
  Width=1440;Height=900;Show("Главная");RenderDesktopRecent(demo);await PreviewWindow(this,"28-desktop-wide-home");
  foreach(var card in DesktopRecentTracks.Children.OfType<StackPanel>()){var host=(Grid)card.Children[0];var more=(Button)host.Children[2];var pos=more.TranslatePoint(new Point(0,0),host);if(Math.Abs(host.ActualWidth-host.ActualHeight)>1||Math.Abs(host.ActualWidth-pos.X-more.ActualWidth-6)>1||Math.Abs(pos.Y-6)>1||more.Background!=Brushes.Transparent)throw new InvalidOperationException("Recent artwork menu is not anchored to the cover");}
  var homeLeft=DesktopHomeTitle.TranslatePoint(new Point(),desktopWorkspace).X;var cardLeft=((FrameworkElement)DesktopRecentTracks.Children[0]).TranslatePoint(new Point(),desktopWorkspace).X;if(Math.Abs(homeLeft-cardLeft)>1)throw new InvalidOperationException("Home content is not aligned");
  if(desktopSidebar?.Visibility!=Visibility.Collapsed||compactNavigation?.Visibility!=Visibility.Visible)throw new InvalidOperationException("Sidebar must be hidden on launch");
  ToggleDesktopSidebar();await Dispatcher.InvokeAsync(()=>{},DispatcherPriority.Render);if(desktopSidebar?.Visibility!=Visibility.Visible||compactNavigation?.Visibility!=Visibility.Collapsed)throw new InvalidOperationException("Sidebar toggle failed");ToggleDesktopSidebar();await Dispatcher.InvokeAsync(()=>{},DispatcherPriority.Render);
  string originalAccount=account;account="preview";using(var remoteDemo=JsonDocument.Parse("{\"device_id\":\"ios_preview\",\"track_id\":\"preview-1\",\"playing\":false}")){if(!IsRemotePlayback(remoteDemo.RootElement,deviceID))throw new InvalidOperationException("Paused remote playback must be transferable");SetRemotePlayback(remoteDemo.RootElement.Clone());if(RemoteContinueBanner.Visibility!=Visibility.Visible)throw new InvalidOperationException("Remote banner missing");remoteAppearedAt=Environment.TickCount64-9000;RefreshRemoteHandoff();if(CompactContinueButton.Visibility!=Visibility.Visible||RemoteContinueBanner.Visibility!=Visibility.Collapsed)throw new InvalidOperationException("Remote banner did not collapse");SetRemotePlayback(null);if(CompactContinueButton.Visibility!=Visibility.Collapsed)throw new InvalidOperationException("Remote banner remained visible");}account=originalAccount;
  var mid=MiniPlay.TranslatePoint(new Point(MiniPlay.ActualWidth/2,MiniPlay.ActualHeight/2),Dock);
  if(Math.Abs(mid.X-Dock.ActualWidth/2)>3)throw new InvalidOperationException("Mini transport is not centered");
  Show("Медиатека");await PreviewWindow(this,"29-desktop-wide-library");
  Home.Visibility=Library.Visibility=Dock.Visibility=Visibility.Collapsed;PlayerPage.Visibility=Visibility.Visible;await PreviewWindow(this,"30-desktop-wide-player");
  if(PlayerArtworkPane.ActualWidth<=0||PlayerControlsPane.ActualWidth<=0)throw new InvalidOperationException("Desktop player columns not measured");
  Width=800;Height=620;Show("Главная");RenderDesktopRecent(demo);await PreviewWindow(this,"31-desktop-compact-home");
  ToggleDesktopQueue(true);await PreviewWindow(this,"37-compact-queue");if(DesktopContentArea.Visibility!=Visibility.Hidden)throw new InvalidOperationException("Compact queue must not overlap content");ToggleDesktopQueue(false);
  Show("Поиск");shown=demo.ToList();Tracks.ItemsSource=shown;Home.Visibility=Library.Visibility=Dock.Visibility=Visibility.Collapsed;PlayerPage.Visibility=Visibility.Visible;ReturnFromDesktopPlayer();if(Tracks.Items.Count!=demo.Count||Library.Visibility!=Visibility.Visible)throw new InvalidOperationException("Closing player discarded search results");
  if(desktopSidebar?.Visibility!=Visibility.Collapsed||compactNavigation?.Visibility!=Visibility.Visible)throw new InvalidOperationException("Compact navigation is clipped");
  Show("Медиатека");await PreviewWindow(this,"32-desktop-compact-library");
  Width=1120;Height=800;
  Show("Медиатека");if(iphoneLibrary?.Visibility!=Visibility.Visible||Tracks.Visibility!=Visibility.Collapsed)throw new InvalidOperationException("Library overview did not open");await PreviewWindow(this,"26-library-overview");
  ApplyVisualTheme("winter",false);Show("Главная");await PreviewWindow(this,"27-winter-home");
  if(visualTheme!="winter"||ViceSunsetBackdrop.Visibility!=Visibility.Collapsed||SnowScene.Visibility!=Visibility.Visible)throw new InvalidOperationException("Winter theme is not isolated");
  Show("Медиатека");await PreviewWindow(this,"33-winter-library");
  ApplyVisualTheme("standard",false);Show("Избранное");await PreviewWindow(this,"34-standard-favorites");
  Show("Главная");ToggleDesktopQueue(true);await PreviewWindow(this,"35-standard-queue");
  if(queuePane!=null&&queuePane.TranslatePoint(new Point(0,queuePane.ActualHeight),desktopWorkspace).Y>Dock.TranslatePoint(new Point(0,0),desktopWorkspace).Y+1)throw new InvalidOperationException("Queue overlaps mini player");
  ToggleDesktopQueue(false);
  File.WriteAllText("ui-previews/checks.json",JsonSerializer.Serialize(new{theme="vice-standard-winter",allThreeThemes=true,themeSwitch=true,playCenteredAndLarge=true,states=37,logoNavigation=true,hiddenBackgroundStopped=true,networkRequests=0,compactWidth=800,compactHeight=620,primaryContrast=Contrast(BrushHex("TextBrush"),BrushHex("SurfaceBrush")),secondaryContrast=Contrast(BrushHex("SecondaryBrush"),BrushHex("InputBrush"))}));
 }
 string BrushHex(string key){var color=((SolidColorBrush)FindResource(key)).Color;return $"{color.R:X2}{color.G:X2}{color.B:X2}";}
 async Task PreviewWindow(Window window,string name){await Task.Delay(120);window.UpdateLayout();await Dispatcher.InvokeAsync(()=>{},DispatcherPriority.Render);await PreviewElement(window,name);}
 async Task PreviewElement(FrameworkElement element,string name){
  element.UpdateLayout();await Dispatcher.InvokeAsync(()=>{},DispatcherPriority.Render);
  int width=(int)Math.Ceiling(element.ActualWidth),height=(int)Math.Ceiling(element.ActualHeight);if(width<1||height<1)throw new InvalidOperationException("Empty preview: "+name);
  var bitmap=new RenderTargetBitmap(width,height,96,96,PixelFormats.Pbgra32);bitmap.Render(element);var png=new PngBitmapEncoder();png.Frames.Add(BitmapFrame.Create(bitmap));using var output=File.Create("ui-previews/"+name+".png");png.Save(output);
 }
 static double Contrast(string a,string b){double Light(string hex){double Linear(int offset){var c=Convert.ToInt32(hex.Substring(offset,2),16)/255.0;return c<=.04045?c/12.92:Math.Pow((c+.055)/1.055,2.4);}return .2126*Linear(0)+.7152*Linear(2)+.0722*Linear(4);}var x=Light(a);var y=Light(b);return Math.Round((Math.Max(x,y)+.05)/(Math.Min(x,y)+.05),2);}
 static ImageSource PreviewCover(){
  var drawing=new DrawingGroup();using(var dc=drawing.Open()){
   dc.DrawRectangle(new LinearGradientBrush(Color.FromRgb(57,57,57),Color.FromRgb(22,22,22),45),null,new Rect(0,0,360,360));
   dc.DrawEllipse(new SolidColorBrush(Color.FromArgb(28,168,168,168)),null,new Point(256,118),144,144);
   dc.DrawEllipse(null,new Pen(new SolidColorBrush(Color.FromRgb(91,91,91)),1.5),new Point(180,180),104,104);
   dc.DrawEllipse(null,new Pen(new SolidColorBrush(Color.FromRgb(71,71,71)),1),new Point(180,180),122,122);
   var face=new Typeface("Segoe UI");var text=new FormattedText("NIGHTWELL",CultureInfo.InvariantCulture,FlowDirection.LeftToRight,face,26,new SolidColorBrush(Color.FromRgb(215,215,215)),1);dc.DrawText(text,new Point(104,154));
   var caption=new FormattedText("S E S S I O N S",CultureInfo.InvariantCulture,FlowDirection.LeftToRight,face,12,new SolidColorBrush(Color.FromRgb(166,166,166)),1);dc.DrawText(caption,new Point(131,195));
  }drawing.Freeze();var image=new DrawingImage(drawing);image.Freeze();return image;
 }
}
