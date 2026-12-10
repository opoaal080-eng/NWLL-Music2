using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;

namespace Nightwell.Native;
public partial class MainWindow
{
    sealed record IdentityListen(string Session,Track Track,DateTimeOffset Started,double Seconds);
    readonly SemaphoreSlim identityGate=new(1,1);
    DateTimeOffset identityStart;
    string identityAccount="";
    string IdentityPath(string owner)=>Path.Combine(NativeAPI.Storage,"identity-"+Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(origin+"|"+owner)))+".json");
    static List<IdentityListen> ReadIdentity(string path)
    {
        try{return JsonSerializer.Deserialize<List<IdentityListen>>(File.ReadAllText(path))??new();}catch{return new();}
    }
    async Task StoreIdentityAsync(string owner,IdentityListen entry)
    {
        if(entry.Seconds<1||IsDesignPreview)return;
        var path=IdentityPath(owner);
        await identityGate.WaitAsync();
        try{
            await Task.Run(()=>{
                Directory.CreateDirectory(NativeAPI.Storage);
                var records=ReadIdentity(path);
                int i=records.FindIndex(x=>x.Session==entry.Session);
                if(i<0)records.Add(entry);else if(records[i].Seconds<entry.Seconds)records[i]=entry;
                records=records.OrderByDescending(x=>x.Started).Take(5000).ToList();
                File.WriteAllText(path+".tmp",JsonSerializer.Serialize(records));File.Move(path+".tmp",path,true);
            });
        }catch{}finally{identityGate.Release();}
    }
    Track? identityTrack;
    void BeginIdentity()
    {
        identityStart=DateTimeOffset.Now;identityAccount=account;identityTrack=Current;
    }
    void CaptureIdentity()
    {
        if(identityTrack!=null&&listenedSeconds>=1)
            _=StoreIdentityAsync(identityAccount,new IdentityListen(listeningSession,identityTrack,identityStart,listenedSeconds));
    }
    async Task<List<IdentityListen>> GetIdentity()
    {
        var path=IdentityPath(account);
        await identityGate.WaitAsync();
        try{return await Task.Run(()=>ReadIdentity(path));}
        finally{identityGate.Release();}
    }
    async void OpenHistory()
    {
        CaptureIdentity();
        var rows=await GetIdentity();
        var panel=new StackPanel();
        panel.Children.Add(Label("История прослушиваний"));
        panel.Children.Add(new TextBlock{Text="На этом устройстве · включая офлайн",Opacity=.65,Margin=new Thickness(0,0,0,12)});
        var window=Sheet("История",panel,650);
        if(rows.Count==0){panel.Children.Add(Label("Здесь появятся прослушанные треки"));return;}
        foreach(var day in rows.OrderByDescending(x=>x.Started).Take(150).GroupBy(x=>x.Started.LocalDateTime.Date)){
            panel.Children.Add(Label(day.Key.ToString("dddd, d MMMM",CultureInfo.GetCultureInfo("ru-RU"))));
            foreach(var entry in day){
                var button=new Button{Content=TrackIndicatorLabel(entry.Track.id,entry.Track.title+"  ·  "+entry.Track.artist),Style=(Style)FindResource("QuietButton"),HorizontalAlignment=HorizontalAlignment.Stretch,HorizontalContentAlignment=HorizontalAlignment.Left};
                button.Click+=(_,_)=>{
                    if(!System.Net.NetworkInformation.NetworkInterface.GetIsNetworkAvailable()&&LocalAudioPath(entry.Track)==null){Status.Text="Трек не скачан";return;}
                    ClearSmartRepeat();ResetOfflineRhythm();holidayWaveActive=false;queue=new(){entry.Track};index=0;wave=false;TakePlaybackHere();PlayCurrent();window.Close();
                };panel.Children.Add(button);
            }
        }
    }
    async void OpenAccountIdentity()
    {
        if(account.Length==0){Login();return;}
        string owner=account,server=origin;
        var panel=new StackPanel();
        panel.Children.Add(Label("История аккаунта"));
        var status=Label("Загружаем статистику…");panel.Children.Add(status);
        var window=Sheet("Music Identity · аккаунт",panel,650);
        using var cancel=CancellationTokenSource.CreateLinkedTokenSource(lifetime.Token);
        cancel.CancelAfter(TimeSpan.FromSeconds(15));
        window.Closed+=(_,_)=>{try{cancel.Cancel();}catch(ObjectDisposedException){}};
        bool valid()=>window.IsVisible&&account==owner&&origin==server;
        try{
            var premium=await api.Request("api/premium/me",cancellation:cancel.Token);
            if(!valid())return;
            if(!premium.TryGetProperty("premium",out var allowed)||allowed.ValueKind!=JsonValueKind.True){
                status.Text="История аккаунта доступна с подтверждённым Premium.";return;
            }
            var data=await api.Request("api/premium/statistics",cancellation:cancel.Token);
            if(!valid())return;
            status.Text="Последние 90 дней · данные аккаунта со всех устройств. Месяцы считаются по UTC.";
            double number(JsonElement element,string name)=>element.TryGetProperty(name,out var value)&&value.TryGetDouble(out var n)&&double.IsFinite(n)?Math.Max(0,n):0;
            void Metric(string title,string value){var card=new StackPanel();card.Children.Add(new TextBlock{Text=value,FontSize=30,FontWeight=FontWeights.SemiBold});card.Children.Add(Label(title));panel.Children.Add(SettingsCard(card));}
            Metric("Минут музыки",Math.Round(number(data,"seconds")/60).ToString("N0"));
            Metric("Сессий",number(data,"sessions").ToString("N0"));
            foreach(var section in new[]{("По месяцам","months","month"),("Топ исполнителей","artists","artist"),("Топ треков","tracks","title")}){
                panel.Children.Add(Label(section.Item1));
                if(!data.TryGetProperty(section.Item2,out var items)||items.ValueKind!=JsonValueKind.Array)continue;
                foreach(var item in items.EnumerateArray().Take(30)){
                    if(item.TryGetProperty(section.Item3,out var name)&&name.ValueKind==JsonValueKind.String)
                        panel.Children.Add(Label(name.GetString()+" · "+Math.Round(number(item,"seconds")/60)+" мин"));
                }
            }
        }catch(Exception){if(valid())status.Text="Не удалось загрузить историю аккаунта. Локальная история остаётся доступной.";}
    }

    async void OpenMusicIdentity()
    {
        CaptureIdentity();var all=await GetIdentity();var now=DateTimeOffset.Now;var rows=all.Where(x=>x.Started>=now.AddDays(-30)).ToList();
        var panel=new StackPanel();panel.Children.Add(Label("Music Identity"));
        panel.Children.Add(new TextBlock{Text="Последние 30 дней · статистика этого устройства",Opacity=.65,TextWrapping=TextWrapping.Wrap});
        void Metric(string title,string value){var card=new StackPanel();card.Children.Add(new TextBlock{Text=value,FontSize=30,FontWeight=FontWeights.SemiBold});card.Children.Add(Label(title));panel.Children.Add(SettingsCard(card));}
        Metric("Минут музыки",Math.Round(rows.Sum(x=>x.Seconds)/60).ToString("N0"));
        Metric("Прослушиваний",rows.Count.ToString("N0"));Metric("Разных исполнителей",rows.Select(x=>x.Track.artist).Distinct().Count().ToString("N0"));
        panel.Children.Add(Label("Топ исполнителей"));
        foreach(var group in rows.GroupBy(x=>x.Track.artist).OrderByDescending(x=>x.Sum(v=>v.Seconds)).Take(5))panel.Children.Add(Label(group.Key+" · "+Math.Round(group.Sum(x=>x.Seconds)/60)+" мин"));
        panel.Children.Add(Label("Последние 7 дней"));
        for(int i=6;i>=0;i--){var date=now.LocalDateTime.Date.AddDays(-i);panel.Children.Add(Label(date.ToString("dddd",CultureInfo.GetCultureInfo("ru-RU"))+" · "+Math.Round(rows.Where(x=>x.Started.LocalDateTime.Date==date).Sum(x=>x.Seconds)/60)+" мин"));}
        var accountButton=new Button{Content="История аккаунта · Premium",Style=(Style)FindResource("QuietButton"),Margin=new Thickness(0,12,0,0)};
        accountButton.Click+=(_,_)=>OpenAccountIdentity();panel.Children.Add(accountButton);
        Sheet("Music Identity",panel,650);
    }
}
