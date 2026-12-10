using System;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Data;
using System.Windows.Automation;
using System.Windows.Threading;

namespace Nightwell.Native;
internal static class DesktopMotion
{
 static bool Enabled=>SystemParameters.ClientAreaAnimation;
 internal static void Register(){
  EventManager.RegisterClassHandler(typeof(ButtonBase),UIElement.PreviewMouseLeftButtonDownEvent,new MouseButtonEventHandler((s,e)=>{if(s is Button b)Pulse(b,.96);}),true);
  EventManager.RegisterClassHandler(typeof(ButtonBase),UIElement.PreviewMouseLeftButtonUpEvent,new MouseButtonEventHandler((s,e)=>{if(s is Button b)Pulse(b,1);}),true);
  EventManager.RegisterClassHandler(typeof(ButtonBase),UIElement.MouseEnterEvent,new MouseEventHandler((s,e)=>{if(s is Button b&&!b.IsPressed)Pulse(b,1.015);}),true);
  EventManager.RegisterClassHandler(typeof(ButtonBase),UIElement.LostMouseCaptureEvent,new MouseEventHandler((s,e)=>{if(s is Button b)Pulse(b,b.IsMouseOver?1.015:1);}),true);
  EventManager.RegisterClassHandler(typeof(ButtonBase),UIElement.MouseLeaveEvent,new MouseEventHandler((s,e)=>{if(s is Button b)Pulse(b,1);}),true);
  EventManager.RegisterClassHandler(typeof(ContextMenu),ContextMenu.OpenedEvent,new RoutedEventHandler((s,e)=>{if(s is ContextMenu menu)Reveal(menu,180);}));
  EventManager.RegisterClassHandler(typeof(Window),FrameworkElement.LoadedEvent,new RoutedEventHandler((s,e)=>{if(s is Window w&&w is not MainWindow&&w.Content is FrameworkElement content)Reveal(content,220);}));
 }
 static void Pulse(Button b,double target){
  if(!Enabled||!b.IsEnabled)return;
  if(b.RenderTransform is not ScaleTransform scale){if(b.RenderTransform!=null&&!b.RenderTransform.Value.IsIdentity)return;scale=new ScaleTransform(1,1);b.RenderTransformOrigin=new Point(.5,.5);b.RenderTransform=scale;}
  if(scale.IsFrozen)return;
  var duration=TimeSpan.FromMilliseconds(target==1?160:90);
  scale.BeginAnimation(ScaleTransform.ScaleXProperty,new DoubleAnimation(target,duration){EasingFunction=new QuadraticEase{EasingMode=EasingMode.EaseOut}});
  scale.BeginAnimation(ScaleTransform.ScaleYProperty,new DoubleAnimation(target,duration){EasingFunction=new QuadraticEase{EasingMode=EasingMode.EaseOut}});
 }
 internal static void Reveal(FrameworkElement element,int ms){
  if(!Enabled||!element.IsVisible)return;
  element.BeginAnimation(UIElement.OpacityProperty,new DoubleAnimation(.45,element.Opacity,TimeSpan.FromMilliseconds(ms)){EasingFunction=new CubicEase{EasingMode=EasingMode.EaseOut},FillBehavior=FillBehavior.Stop});
 }
 internal static object? ClickedItem(ItemsControl list,object source){
  for(var v=source as DependencyObject;v!=null;v=v is Visual||v is System.Windows.Media.Media3D.Visual3D?VisualTreeHelper.GetParent(v):LogicalTreeHelper.GetParent(v)){
   if(v is ButtonBase||v is ScrollBar||v is Thumb)return null;
   if(v is ListBoxItem item)return list.ItemContainerGenerator.ItemFromContainer(item);
   if(ReferenceEquals(v,list))break;
  }return null;
 }
}
public sealed class DesktopPlayingIndicator:FrameworkElement
{
 public static readonly DependencyProperty TrackIdProperty=DependencyProperty.Register(nameof(TrackId),typeof(string),typeof(DesktopPlayingIndicator),new FrameworkPropertyMetadata("",FrameworkPropertyMetadataOptions.AffectsRender,Changed));
 public static readonly DependencyProperty ActiveIdProperty=DependencyProperty.Register(nameof(ActiveId),typeof(string),typeof(DesktopPlayingIndicator),new FrameworkPropertyMetadata("",FrameworkPropertyMetadataOptions.AffectsRender,Changed));
 public static readonly DependencyProperty AudibleProperty=DependencyProperty.Register(nameof(Audible),typeof(bool),typeof(DesktopPlayingIndicator),new FrameworkPropertyMetadata(false,FrameworkPropertyMetadataOptions.AffectsRender,Changed));
 public string TrackId{get=>(string)GetValue(TrackIdProperty);set=>SetValue(TrackIdProperty,value);}
 public string ActiveId{get=>(string)GetValue(ActiveIdProperty);set=>SetValue(ActiveIdProperty,value);}
 public bool Audible{get=>(bool)GetValue(AudibleProperty);set=>SetValue(AudibleProperty,value);}
 readonly DispatcherTimer timer=new(){Interval=TimeSpan.FromMilliseconds(45)};
 bool Active=>!string.IsNullOrEmpty(TrackId)&&TrackId==ActiveId;
 public DesktopPlayingIndicator(){
  timer.Tick+=(_,_)=>InvalidateVisual();Loaded+=(_,_)=>{if(Application.Current.MainWindow is MainWindow m){SetBinding(ActiveIdProperty,new Binding(nameof(MainWindow.PlayingTrackId)){Source=m});SetBinding(AudibleProperty,new Binding(nameof(MainWindow.TrackAudible)){Source=m});}Update();};
  Unloaded+=(_,_)=>timer.Stop();IsVisibleChanged+=(_,_)=>Update();
 }
 static void Changed(DependencyObject d,DependencyPropertyChangedEventArgs e)=>((DesktopPlayingIndicator)d).Update();
 void Update(){if(IsLoaded&&IsVisible&&Active&&Audible&&SystemParameters.ClientAreaAnimation)timer.Start();else timer.Stop();AutomationProperties.SetName(this,Active?(Audible?"Сейчас играет":"На паузе"):"");InvalidateVisual();}
 protected override void OnRender(DrawingContext dc){base.OnRender(dc);if(!Active)return;double w=ActualWidth/7.5,h=ActualHeight;var brush=Brushes.White;var outline=new Pen(new SolidColorBrush(Color.FromArgb(180,0,0,0)),1);for(int i=0;i<4;i++){double height=h*(Audible&&SystemParameters.ClientAreaAnimation ? .25+.65*Math.Abs(Math.Sin(Environment.TickCount64/180.0+i*1.1)):.28);dc.DrawRoundedRectangle(brush,outline,new Rect(i*w*2,(h-height)/2,w,height),w/2,w/2);}}
}
public partial class MainWindow
{
 StackPanel TrackIndicatorLabel(string id,string label){var row=new StackPanel{Orientation=Orientation.Horizontal};row.Children.Add(new DesktopPlayingIndicator{TrackId=id,Width=20,Height=16,Margin=new Thickness(0,0,8,0)});row.Children.Add(new TextBlock{Text=label,TextTrimming=TextTrimming.CharacterEllipsis});return row;}
 readonly DispatcherTimer lyricMotion=new(){Interval=TimeSpan.FromMilliseconds(16)};
 double lyricFrom,lyricTo;long lyricMotionStart;bool lyricMotionReady;
 void CancelLyricsMotion()=>lyricMotion.Stop();
 void ScrollLyricsSmooth(double target){
  target=Math.Clamp(target,0,LyricsPanel.ScrollableHeight);
  if(!SystemParameters.ClientAreaAnimation||IsDesignPreview){LyricsPanel.ScrollToVerticalOffset(target);return;}
  if(!lyricMotionReady){lyricMotionReady=true;lyricMotion.Tick+=(_,_)=>{double p=Math.Clamp((Environment.TickCount64-lyricMotionStart)/330.0,0,1);LyricsPanel.ScrollToVerticalOffset(lyricFrom+(lyricTo-lyricFrom)*(1-Math.Pow(1-p,3)));if(p>=1||!LyricsPanel.IsVisible)lyricMotion.Stop();};}
  lyricFrom=LyricsPanel.VerticalOffset;lyricTo=target;lyricMotionStart=Environment.TickCount64;lyricMotion.Start();
 }
}
