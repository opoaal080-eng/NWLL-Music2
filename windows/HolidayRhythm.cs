using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.RegularExpressions;
using System.Threading;
using System.Threading.Tasks;

namespace Nightwell.Native;
public partial class MainWindow
{
    bool holidayEnabled, holidayWaveActive;
    int seasonalSearchSlot;
    static readonly string[] HolidayQueries = {
        "новогодние песни","christmas songs","новый год","jingle bells","happy new year","рождественские песни",
        "last christmas","all i want for christmas is you","в лесу родилась елочка","новогодняя дискотека","let it snow","winter wonderland"
    };
    static bool HolidayMatch(Track track)
    {
        string Normalize(string value)=>Regex.Replace(value.ToLowerInvariant().Replace('ё','е'),@"[^\p{L}\p{N}]+"," ").Trim();
        string title=Normalize(track.title), artist=Normalize(track.artist);
        var words=title.Split(' ');
        if(words.Any(w=>w.StartsWith("новогод")||w.StartsWith("рождеств")||new[]{"christmas","xmas","christmastime","noel","navidad","weihnachten"}.Contains(w)))return true;
        string[] phrases={"новый год","новым годом","нового года","новому году","new year","new years","jingle bells","jingle bell rock","let it snow","winter wonderland","santa claus","santa baby","silent night","holy night","deck the halls","sleigh ride","little drummer boy","carol of the bells","auld lang syne","снегурочка","дед мороз","деда мороза","в лесу родилась елочка","маленькой елочке холодно зимой","елочка гори","елки шарики хлопушки","кабы не было зимы","три белых коня","снежинка песенка"};
        return phrases.Any(p=>(" "+title+" ").Contains(" "+p+" ")) || (title.StartsWith("пять минут")&&artist.Contains("гурченко"));
    }
    async Task<List<Track>> SeasonalTracks(IEnumerable<string> excluded, bool initial)
    {
        var ids=excluded.ToHashSet();
        var result=new List<Track>();
        void Add(IEnumerable<Track> tracks) { foreach(var t in tracks) if(HolidayMatch(t)&&!hiddenTracks.Contains(t.id)&&!ArtistBlocked(t)&&ids.Add(t.id)) result.Add(t); }
        var local=await Task.Run(ReadOffline);
        Add(local);
        if(account.Length==0 || !System.Net.NetworkInformation.NetworkInterface.GetIsNetworkAvailable())return result;
        if(initial)Add(catalog);
        using var budget=CancellationTokenSource.CreateLinkedTokenSource(lifetime.Token);
        budget.CancelAfter(TimeSpan.FromSeconds(18));
        int start=seasonalSearchSlot; seasonalSearchSlot=(seasonalSearchSlot+4)%(HolidayQueries.Length*2);
        var tasks=Enumerable.Range(start,4).Select(async slot=>{
            try {
                string query=HolidayQueries[(slot/2)%HolidayQueries.Length], provider=slot%2==0?"soundcloud":"audius";
                return ParseTracks(await api.Request("api/tracks?q="+Uri.EscapeDataString(query)+"&provider="+provider,cancellation:budget.Token));
            } catch {return new List<Track>();}
        }).ToArray();
        foreach(var tracks in await Task.WhenAll(tasks))Add(tracks);
        return result.OrderBy(_=>Random.Shared.Next()).ToList();
    }
}
