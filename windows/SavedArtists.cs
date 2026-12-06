using System.IO;
using System.Text;
using System.Text.Json;
using System.Text.RegularExpressions;
using System.Security.Cryptography;
using System.Windows;
using System.Windows.Controls;

namespace Nightwell.Native;
public partial class MainWindow {
 sealed record ArtistEdit(string name,bool favorite,string token);
 sealed record ArtistCache(List<string> Names,List<ArtistEdit> Pending);
 List<string> desktopArtists=[];
 List<ArtistEdit> desktopArtistPending=[];
 string desktopArtistScope="";
 readonly SemaphoreSlim desktopArtistGate=new(1,1);
 static string ArtistKey(string name)=>string.Join(" ",Regex.Matches(name.Normalize(NormalizationForm.FormKC).ToLowerInvariant().Replace('ё','е'),@"[^\W_]+").Select(x=>x.Value));
 string DesktopArtistPath(string scope)=>Path.Combine(NativeAPI.Storage,"artists-"+Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(scope)))+".json");
 void ClearSavedArtistView(){desktopArtistScope="";desktopArtists=[];desktopArtistPending=[];}
 void RestoreDesktopArtists(){
  string scope=account.Length==0?"":api.Origin.AbsoluteUri+"|"+account;
  if(scope==desktopArtistScope)return;
  ClearSavedArtistView();desktopArtistScope=scope;
  if(scope.Length==0)return;
  try{
   var saved=JsonSerializer.Deserialize<ArtistCache>(File.ReadAllText(DesktopArtistPath(scope)));
   if(saved!=null){desktopArtists=saved.Names??[];desktopArtistPending=saved.Pending??[];}
  }catch{}
 }
 void PersistDesktopArtists(){
  if(desktopArtistScope.Length==0)return;
  try{
   string file=DesktopArtistPath(desktopArtistScope),temp=file+"."+Guid.NewGuid().ToString("N")+".tmp";
   try{File.WriteAllText(temp,JsonSerializer.Serialize(new ArtistCache(desktopArtists,desktopArtistPending)));File.Move(temp,file,true);}
   finally{if(File.Exists(temp))File.Delete(temp);}
  }catch{}
 }
 bool IsDesktopArtistSaved(string name){RestoreDesktopArtists();return desktopArtists.Any(x=>ArtistKey(x)==ArtistKey(name));}
 async Task SyncDesktopArtists(){
  RestoreDesktopArtists();if(account.Length==0)return;
  string owner=account,scope=desktopArtistScope;var client=api;
  if(!await desktopArtistGate.WaitAsync(0))return;
  try{
   for(int attempt=0;attempt<4;attempt++){
    if(account!=owner||desktopArtistScope!=scope||!ReferenceEquals(api,client))return;
    var pending=desktopArtistPending.Take(500).ToList();
    using var timeout=CancellationTokenSource.CreateLinkedTokenSource(lifetime.Token);
    timeout.CancelAfter(TimeSpan.FromSeconds(12));
    JsonElement result;
    if(pending.Count==0)result=await client.Request("api/v2/artists/favorites",cancellation:timeout.Token);
    else result=await client.Request("api/v2/artists/sync","POST",new{account_id=owner,changes=pending.Select(x=>new{x.name,x.favorite}).ToArray()},timeout.Token);
    if(account!=owner||desktopArtistScope!=scope||!ReferenceEquals(api,client)||result.GetProperty("account_id").GetString()!=owner)return;
    var sent=pending.Select(x=>x.token).ToHashSet();
    desktopArtistPending.RemoveAll(x=>sent.Contains(x.token));
    desktopArtists=(result.GetProperty("artists").Deserialize<List<NativeAPI.NasArtist>>()??[]).Select(x=>x.name).ToList();
    foreach(var op in desktopArtistPending){
     desktopArtists.RemoveAll(x=>ArtistKey(x)==ArtistKey(op.name));
     if(op.favorite)desktopArtists.Insert(0,op.name);
    }
    PersistDesktopArtists();if(desktopArtistPending.Count==0)return;
   }
  }catch{}finally{desktopArtistGate.Release();}
 }
 async Task ToggleDesktopArtist(string name){
  if(account.Length==0){Login();return;}
  RestoreDesktopArtists();
  string key=ArtistKey(name);if(key.Length==0||name.Length>160)return;
  bool desired=desktopArtists.RemoveAll(x=>ArtistKey(x)==key)==0;
  if(desired){if(desktopArtists.Count>=500)return;desktopArtists.Insert(0,name);}
  desktopArtistPending.RemoveAll(x=>ArtistKey(x.name)==key);
  desktopArtistPending.Add(new(name,desired,Guid.NewGuid().ToString("N")));
  PersistDesktopArtists();await SyncDesktopArtists();
 }
 async Task OpenDesktopArtists(){
  if(account.Length==0){Login();return;}
  await SyncDesktopArtists();
  var panel=new StackPanel();panel.Children.Add(Label("Избранные исполнители"));
  if(desktopArtists.Count==0)panel.Children.Add(Label("Добавляй артистов из их профилей"));
  var owner=account;var window=Sheet("Исполнители",panel);
  foreach(string name in desktopArtists.ToList()){
   var row=new DockPanel{Margin=new Thickness(0,3,0,3)};
   var remove=new Button{Content="Убрать",MinWidth=86};DockPanel.SetDock(remove,System.Windows.Controls.Dock.Right);
   remove.Click+=async(_,_)=>{if(owner!=account)return;if(IsDesktopArtistSaved(name))await Guard(()=>ToggleDesktopArtist(name));if(!IsDesktopArtistSaved(name))panel.Children.Remove(row);};
   row.Children.Add(remove);
   var open=new Button{Content=name,HorizontalContentAlignment=HorizontalAlignment.Left};
   open.Click+=async(_,_)=>{if(owner!=account)return;window.Close();await Guard(()=>ArtistProfile(name));};
   row.Children.Add(open);panel.Children.Add(row);
  }
 }
}
