using System;
using System.Linq;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;

namespace Nightwell.Native;
public partial class MainWindow
{
    void ReturnFromDesktopPlayer()
    {
        CloseDesktopPanes();SetKaraoke(false);lyricsCancellation?.Cancel();
        LyricsPanel.Visibility=Visibility.Collapsed;Cover.Visibility=Visibility.Visible;
        PlayerPage.Visibility=Visibility.Collapsed;Dock.Visibility=Visibility.Visible;
        Home.Visibility=screen=="Главная"?Visibility.Visible:Visibility.Collapsed;
        Library.Visibility=screen=="Главная"?Visibility.Collapsed:Visibility.Visible;
        Ribbon.Focused=false;Ribbon.EdgeOnly=screen!="Главная";ApplyDesktopSizing();UpdateSidebarSelection();
    }
    async Task PreviewTrackLyrics(Track track)
    {
        var panel=new StackPanel();
        panel.Children.Add(new TextBlock{Text=track.title,FontSize=24,FontWeight=FontWeights.SemiBold,TextWrapping=TextWrapping.Wrap});
        var body=new TextBlock{Text="Загружаем текст…",TextWrapping=TextWrapping.Wrap,FontSize=17,LineHeight=29,Margin=new Thickness(0,16,0,0)};
        panel.Children.Add(body);var window=Sheet("Текст песни",panel,620);
        using var cancel=CancellationTokenSource.CreateLinkedTokenSource(lifetime.Token);
        cancel.CancelAfter(TimeSpan.FromSeconds(25));
        window.Closed+=(_,_)=>{try{cancel.Cancel();}catch(ObjectDisposedException){}};
        try{
            var value=await api.Request("api/lyrics/"+Uri.EscapeDataString(track.id),cancellation:cancel.Token);
            if(!window.IsVisible)return;
            string plain=value.TryGetProperty("plain",out var text)&&text.ValueKind==JsonValueKind.String?text.GetString()??"":"";
            if(string.IsNullOrWhiteSpace(plain)&&value.TryGetProperty("lines",out var lines)&&lines.ValueKind==JsonValueKind.Array)
                plain=string.Join("\n",lines.EnumerateArray().Select(v=>v.TryGetProperty("text",out var line)?line.GetString()??"":""));
            body.Text=string.IsNullOrWhiteSpace(plain)?"Текст пока недоступен.":plain;
        }catch(OperationCanceledException){if(window.IsVisible)body.Text="Не удалось загрузить текст.";}catch{if(window.IsVisible)body.Text="Не удалось загрузить текст.";}
    }
}
