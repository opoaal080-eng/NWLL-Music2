using System.Diagnostics;
using System.Windows;
using System.Windows.Media;
namespace Nightwell.Native;
// A bounded vector scene. No blur effects, audio capture, or extra media decoder.
public sealed class RibbonScene:FrameworkElement {
 readonly Stopwatch clock=Stopwatch.StartNew();
 readonly RadialGradientBrush[] glows=new RadialGradientBrush[3];
 readonly LinearGradientBrush[] silk=new LinearGradientBrush[3];
 readonly SolidColorBrush edgeBrush=new(Color.FromArgb(52,155,155,155));
 readonly LinearGradientBrush shade=new(Color.FromArgb(130,12,12,12),Color.FromArgb(10,12,12,12),0);
 double last,phase=.8,energy,speed=.07;bool hooked;Window? owner;
 Color first=Color.FromRgb(123,123,123),second=Color.FromRgb(106,106,106),targetFirst=Color.FromRgb(123,123,123),targetSecond=Color.FromRgb(106,106,106);
 public bool Playing{get;set;}public bool Focused{get;set;}public bool EdgeOnly{get;set;}public double Intensity{get;set;}=1;
 public double? PreviewPhase{get;set;}
 public long RenderedFrames{get;private set;}
 public RibbonScene(){
  IsHitTestVisible=false;
  for(int i=0;i<3;i++){
   glows[i]=new RadialGradientBrush{ColorInterpolationMode=ColorInterpolationMode.ScRgbLinearInterpolation};foreach(double offset in new[]{0.0,.22,.46,.70,.87,1.0})glows[i].GradientStops.Add(new GradientStop(Colors.Transparent,offset));
   silk[i]=new LinearGradientBrush{StartPoint=new Point(0,0),EndPoint=new Point(.3,1)};
   foreach(var offset in new[]{0.0,.24,.52,.75,1.0})silk[i].GradientStops.Add(new GradientStop(Colors.Transparent,offset));
  }
  Loaded+=(_,_)=>{owner=Window.GetWindow(this);if(owner!=null)owner.StateChanged+=OwnerStateChanged;Refresh();};
  IsVisibleChanged+=(_,_)=>Refresh();Unloaded+=(_,_)=>{Detach();if(owner!=null)owner.StateChanged-=OwnerStateChanged;owner=null;};
 }
 public void SetPalette(Color a,Color b){targetFirst=a;targetSecond=b;}
 static Color Neutral(Color value){byte light=(byte)(.2126*value.R+.7152*value.G+.0722*value.B);return Color.FromRgb(light,light,light);}
 public void ResetPalette()=>SetPalette(Color.FromRgb(123,123,123),Color.FromRgb(106,106,106));
 void OwnerStateChanged(object? sender,EventArgs args)=>Refresh();
 void Refresh(){if(IsVisible&&IsLoaded&&Opacity>0.001&&owner?.WindowState!=WindowState.Minimized){if(!hooked){last=clock.Elapsed.TotalSeconds;CompositionTarget.Rendering+=Frame;hooked=true;}}else Detach();}
 void Detach(){if(hooked)CompositionTarget.Rendering-=Frame;hooked=false;}
 void Frame(object? sender,EventArgs args){
  double now=clock.Elapsed.TotalSeconds;int fps=(RenderCapability.Tier>>16)==0?(Playing?12:8):(Playing?24:12);
  if(now-last<1.0/fps)return;double dt=Math.Clamp(now-last,0,.12);last=now;
  energy+=( (Playing?.38+.38*Math.Clamp(Intensity,0,1):.10)-energy)*Math.Min(1,dt*2.0);
  speed+=((Playing?.19:.12)-speed)*Math.Min(1,dt*1.5);phase+=dt*speed;
  first=Blend(first,targetFirst,dt*1.6);second=Blend(second,targetSecond,dt*1.6);InvalidateVisual();
 }
 static Color Blend(Color a,Color b,double amount){amount=Math.Clamp(amount,0,1);return Color.FromRgb((byte)(a.R+(b.R-a.R)*amount),(byte)(a.G+(b.G-a.G)*amount),(byte)(a.B+(b.B-a.B)*amount));}
 static Color Alpha(Color color,int alpha)=>Color.FromArgb((byte)Math.Clamp(alpha,0,255),color.R,color.G,color.B);
 protected override void OnRender(DrawingContext dc){
  base.OnRender(dc);double w=ActualWidth,h=ActualHeight;if(w<2||h<2)return;RenderedFrames++;
  double t=PreviewPhase??phase,level=PreviewPhase.HasValue?(Playing?.76:.12):energy;
  dc.PushClip(new RectangleGeometry(new Rect(0,0,w,h)));
  dc.PushOpacity(Focused?.70:1);
  for(int i=0;i<3;i++){
   Color color=i==1?second:first;var glow=glows[i];for(int j=0;j<glow.GradientStops.Count;j++){double p=glow.GradientStops[j].Offset;double fade=1-p*p*(3-2*p);glow.GradientStops[j].Color=Alpha(color,(int)Math.Round(180*fade));}
   double x=EdgeOnly?(i==0?.15+.18*Math.Sin(t):i==1?.76+.16*Math.Cos(t*.7):.5):(i==0?-.06+.06*Math.Sin(t):i==1?1.06+.06*Math.Cos(t*.7):.5+.25*Math.Sin(t*.5));
   double y=EdgeOnly?-.13+.12*Math.Cos(t*.7+i):(i==2?1.12:.45+.32*Math.Sin(t*.6+i));
   double radiusX=w*(EdgeOnly?.49:i==2?.59:.54),radiusY=h*(EdgeOnly?.62:i==2?.62:.87);
   dc.PushOpacity(i==0?.52+level*.13:i==1?.43+level*.12:.30);
   dc.DrawEllipse(glow,null,new Point(w*x,h*y),radiusX,radiusY);dc.Pop();
  }
  dc.Pop();dc.Pop();
 }
}
