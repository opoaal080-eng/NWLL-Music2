using System;
using System.Diagnostics;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Threading;
using System.Threading.Tasks;

namespace Nightwell.Native;
public partial class MainWindow
{
    bool startupHintsShown;
    async Task StudioSplash()
    {
        if(IsDesignPreview||Environment.GetCommandLineArgs().Contains("--native-smoke")||Content is not Grid root)return;
        var title=new TextBlock{Text="Nightwell Studio",FontSize=40,FontWeight=FontWeights.Light,Foreground=Brushes.White,
            HorizontalAlignment=HorizontalAlignment.Center,VerticalAlignment=VerticalAlignment.Center,Opacity=0};
        var overlay=new Grid{Background=new SolidColorBrush(Color.FromRgb(8,8,10)),IsHitTestVisible=false};
        overlay.Children.Add(title);Grid.SetRowSpan(overlay,root.RowDefinitions.Count);Panel.SetZIndex(overlay,100);
        root.Children.Add(overlay);
        title.BeginAnimation(OpacityProperty,new DoubleAnimation(0,1,TimeSpan.FromMilliseconds(380)));
        await Task.Delay(1050);
        overlay.BeginAnimation(OpacityProperty,new DoubleAnimation(1,0,TimeSpan.FromMilliseconds(450)));
        await Task.Delay(460);root.Children.Remove(overlay);
    }
    void ShowStartupHints()
    {
        if(startupHintsShown||IsDesignPreview)return;startupHintsShown=true;
        var panel=new StackPanel();
        panel.Children.Add(Label("Управляй своим ритмом"));
        void Hint(string icon,string title,string description){
            var row=new StackPanel{Orientation=Orientation.Horizontal,Margin=new Thickness(0,12,0,12)};
            var glyph=NightwellIcons.Draw(icon,26);glyph.Margin=new Thickness(0,0,16,0);row.Children.Add(glyph);
            var text=new StackPanel{MaxWidth=340};text.Children.Add(new TextBlock{Text=title,FontSize=16,FontWeight=FontWeights.SemiBold});
            text.Children.Add(new TextBlock{Text=description,TextWrapping=TextWrapping.Wrap,Opacity=.65,Margin=new Thickness(0,5,0,0)});
            row.Children.Add(text);panel.Children.Add(row);
        }
        Hint("play","Новая подборка","Удерживай Play на главной или нажми правой кнопкой мыши.");
        Hint("repeat","Умный повтор","Удерживай повтор в плеере и задай число прослушиваний.");
        Hint("library","Твоя медиатека","Открывай избранное, плейлисты, офлайн и историю через нижнюю панель.");
        var done=new Button{Content="Понятно",Style=(Style)FindResource("PrimaryButton")};panel.Children.Add(done);
        var window=Sheet("Nightwell Music",panel,480);done.Click+=(_,_)=>window.Close();
    }
}
public sealed class WinterSnow : FrameworkElement
{
    readonly Stopwatch clock=Stopwatch.StartNew();
    readonly DispatcherTimer timer=new(DispatcherPriority.Background){Interval=TimeSpan.FromMilliseconds(50)};
    readonly double[] x=new double[70], y=new double[70], speed=new double[70], size=new double[70];
    readonly SolidColorBrush[] brushes={new(Color.FromArgb(65,235,244,255)),new(Color.FromArgb(100,235,244,255)),new(Color.FromArgb(145,245,249,255))};
    Window? owner;
    public WinterSnow(){
        var rng=new Random(1226);
        for(int i=0;i<x.Length;i++){x[i]=rng.NextDouble();y[i]=rng.NextDouble();speed[i]=.015+rng.NextDouble()*.04;size[i]=.7+rng.NextDouble()*1.5;}
        timer.Tick+=(_,_)=>InvalidateVisual();
        Loaded+=(_,_)=>{owner=Window.GetWindow(this);if(owner!=null)owner.StateChanged+=StateChanged;Refresh();};
        Unloaded+=(_,_)=>{timer.Stop();if(owner!=null)owner.StateChanged-=StateChanged;owner=null;};
        IsVisibleChanged+=(_,_)=>Refresh();
    }
    void StateChanged(object? sender,EventArgs e)=>Refresh();
    void Refresh(){if(IsLoaded&&IsVisible&&owner?.WindowState!=WindowState.Minimized&&SystemParameters.ClientAreaAnimation)timer.Start();else timer.Stop();}
    protected override void OnRender(DrawingContext dc){
        base.OnRender(dc);
        double t=SystemParameters.ClientAreaAnimation?clock.Elapsed.TotalSeconds:0;
        for(int i=0;i<x.Length;i++){
            double px=((x[i]+.014*Math.Sin(t*.4+i)+1)%1)*ActualWidth;
            double py=((y[i]+t*speed[i])%1)*ActualHeight;
            dc.DrawEllipse(brushes[i%3],null,new Point(px,py),size[i],size[i]);
        }
    }
}
