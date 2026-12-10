using System.IO;
using System.Text;
using System.Text.Json;
using System.Text.RegularExpressions;
using System.Security.Cryptography;

namespace Nightwell.Native;
internal sealed record TransferRecord(string id,string title,string artist,double? duration,string? isrc,string? version,string? album,string? metadata_artist,string? performer,string? artist_credit,string? metadata_title);
internal sealed record TransferPage(int schema,string revision,bool full,List<TransferRecord> tracks,List<string> removed);
internal sealed record TransferCache(string revision,List<TransferRecord> tracks);
internal static class TransferV2 {
 static readonly SemaphoreSlim Gate=new(1,1);
 public static async Task<List<TransferRecord>> Catalog(NativeAPI client,string owner,CancellationToken token){
  if(string.IsNullOrEmpty(owner))throw new IOException("Войди в аккаунт.");
  await Gate.WaitAsync(token);
  try{
   var scope=Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(client.Origin.AbsoluteUri+"|"+owner)));
   var dir=Path.Combine(NativeAPI.Storage,"transfer-v2");Directory.CreateDirectory(dir);
   var path=Path.Combine(dir,scope+".json");
   TransferCache? cached=null;
   try{cached=JsonSerializer.Deserialize<TransferCache>(await File.ReadAllTextAsync(path,token));}catch(OperationCanceledException){throw;}catch{}
   if(cached?.tracks==null)cached=null;
   var query=cached==null?"":"?since="+Uri.EscapeDataString(cached.revision);
   var raw=await client.Request("api/v2/transfer/catalog"+query,cancellation:token);
   var page=raw.Deserialize<TransferPage>()??throw new IOException("Каталог недоступен.");
   if(page.schema!=2||string.IsNullOrEmpty(page.revision)||page.tracks==null||page.removed==null||(!page.full&&cached==null))throw new IOException("Некорректная версия каталога.");
   var rows=await Task.Run(()=>{
    var map=new Dictionary<string,TransferRecord>(StringComparer.Ordinal);
    if(!page.full)foreach(var row in cached!.tracks)map[row.id]=row;
    foreach(var id in page.removed)map.Remove(id);
    foreach(var row in page.tracks)if(!string.IsNullOrEmpty(row.id))map[row.id]=row;
    return map.Values.OrderBy(x=>x.id,StringComparer.Ordinal).ToList();
   },token);
   if(page.full||page.revision!=cached?.revision){
    var temp=path+"."+Guid.NewGuid().ToString("N")+".tmp";
    try{await File.WriteAllTextAsync(temp,JsonSerializer.Serialize(new TransferCache(page.revision,rows)),token);File.Move(temp,path,true);}
    catch(OperationCanceledException){throw;}catch(IOException){}finally{if(File.Exists(temp))File.Delete(temp);}
   }
   return rows;
  }finally{Gate.Release();}
 }
 public sealed record Match(LocalTransferInput.Row Original,TransferRecord? Found,string Reason,bool Ambiguous=false);
 static string Norm(string? s)=>LocalTransferInput.Normalize(s??"");
 static string RecordingTitle(TransferRecord row){
  var title=row.title??"";var version=row.version??"";
  return version.Length>0&&!Norm(title).Contains(Norm(version))?title+" ("+version+")":title;
 }
 static string Title(string s)=>Norm(Regex.Replace(s,@"\b(?:official music video|official audio|official video|lyrics? video|official|visualizer|lyrics?)\b"," ",RegexOptions.IgnoreCase));
 static readonly HashSet<string> Versions=new(new[]{"remix","remiks","live","concert","kontsert","acoustic","akustika","instrumental","karaoke","cover","kaver","remaster","remastered","sped","slowed","edit","extended","reverb"});
 static string Version(string s)=>string.Join("|",Norm(s).Split(' ').Where(Versions.Contains).Distinct().OrderBy(x=>x));
 static string Code(string? s)=>(s??"").Trim().ToUpperInvariant();
 static bool ValidCode(string s)=>Regex.IsMatch(s,@"^[A-Z]{2}[A-Z0-9]{3}[0-9]{7}$");
 static bool Compatible(LocalTransferInput.Row r,TransferRecord c){
  var code=Code(r.ISRC);var other=Code(c.isrc);
  return !(ValidCode(code)&&ValidCode(other)&&code!=other)&&Version(r.Title)==Version(RecordingTitle(c))
   &&(r.Duration<=0||c.duration is not >0||Math.Abs(r.Duration-c.duration.Value)<=Math.Max(8,r.Duration*.06));
 }
 static double Distance(LocalTransferInput.Row r,TransferRecord c)=>r.Duration>0&&c.duration is >0?Math.Abs(r.Duration-c.duration.Value):double.PositiveInfinity;
 static bool Same(TransferRecord a,TransferRecord b)=>a.id==b.id||ValidCode(Code(a.isrc))&&Code(a.isrc)==Code(b.isrc);
 static bool Ambiguous(LocalTransferInput.Row r,TransferRecord first,TransferRecord second){
  if(Same(first,second))return false;
  double a=Distance(r,first),b=Distance(r,second);
  return !(a<=Math.Max(3,r.Duration*.02)&&double.IsFinite(b)&&b-a>Math.Max(3,r.Duration*.02));
 }
 static double Similar(string a,string b){
  if(a==b)return a.Length>0?1:0;
  if(a.Length==0||b.Length==0||a.Length>150||b.Length>150)return 0;
  var old=Enumerable.Range(0,b.Length+1).ToArray();
  var next=new int[b.Length+1];
  for(int i=1;i<=a.Length;i++){
   next[0]=i;
   for(int j=1;j<=b.Length;j++)next[j]=Math.Min(Math.Min(old[j]+1,next[j-1]+1),old[j-1]+(a[i-1]==b[j-1]?0:1));
   (old,next)=(next,old);
  }
  return 1.0-(double)old[b.Length]/Math.Max(a.Length,b.Length);
 }
 public static List<Match> MatchAll(List<LocalTransferInput.Row> input,List<TransferRecord> rows,string mode,CancellationToken token){
  var exact=new Dictionary<string,List<TransferRecord>>();
  var byArtist=new Dictionary<string,List<TransferRecord>>();
  var byTitle=new Dictionary<string,List<TransferRecord>>();
  var byCode=new Dictionary<string,List<TransferRecord>>();
  void Add(Dictionary<string,List<TransferRecord>> map,string key,TransferRecord item){if(key.Length==0)return;if(!map.TryGetValue(key,out var l))map[key]=l=new();l.Add(item);}
  foreach(var row in rows){
   token.ThrowIfCancellationRequested();
   if(string.IsNullOrEmpty(row.id)||string.IsNullOrEmpty(row.title)||string.IsNullOrEmpty(row.artist))continue;
   var title=Title(RecordingTitle(row));var artist=Norm(row.metadata_artist??row.performer??row.artist);
   Add(exact,title+"|"+artist,row);Add(byArtist,artist,row);Add(byTitle,title,row);
   if(ValidCode(Code(row.isrc)))Add(byCode,Code(row.isrc),row);
  }
  var result=new List<Match>(input.Count);
  foreach(var r in input){
   token.ThrowIfCancellationRequested();
   var title=Title(r.Title);var artist=Norm(r.Artist);
   if(ValidCode(Code(r.ISRC))&&byCode.TryGetValue(Code(r.ISRC),out var codes)){
    var candidates=codes.Where(c=>Compatible(r,c)).OrderBy(c=>Distance(r,c)).ThenBy(c=>c.id).ToArray();
    if(candidates.Length>0){result.Add(new(r,candidates[0],"ISRC"));continue;}
   }
   if(exact.TryGetValue(title+"|"+artist,out var same)){
    var candidates=same.Where(c=>Compatible(r,c)).OrderBy(c=>Distance(r,c)).ThenBy(c=>c.id).ToArray();
    if(candidates.Length>0){
     bool uncertain=candidates.Skip(1).Any(c=>Ambiguous(r,candidates[0],c));
     result.Add(uncertain?new(r,null,"Несколько разных записей",true):new(r,candidates[0],"Точное совпадение"));continue;
    }
   }
   var pool=(byArtist.GetValueOrDefault(artist)??new()).Concat(byTitle.GetValueOrDefault(title)??new()).DistinctBy(c=>c.id).Take(500).ToList();
   if(rows.Count<=250)pool=rows;
   double minTitle=mode=="safe"?.97:mode=="wide"?.86:.91,minArtist=mode=="safe"?.97:mode=="wide"?.85:.91;
   var scored=new List<(TransferRecord row,double score)>();
   foreach(var row in pool){
    if(!Compatible(r,row))continue;
    var t=Similar(title,Title(RecordingTitle(row)));var ar=Similar(artist,Norm(row.metadata_artist??row.performer??row.artist));
    if(t>=minTitle&&ar>=minArtist)scored.Add((row,t*.65+ar*.35));
   }
   var ordered=scored.OrderByDescending(c=>c.score).ThenBy(c=>c.row.id).ToList();
   if(ordered.Count==0){result.Add(new(r,null,"Не найдено надёжного совпадения"));continue;}
   var best=ordered[0];bool ambiguous=ordered.Skip(1).Any(c=>best.score-c.score<.035&&!Same(best.row,c.row));
   result.Add(ambiguous?new(r,null,"Несколько похожих записей",true):new(r,best.row,"Совпадение метаданных"));
  }
  return result;
 }
}
