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
    DateTime lyricsFetchedAt=DateTime.MinValue;
    static readonly Brush FutureLyric=FrozenLyric(90,255,255,255), PastLyric=FrozenLyric(120,255,255,255), ActivePendingLyric=FrozenLyric(115,255,255,255);
    static Brush FrozenLyric(byte a,byte r,byte g,byte b){var brush=new SolidColorBrush(Color.FromArgb(a,r,g,b));brush.Freeze();return brush;}
    readonly List<bool> exactLyricRows=new();
    readonly Dictionary<Run,double> lyricEnds=new();
    readonly Dictionary<Run,LinearGradientBrush> lyricFills=new();
    static bool ReadWordEnd(JsonElement word,out double end){end=0;foreach(string key in new[]{"end","end_ms"})if(word.TryGetProperty(key,out var v)&&v.ValueKind==JsonValueKind.Number&&v.TryGetDouble(out end)){if(key=="end_ms")end/=1000;return double.IsFinite(end)&&end>=0;}return false;}
    void PaintTimedWord(Run run,double start,double position){double end=lyricEnds.GetValueOrDefault(run,start+.4);double progress=Math.Clamp((position-start)/Math.Max(.06,end-start),0,1);if(progress<=0){if(!ReferenceEquals(run.Foreground,ActivePendingLyric))run.Foreground=ActivePendingLyric;return;}if(progress>=1){if(!ReferenceEquals(run.Foreground,Brushes.White))run.Foreground=Brushes.White;return;}if(!lyricFills.TryGetValue(run,out var brush)){brush=new LinearGradientBrush{StartPoint=new Point(0,.5),EndPoint=new Point(1,.5),GradientStops=new GradientStopCollection{new GradientStop(Colors.White,0),new GradientStop(Colors.White,0),new GradientStop(Color.FromArgb(115,255,255,255),0),new GradientStop(Color.FromArgb(115,255,255,255),1)}};lyricFills[run]=brush;}brush.GradientStops[1].Offset=progress;brush.GradientStops[2].Offset=Math.Min(1,progress+.025);run.Foreground=brush;}
    void ApplyQueueSpace(){if(DesktopContentArea==null)return;bool open=queuePane?.Visibility==Visibility.Visible;double available=desktopWorkspace?.ActualWidth??0;bool separate=available>=920;double width=separate?Math.Min(350,available*.34):Math.Max(0,available-32);DesktopContentArea.Margin=new Thickness(0,0,open&&separate?width+16:0,0);bool other=settingsPane?.Visibility==Visibility.Visible||profilePane?.Visibility==Visibility.Visible||familyPane?.Visibility==Visibility.Visible;DesktopContentArea.Visibility=other||open&&!separate?Visibility.Hidden:Visibility.Visible;if(queuePane!=null){queuePane.Width=width;queuePane.Background=Brushes.Transparent;queuePane.BorderThickness=separate?new Thickness(1,0,0,0):new Thickness(0);queuePane.HorizontalAlignment=separate?HorizontalAlignment.Right:HorizontalAlignment.Stretch;}}
    void LayoutDesktopLyrics(){bool open=LyricsPanel.Visibility==Visibility.Visible;Grid.SetColumn(PlayerArtworkPane,open?2:0);Grid.SetColumn(PlayerControlsPane,open?0:2);PlayerLayout.ColumnDefinitions[0].Width=new GridLength(open?1:1,GridUnitType.Star);PlayerLayout.ColumnDefinitions[2].Width=new GridLength(open?1.85:1,GridUnitType.Star);PlayerLayout.MaxWidth=open?1440:1120;timer.Interval=TimeSpan.FromMilliseconds(open?80:400);LyricsText.TextAlignment=TextAlignment.Left;}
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
        DesktopSeek.LostMouseCapture+=(_,_)=>Dispatcher.BeginInvoke(DispatcherPriority.Background,new Action(()=>desktopSeeking=false));
        FullSeek.LostMouseCapture+=(_,_)=>Dispatcher.BeginInvoke(DispatcherPriority.Background,new Action(()=>scrubbing=false));
        DesktopSeek.PreviewKeyUp+=async(_,e)=>{if(e.Key is Key.Left or Key.Right or Key.Home or Key.End or Key.PageUp or Key.PageDown){await CommitDesktopSeek(DesktopSeek.Value);e.Handled=true;}};
        FullSeek.PreviewKeyUp+=async(_,e)=>{if(e.Key is Key.Left or Key.Right or Key.Home or Key.End or Key.PageUp or Key.PageDown){await CommitDesktopSeek(FullSeek.Value);e.Handled=true;}};
        LyricsPanel.PreviewMouseWheel+=(_,_)=>lyricsManualScrollUntil=Environment.TickCount64+4000;
        LyricsPanel.IsVisibleChanged+=(_,_)=>LayoutDesktopLyrics();
    }
    long lyricsManualScrollUntil;
    async System.Threading.Tasks.Task CommitDesktopSeek(double position){if(Current==null||audioLength<=0)return;double target=Math.Clamp(position,0,audioLength/1000.0);lyricsManualScrollUntil=0;pendingSeek=null;if(roomCode.Length>0)await Guard(()=>RoomCommand("seek",position:target));else await AudioCommand(()=>player.Time=(long)(target*1000));}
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
        if(desktopKaraoke&&LyricsPanel.Visibility==Visibility.Visible){CloseLyricsClick(sender,e);return;}
        CloseDesktopPanes();
        SetKaraoke(true);
        await Guard(()=>Lyrics(Current));
    }
    void RefreshLyricsAfterTrackChange(Track track)
    {
        if(LyricsPanel.Visibility==Visibility.Visible&&PlayerPage.Visibility==Visibility.Visible){karaokeKey="";karaokeRows.Clear();karaokeActive=-2;_=Guard(()=>Lyrics(track));}
        else{LyricsPanel.Visibility=Visibility.Collapsed;Cover.Visibility=Visibility.Visible;}
    }
    void SetKaraoke(bool enabled)
    {
        if(desktopKaraoke==enabled)return;
        desktopKaraoke=enabled;
        
        karaokeKey="";karaokeRows.Clear();karaokeActive=-2;
        lyricRunsKey="";lyricRuns.Clear();renderedLyric=int.MinValue;
        LyricsText.Inlines.Clear();
        LyricsText.FontSize=enabled?karaokeSize:30;
        LyricsText.LineHeight=enabled?karaokeSize*1.45:44;
        LayoutDesktopLyrics();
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
        panel.Children.Add(new TextBlock{Text="Если нет точных таймингов слов, подсветка рассчитывается приблизительно. Вокал не удаляется.",TextWrapping=TextWrapping.Wrap,Foreground=SecondaryText,FontSize=12,Margin=new Thickness(0,8,0,0)});
        content.Children.Add(SettingsCard(panel));
    }
    static string NormalizeLyric(string value)=>System.Text.RegularExpressions.Regex.Replace(value.Trim(),@"\s+"," ");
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
        lyricsManualScrollUntil=0;
        double target=Math.Clamp(seconds,0,audioLength/1000.0);
        if(roomCode.Length>0)await Guard(()=>RoomCommand("seek",position:target));
        else _=AudioCommand(()=>player.Time=(long)(target*1000));
    }
    void RenderDesktopKaraoke(JsonElement lines,double position)
    {
        if(lines.ValueKind!=JsonValueKind.Array)return;
        if(karaokeKey!=lyricsID||karaokeRows.Count!=lines.GetArrayLength()||LyricsText.Inlines.Count==0)
        {
            karaokeKey=lyricsID;karaokeRows.Clear();exactLyricRows.Clear();lyricEnds.Clear();lyricFills.Clear();LyricsText.Inlines.Clear();karaokeActive=-2;
            var all=lines.EnumerateArray().Where(v=>v.TryGetProperty("time",out var vtime)&&vtime.ValueKind==JsonValueKind.Number).OrderBy(v=>v.GetProperty("time").GetDouble()).ToArray();
            for(int lineIndex=0;lineIndex<all.Length;lineIndex++)
            {
                var line=all[lineIndex];
                if(!line.TryGetProperty("time",out var tm)||tm.ValueKind!=JsonValueKind.Number)continue;
                double start=tm.GetDouble();
                string text=line.TryGetProperty("text",out var raw)?raw.GetString()??"":"";
                var segments=new List<(double Time,string Text)>();var explicitEnds=new List<double>();
                if(exactKaraokeWords&&line.TryGetProperty("words",out var words)&&words.ValueKind==JsonValueKind.Array)
                {
                    double previous=start-.5;
                    foreach(var word in words.EnumerateArray()){
                        if(!ReadWordTime(word,out double at)||at<previous||!word.TryGetProperty("text",out var value)||value.ValueKind!=JsonValueKind.String){segments.Clear();break;}
                        previous=at;segments.Add((at,value.GetString()??""));explicitEnds.Add(ReadWordEnd(word,out var e)&&e>at?e:double.NaN);
                    }
                    if(NormalizeLyric(string.Concat(segments.Select(v=>v.Text)))!=NormalizeLyric(text)){
                        if(NormalizeLyric(string.Join(" ",segments.Select(v=>v.Text)))==NormalizeLyric(text)){
                            for(int k=0;k<segments.Count-1;k++)if(!segments[k].Text.EndsWith(" "))segments[k]=(segments[k].Time,segments[k].Text+" ");
                        }else segments.Clear();
                    }
                }
                bool exact=segments.Count>0;
                if(!exact&&exactKaraokeWords){
                    var parts=System.Text.RegularExpressions.Regex.Matches(text,@"\S+\s*").Cast<System.Text.RegularExpressions.Match>().Select(v=>v.Value).ToArray();
                    double end=lineIndex+1<all.Length?all[lineIndex+1].GetProperty("time").GetDouble():start+4;
                    double duration=Math.Max(.2,Math.Min(end-start,Math.Max(1.1,parts.Length*1.35)));
                    double total=parts.Sum(v=>Math.Max(2,v.Trim().Length)),elapsed=0;
                    foreach(string part in parts){segments.Add((start+duration*elapsed/Math.Max(1,total),part));elapsed+=Math.Max(2,part.Trim().Length);}
                }
                exactLyricRows.Add(exact);
                var runs=new List<Run>();var timed=new List<(double,Run)>();
                if(segments.Count==0){var run=new Run(text);runs.Add(run);LyricsText.Inlines.Add(run);}
                else for(int k=0;k<segments.Count;k++){var segment=segments[k];var run=new Run(segment.Text);runs.Add(run);timed.Add((segment.Time,run));LyricsText.Inlines.Add(run);double next=k+1<segments.Count?segments[k+1].Time:Math.Min(segment.Time+1.1,lineIndex+1<all.Length?all[lineIndex+1].GetProperty("time").GetDouble():segment.Time+1.1);double end=exact&&k<explicitEnds.Count&&double.IsFinite(explicitEnds[k])?explicitEnds[k]:next;lyricEnds[run]=Math.Max(segment.Time+.06,Math.Min(end,segment.Time+4));}
                foreach(var lyricRun in runs)lyricRun.MouseLeftButtonUp+=(_,e)=>{e.Handled=true;SeekKaraokeLine(start);};
                foreach(var lyricRun in runs){lyricRun.FontWeight=FontWeights.SemiBold;lyricRun.Foreground=FutureLyric;}
                karaokeRows.Add((start,timed,runs));
                LyricsText.Inlines.Add(new LineBreak());LyricsText.Inlines.Add(new LineBreak());
            }
        }
        int active=karaokeRows.FindLastIndex(row=>row.Time<=position);
        if(active!=karaokeActive) LyricsTimingLabel.Text=active>=0&&exactLyricRows[active]?"Точная синхронизация по словам":active>=0&&karaokeRows[active].Words.Count>0?"Приблизительная подсветка слов · тайминги строк":"Синхронизация по строкам";
        for(int i=0;i<karaokeRows.Count;i++)
        {
            var row=karaokeRows[i];
            if(active!=karaokeActive)foreach(var run in row.Runs)run.Foreground=i==active?Brushes.White:i<active?PastLyric:FutureLyric;
            if(i==active)foreach(var word in row.Words)PaintTimedWord(word.Word,word.Time,position);
        }
        if(active!=karaokeActive&&active>=0&&karaokeRows[active].Runs.Count>0)
        {
            var run=karaokeRows[active].Runs[0];
            Dispatcher.BeginInvoke(DispatcherPriority.Background,new Action(()=>{
                if(!LyricsPanel.IsVisible||karaokeActive!=active||Environment.TickCount64<lyricsManualScrollUntil)return;
                try{var rect=run.ContentStart.GetCharacterRect(LogicalDirection.Forward);if(!rect.IsEmpty)LyricsPanel.ScrollToVerticalOffset(Math.Max(0,rect.Top+LyricsText.Margin.Top-LyricsPanel.ViewportHeight*.43));}catch{}
            }));
        }
        karaokeActive=active;
    }
}
