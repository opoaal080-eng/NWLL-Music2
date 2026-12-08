using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;

namespace Nightwell.Native;
public partial class MainWindow
{
    string ReplacementPath=>Path.Combine(NativeAPI.Storage,"replacement-order.json");
    Dictionary<string,List<string>> replacementOrders=new();
    string OrderKey(string collection)=>origin+"|"+account+"|"+collection;
    void LoadReplacementOrder()
    {
        try{replacementOrders=JsonSerializer.Deserialize<Dictionary<string,List<string>>>(File.ReadAllText(ReplacementPath))??new();}catch{}
    }
    void SaveReplacementOrder(string collection,List<string> ids)
    {
        replacementOrders[OrderKey(collection)]=ids;
        try{Directory.CreateDirectory(NativeAPI.Storage);File.WriteAllText(ReplacementPath+".tmp",JsonSerializer.Serialize(replacementOrders));File.Move(ReplacementPath+".tmp",ReplacementPath,true);}catch{}
    }
    List<string> OrderedIds(IEnumerable<string> canonical,string collection,bool newFirst)
    {
        var ids=canonical.Distinct().ToList();
        if(!replacementOrders.TryGetValue(OrderKey(collection),out var preferred))return ids;
        var membership=ids.ToHashSet();var known=preferred.Where(membership.Contains).Distinct().ToList();
        var unknown=ids.Except(known).ToList();
        return newFirst?unknown.Concat(known).ToList():known.Concat(unknown).ToList();
    }
    List<Track> OrderedPlaylist(List<Track> tracks,string id)
    {
        var byId=tracks.GroupBy(t=>t.id).ToDictionary(g=>g.Key,g=>g.First());
        return OrderedIds(tracks.Select(t=>t.id),"playlist|"+id,false).Select(x=>byId[x]).ToList();
    }
    async Task ReplaceTrackDialog(Track original)
    {
        if(account.Length==0){Login();return;}
        string owner=account,collection=screen=="Избранное"?"favorites":playlist.Length>0?"playlist|"+playlist:"";
        if(collection.Length==0){Status.Text="Открой избранное или свой плейлист для замены версии.";return;}
        var panel=new StackPanel();panel.Children.Add(Label("Заменить версию"));
        panel.Children.Add(Label(original.DisplayTitle+" · "+original.artist));
        var input=new TextBox{Text=original.artist+" "+original.title};panel.Children.Add(input);
        var results=new StackPanel();var note=new TextBlock{TextWrapping=TextWrapping.Wrap,Margin=new Thickness(0,8,0,8)};panel.Children.Add(note);
        var search=new Button{Content="Найти другие версии"};panel.Children.Add(search);panel.Children.Add(results);
        var window=Sheet("Другая версия трека",panel,650);
        async Task Search(){
            search.IsEnabled=false;results.Children.Clear();note.Text="Ищем…";
            try{
                using var token=new CancellationTokenSource(TimeSpan.FromSeconds(18));
                var found=ParseTracks(await api.Request("api/tracks?q="+Uri.EscapeDataString(input.Text.Trim()),cancellation:token.Token));
                if(owner!=account||!window.IsVisible)return;
                foreach(var candidate in found.Where(t=>t.id!=original.id).DistinctBy(t=>t.id).Take(15)){
                    var block=new StackPanel();block.Children.Add(Label(candidate.DisplayTitle+" · "+candidate.artist));
                    var use=new Button{Content="Заменить",Style=(Style)FindResource("PrimaryButton")};
                    use.Click+=async(_,_)=>{
                        if(owner!=account)return;
                        if(!NightwellChrome.Confirm(window,"Заменить «"+original.title+"» на «"+candidate.title+"» в этой коллекции?"))return;
                        use.IsEnabled=false;
                        try{await ReplaceTrackInCollection(original,candidate,collection,owner);window.Close();}catch(Exception ex){note.Text=ex.Message;use.IsEnabled=true;}
                    };block.Children.Add(use);results.Children.Add(SettingsCard(block));
                }
                note.Text=results.Children.Count==0?"Другие версии пока не найдены.":"Выбери нужную версию.";
            }catch(Exception ex){note.Text=ex.Message;}finally{search.IsEnabled=true;}
        }
        search.Click+=async(_,_)=>await Search();await Search();
    }
    async Task ReplaceTrackInCollection(Track original,Track candidate,string collection,string owner)
    {
        bool favorite=collection=="favorites";
        string id=favorite?"":collection.Substring("playlist|".Length);
        string path=favorite?"api/likes":"api/playlists/"+Uri.EscapeDataString(id)+"/tracks";
        List<string> Read(JsonElement data)=>favorite?(data.GetProperty("ids").Deserialize<List<string>>()??new()):ParseTracks(data).Select(t=>t.id).ToList();
        void CheckOwner(){if(owner!=account)throw new IOException("Аккаунт изменился");}
        var before=Read(await api.Request(path));CheckOwner();
        if(!before.Contains(original.id))throw new IOException("Исходный трек уже отсутствует.");
        var order=OrderedIds(before,collection,favorite);
        if(!before.Contains(candidate.id))await api.Request(path+"/"+Uri.EscapeDataString(candidate.id),"POST");
        CheckOwner();
        if(!Read(await api.Request(path)).Contains(candidate.id))throw new IOException("Не удалось добавить новую версию. Исходный трек сохранён.");
        CheckOwner();
        await api.Request(path+"/"+Uri.EscapeDataString(original.id),"DELETE");
        CheckOwner();var after=await api.Request(path);CheckOwner();var canonical=Read(after);
        if(!canonical.Contains(candidate.id)||canonical.Contains(original.id))throw new IOException("Сервер не подтвердил замену.");
        order=order.Where(x=>x!=candidate.id).Select(x=>x==original.id?candidate.id:x).ToList();
        SaveReplacementOrder(collection,order.Where(canonical.Contains).Concat(canonical.Except(order)).ToList());
        if(favorite){
            likes=canonical.ToHashSet();likeOrder=canonical;
            if(!catalog.Any(t=>t.id==candidate.id))catalog.Add(candidate);
            if(screen=="Избранное")Show("Избранное");
        }else if(playlist==id){
            shown=OrderedPlaylist(ParseTracks(after),id);Tracks.ItemsSource=shown;
        }
        Status.Text="Версия трека заменена.";
    }
}
