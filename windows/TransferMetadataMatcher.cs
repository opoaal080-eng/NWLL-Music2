using System.Text;
using System.Text.RegularExpressions;
using System.Globalization;
namespace Nightwell.Native;
internal static class TransferMetadataMatcher {
 static readonly string Ru="абвгдеёжзийклмнопрстуфхцчшщъыьэюя";
 static readonly string[] Lat={"a","b","v","g","d","e","e","zh","z","i","y","k","l","m","n","o","p","r","s","t","u","f","h","ts","ch","sh","sch","","y","","e","yu","ya"};
 const string Featuring=@"(?:feat\.?|ft\.?|featuring|при\s+уч(?:астии|аст)?\.?)";
 static readonly Regex CreditSeparator=new(@"\s+(?:[\(\[【]\s*)?(?:"+Featuring+@"|with|x|и)\s+|\s*[,&;/+]\s*",RegexOptions.IgnoreCase);
 public static string Key(string? raw){
  var words=Regex.Split((raw??"").Normalize(NormalizationForm.FormKC).ToLowerInvariant(),@"[^\p{L}\p{N}]+");
  var output=new List<string>();
  foreach(var word in words){if(word.Length==0)continue;int latin=word.Count(c=>c>='a'&&c<='z'),cyr=word.Count(c=>Ru.Contains(c));var b=new StringBuilder();foreach(char c in word){int n=Ru.IndexOf(c),v="аеорсухкмтвн".IndexOf(c);if(latin>cyr&&cyr<=2&&v>=0)b.Append("aeopcyxkmtbh"[v]);else if(n>=0)b.Append(Lat[n]);else b.Append(c);}output.Add(b.ToString());}
  return new string(string.Join(" ",output).Normalize(NormalizationForm.FormD).Where(c=>CharUnicodeInfo.GetUnicodeCategory(c)!=UnicodeCategory.NonSpacingMark).ToArray()).Normalize(NormalizationForm.FormC);
 }
 public static string? Code(string? raw){var code=Regex.Replace((raw??"").ToUpperInvariant(),@"[\s-]","");return Regex.IsMatch(code,@"^[A-Z]{2}[A-Z0-9]{3}[0-9]{7}$")?code:null;}
 public static string Strip(string raw)=>Regex.Replace(raw,@"(?:\s*\.\s*(?:mp3|m4a|flac|wav|ogg|opus|aac|aiff|alac|wma|mp4))+\s*$","",RegexOptions.IgnoreCase).Trim();
 public static string Clean(string raw){
  var s=Regex.Replace(Strip(raw),@"[\(\[【](?![^\)\]】]*\b(?:remix|ремикс|live|acoustic|instrumental|cover|karaoke|sped|slowed|reverb|remaster))[^\)\]】]*(?:official|music\s+video|audio|lyrics?|visuali[sz]er|официальн|видеоклип|текст\s+песни|320\s*k?bps|hq|hd|4k)[^\)\]】]*[\)\]】]"," ",RegexOptions.IgnoreCase);
  s=Regex.Replace(s,@"\s+(?:[-–—|:]\s*)?(?:official\s+(?:music\s+)?(?:audio|video)|official|lyrics?\s+video|visuali[sz]er|официальн\w*\s+клип|320\s*k?bps|hq|hd|4k)\s*$"," ",RegexOptions.IgnoreCase);
  s=Regex.Replace(s,@"\s*[\(\[【]?\b"+Featuring+@"\s+[^\)\]】]+[\)\]】]?"," ",RegexOptions.IgnoreCase);
  return Regex.Replace(Strip(s),@"\s+"," ").Trim().Trim('-','–','—','|',':').Trim();
 }
 public static string Primary(string raw)=>CreditSeparator.Split(raw).FirstOrDefault()?.Trim()??raw;
 static string[] Credits(string raw)=>CreditSeparator.Split(raw).Select(Key).Where(x=>x.Length>0).Distinct().ToArray();
 static string Compact(string s)=>s.Replace(" ","");
 static string Phonetic(string s){foreach(var (a,b) in new[]{("shch","sch"),("kh","h"),("yo","e"),("ye","e"),("iy","i"),("ii","i")})s=s.Replace(a,b);return s;}
 static HashSet<string> Grams(string s){s=Compact(s);s=s[..Math.Min(96,s.Length)];if(s.Length<3)return s.Length==0?new():new(){s};return Enumerable.Range(0,s.Length-2).Select(n=>s.Substring(n,3)).ToHashSet();}
 static double Sim(string a,string b){if(a==b)return a.Length==0?0:1;a=a[..Math.Min(a.Length,180)];b=b[..Math.Min(b.Length,180)];if(a.Length==0||b.Length==0)return 0;var p=Enumerable.Range(0,b.Length+1).ToArray();var before=new int[b.Length+1];var row=new int[b.Length+1];for(int i=1;i<=a.Length;i++){row[0]=i;for(int j=1;j<=b.Length;j++){row[j]=Math.Min(Math.Min(row[j-1]+1,p[j]+1),p[j-1]+(a[i-1]==b[j-1]?0:1));if(i>1&&j>1&&a[i-1]==b[j-2]&&a[i-2]==b[j-1])row[j]=Math.Min(row[j],before[j-2]+1);}(before,p,row)=(p,row,before);}return Math.Max(0,1.0-(double)p[b.Length]/Math.Max(a.Length,b.Length));}
 static double Tokens(string a,string b){var x=a.Split(' ',StringSplitOptions.RemoveEmptyEntries);var y=b.Split(' ',StringSplitOptions.RemoveEmptyEntries);if(x.Length==0||y.Length==0)return 0;return Math.Min(x.Average(v=>y.Max(z=>Sim(v,z))),y.Average(v=>x.Max(z=>Sim(v,z))));}
 static double Dice(string a,string b){var x=Grams(a);var y=Grams(b);return x.Count==0||y.Count==0?0:2.0*x.Intersect(y).Count()/(x.Count+y.Count);}
 sealed record Title(string Core,HashSet<string> Versions,string Detail);
 const string Marker=@"\b(remix|ремикс|live|concert|концерт\w*|acoustic|акуст\w*|instrumental|инструментал|karaoke|караоке|cover|кавер|sped\s*up|speed\s*up|nightcore|slowed|замедлен\w*|reverb|remaster\w*|ремастер\w*|radio\s+edit|extended|clean\s+version|demo|демо|[89]d\s+audio)\b";
 static Title ParseTitle(string raw){
  string core=Clean(raw);var sections=new List<string>();
  core=Regex.Replace(core,@"[\(\[]([^\)\]]+)[\)\]]|(?:\s+[-–—|:]\s+)([^\n]+)$",m=>{if(!Regex.IsMatch(m.Value,Marker,RegexOptions.IgnoreCase))return m.Value;sections.Add(m.Value);return "";});
  var tail=Regex.Match(core,@"\s+(remix|ремикс|live|acoustic|instrumental|karaoke|cover|sped\s*up|speed\s*up|nightcore|slowed(?:\s*[+&]\s*reverb)?|remaster(?:ed)?(?:\s+\d{4})?|radio\s+edit|extended|demo|[89]d\s+audio)\s*$",RegexOptions.IgnoreCase);
  if(tail.Success&&core[..tail.Index].Trim().Length>0){sections.Add(tail.Value);core=core[..tail.Index];}
  var versions=new HashSet<string>();var details=new List<string>();
  foreach(var section in sections){var s=Key(section);foreach(var (pattern,name) in new[]{("remix|remiks","remix"),("live|concert|kontsert","live"),("acoustic|akust","acoustic"),("instrumental","instrumental"),("karaoke","karaoke"),("cover|kaver","cover"),("sped|speed|nightcore","sped"),("slowed|zamedlen","slowed"),("reverb","reverb"),("remaster","remaster"),("radio edit","radio"),("extended","extended"),("clean version","clean"),("demo","demo"),("8d|9d","spatial")})if(Regex.IsMatch(s,@"\b(?:"+pattern+@")\w*\b"))versions.Add(name);
   if(s.Contains("remix")||s.Contains("remiks")){var d=Regex.Replace(s,@"\b(?:remix|remiks|version|versiya|mix|official|audio|video|hq|hd)\b|\b\d{4}\b"," ").Trim();if(d.Length>0)details.Add(d);}}
  return new(Key(core),versions,string.Join(" ",details.OrderBy(x=>x,StringComparer.Ordinal)));
 }
 sealed record Variant(Title Title,string Artist,string[] Credits,bool Embedded,bool Loose);
 sealed record Metadata(TransferRecord Row,string? Code,double? Duration,List<Variant> Variants);
 static Metadata Meta(TransferRecord row){
  var title=Strip(row.title??"");if(!string.IsNullOrEmpty(row.version)&&Key(row.version).Length>0&&!Key(title).Contains(Key(row.version)))title+=" ("+row.version+")";
  var pairs=new List<(string Title,string Artist,bool Embedded,bool Loose)>{(title,row.artist??"",false,false)};
  foreach(var a in new[]{row.performer,row.artist_credit,row.metadata_artist})if(!string.IsNullOrWhiteSpace(a))pairs.Add((title,a,false,false));
  if(!string.IsNullOrWhiteSpace(row.metadata_title))pairs.Add((row.metadata_title,row.metadata_artist??row.performer??row.artist,false,false));
  // Reversed fields are only a hypothesis with exact corroboration.
  if(!string.IsNullOrWhiteSpace(row.artist))pairs.Add((row.artist,title,true,true));
  foreach(Match m in Regex.Matches(title,@"\s+[-‐‑–—−|:]\s+|[-‐‑–—−]").Cast<Match>().Take(6)){
   var a=title[..m.Index].Trim();var b=title[(m.Index+m.Length)..].Trim();bool loose=!char.IsWhiteSpace(m.Value[0])||!char.IsWhiteSpace(m.Value[^1]);if(a.Length>0&&b.Length>0){pairs.Add((b,a,true,loose));pairs.Add((a,b,true,loose));}}
  foreach(Match m in Regex.Matches(title,@"\(([^()\[\]【】]+)\)|\[([^()\[\]【】]+)\]|【([^()\[\]【】]+)】").Cast<Match>().Take(8)){
   var a=Regex.Replace(m.Groups.Cast<Group>().Skip(1).First(g=>g.Success).Value,@"^\s*(?:original\s+artist|original\s+performer|artist|performer|оригинальный\s+исполнитель|исполнитель|артист)\s*[:=]\s*","",RegexOptions.IgnoreCase).Trim();
   if(a.Length==0||a.Length>160||Regex.IsMatch(a,Marker+@"|\b(?:remiks|official|audio|video|lyrics?|visuali[sz]er|hq|hd|4k|feat\.?|ft\.?|featuring|при\s+уч\w*|prod\.?|produced\s+by|edit|version|версия)\b|^\d{4}$",RegexOptions.IgnoreCase))continue;
   var song=Regex.Replace(title.Remove(m.Index,m.Length),@"\s+"," ").Trim();if(song.Length>0)pairs.Add((song,a,true,true));}
  var seen=new HashSet<string>();var variants=new List<Variant>();
  foreach(var p in pairs){var t=ParseTitle(p.Title);var a=Key(p.Artist);if(t.Core.Length==0||a.Length==0||a==Key("Исполнитель не указан")||!seen.Add(t.Core+"|"+a+"|"+string.Join(",",t.Versions.OrderBy(x=>x))))continue;variants.Add(new(t,a,Credits(p.Artist),p.Embedded,p.Loose));}
  return new(row,Code(row.isrc),row.duration is double d&&double.IsFinite(d)&&d>0&&d<86400?d:null,variants);
 }
 sealed record Pair(double[] F,bool VersionConflict,bool DurationConflict,bool ISRCConflict){
  public double Title=>F[0];public double Artist=>F[4];public bool Exact=>F[9]==1&&F[10]==1&&F[12]==1;public double Score=>.64*Title+.30*Artist+.06*(F[8]==1?F[7]:.8);public bool Valid=>!VersionConflict&&!DurationConflict&&!ISRCConflict;
 }
 static Pair? Compare(Metadata q,Metadata c){
  Pair? best=null;
  foreach(var a in q.Variants)foreach(var b in c.Variants){
   if((a.Loose||b.Loose)&&(!(a.Artist==b.Artist||a.Credits.ToHashSet().SetEquals(b.Credits))||Compact(a.Title.Core)!=Compact(b.Title.Core)))continue;
   double compact=Sim(Compact(a.Title.Core),Compact(b.Title.Core)),token=Tokens(a.Title.Core,b.Title.Core),title=Math.Max(Sim(a.Title.Core,b.Title.Core),Math.Max(compact,token*.99));
   double full=Math.Max(Sim(a.Artist,b.Artist),Tokens(a.Artist,b.Artist)),artist=full,primary=0;bool exact=a.Artist==b.Artist;
   for(int i=0;i<a.Credits.Length;i++)for(int j=0;j<b.Credits.Length;j++){var x=a.Credits[i];var y=b.Credits[j];double v=Math.Max(Sim(x,y),Sim(Phonetic(x),Phonetic(y))*.99);if(i==0||j==0){artist=Math.Max(artist,v);if(x==y)exact=true;}if(i==0&&j==0)primary=v;}
   bool version=!a.Title.Versions.Where(x=>x!="remaster").ToHashSet().SetEquals(b.Title.Versions.Where(x=>x!="remaster"))||(a.Title.Detail.Length>0&&b.Title.Detail.Length>0&&Sim(a.Title.Detail,b.Title.Detail)<.92);
   bool known=q.Duration.HasValue&&c.Duration.HasValue;double delta=Math.Abs((q.Duration??0)-(c.Duration??0)),duration=known?Math.Max(0,1-delta/Math.Max(12,(q.Duration??0)*.08)):.5;
   var f=new[]{title,compact,token,Dice(a.Title.Core,b.Title.Core),artist,full,Tokens(a.Artist,b.Artist),duration,known?1d:0,Compact(a.Title.Core)==Compact(b.Title.Core)?1d:0,exact?1d:0,primary,a.Title.Versions.SetEquals(b.Title.Versions)&&!version?1d:0,b.Embedded?1d:0,q.Code!=null&&q.Code==c.Code?1d:0,Math.Min(1,Compact(a.Title.Core).Length/16d)};
   var pair=new Pair(f,version,known&&delta>Math.Max(15,(q.Duration??0)*.12),q.Code!=null&&c.Code!=null&&q.Code!=c.Code);
   if(best==null||pair.Score-(version?1:0)>best.Score-(best.VersionConflict?1:0))best=pair;
  }return best;
 }
 static bool Same(Metadata a,Metadata b){if(a.Code!=null&&b.Code!=null)return a.Code==b.Code;var p=Compare(a,b);return p is {Valid:true}&&p.F[9]==1&&p.F[10]==1&&(!a.Duration.HasValue||!b.Duration.HasValue||Math.Abs(a.Duration.Value-b.Duration.Value)<=Math.Max(3,Math.Min(a.Duration.Value,b.Duration.Value)*.02));}
 public static List<TransferV2.Match> MatchAll(List<LocalTransferInput.Row> input,List<TransferRecord> rows,string mode,bool neural,CancellationToken token,IProgress<int>? progress=null){
  var entries=new List<Metadata>();var titleIndex=new Dictionary<string,List<int>>();var artistIndex=new Dictionary<string,List<int>>();var gramIndex=new Dictionary<string,List<int>>();var codeIndex=new Dictionary<string,List<int>>();var seen=new HashSet<string>();
  void Add(Dictionary<string,List<int>> map,string key,int n,int cap=int.MaxValue){if(!map.TryGetValue(key,out var l))map[key]=l=new();if(l.Count<cap&&(l.Count==0||l[^1]!=n))l.Add(n);}
  foreach(var row in rows){token.ThrowIfCancellationRequested();if(!Regex.IsMatch(row.id??"",@"^[A-Za-z0-9_-]{1,100}$")||!seen.Add(row.id!))continue;var m=Meta(row);if(m.Variants.Count==0)continue;int n=entries.Count;entries.Add(m);if(m.Code!=null)Add(codeIndex,m.Code,n);
   foreach(var v in m.Variants){Add(titleIndex,v.Title.Core,n);foreach(var a in v.Credits)Add(artistIndex,a,n);foreach(var g in Grams(v.Title.Core))Add(gramIndex,"t:"+g,n,2000);foreach(var g in Grams(v.Artist))Add(gramIndex,"a:"+g,n,2000);}}
  var result=new List<TransferV2.Match>();
  foreach(var row in input){token.ThrowIfCancellationRequested();var q=Meta(new("",row.Title,row.Artist,row.Duration,row.ISRC,null,null,null,null,null,null));
   var votes=new Dictionary<int,double>();var exact=new HashSet<int>();
   void Vote(int n,double weight)=>votes[n]=votes.GetValueOrDefault(n)+weight;
   foreach(var v in q.Variants){if(titleIndex.TryGetValue(v.Title.Core,out var hits))exact.UnionWith(hits);foreach(var a in v.Credits)if(artistIndex.TryGetValue(a,out var artists))foreach(int n in artists)Vote(n,3);
    foreach(var g in Grams(v.Title.Core).Select(x=>"t:"+x).Concat(Grams(v.Artist).Select(x=>"a:"+x)))if(gramIndex.TryGetValue(g,out var list))foreach(var n in list)Vote(n,(g.StartsWith("t:")?3:1)/Math.Log2(list.Count+2));}
   double Delta(int n)=>q.Duration.HasValue?(entries[n].Duration.HasValue?Math.Abs(q.Duration.Value-entries[n].Duration!.Value):double.PositiveInfinity):0;
   var identities=new List<int>();bool isrc=false;
   if(q.Code!=null&&codeIndex.TryGetValue(q.Code,out var codes)){foreach(int n in codes){var p=Compare(q,entries[n]);if(p is {Valid:true})identities.Add(n);}isrc=identities.Count>0;}
   if(!isrc)foreach(int n in exact){token.ThrowIfCancellationRequested();if(Compare(q,entries[n]) is {Valid:true,Exact:true})identities.Add(n);}
   TransferV2.Match match;
   if(identities.Count>0){var ranked=identities.OrderBy(Delta).ThenBy(n=>entries[n].Row.id,StringComparer.Ordinal).ToList();int best=ranked[0];double tolerance=Math.Max(3,(q.Duration??0)*.02);bool ambiguous=!isrc&&ranked.Skip(1).Any(n=>!Same(entries[best],entries[n])&&!(q.Duration.HasValue&&double.IsFinite(Delta(n))&&Delta(best)<=tolerance&&Delta(n)-Delta(best)>tolerance));match=ambiguous?new(row,null,"Несколько разных записей",true):new(row,entries[best].Row,isrc?"ISRC":"Точное совпадение");}
   else{
    foreach(int n in exact)Vote(n,20);if(entries.Count<=500)for(int n=0;n<entries.Count;n++)Vote(n,1);
    var ranked=new List<(int N,double Score,string Method)>();
    foreach(var hit in votes.OrderByDescending(x=>x.Value).ThenBy(x=>entries[x.Key].Row.id,StringComparer.Ordinal).Take(900)){token.ThrowIfCancellationRequested();var p=Compare(q,entries[hit.Key]);if(p==null||!p.Valid||mode=="safe"&&p.F[12]!=1)continue;
     var limits=mode=="safe"?(.96,.94,.96):mode=="wide"?(.85,.81,.87):(.90,.87,.91);double score=p.Score;bool accept=p.Title>=limits.Item1&&p.Artist>=limits.Item2&&score>=limits.Item3;string method="Метаданные";
     if(neural){double prob=TransferNeuralModel.Predict(p.F);double tf=mode=="safe"?.94:mode=="wide"?.70:.79,af=mode=="safe"?.93:mode=="wide"?.72:.82,threshold=mode=="safe"?.985:mode=="wide"?.92:.96;
      if(prob>=threshold&&p.Title>=tf&&p.Artist>=af&&(p.Title>=.86||(p.F[8]==1&&p.F[7]>=.65&&p.Artist>=.93))&&(p.F[15]>=.32||p.F[9]==1)){accept=true;score=Math.Max(score,.55*p.Score+.45*prob);method="Нейросеть";}}
     if(accept)ranked.Add((hit.Key,score,method));}
    var ordered=ranked.OrderByDescending(x=>x.Score).ThenBy(x=>entries[x.N].Row.id,StringComparer.Ordinal).ToList();
    if(ordered.Count==0)match=new(row,null,"Не найдено надёжного совпадения");else{var best=ordered[0];bool ambiguous=ordered.Skip(1).Any(x=>best.Score-x.Score<(mode=="safe"?.045:.025)&&!Same(entries[best.N],entries[x.N]));match=ambiguous?new(row,null,"Несколько похожих записей",true):new(row,entries[best.N].Row,best.Method);}
   }result.Add(match);if(result.Count%10==0||result.Count==input.Count)progress?.Report(result.Count);
  }return result;
 }
 public static List<TransferRecord> Search(List<TransferRecord> rows,string query,CancellationToken token){
  var key=Key(Strip(query));var words=key.Split(' ',StringSplitOptions.RemoveEmptyEntries);if(words.Length==0)return new();var ranked=new List<(int Score,TransferRecord Row)>();
  foreach(var row in rows){token.ThrowIfCancellationRequested();string title=Key(Strip(row.title??"")),artist=Key(row.artist),metadata=Key(row.metadata_artist)+" "+Key(row.performer)+" "+Key(row.artist_credit);string text=title+" "+artist+" "+metadata;if(words.All(text.Contains))ranked.Add((title==key?120:(artist+" "+title==key||title+" "+artist==key?140:text.Contains(key)?100:70),row));}
  return ranked.OrderByDescending(x=>x.Score).ThenBy(x=>x.Row.id,StringComparer.Ordinal).Take(60).Select(x=>x.Row).ToList();
 }
}
