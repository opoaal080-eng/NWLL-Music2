using System.Globalization;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Data;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Imaging;
namespace Nightwell.Native;
public partial class MainWindow {
 public static readonly DependencyProperty PlayingTrackIdProperty=DependencyProperty.Register(nameof(PlayingTrackId),typeof(string),typeof(MainWindow),new PropertyMetadata(""));
 public static readonly DependencyProperty TrackAudibleProperty=DependencyProperty.Register(nameof(TrackAudible),typeof(bool),typeof(MainWindow),new PropertyMetadata(false));
 public bool TrackAudible{get=>(bool)GetValue(TrackAudibleProperty);set=>SetValue(TrackAudibleProperty,value);}
 public static readonly DependencyProperty ActiveArtworkProperty=DependencyProperty.Register(nameof(ActiveArtwork),typeof(ImageSource),typeof(MainWindow));
 public string PlayingTrackId{get=>(string)GetValue(PlayingTrackIdProperty);set=>SetValue(PlayingTrackIdProperty,value);}
 public ImageSource? ActiveArtwork{get=>(ImageSource?)GetValue(ActiveArtworkProperty);set=>SetValue(ActiveArtworkProperty,value);}
 bool backgroundOnly;
 void LogoHomeClick(object sender,RoutedEventArgs e){LeaveBackgroundMode();Show("Главная");}
 void LeaveBackgroundMode(){if(backgroundOnly)RestoreSidebarAfterBackground();backgroundOnly=false;ApplyDesktopSizing();Status.ClearValue(VisibilityProperty);Header.Visibility=HomeControls.Visibility=HomeHeading.Visibility=PlaybackBadge.Visibility=Visibility.Visible;HeaderRow.Height=new GridLength(56);MouseLeftButtonUp-=RestoreBackground;}
 void UpdatePlaybackChrome(){
  PlayingTrackId=currentID;TrackAudible=audioPlaying;RefreshQueuePresentation();Ribbon.Playing=audioPlaying;Ribbon.Intensity=userVolume;Ribbon.Focused=PlayerPage.Visibility==Visibility.Visible;
  SetHeartVector(likes.Contains(currentID));
  FullLike.ToolTip=MiniLike.ToolTip=likes.Contains(currentID)?"Убрать из избранного":"В избранное";
  PlaybackBadgeText.Text=Current==null?"ТВОЙ ПОТОК":audioPlaying?"СЕЙЧАС ИГРАЕТ":"НА ПАУЗЕ";
  PlaybackDot.Opacity=audioPlaying?1:.4;
  SetMode(ShuffleButton,shuffle);SetMode(RepeatButton,repeat>0||smartRemaining>0);RepeatOne.Text=smartTrack==currentID&&smartRemaining>0?(smartRemaining+1).ToString():"1";RepeatOne.Visibility=repeat==2||smartRemaining>0?Visibility.Visible:Visibility.Collapsed;
  RepeatButton.ToolTip=smartRemaining>0?$"Умный повтор: ещё {smartRemaining}":new[]{"Повтор выключен","Повтор очереди","Повтор трека"}[repeat];
 }
 void SetMode(Button button,bool active){
  if(button.Tag is bool previous && previous==active)return;
  button.Tag=active;
  // Neutral transport buttons: no purple state chip on the artwork-based player.
  button.Background=Brushes.Transparent;
  button.Foreground=Brushes.White;
  button.Opacity=active?1:.48;
  button.BorderBrush=Brushes.Transparent;
  button.BorderThickness=new Thickness(0);
  button.ToolTip=button==ShuffleButton?(active?"Перемешивание включено":"Перемешивание выключено"):button.ToolTip;
 }
 void SearchClearClick(object sender,RoutedEventArgs e){SearchBox.Clear();SearchBox.Focus();}
 void MiniQueueClick(object sender,RoutedEventArgs e)=>ToggleDesktopQueue();
 void InterfaceKeyDown(object sender,KeyEventArgs e){
  if(e.Key==Key.F&&Keyboard.Modifiers.HasFlag(ModifierKeys.Control)){Show("Поиск");SearchBox.Focus();e.Handled=true;return;}
  if(Keyboard.FocusedElement is TextBox or PasswordBox or ComboBox)return;
  if(e.Key==Key.Escape){if(HandleDesktopEscape()){e.Handled=true;return;}if(backgroundOnly){LeaveBackgroundMode();Show("Главная");}else if(LyricsPanel.Visibility==Visibility.Visible)CloseLyricsClick(sender,e);else if(PlayerPage.Visibility==Visibility.Visible)ReturnFromDesktopPlayer();else Show("Главная");e.Handled=true;}
  else if(e.Key==Key.Space&&Keyboard.FocusedElement is not System.Windows.Controls.Primitives.ButtonBase){ToggleClick(sender,e);e.Handled=true;}
 }
 static (Color,Color) ArtworkPalette(BitmapSource source){
  try{var tiny=new TransformedBitmap(source,new ScaleTransform(24.0/source.PixelWidth,24.0/source.PixelHeight));var converted=new FormatConvertedBitmap(tiny,PixelFormats.Bgra32,null,0);byte[] pixels=new byte[24*24*4];converted.CopyPixels(pixels,96,0);
   double r=0,g=0,b=0,total=0;for(int i=0;i<pixels.Length;i+=4){if(pixels[i+3]<120)continue;double hi=Math.Max(pixels[i],Math.Max(pixels[i+1],pixels[i+2])),lo=Math.Min(pixels[i],Math.Min(pixels[i+1],pixels[i+2]));if(hi<28||lo>224)continue;double weight=.3+(hi-lo)/255.0;r+=pixels[i+2]*weight;g+=pixels[i+1]*weight;b+=pixels[i]*weight;total+=weight;}
   if(total>0){byte Bound(double value)=>(byte)Math.Clamp(38+value/total*.53,45,165);var a=Color.FromRgb(Bound(r),Bound(g),Bound(b));var other=Color.FromRgb((byte)Math.Min(190,a.R*1.14+12),(byte)Math.Min(190,a.G*1.14+12),(byte)Math.Min(190,a.B*1.14+12));return(a,other);}
  }catch{}
  return(Color.FromRgb(123,123,123),Color.FromRgb(106,106,106));
 }
}
public sealed class TrackMatchConverter:IMultiValueConverter {
 public object Convert(object[] values,Type targetType,object parameter,CultureInfo culture)=>values.Length>1&&values[0] is string id&&id.Length>0&&values[1] is string playing&&id==playing;
 public object[] ConvertBack(object value,Type[] targetTypes,object parameter,CultureInfo culture)=>throw new NotSupportedException();
}
public sealed class CurrentArtworkConverter:IMultiValueConverter {
 public object? Convert(object[] values,Type targetType,object parameter,CultureInfo culture)=>values.Length>2&&values[0] is string id&&values[1] is string playing&&id==playing&&values[2] is ImageSource image?image:null;
 public object[] ConvertBack(object value,Type[] targetTypes,object parameter,CultureInfo culture)=>throw new NotSupportedException();
}
public sealed class TrackCountConverter:IValueConverter {
 public object Convert(object value,Type targetType,object parameter,CultureInfo culture){int count=value is int n?n:0;string word=count%100 is >=11 and <=14?"треков":count%10==1?"трек":count%10 is >=2 and <=4?"трека":"треков";return count+" "+word;}
 public object ConvertBack(object value,Type targetType,object parameter,CultureInfo culture)=>throw new NotSupportedException();
}
