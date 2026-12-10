using System.IO;
using System.Globalization;
using System.Text;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace Nightwell.Native;

// Entire parser, candidate index and trainable feed-forward ranker stay on this PC.
// The server is used only for catalog/search reads and standard playlist writes.
internal static class LocalTransferInput {
 public sealed record Row(string Title,string Artist,double Duration,string? ISRC=null);
 static string Field(JsonElement value, params string[] keys) {
  foreach(var key in keys) if(value.ValueKind==JsonValueKind.Object&&value.TryGetProperty(key,out var item)) {
   if(item.ValueKind==JsonValueKind.String)return item.GetString()??"";
   if(item.ValueKind==JsonValueKind.Object&&item.TryGetProperty("name",out var name))return name.GetString()??"";
   if(item.ValueKind==JsonValueKind.Array)return string.Join(", ",item.EnumerateArray().Select(x=>x.ValueKind==JsonValueKind.String?x.GetString():x.ValueKind==JsonValueKind.Object&&x.TryGetProperty("name",out var n)?n.GetString():"").Where(x=>!string.IsNullOrWhiteSpace(x)));
  }
  return "";
 }
 public static List<Row> Parse(string input) {
  if(Encoding.UTF8.GetByteCount(input)>1024*1024)throw new InvalidDataException("Максимальный размер файла 1 МБ.");
  var result=new List<Row>();
  void Add(string title,string artist,double duration=0,string? isrc=null) {
   title=title.Trim();artist=artist.Trim();
   if(title.Length==0||artist.Length==0||title.Length>300||artist.Length>300)throw new InvalidDataException("Проверь название и исполнителя трека.");
   if(result.Count>=1000)throw new InvalidDataException("Переноси до 1000 треков за раз.");
   var code=TransferMetadataMatcher.Code(isrc);
   result.Add(new Row(title,artist,duration,code));
  }
  var raw=input.Trim().TrimStart('\uFEFF');
  if(raw.StartsWith("[")||raw.StartsWith("{")) {
   using var json=JsonDocument.Parse(raw);
   var root=json.RootElement;
   JsonElement tracks=root;
   if(root.ValueKind==JsonValueKind.Object) {
    if(root.TryGetProperty("tracks",out var list)||root.TryGetProperty("items",out list)||root.TryGetProperty("audios",out list))tracks=list;
    else if(root.TryGetProperty("playlist",out var playlist)&&playlist.ValueKind==JsonValueKind.Object&&playlist.TryGetProperty("tracks",out var playlistTracks))tracks=playlistTracks;
    else if(root.TryGetProperty("response",out var response)&&response.ValueKind==JsonValueKind.Object&&response.TryGetProperty("items",out var responseTracks))tracks=responseTracks;
    else throw new InvalidDataException("В JSON требуется массив tracks, items или audios.");
   }
   if(tracks.ValueKind!=JsonValueKind.Array)throw new InvalidDataException("В JSON требуется массив треков.");
   foreach(var entry in tracks.EnumerateArray()) {
    var row=entry;
    if(entry.ValueKind==JsonValueKind.Object){
     foreach(var key in new[]{"track","audio","song"})
      if(entry.TryGetProperty(key,out var nested)&&nested.ValueKind==JsonValueKind.Object){row=nested;break;}
    }
    var title=Field(row,"title","name");
    var artist=Field(row,"artist","artists","performer","artist_name","artistName");
    double duration=0;
    foreach(var key in new[]{"duration","duration_ms","durationMs"})if(row.TryGetProperty(key,out var v)&&v.ValueKind==JsonValueKind.Number) {
     duration=v.GetDouble();if(key!="duration")duration/=1000;break;
    }
    string? isrc=null;
    if(row.TryGetProperty("isrc",out var code)&&code.ValueKind==JsonValueKind.String)isrc=code.GetString();
    else foreach(var key in new[]{"external_ids","externalIds"})
      if(row.TryGetProperty(key,out var details)&&details.ValueKind==JsonValueKind.Object&&details.TryGetProperty("isrc",out var value)&&value.ValueKind==JsonValueKind.String){isrc=value.GetString();break;}
    var version=Field(row,"version");
    if(version.Length>0&&!Normalize(title).Contains(Normalize(version)))title+=" ("+version+")";
    Add(title,artist,duration,isrc);
   }
  } else {
   var lines=raw.Split('\n').Select(x=>x.TrimEnd('\r')).Where(x=>!string.IsNullOrWhiteSpace(x)).ToArray();
   if(lines.Length==0)throw new InvalidDataException("Список пуст.");
   char separator=lines[0].Contains('\t')?'\t':lines[0].Contains(';')?';':',';
   var headers=SplitCSV(lines[0],separator).Select(Normalize).ToArray();
   var name=Array.FindIndex(headers,h=>new[]{"title","track","name","song","название","трек"}.Contains(h));
   var artist=Array.FindIndex(headers,h=>new[]{"artist","artists","исполнитель","исполнители"}.Contains(h));
   var isrc=Array.FindIndex(headers,h=>h=="isrc");
   var duration=Array.FindIndex(headers,h=>new[]{"duration","durationms","длительность"}.Contains(h));
   if(name>=0&&artist>=0) {
    foreach(var line in lines.Skip(1)){
     var cells=SplitCSV(line,separator);
     if(cells.Count<=Math.Max(name,artist))continue;
     double seconds=0;
     if(duration>=0&&duration<cells.Count&&double.TryParse(cells[duration],NumberStyles.Float,CultureInfo.InvariantCulture,out var parsed))
      seconds=headers[duration]=="durationms"?parsed/1000:parsed;
     Add(cells[name],cells[artist],seconds,isrc>=0&&isrc<cells.Count?cells[isrc]:null);
    }
   } else {
    foreach(var line in lines) {
     var cut=Regex.Match(line,@"\s+[—–-]\s+|\t");
     if(!cut.Success)throw new InvalidDataException("Нужен формат «Исполнитель — Название» или CSV с заголовками.");
     Add(line[(cut.Index+cut.Length)..],line[..cut.Index]);
    }
   }
  }
  var unique=result.DistinctBy(x=>x.ISRC!=null?"isrc:"+x.ISRC:"metadata:"+Normalize(x.Artist)+"|"+Normalize(TransferMetadataMatcher.Strip(x.Title))).ToList();
  if(unique.Count==0)throw new InvalidDataException("Нет треков для переноса.");
  return unique;
 }
 static List<string> SplitCSV(string line,char delimiter) {
  var fields=new List<string>();var value=new StringBuilder();bool quoted=false;
  for(int i=0;i<line.Length;i++) {
   char c=line[i];
   if(c=='"') {if(quoted&&i+1<line.Length&&line[i+1]=='"'){value.Append('"');i++;}else quoted=!quoted;}
   else if(c==delimiter&&!quoted){fields.Add(value.ToString());value.Clear();}
   else value.Append(c);
  }
  fields.Add(value.ToString());return fields;
 }
 public static IEnumerable<string> SearchQueries(Row row) {
  var cleaned=Regex.Replace(row.Title,@"\([^)]*(?:official|video|audio|lyrics?|visualizer)[^)]*\)"," ",RegexOptions.IgnoreCase);
  cleaned=Regex.Replace(cleaned,@"\b(?:feat\.?|ft\.?|featuring)\s+.+$"," ",RegexOptions.IgnoreCase);
  cleaned=Regex.Replace(cleaned,@"\b(?:official|music video|lyrics? video|visualizer|audio)\b"," ",RegexOptions.IgnoreCase);
  cleaned=Regex.Replace(cleaned,@"\s+"," ").Trim();
  var unique=new HashSet<string>();
  foreach(var candidate in new[]{row.Artist+" "+TransferMetadataMatcher.Strip(row.Title),TransferMetadataMatcher.Primary(row.Artist)+" "+TransferMetadataMatcher.Clean(row.Title),TransferMetadataMatcher.Clean(row.Title),TransferMetadataMatcher.Key(row.Artist+" "+TransferMetadataMatcher.Clean(row.Title)),cleaned}) {
   var text=candidate.Trim();
   if(text.Length==0||!unique.Add(Regex.Replace(text.ToLowerInvariant(),@"\s+"," ")))continue;
   yield return text;
   if(unique.Count>=5)yield break;
  }
 }
 public static string Normalize(string text) {
  text=text.Normalize(NormalizationForm.FormKC).ToLowerInvariant().Replace('ё','е');
  const string ru="абвгдежзийклмнопрстуфхцчшщыэюя";
  string[] lat={"a","b","v","g","d","e","zh","z","i","y","k","l","m","n","o","p","r","s","t","u","f","h","ts","ch","sh","sch","y","e","yu","ya"};
  var b=new StringBuilder();
  foreach(var ch in text) {
   int pos=ru.IndexOf(ch);
   if(pos>=0)b.Append(lat[pos]);
   else b.Append(char.IsLetterOrDigit(ch)?ch:' ');
  }
  return Regex.Replace(b.ToString(),@"\s+"," ").Trim();
 }
}

