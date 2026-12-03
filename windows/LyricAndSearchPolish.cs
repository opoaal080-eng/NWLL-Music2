using System;
using System.Collections.Generic;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Documents;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Threading;

namespace Nightwell.Native;
public partial class MainWindow
{
    string lyricRunsKey="";
    readonly List<Run> lyricRuns=new();
    string searchProvider="all";
    void SetupSearchProviders()
    {
        var row=new StackPanel{Orientation=Orientation.Horizontal,Margin=new Thickness(0,8,0,0),HorizontalAlignment=HorizontalAlignment.Left};
        var caption=new TextBlock{Text="Источник",VerticalAlignment=VerticalAlignment.Center,Opacity=.65,Margin=new Thickness(0,0,12,0)};
        row.Children.Add(caption);
        var picker=new ComboBox{ItemsSource=new[]{"Все источники","SoundCloud","Audius"},SelectedIndex=0,MinWidth=160};
        picker.SelectionChanged+=(_,_)=>{
            searchProvider=picker.SelectedIndex==1?"soundcloud":picker.SelectedIndex==2?"audius":"all";
            if(screen=="Поиск"&&SearchBox.Text.Trim().Length>0)SearchChanged(SearchBox,null!);
        };
        row.Children.Add(picker);SearchOptions.Children.Add(row);
    }
    bool SearchProviderMatches(Track track)
    {
        if(searchProvider=="all")return true;
        if(searchProvider=="audius")return track.source=="audius"||track.id.StartsWith("audius_",StringComparison.OrdinalIgnoreCase);
        return track.source=="soundcloud"||track.id.StartsWith("sc_",StringComparison.OrdinalIgnoreCase);
    }
    void RenderKineticLyrics(System.Text.Json.JsonElement lines,double position)
    {
        var all=lines.EnumerateArray().ToArray();
        int active=Array.FindLastIndex(all,l=>l.GetProperty("time").GetDouble()<=position);
        if(lyricRunsKey!=lyricsID||lyricRuns.Count!=all.Length||LyricsText.Inlines.Count==0){
            lyricRunsKey=lyricsID;lyricRuns.Clear();LyricsText.Inlines.Clear();renderedLyric=int.MinValue;
            foreach(var item in all){
                var run=new Run(item.GetProperty("text").GetString()??""){Foreground=new SolidColorBrush(Color.FromArgb(110,255,255,255))};
                lyricRuns.Add(run);LyricsText.Inlines.Add(run);LyricsText.Inlines.Add(new LineBreak());LyricsText.Inlines.Add(new LineBreak());
            }
        }
        if(renderedLyric==active)return;
        renderedLyric=active;
        for(int i=0;i<lyricRuns.Count;i++){
            var run=lyricRuns[i];var target=i==active?Colors.White:Color.FromArgb((byte)(i<active?145:90),255,255,255);
            if(run.Foreground is SolidColorBrush brush){
                brush.BeginAnimation(SolidColorBrush.ColorProperty,new ColorAnimation(target,TimeSpan.FromMilliseconds(180)));
            }
            run.FontWeight=i==active?FontWeights.SemiBold:FontWeights.Normal;
        }
        if(active>=0&&LyricsPanel.IsVisible){
            var selected=lyricRuns[active];
            Dispatcher.BeginInvoke(DispatcherPriority.Background,new Action(()=>{
                if(!LyricsPanel.IsVisible||renderedLyric!=active)return;
                try{var rect=selected.ContentStart.GetCharacterRect(LogicalDirection.Forward);if(!rect.IsEmpty)LyricsPanel.ScrollToVerticalOffset(Math.Max(0,rect.Top+LyricsText.Margin.Top-LyricsPanel.ViewportHeight*.36));}catch{}
            }));
        }
    }
    void RefreshQueuePresentation()
    {
        if(queuePane?.Visibility!=Visibility.Visible||queueList==null)return;
        if(queueList.Items.Count!=queue.Count||!queueList.Items.Cast<Track>().Select(t=>t.id).SequenceEqual(queue.Select(t=>t.id))){
            queueList.ItemsSource=queue.ToList();if(queueSummary!=null)queueSummary.Text=queue.Count+" треков";
        }
    }
}
