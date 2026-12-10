using System.Text;
using System.Text.RegularExpressions;
namespace Nightwell.Native;
internal static class TrackAttribution {
 public const int Version=4;
 const string Unknown="Исполнитель не указан";
 const string Feature=@"(?:feat(?:uring)?\.?|ft\.?|при\s+уч(?:астии|аст)?\.?)";
 const string Variant=@"(?:remix|ремикс|live|лайв|concert|концерт|acoustic|акустика|instrumental|инструментал|karaoke|караоке|cover|кавер|sped\s*up|speed\s*up|nightcore|slowed|reverb|remaster\w*|radio\s+edit|extended|demo|official|audio|video|lyrics?|visuali[sz]er|hq|hd|4k|edit|version|версия|prod\.?)";
 static string Clean(string? s)=>(s??"").Trim();
 static string Song(string? s)=>Regex.Replace(Clean(s),@"(?i)(?:\s*\.\s*(?:mp3|m4a|flac|wav|ogg|opus|aac|aiff|alac|wma|mp4))+\s*$","").Trim();
 public static string Key(string? s)=>Regex.Replace(Clean(s).Normalize(NormalizationForm.FormKC).ToLowerInvariant().Replace('ё','е'),@"[^\p{L}\p{N}]","");
 static bool Same(string? a,string? b)=>Key(a).Length>0&&Key(a)==Key(b);
 static bool Known(string? s)=>!string.IsNullOrWhiteSpace(s)&&s!=Unknown;
 static bool VersionTag(string s)=>Regex.IsMatch(s,@"(?i)^(?:[\[(]\s*)?"+Variant+@"(?:\b|$)|\b(?:remix|ремикс|cover|кавер|remaster\w*|sped\s*up|speed\s*up|slowed|reverb)\s*[\])]?$");
 static bool Credit(string s)=>s.Length is >0 and <=160&&s.Any(char.IsLetter)&&!VersionTag(s)&&!Regex.IsMatch(s,@"(?i)^"+Feature+@"\s|^\d{4}$");
 public static string[] Credits(string? s)=>Regex.Split(Clean(s),@"(?i)\s+"+Feature+@"\s+|\s+[&+x×]\s+|\s*[,;]\s*").Select(Clean).Where(Known).DistinctBy(Key).ToArray();
 public static bool Includes(Track t,string name)=>Credits(t.artist).Any(x=>Same(x,name));
 static string Merge(string primary,IEnumerable<string> guests){var list=Credits(primary).Concat(guests).Where(Known).DistinctBy(Key).ToArray();return list.Length==0?Unknown:string.Join(", ",list);}
 static (string Song,string[] Guests) Featured(string title){
  var guests=new List<string>();
  foreach(string pattern in new[]{@"(?i)[(\[]\s*"+Feature+@"\s+([^\])]+)[\])]",@"(?i)\s+"+Feature+@"\s+([^()\[\]]+)(?=\s*[\[(]|$)"}){
   foreach(Match m in Regex.Matches(title,pattern).Cast<Match>().Reverse()){var names=Clean(m.Groups[1].Value);if(names.Length==0||names.Length>200||VersionTag(names))continue;var rest=title.Remove(m.Index,m.Length).Trim();if(rest.Length==0)continue;guests.InsertRange(0,Credits(names));title=rest;}
  }return (Regex.Replace(title,@"\s+"," ").Trim(),guests.ToArray());
 }
 record Split(string Left,string Right,bool Strong);
 static IEnumerable<Split> Splits(string s){foreach(Match m in Regex.Matches(s,@"\s+[-‐‑–—−|:]\s+|[-‐‑–—−]").Cast<Match>().Take(6)){var a=Clean(s[..m.Index]);var b=Clean(s[(m.Index+m.Length)..]);if(a.Length>0&&b.Length>0)yield return new(a,b,char.IsWhiteSpace(m.Value[0])&&char.IsWhiteSpace(m.Value[^1])||m.Value.Contains('–')||m.Value.Contains('—')||Regex.IsMatch(a,@"^[\p{L}]{1,5}\d{1,5}$"));}}
 record Bracket(string Name,string Song,bool Labelled);
 static IEnumerable<Bracket> Brackets(string title){foreach(Match m in Regex.Matches(title,@"\(([^()\[\]【】]+)\)|\[([^()\[\]【】]+)\]|【([^()\[\]【】]+)】").Cast<Match>().Take(8)){var raw=Clean(m.Groups.Cast<Group>().Skip(1).First(g=>g.Success).Value);var a=Regex.Replace(raw,@"(?i)^(?:original\s+artist|original\s+performer|artist|performer|оригинальный\s+исполнитель|исполнитель|артист)\s*[:=]\s*","").Trim();var song=Regex.Replace(title.Remove(m.Index,m.Length),@"\s+"," ").Trim();if(Credit(a)&&song.Length>0)yield return new(a,song,a!=raw);}}
 static (string Core,string Tag) Spatial(string title){var m=Regex.Match(title,@"(?i)\s*[\[(]?\s*(?:(?:8d|9d|10d|16d)\s*(?:audio|sound)?|(?:360|spatial|binaural)\s+audio)\s*[\])]?\s*$");return m.Success&&title[..m.Index].Trim().Length>0?(title[..m.Index].Trim().TrimEnd('-','–','—','|').Trim(),m.Value.Trim(' ','(',')','[',']')):(title,"");}
 static string? ExplicitArtist(Track t)=>new[]{t.metadata_artist,t.performer,t.artist_credit}.FirstOrDefault(Known);
 static bool Authoritative(Track t)=>Known(ExplicitArtist(t))&&!string.IsNullOrWhiteSpace(t.metadata_title);
 static bool Remote(Track t)=>t.is_remote||!string.IsNullOrWhiteSpace(t.uploader)||(t.source?.ToLowerInvariant() is "cloud" or "sc" or "soundcloud" or "audius")||Uri.TryCreate(t.source_url,UriKind.Absolute,out var u)&&(u.Host=="soundcloud.com"||u.Host.EndsWith(".soundcloud.com")||u.Host.EndsWith(".sndcdn.com"));
 public static void Normalize(Track t){
  if(t._artist_attribution_version==Version&&t._raw_title!=null&&t._raw_artist!=null)return;
  string title=Song(t._raw_title??t.title),raw=Clean(t._raw_artist??t.artist),upload=Clean(t._raw_uploader??t.uploader);
  if(t._artist_attribution_version==2&&!Known(raw)&&Known(upload)){raw=upload;upload="";}
  t._raw_title??=t.title;t._raw_artist??=raw;t._raw_uploader??=upload;t._artist_attribution_version=Version;
  string direct=Clean(ExplicitArtist(t)),explicitTitle=Song(t.metadata_title);
  bool remote=Remote(t),knownUploader=Same(raw,upload);
  void Set(string song,string artist){
   var f=Featured(Song(song));t.title=f.Song;t.artist=Merge(Known(artist)?artist:Unknown,f.Guests);
   t.uploader=Known(upload)&&!Same(upload,artist)?upload:remote&&Known(raw)&&!Credits(artist).Any(x=>Same(x,raw))&&!Same(raw,artist)&&!Same(raw,song)&&!Same(raw,title)?raw:null;
   if(!Known(direct)&&explicitTitle.Length==0&&Confirmed(t,out var corrected)) {t.title=corrected.Title;t.artist=corrected.Artist;}
  }
  if(Known(direct)){
   if(explicitTitle.Length>0){Set(explicitTitle,direct);return;}
   if(Same(title,direct)&&Known(raw)&&!Same(raw,direct)&&!knownUploader){Set(raw,direct);return;}
   foreach(var split in Splits(title)){if(Same(split.Left,direct)&&!VersionTag(split.Right)){Set(split.Right,direct);return;}if(Same(split.Right,direct)){Set(split.Left,direct);return;}}
   foreach(var b in Brackets(title))if(Same(b.Name,direct)){Set(b.Song,direct);return;}
   Set(title,direct);return;
  }
  if(explicitTitle.Length>0){if(Same(raw,explicitTitle)&&Credit(title)&&!Same(title,explicitTitle)){Set(explicitTitle,title);return;}if(Known(raw)&&!knownUploader){Set(explicitTitle,raw);return;}}
  if(Known(raw))foreach(var split in Splits(raw)){if(Same(split.Right,title)&&Credit(split.Left)){Set(title,split.Left);return;}if(Same(split.Left,title)&&Credit(split.Right)){Set(title,split.Right);return;}}
  if(remote||knownUploader){
   if(Known(raw)&&!knownUploader){foreach(var split in Splits(title)){if(Same(split.Left,raw)&&!VersionTag(split.Right)){Set(split.Right,raw);return;}if(Same(split.Right,raw)){Set(split.Left,raw);return;}}foreach(var b in Brackets(title))if(Same(b.Name,raw)){Set(b.Song,raw);return;}}
   var brackets=Brackets(title).ToList();var labelled=brackets.FirstOrDefault(b=>b.Labelled);if(labelled!=null){Set(labelled.Song,labelled.Name);return;}
   if(knownUploader&&brackets.Count==1){Set(brackets[0].Song,brackets[0].Name);return;}
   var guess=Splits(title).FirstOrDefault();if(guess!=null&&guess.Strong&&Credit(guess.Left)&&!VersionTag(guess.Right)){Set(guess.Right,guess.Left);return;}
  }Set(explicitTitle.Length>0?explicitTitle:title,raw);
 }
 static bool Confirmed(Track t,out (string Title,string Artist) result){var p=Credits(t.artist);var s=Spatial(t.title);result=default;if(p.Length<3||Key(p[0])!="fbm"||Key(s.Core)!="asteria"||!p.Skip(1).Select(Key).ToHashSet().IsSupersetOf(new[]{"6arelyhuman","kets4eki"}))return false;result=(p[0]+(s.Tag.Length>0?" ("+s.Tag+")":""),Merge(s.Core,p.Skip(1)));return true;}
 public sealed class Index {
  sealed record Ref(string Id,string Title,string Artist,string? Isrc,double Duration,bool Authoritative);
  readonly Dictionary<string,List<Ref>> pairs=new();readonly Dictionary<string,HashSet<string>> titles=new();
  public Index(IEnumerable<Track> tracks){
   foreach(var t in tracks){var strong=Authoritative(t);if(!strong&&(!Known(t.artist)||Same(t.artist,t.uploader)||t._raw_artist!=null&&!Same(t._raw_artist,t.artist)))continue;
    var title=Spatial(Featured(Song(strong?t.metadata_title:t.title)).Song).Core;var names=Credits(strong?ExplicitArtist(t):t.artist);if(names.Length==0||!Credit(names[0])||Spatial(names[0]).Tag.Length>0||Key(title).Length==0||Same(title,names[0]))continue;
    var p=Key(title)+"|"+Key(names[0]);if(!pairs.TryGetValue(p,out var refs))pairs[p]=refs=new();if(refs.Count<12)refs.Add(new(t.id,title,names[0],t.isrc,t.duration,strong));
    foreach(var n in names){var k=Key(n);if(!titles.TryGetValue(k,out var ts))titles[k]=ts=new();if(ts.Count<12)ts.Add(Key(title));}
   }
  }
  int Evidence(Track t,string title,string artist){if(!pairs.TryGetValue(Key(Spatial(title).Core)+"|"+Key(artist),out var refs))return 0;int score=0,count=0;foreach(var r in refs){if(r.Id==t.id)continue;var code=TransferMetadataMatcher.Code(t.isrc);var other=TransferMetadataMatcher.Code(r.Isrc);if(code!=null&&other!=null&&code!=other)continue;if(code!=null&&code==other)return 100;if(t.duration>0&&r.Duration>0&&Math.Abs(t.duration-r.Duration)>Math.Max(8,t.duration*.06))continue;count++;score=Math.Max(score,r.Authoritative?80:t.duration>0&&r.Duration>0?50:30);}return score+(count>1?12:0);}
  public Track Correct(Track t){
   Normalize(t);if(Authoritative(t)||!Remote(t)&&!Known(t.uploader))return t;
   var p=Credits(t.artist);if(p.Length==0)return t;var s=Spatial(t.title);
   if(!Credit(s.Core)||!Credit(p[0])||Same(s.Core,p[0])||Splits(s.Core).Any()||Spatial(p[0]).Tag.Length>0)return t;
   int forward=Evidence(t,t.title,p[0]),reverse=Evidence(t,p[0],s.Core);
   var known=titles.GetValueOrDefault(Key(s.Core));var old=titles.GetValueOrDefault(Key(p[0]));bool artistEvidence=s.Tag.Length>0&&known!=null&&known.Count(x=>x!=Key(p[0])&&x!=Key(s.Core))>=2&&(old==null||old.All(x=>x==Key(s.Core)));
   if(reverse>=50&&reverse>forward+20||forward==0&&artistEvidence)return t with{title=p[0]+(s.Tag.Length>0?" ("+s.Tag+")":""),artist=Merge(s.Core,p.Skip(1))};
   return t;
  }
 }
}
