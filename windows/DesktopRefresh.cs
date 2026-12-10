using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Documents;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Threading;

namespace Nightwell.Native;
public partial class MainWindow
{
    bool desktopKaraoke, desktopSeeking, exactKaraokeWords=true;
    double karaokeSize=36;
    string karaokeKey="";
    int karaokeActive=-2;
    readonly List<(double Time, List<(double Time,Run Word)> Words, List<Run> Runs)> karaokeRows=new();
    string DesktopLyricsPreferences => Path.Combine(NativeAPI.Storage,"desktop-lyrics.json");

    System.Threading.Tasks.Task DesktopQueueTrack(Track track,bool next)
    {
        if(roomCode.Length>0){Status.Text="Изменение локальной очереди недоступно при совместном прослушивании";return System.Threading.Tasks.Task.CompletedTask;}
        if(Current==null){queue=new List<Track>{track};index=0;wave=false;PlayCurrent();return System.Threading.Tasks.Task.CompletedTask;}
        if(Current.id==track.id){Status.Text="Этот трек уже играет";return System.Threading.Tasks.Task.CompletedTask;}
        if(nextPreparing){Status.Text="Дождись переключения трека";return System.Threading.Tasks.Task.CompletedTask;}
        // Keep the current index stable; only remove duplicates from the future queue.
        for(int j=queue.Count-1;j>index;j--)if(queue[j].id==track.id)queue.RemoveAt(j);
        if(next){queue.Insert(index+1,track);shuffle=false;}
        else queue.Add(track);
        RefreshQueuePresentation();QueueSavePlayback();UpdatePlaybackChrome();
        Status.Text=next?"Трек будет следующим":"Трек добавлен в очередь";
        return System.Threading.Tasks.Task.CompletedTask;
    }
    void SetupDesktopRefresh()
    {
        try {
            using var doc=JsonDocument.Parse(File.ReadAllText(DesktopLyricsPreferences));
            if(doc.RootElement.TryGetProperty("size",out var size))karaokeSize=Math.Clamp(size.GetDouble(),24,48);
            if(doc.RootElement.TryGetProperty("words",out var words))exactKaraokeWords=words.GetBoolean();
        } catch { }
        DesktopSeek.AddHandler(UIElement.PreviewMouseLeftButtonDownEvent,new MouseButtonEventHandler((_,_)=>desktopSeeking=true),true);
        DesktopSeek.AddHandler(UIElement.PreviewMouseLeftButtonUpEvent,new MouseButtonEventHandler(async (_,_)=>{
            if(!desktopSeeking)return;
            desktopSeeking=false;
            if(Current==null||audioLength<=0)return;
            double target=Math.Clamp(DesktopSeek.Value,0,audioLength/1000.0);
            if(roomCode.Length>0)await Guard(()=>RoomCommand("seek",position:target));
            else _=AudioCommand(()=>player.Time=(long)(target*1000));
        }),true);
        DesktopSeek.LostMouseCapture+=(_,_)=>desktopSeeking=false;
        LyricsPanel.IsVisibleChanged+=(_,_)=>{if(!LyricsPanel.IsVisible&&desktopKaraoke)SetKaraoke(false);};
    }
    void UpdateDesktopSeek(double position,double duration)
    {
        if(!desktopSeeking){DesktopSeek.Maximum=duration;DesktopSeek.Value=Math.Clamp(position,0,duration);}
        DesktopElapsed.Text=Time(position);DesktopDuration.Text=Time(duration);
    }
    void DesktopShortcutClick(object sender,RoutedEventArgs e)
    { if(sender is Button {Tag:string target})Show(target); }
    async void KaraokeClick(object sender,RoutedEventArgs e)
    {
        if(Current==null){Status.Text="Сначала включи трек";return;}
        if(desktopKaraoke){CloseLyricsClick(sender,e);return;}
        CloseDesktopPanes();
        SetKaraoke(true);
        await Guard(()=>Lyrics(Current));
    }
    void RefreshLyricsAfterTrackChange(Track track)
    {
        if(desktopKaraoke&&PlayerPage.IsVisible){karaokeKey="";karaokeRows.Clear();karaokeActive=-2;_=Guard(()=>Lyrics(track));}
        else{LyricsPanel.Visibility=Visibility.Collapsed;Cover.Visibility=Visibility.Visible;}
    }
    void SetKaraoke(bool enabled)
    {
        if(desktopKaraoke==enabled)return;
        desktopKaraoke=enabled;
        timer.Interval=TimeSpan.FromMilliseconds(enabled?150:400);
        karaokeKey="";karaokeRows.Clear();karaokeActive=-2;
        lyricRunsKey="";lyricRuns.Clear();renderedLyric=int.MinValue;
        LyricsText.Inlines.Clear();
        LyricsText.FontSize=enabled?karaokeSize:26;
        LyricsText.LineHeight=enabled?karaokeSize*1.5:39;
        LyricsText.TextAlignment=enabled?TextAlignment.Center:TextAlignment.Left;
        PlayerLayout.ColumnDefinitions[0].Width=new GridLength(enabled?1.8:1,GridUnitType.Star);
        PlayerLayout.ColumnDefinitions[2].Width=new GridLength(1,GridUnitType.Star);
        KaraokeButton.Opacity=enabled?1:.75;
        KaraokeButton.ToolTip=enabled?"Закрыть караоке":"Караоке";
    }
    void SaveDesktopLyricsPreferences()
    {
        try {Directory.CreateDirectory(NativeAPI.Storage);File.WriteAllText(DesktopLyricsPreferences,JsonSerializer.Serialize(new{size=karaokeSize,words=exactKaraokeWords}));}catch{}
    }
    void AddDesktopLyricsSettings(StackPanel content)
    {
        content.Children.Add(SectionLabel("КАРАОКЕ"));
        var panel=new StackPanel();
        var label=new TextBlock{Text=$"Размер текста · {karaokeSize:0}",Margin=new Thickness(0,0,0,8)};
        var size=new Slider{Minimum=24,Maximum=48,TickFrequency=2,IsSnapToTickEnabled=true,Value=karaokeSize};
        size.ValueChanged+=(_,_)=>{karaokeSize=size.Value;label.Text=$"Размер текста · {karaokeSize:0}";if(desktopKaraoke){LyricsText.FontSize=karaokeSize;LyricsText.LineHeight=karaokeSize*1.5;}SaveDesktopLyricsPreferences();};
        var words=new CheckBox{Content="Подсвечивать слова при наличии точных таймингов",IsChecked=exactKaraokeWords};
        words.Click+=(_,_)=>{exactKaraokeWords=words.IsChecked==true;karaokeKey="";SaveDesktopLyricsPreferences();};
        panel.Children.Add(label);panel.Children.Add(size);panel.Children.Add(words);
        panel.Children.Add(new TextBlock{Text="Если есть только тайминги строк, подсвечивается вся строка. Вокал не удаляется.",TextWrapping=TextWrapping.Wrap,Foreground=SecondaryText,FontSize=12,Margin=new Thickness(0,8,0,0)});
        content.Children.Add(SettingsCard(panel));
    }
    static bool ReadWordTime(JsonElement word,out double time)
    {
        time=0;
        foreach(string key in new[]{"start","time","seconds","start_ms"})
            if(word.TryGetProperty(key,out var v)&&v.ValueKind==JsonValueKind.Number&&v.TryGetDouble(out time)){
                if(key=="start_ms")time/=1000;return double.IsFinite(time)&&time>=0;
            }
        return false;
    }
    async void SeekKaraokeLine(double seconds)
    {
        if(Current==null||audioLength<=0)return;
        double target=Math.Clamp(seconds,0,audioLength/1000.0);
        if(roomCode.Length>0)await Guard(()=>RoomCommand("seek",position:target));
        else _=AudioCommand(()=>player.Time=(long)(target*1000));
    }
    void RenderDesktopKaraoke(JsonElement lines,double position)
    {
        if(lines.ValueKind!=JsonValueKind.Array)return;
        if(karaokeKey!=lyricsID||karaokeRows.Count!=lines.GetArrayLength()||LyricsText.Inlines.Count==0)
        {
            karaokeKey=lyricsID;karaokeRows.Clear();LyricsText.Inlines.Clear();karaokeActive=-2;
            foreach(var line in lines.EnumerateArray())
            {
                if(!line.TryGetProperty("time",out var tm)||tm.ValueKind!=JsonValueKind.Number)continue;
                double start=tm.GetDouble();
                string text=line.TryGetProperty("text",out var raw)?raw.GetString()??"":"";
                var segments=new List<(double Time,string Text)>();
                if(exactKaraokeWords&&line.TryGetProperty("words",out var words)&&words.ValueKind==JsonValueKind.Array)
                {
                    double previous=start-.5;
                    foreach(var word in words.EnumerateArray()){
                        if(!ReadWordTime(word,out double at)||at<previous||!word.TryGetProperty("text",out var value)||value.ValueKind!=JsonValueKind.String){segments.Clear();break;}
                        previous=at;segments.Add((at,value.GetString()??""));
                    }
                    if(string.Concat(segments.Select(v=>v.Text)).Trim()!=text.Trim())segments.Clear();
                }
                var runs=new List<Run>();var timed=new List<(double,Run)>();
                if(segments.Count==0){var run=new Run(text);runs.Add(run);LyricsText.Inlines.Add(run);}
                else foreach(var segment in segments){var run=new Run(segment.Text);runs.Add(run);timed.Add((segment.Time,run));LyricsText.Inlines.Add(run);}
                foreach(var lyricRun in runs)lyricRun.MouseLeftButtonUp+=(_,e)=>{e.Handled=true;SeekKaraokeLine(start);};
                karaokeRows.Add((start,timed,runs));
                LyricsText.Inlines.Add(new LineBreak());LyricsText.Inlines.Add(new LineBreak());
            }
        }
        int active=karaokeRows.FindLastIndex(row=>row.Time<=position);
        for(int i=0;i<karaokeRows.Count;i++)
        {
            var row=karaokeRows[i];
            if(active!=karaokeActive)foreach(var run in row.Runs){run.Foreground=i==active?Brushes.White:new SolidColorBrush(Color.FromArgb((byte)(i<active?125:90),255,255,255));run.FontWeight=i==active?FontWeights.SemiBold:FontWeights.Normal;}
            if(i==active)foreach(var word in row.Words)word.Word.Foreground=position>=word.Time?Brushes.White:Brushes.Gray;
        }
        if(active!=karaokeActive&&active>=0&&karaokeRows[active].Runs.Count>0)
        {
            var run=karaokeRows[active].Runs[0];
            Dispatcher.BeginInvoke(DispatcherPriority.Background,new Action(()=>{
                if(!desktopKaraoke||!LyricsPanel.IsVisible||karaokeActive!=active)return;
                try{var rect=run.ContentStart.GetCharacterRect(LogicalDirection.Forward);if(!rect.IsEmpty)LyricsPanel.ScrollToVerticalOffset(Math.Max(0,rect.Top+LyricsText.Margin.Top-LyricsPanel.ViewportHeight*.36));}catch{}
            }));
        }
        karaokeActive=active;
    }
}
