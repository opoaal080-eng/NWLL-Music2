using System.Globalization;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Threading;
namespace Nightwell.Native;
internal static class TerminalAppearance {
 public static string Accent="65FFB1",Code="42D99A",Binary="35CBFF";
 public static bool Motion=true;
 public static double Speed=.8,Density=.7;
 public static string Valid(string? input,string fallback)=>System.Text.RegularExpressions.Regex.IsMatch(input??"",@"^#?[0-9A-Fa-f]{6}$")?input!.TrimStart('#').ToUpperInvariant():fallback;
 public static Color ColorOf(string hex)=>(Color)ColorConverter.ConvertFromString("#"+Valid(hex,"65FFB1"));
 public static Color Readable(string hex){var c=ColorOf(hex);double l=(c.R*.2126+c.G*.7152+c.B*.0722)/255;double a=Math.Max(0,(.53-l)/Math.Max(.001,1-l));byte B(byte v)=>(byte)Math.Clamp(Math.Round(v+(255-v)*a),0,255);return Color.FromRgb(B(c.R),B(c.G),B(c.B));}
 public static string Hex(Color c)=>$"#{c.R:X2}{c.G:X2}{c.B:X2}";
 public static string Tint(Color c,double amount){byte B(byte v)=>(byte)Math.Clamp(Math.Round(7+v*amount),0,255);return Hex(Color.FromRgb(B(c.R),B(c.G),B(c.B)));}
}
internal sealed class TerminalCodeLayer:FrameworkElement {
 readonly DispatcherTimer timer=new(DispatcherPriority.Background){Interval=TimeSpan.FromMilliseconds(125)};
 readonly Typeface font=new(new FontFamily("Consolas"),FontStyles.Normal,FontWeights.Normal,FontStretches.Normal);
 readonly string[] lines={"nw://session --active","const stream = await audio.next();","[SYS] catalogue.index :: ready","fn play(track) -> Result<Audio>","cache::read(local.snapshot)","if (online) sync.delta();","0x4E 0x57 0x4C 0x4C","render.pipeline = stable","$ nightwell --local-first","{ queue: loaded, status: ok }"};
 double phase;
 public TerminalCodeLayer(){IsHitTestVisible=false;ClipToBounds=true;SetResourceReference(VisibilityProperty,"TerminalVisibility");timer.Tick+=(_,_)=>{if(!IsVisible||!TerminalAppearance.Motion){timer.Stop();return;}phase+=TerminalAppearance.Speed*2;InvalidateVisual();};Loaded+=(_,_)=>Refresh();Unloaded+=(_,_)=>timer.Stop();IsVisibleChanged+=(_,_)=>Refresh();}
 public void Refresh(){if(IsLoaded&&IsVisible&&TerminalAppearance.Motion)timer.Start();else timer.Stop();InvalidateVisual();}
 protected override void OnRender(DrawingContext dc){
  base.OnRender(dc);if(!IsVisible||ActualWidth<1||ActualHeight<1)return;
  var code=new SolidColorBrush(TerminalAppearance.ColorOf(TerminalAppearance.Code)){Opacity=.07};code.Freeze();
  var binary=new SolidColorBrush(TerminalAppearance.ColorOf(TerminalAppearance.Binary)){Opacity=.07};binary.Freeze();
  var line=new SolidColorBrush(TerminalAppearance.ColorOf(TerminalAppearance.Accent)){Opacity=.025};line.Freeze();
  var pen=new Pen(line,1);pen.Freeze();
  double dpi=VisualTreeHelper.GetDpi(this).PixelsPerDip;
  void Draw(string value,double x,double y,Brush brush,double size)=>dc.DrawText(new FormattedText(value,CultureInfo.InvariantCulture,FlowDirection.LeftToRight,font,size,brush,dpi),new Point(x,y));
  int count=(int)(4+9*TerminalAppearance.Density);double step=Math.Max(30,ActualHeight/Math.Max(1,count));
  for(int n=0;n<count;n++){double y=(n*step+phase)%(ActualHeight+24)-12;Draw(lines[n%lines.Length],18+(n%3)*22,y,code,12);}
  for(int c=0;c<Math.Min(14,(int)(ActualWidth/38*TerminalAppearance.Density));c++){double x=ActualWidth-22-c*26;for(int r=0;r<Math.Min(30,(int)(ActualHeight/21));r++){int bit=((r*17+c*7+(int)(phase/18))%3)==0?1:0;Draw(bit.ToString(),x,(r*23+phase*(.5+c%3*.15))%(ActualHeight+18)-12,binary,10);}}
  for(double y=0;y<ActualHeight;y+=6)dc.DrawLine(pen,new Point(0,y),new Point(ActualWidth,y));
 }
}
public partial class MainWindow {
 bool changingTerminalSettings;
 void ApplyTerminalPalette(){
  var c=TerminalAppearance.Readable(TerminalAppearance.Accent);string accent=TerminalAppearance.Hex(c);
  foreach(var key in new[]{"TextBrush","AccentBrush","SliderThumbBrush","SliderActiveBrush","PlayerHoverOutlineBrush"})SetThemeToken(key,accent);
  foreach(var key in new[]{"SecondaryBrush","MutedBrush","SideSecondaryBrush"})SetThemeToken(key,TerminalAppearance.Tint(c,.70));
  foreach(var key in new[]{"WindowBrush","RailBrush","PaneBrush","DockBrush","SurfaceBrush","CollectionSurfaceBrush","FavoritesSurfaceBrush","RaisedBrush","InputBrush","HoverBrush","LineBrush","AccentSurfaceBrush","SelectionBrush","SidebarSelectionBrush","PrimaryButtonBrush","PrimaryHoverBrush","PrimaryPressedBrush","QuietHoverBrush","QuietPressedBrush","PlayerButtonBrush","PlayerHoverBrush","PlayerPressedBrush","PlayerOutlineBrush","PlayerActionBrush","PlayerActionHoverBrush","PlayerActionPressedBrush","PlayerActionOutlineBrush","PlayerActiveBrush","SliderInactiveBrush"}){
   double level=key switch{"WindowBrush"=>0,"RailBrush" or "PaneBrush"=>.025,"SurfaceBrush" or "DockBrush" or "CollectionSurfaceBrush"=>.045,"InputBrush" or "RaisedBrush"=>.075,"LineBrush" or "PlayerOutlineBrush" or "PlayerActionOutlineBrush"=>.36,"HoverBrush" or "PrimaryHoverBrush" or "PlayerHoverBrush" or "PlayerActionHoverBrush"=>.24,"SelectionBrush" or "SidebarSelectionBrush" or "AccentSurfaceBrush"=>.19,_=>.13};SetThemeToken(key,TerminalAppearance.Tint(c,level));
  }
 }
 FrameworkElement TerminalSettingsPanel(){
  var panel=new StackPanel{Margin=new Thickness(0,10,0,0)};panel.SetResourceReference(VisibilityProperty,"TerminalVisibility");
  panel.Children.Add(Label("TERMINAL // CUSTOMIZE"));
  var boxes=new List<TextBox>();
  void Field(string label,string hex){panel.Children.Add(Label(label));var b=new TextBox{Text=hex,MaxLength=7};boxes.Add(b);panel.Children.Add(b);}
  Field("Акцент · HEX",TerminalAppearance.Accent);Field("Строки кода · HEX",TerminalAppearance.Code);Field("Двоичный поток · HEX",TerminalAppearance.Binary);
  var motion=new CheckBox{Content="Анимация кода",IsChecked=TerminalAppearance.Motion,Margin=new Thickness(0,8,0,0)};panel.Children.Add(motion);
  panel.Children.Add(Label("Скорость"));var speed=new Slider{Minimum=.15,Maximum=2,Value=TerminalAppearance.Speed};panel.Children.Add(speed);
  panel.Children.Add(Label("Плотность"));var density=new Slider{Minimum=.1,Maximum=1,Value=TerminalAppearance.Density};panel.Children.Add(density);
  var note=new TextBlock{TextWrapping=TextWrapping.Wrap};panel.Children.Add(note);
  var apply=new Button{Content="Применить цвета и движение"};panel.Children.Add(apply);
  apply.Click+=(_,_)=>{var colors=boxes.Select(b=>TerminalAppearance.Valid(b.Text,"")).ToArray();if(colors.Any(string.IsNullOrEmpty)){note.Text="Укажи шесть шестнадцатеричных цифр.";return;}TerminalAppearance.Accent=colors[0];TerminalAppearance.Code=colors[1];TerminalAppearance.Binary=colors[2];TerminalAppearance.Motion=motion.IsChecked==true;TerminalAppearance.Speed=speed.Value;TerminalAppearance.Density=density.Value;ApplyVisualTheme("terminal");note.Text="Применено.";};
  var reset=new Button{Content="Сбросить цвета"};panel.Children.Add(reset);reset.Click+=(_,_)=>{boxes[0].Text="65FFB1";boxes[1].Text="42D99A";boxes[2].Text="35CBFF";motion.IsChecked=true;speed.Value=.8;density.Value=.7;apply.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));};
  return panel;
 }
}
