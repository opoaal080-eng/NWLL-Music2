using System.IO;
using System.Text;
using System.Text.Json;
using System.Security.Cryptography;
using System.Windows;
using System.Windows.Controls;

namespace Nightwell.Native;
public partial class MainWindow {
 sealed record WindowsTransferDraft(string Name,string RequestId,List<TransferV2.Match> Matches,string Mode,bool Neural,List<int> Attempted,List<int> Skipped,string? PlaylistId,string[]? CommitIds,List<string> Saved);
 string TransferDraftPath(NativeAPI client,string owner)=>Path.Combine(NativeAPI.Storage,"transfer-draft-"+Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(client.Origin.AbsoluteUri+"|"+owner)))+".json");
 void NativeTransfer(){
  if(account.Length==0){Login();return;}
  var client=api;string owner=account;var cancel=new CancellationTokenSource();
  bool Current()=>!cancel.IsCancellationRequested&&ReferenceEquals(client,api)&&owner==account;
  var panel=new StackPanel();var window=Sheet("Перенести музыку",panel,760,false);window.Width=660;window.Closed+=(_,_)=>cancel.Cancel();
  panel.Children.Add(Label("Локальный перенос музыки"));
  panel.Children.Add(new TextBlock{Text="Поиск и нейросеть работают на компьютере. Интернет нужен для обновления каталога, дополнительного поиска и сохранения.",TextWrapping=TextWrapping.Wrap});
  var name=new TextBox{Text="Перенос музыки",MaxLength=80};panel.Children.Add(name);
  panel.Children.Add(Label("Алгоритм"));
  var method=new ComboBox{ItemsSource=new[]{"Нейросеть · transfer-metadata-v2","Быстрый · метаданные"},SelectedIndex=0};panel.Children.Add(method);
  panel.Children.Add(Label("Точность"));
  var mode=new ComboBox{ItemsSource=new[]{"Точный","Сбалансированный","Расширенный"},SelectedIndex=1};panel.Children.Add(mode);
  var choose=new Button{Content="Открыть JSON, CSV или TXT"};panel.Children.Add(choose);
  var input=new TextBox{AcceptsReturn=true,Height=105,TextWrapping=TextWrapping.Wrap,VerticalScrollBarVisibility=ScrollBarVisibility.Auto};panel.Children.Add(input);
  choose.Click+=async(_,_)=>{try{var files=NightwellChrome.PickFiles(window,false,".json",".csv",".txt");if(files.Length==0)return;if(new FileInfo(files[0]).Length>1048576)throw new IOException("Максимум 1 МБ");input.Text=await File.ReadAllTextAsync(files[0],cancel.Token);}catch(Exception ex){if(Current())NightwellChrome.Confirm(window,ex.Message,false);}};
  var status=new TextBlock{TextWrapping=TextWrapping.Wrap,Margin=new Thickness(0,12,0,8)};panel.Children.Add(status);
  var bar=new ProgressBar{Minimum=0,Maximum=1,Height=5,Visibility=Visibility.Collapsed};panel.Children.Add(bar);
  var start=new Button{Content="Найти треки",Margin=new Thickness(0,8,0,4)};panel.Children.Add(start);
  var external=new Button{Content="Поиск в источниках · до 10 треков"};panel.Children.Add(external);
  var missing=new ListBox{Height=180,DisplayMemberPath="Label"};panel.Children.Add(missing);
  var manual=new Button{Content="Найти выбранный вручную"};panel.Children.Add(manual);
  var skip=new Button{Content="Пропустить выбранный"};panel.Children.Add(skip);
  var report=new Button{Content="Скопировать ненайденные"};panel.Children.Add(report);
  var reset=new Button{Content="Новый перенос"};panel.Children.Add(reset);
  WindowsTransferDraft draft=new(name.Text,Guid.NewGuid().ToString(),new(),"balanced",true,new(),new(),null,null,new());
  List<TransferRecord>? catalogRows=null;bool busy=false;var path=TransferDraftPath(client,owner);
  async Task Persist(){var snapshot=draft;var temp=path+"."+Guid.NewGuid().ToString("N")+".tmp";try{await File.WriteAllTextAsync(temp,JsonSerializer.Serialize(snapshot));File.Move(temp,path,true);}finally{if(File.Exists(temp))File.Delete(temp);}}
  void Update(string? message=null){
   int found=draft.Matches.Count(x=>x.Found!=null);
   bool prepared=draft.Matches.Count>0;
   status.Text=message??(prepared?$"Найдено {found} из {draft.Matches.Count}. Сохранено: {draft.Saved.Count}.":"Добавь список треков.");
   start.Content=draft.PlaylistId!=null?"Плейлист создан":prepared?"Сохранить найденные":"Найти треки";
   start.IsEnabled=!busy&&draft.PlaylistId==null&&(!prepared||found>0);
   external.IsEnabled=!busy&&draft.CommitIds==null&&draft.Matches.Where((x,i)=>x.Found==null&&!x.Ambiguous&&!draft.Skipped.Contains(i)).Any();
   var selected=(missing.SelectedItem as TransferMissingRow)?.Index;
   missing.ItemsSource=draft.Matches.Select((x,i)=>new TransferMissingRow(i,x.Original.Artist+" — "+x.Original.Title+" · "+x.Reason)).Where(x=>draft.Matches[x.Index].Found==null).ToList();
   if(selected!=null)missing.SelectedItem=((IEnumerable<TransferMissingRow>)missing.ItemsSource).FirstOrDefault(x=>x.Index==selected);
   if(missing.SelectedIndex<0&&missing.Items.Count>0)missing.SelectedIndex=0;
   manual.IsEnabled=skip.IsEnabled=!busy&&missing.Items.Count>0&&(draft.CommitIds==null||draft.PlaylistId!=null);
   report.IsEnabled=missing.Items.Count>0;reset.IsEnabled=!busy;choose.IsEnabled=!busy&&!prepared;input.IsReadOnly=prepared||busy;
   mode.IsEnabled=method.IsEnabled=!busy&&!prepared;name.IsReadOnly=busy||draft.CommitIds!=null;
   bar.Visibility=busy?Visibility.Visible:Visibility.Collapsed;
  }
  async Task Run(Func<Task> work){
   if(busy||!Current())return;busy=true;Update();bar.IsIndeterminate=true;
   string? error=null;
   try{await work();}catch(OperationCanceledException){}catch(Exception ex){error=ex.Message;}
   finally{busy=false;if(Current())Update(error);}
  }
  async Task<List<TransferRecord>> GetCatalog(){return catalogRows??=await TransferV2.Catalog(client,owner,cancel.Token);}
  async Task<(List<TransferRecord> Rows,bool Pending)> Page(string q,string provider,CancellationToken token){
   using var timeout=CancellationTokenSource.CreateLinkedTokenSource(token);timeout.CancelAfter(TimeSpan.FromSeconds(12));
   var r=await client.Request("api/tracks?q="+Uri.EscapeDataString(q)+"&provider="+provider,cancellation:timeout.Token);
   return (r.TryGetProperty("tracks",out var arr)&&arr.ValueKind==JsonValueKind.Array?arr.Deserialize<List<TransferRecord>>()??new():new(),r.TryGetProperty("search_pending",out var p)&&p.ValueKind==JsonValueKind.True);
  }
  async Task<List<TransferRecord>> Candidates(string query,string provider,CancellationToken token){
   var rows=new Dictionary<string,TransferRecord>();
   for(int n=0;n<3;n++){var p=await Page(query,provider,token);foreach(var row in p.Rows.Take(500))if(!string.IsNullOrEmpty(row.id))rows[row.id]=row;if(!p.Pending)return rows.Values.ToList();if(n<2)await Task.Delay(1500,token);}
   return rows.Values.ToList();
  }
  start.Click+=async(_,_)=>await Run(async()=>{
   if(draft.Matches.Count==0){
    var raw=input.Text;string selectedMode=new[]{"safe","balanced","wide"}[Math.Clamp(mode.SelectedIndex,0,2)];bool neural=method.SelectedIndex==0;
    var originals=await Task.Run(()=>LocalTransferInput.Parse(raw),cancel.Token);status.Text="Обновляем локальный каталог…";
    var rows=await GetCatalog();if(!Current())return;
    status.Text=neural?"Сопоставляем нейросетью…":"Сопоставляем метаданные…";bar.IsIndeterminate=false;bar.Maximum=originals.Count;bar.Value=0;
    var progress=new Progress<int>(n=>{if(Current()&&busy){bar.Value=n;status.Text=$"Проверено {n} / {originals.Count}";}});
    var matches=await Task.Run(()=>TransferV2.MatchAll(originals,rows,selectedMode,cancel.Token,neural,progress),cancel.Token);
    if(!Current())return;draft=draft with{Name=name.Text,Matches=matches,Mode=selectedMode,Neural=neural};await Persist();return;
   }
   if(draft.PlaylistId!=null)return;
   string title=draft.CommitIds==null?name.Text.Trim():draft.Name;
   if(title.Length==0||title.Length>80)throw new IOException("Укажи название плейлиста.");
   var ids=draft.CommitIds??draft.Matches.Where(x=>x.Found!=null).Select(x=>x.Found!.id).Distinct().ToArray();
   if(ids.Length==0)throw new IOException("Нет найденных треков.");
   draft=draft with{Name=title,CommitIds=ids};await Persist();if(!Current())return;
   status.Text="Сохраняем одним запросом…";using var timeout=CancellationTokenSource.CreateLinkedTokenSource(cancel.Token);timeout.CancelAfter(TimeSpan.FromSeconds(45));
   var result=await client.Request("api/v2/transfer/commit","POST",new{name=title,request_id=draft.RequestId,track_ids=ids},timeout.Token);
   if(!Current())return;
   string id=result.GetProperty("id").GetString()??throw new IOException("Нет ID плейлиста.");
   var rejected=result.GetProperty("rejected").Deserialize<List<string>>()??new();
   var saved=result.TryGetProperty("track_ids",out var savedRows)&&savedRows.ValueKind==JsonValueKind.Array?savedRows.Deserialize<List<string>>()??new():ids.Where(x=>!rejected.Contains(x)).ToList();
   draft=draft with{PlaylistId=id,Saved=saved,Matches=draft.Matches.Select(x=>x.Found!=null&&rejected.Contains(x.Found.id)?x with{Found=null,Reason="Недоступно. Выбери замену."}:x).ToList()};await Persist();
   if(!playlists.Any(p=>p.id==id)){playlists.Add(new Playlist{id=id,name=title});if(screen=="Плейлисты")Show(screen);}
  });
  external.Click+=async(_,_)=>await Run(async()=>{
   var available=draft.Matches.Select((x,i)=>(x,i)).Where(v=>v.x.Found==null&&!v.x.Ambiguous&&!draft.Skipped.Contains(v.i)).Select(v=>v.i).ToList();
   var remaining=available.Where(i=>!draft.Attempted.Contains(i)).ToList();if(remaining.Count==0){draft.Attempted.Clear();remaining=available;}
   int done=0;foreach(int i in remaining.Take(10)){
    if(!Current())return;status.Text=$"Дополнительный поиск {++done}/{Math.Min(10,remaining.Count)}";
    var item=draft.Matches[i];TransferV2.Match? found=null;
    foreach(var provider in new[]{"soundcloud","audius"}){
     var pool=new Dictionary<string,TransferRecord>();bool complete=true;
     foreach(var q in LocalTransferInput.SearchQueries(item.Original).Take(3)){
      try{for(int n=0;n<3;n++){var p=await Page(q,provider,cancel.Token);foreach(var r in p.Rows.Take(500))if(pool.Count<2000&&!string.IsNullOrEmpty(r.id))pool[r.id]=r;if(!p.Pending)break;if(n==2)complete=false;else await Task.Delay(1500,cancel.Token);}}
      catch(OperationCanceledException) when(cancel.IsCancellationRequested){throw;}catch{complete=false;}
     }
     if(pool.Count>0){var candidate=await Task.Run(()=>TransferV2.MatchAll(new(){item.Original},pool.Values.ToList(),draft.Mode,cancel.Token,draft.Neural)[0],cancel.Token);if(candidate.Ambiguous||candidate.Found!=null&&(complete||candidate.Reason=="ISRC"||candidate.Reason=="Точное совпадение")){found=candidate;break;}}
    }
    if(!Current())return;if(found!=null)draft.Matches[i]=found;draft.Attempted.Add(i);await Persist();
   }
  });
  manual.Click+=(_,_)=>{
   if(busy||missing.SelectedItem is not TransferMissingRow row)return;int ix=row.Index;var original=draft.Matches[ix].Original;
   var details=new StackPanel();details.Children.Add(Label(original.Artist+" — "+original.Title));var query=new TextBox{Text=original.Artist+" "+original.Title};details.Children.Add(query);
   var local=new Button{Content="В локальном каталоге"};details.Children.Add(local);var sources=new Button{Content="В источниках"};details.Children.Add(sources);
   var note=new TextBlock{TextWrapping=TextWrapping.Wrap};details.Children.Add(note);
   var list=new ListBox{Height=300,DisplayMemberPath="Label"};details.Children.Add(list);
   var apply=new Button{Content="Выбрать трек"};details.Children.Add(apply);var dialog=Sheet("Найти вручную",details,650,false);dialog.Owner=window;
   var searchCancel=CancellationTokenSource.CreateLinkedTokenSource(cancel.Token);bool working=false;
   dialog.Closed+=(_,_)=>searchCancel.Cancel();
   async Task Search(bool remote){
    if(working||searchCancel.IsCancellationRequested)return;working=true;local.IsEnabled=sources.IsEnabled=apply.IsEnabled=false;note.Text="Ищем…";
    try{var text=query.Text.Trim();if(text.Length==0||text.Length>600)return;List<TransferRecord> result;
     if(remote){result=await Candidates(text,"soundcloud",searchCancel.Token);if(result.Count==0)result=await Candidates(text,"audius",searchCancel.Token);}
     else{var rows=await GetCatalog();result=await Task.Run(()=>TransferMetadataMatcher.Search(rows,text,searchCancel.Token),searchCancel.Token);}
     if(searchCancel.IsCancellationRequested||!Current())return;list.ItemsSource=result.Take(60).Select(t=>new TransferChoice(t,t.artist+" — "+t.title+(t.duration is >0?$" · {(int)t.duration.Value/60}:{(int)t.duration.Value%60:00}":""))).ToList();note.Text=result.Count==0?"Не найдено. Измени запрос.":"Выбери нужную запись.";
    }catch(Exception ex){if(!searchCancel.IsCancellationRequested)note.Text=ex.Message;}
    finally{working=false;if(!searchCancel.IsCancellationRequested)local.IsEnabled=sources.IsEnabled=apply.IsEnabled=true;}
   }
   local.Click+=async(_,_)=>await Search(false);sources.Click+=async(_,_)=>await Search(true);
   apply.Click+=async(_,_)=>{if(working||list.SelectedItem is not TransferChoice choice||!Current())return;working=true;apply.IsEnabled=false;
    try{if(draft.PlaylistId!=null&&!draft.Saved.Contains(choice.Track.id)){await client.Request("api/playlists/"+Uri.EscapeDataString(draft.PlaylistId)+"/tracks/"+Uri.EscapeDataString(choice.Track.id),"POST",cancellation:searchCancel.Token);if(!Current())return;draft.Saved.Add(choice.Track.id);}
     if(!Current())return;draft.Matches[ix]=new(original,choice.Track,"Вручную");draft.Skipped.Remove(ix);await Persist();Update();dialog.Close();
    }catch(Exception ex){if(!searchCancel.IsCancellationRequested)note.Text=ex.Message;}finally{working=false;apply.IsEnabled=true;}
   };
   dialog.Loaded+=async(_,_)=>await Search(false);dialog.ShowDialog();
  };
  skip.Click+=async(_,_)=>{if(busy||missing.SelectedItem is not TransferMissingRow row)return;if(!draft.Skipped.Contains(row.Index))draft.Skipped.Add(row.Index);draft.Matches[row.Index]=draft.Matches[row.Index] with{Reason="Пропущено вручную"};try{await Persist();}catch(Exception ex){status.Text=ex.Message;return;}Update();};
  report.Click+=(_,_)=>Clipboard.SetText(string.Join("\n",draft.Matches.Where(x=>x.Found==null).Select(x=>x.Original.Artist+" — "+x.Original.Title+" ("+x.Reason+")")));
  reset.Click+=(_,_)=>{if(busy||!NightwellChrome.Confirm(window,"Начать новый перенос? Текущий черновик будет удалён."))return;try{File.Delete(path);}catch{}draft=new("Перенос музыки",Guid.NewGuid().ToString(),new(),"balanced",true,new(),new(),null,null,new());name.Text=draft.Name;input.Clear();mode.SelectedIndex=1;method.SelectedIndex=0;Update();};
  window.Loaded+=async(_,_)=>{await Run(async()=>{if(!File.Exists(path))return;var restored=JsonSerializer.Deserialize<WindowsTransferDraft>(await File.ReadAllTextAsync(path,cancel.Token));if(restored!=null&&Current()){draft=restored;name.Text=draft.Name;mode.SelectedIndex=draft.Mode=="safe"?0:draft.Mode=="wide"?2:1;method.SelectedIndex=draft.Neural?0:1;}});};
  Update();window.Show();
 }
 sealed record TransferMissingRow(int Index,string Label);
 sealed record TransferChoice(TransferRecord Track,string Label);
}
