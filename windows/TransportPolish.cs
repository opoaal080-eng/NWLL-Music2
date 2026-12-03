using System;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;

namespace Nightwell.Native;
public partial class MainWindow
{
    int smartRemaining;
    string smartTrack="";
    bool repeatHoldConsumed;
    void SetupSmartRepeat()
    {
        var hold=new System.Windows.Threading.DispatcherTimer{Interval=TimeSpan.FromMilliseconds(600)};
        hold.Tick+=(_,_)=>{hold.Stop();if(!RepeatButton.IsPressed)return;repeatHoldConsumed=true;OpenSmartRepeat();};
        RepeatButton.PreviewMouseLeftButtonDown+=(_,_)=>{repeatHoldConsumed=false;hold.Start();};
        RepeatButton.PreviewMouseLeftButtonUp+=(_,_)=>hold.Stop();
        RepeatButton.LostMouseCapture+=(_,_)=>hold.Stop();
        RepeatButton.MouseLeave+=(_,_)=>hold.Stop();
        RepeatButton.PreviewKeyDown+=(_,_)=>repeatHoldConsumed=false;
        var menu=new ContextMenu();var smart=new MenuItem{Header="Умный повтор"};smart.Click+=(_,_)=>OpenSmartRepeat();menu.Items.Add(smart);RepeatButton.ContextMenu=menu;
    }
    void OpenSmartRepeat()
    {
        if(Current==null)return;
        var panel=new StackPanel();panel.Children.Add(Label("Сколько раз воспроизвести трек?"));
        var number=new TextBox{Text=(smartTrack==currentID&&smartRemaining>0?smartRemaining+1:2).ToString(),TextAlignment=TextAlignment.Center,FontSize=23};
        var row=new DockPanel();var minus=new Button{Content=NightwellIcons.Draw("minus",18),Width=44};var plus=new Button{Content=NightwellIcons.Draw("plus",18),Width=44};
        DockPanel.SetDock(minus,System.Windows.Controls.Dock.Left);DockPanel.SetDock(plus,System.Windows.Controls.Dock.Right);
        row.Children.Add(minus);row.Children.Add(plus);row.Children.Add(number);panel.Children.Add(row);
        int Value()=>int.TryParse(number.Text,out var n)?Math.Clamp(n,1,100):2;
        minus.Click+=(_,_)=>number.Text=Math.Max(1,Value()-1).ToString();plus.Click+=(_,_)=>number.Text=Math.Min(100,Value()+1).ToString();
        var save=new Button{Content="Применить",Style=(Style)FindResource("PrimaryButton")};panel.Children.Add(save);
        var expected=currentID;var window=Sheet("Умный повтор",panel,270);
        save.Click+=(_,_)=>{if(expected==currentID){repeat=0;smartTrack=expected;smartRemaining=Value()-1;UpdatePlaybackChrome();}window.Close();};
    }
    void ClearSmartRepeat(){smartRemaining=0;smartTrack="";}
    bool ConsumeSmartRepeat()
    {
        if(smartRemaining<=0||smartTrack!=currentID){ClearSmartRepeat();return false;}
        smartRemaining--;return true;
    }

    CancellationTokenSource? transportRamp;
    bool? transportTarget;
    double transportGain=1;
    void ResetTransportRamp()
    {
        transportRamp?.Cancel();transportRamp=null;transportTarget=null;transportGain=1;
    }
    async Task ToggleWithFade()
    {
        bool play=!(transportTarget??audioPlaying);
        transportRamp?.Cancel();
        var request=CancellationTokenSource.CreateLinkedTokenSource(lifetime.Token);
        transportRamp=request;transportTarget=play;
        var token=request.Token;var expected=player;var id=currentID;
        try {
            if(play){
                bool started=false;
                await AudioCommand(()=>{if(token.IsCancellationRequested||player!=expected)return; if(!player.IsPlaying){player.Volume=0;player.Play();started=true;}});
                if(started){transportGain=0;System.Threading.Volatile.Write(ref appliedVolume,-1);lastKnownVolume=-1;}
            }
            double from=transportGain,to=play?1:0;
            for(int step=1;step<=10;step++){
                token.ThrowIfCancellationRequested();if(player!=expected||currentID!=id)return;
                double x=step/10.0;transportGain=from+(to-from)*(x*x*(3-2*x));
                ScheduleVolumeUpdate();await Task.Delay(20,token);
            }
            if(!play){
                await AudioCommand(()=>{if(!token.IsCancellationRequested&&player==expected){pausedAtMs=Math.Max(0,player.Time);player.SetPause(true);}});
            }
        }catch(OperationCanceledException){}
        finally {if(ReferenceEquals(transportRamp,request)){transportRamp=null;transportTarget=null;}request.Dispose();}
    }
}
