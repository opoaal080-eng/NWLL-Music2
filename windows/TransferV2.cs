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
 public static List<Match> MatchAll(List<LocalTransferInput.Row> input,List<TransferRecord> rows,string mode,CancellationToken token,bool neural=true,IProgress<int>? progress=null)=>TransferMetadataMatcher.MatchAll(input,rows,mode,neural,token,progress);
}
