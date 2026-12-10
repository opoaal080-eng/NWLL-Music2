using System.IO;
using System.Net;
using System.Net.Http;
using System.Text.Json;
using System.Windows.Media.Imaging;
using System.Collections.Concurrent;
using System.Text.RegularExpressions;
namespace Nightwell.Native;
internal static class DeviceArtistPhotos {
 static readonly HttpClient http=new(new HttpClientHandler{UseCookies=false,AllowAutoRedirect=false,AutomaticDecompression=DecompressionMethods.GZip|DecompressionMethods.Deflate}){Timeout=TimeSpan.FromSeconds(10)};
 static readonly ConcurrentDictionary<string,Uri> urls=new();
 static readonly ConcurrentDictionary<string,long> retry=new();
 static string Key(string value)=>string.Join(" ",Regex.Matches(value.Normalize(System.Text.NormalizationForm.FormKC).ToLowerInvariant().Replace('ё','е'),@"[^\W_]+").Select(x=>x.Value));
 sealed record Artist(long? id,string name,string? picture_xl,string? picture_big,string? picture_medium,long? nb_fan);
 sealed record Page(List<Artist> data);
 sealed record Song(Artist? artist);
 sealed record Songs(List<Song> data);
 static Artist? Pick(IEnumerable<Artist> rows,string name){var matches=rows.Where(x=>Key(x.name)==Key(name)).DistinctBy(x=>x.id).OrderByDescending(x=>x.nb_fan??0).ToList();return matches.Count==1?matches[0]:matches.Count>1&&matches[0].nb_fan is long fans&&fans>=1000&&matches[1].nb_fan is long second&&fans>=5*Math.Max(1,second)?matches[0]:null;}
 static Uri? Photo(Artist? artist){if(artist==null)return null;foreach(var raw in new[]{artist.picture_xl,artist.picture_big,artist.picture_medium})if(Uri.TryCreate(raw,UriKind.Absolute,out var u)&&u.Scheme=="https"&&u.UserInfo.Length==0&&(u.Host=="dzcdn.net"||u.Host.EndsWith(".dzcdn.net",StringComparison.OrdinalIgnoreCase))&&Regex.IsMatch(u.AbsolutePath,@"/artist/(?!0{32}/)[a-fA-F0-9]{32}/"))return u;return null;}
 static async Task<T?> Get<T>(string path,CancellationToken token){try{var data=await http.GetByteArrayAsync("https://api.deezer.com"+path,token);return data.Length<=4*1024*1024?JsonSerializer.Deserialize<T>(data):default;}catch{return default;}}
 public static async Task<Uri?> Find(string name,CancellationToken token){
  var key=Key(name);if(key.Length==0||token.IsCancellationRequested)return null;if(urls.TryGetValue(key,out var cached))return cached;if(retry.TryGetValue(key,out var until)&&until>Environment.TickCount64)return null;
  var query="?q="+Uri.EscapeDataString(name)+"&limit=40";var page=await Get<Page>("/search/artist"+query,token);var artist=Pick(page?.data??new(),name);var found=Photo(artist);
  if(found==null&&artist?.id is long id){var detail=await Get<Artist>("/artist/"+id,token);if(detail!=null&&Key(detail.name)==key)found=Photo(detail);}
  if(found==null&&!token.IsCancellationRequested){var songs=await Get<Songs>("/search"+query,token);var ids=(songs?.data??new()).Select(x=>x.artist).Where(a=>a!=null&&Key(a.name)==key&&a.id!=null).Select(x=>x!.id!.Value).Distinct().ToList();if(ids.Count==1){var detail=await Get<Artist>("/artist/"+ids[0],token);if(detail!=null&&Key(detail.name)==key)found=Photo(detail);}}
  if(found!=null){if(urls.Count>=512)urls.Clear();urls[key]=found;}else if(!token.IsCancellationRequested){if(retry.Count>=512)retry.Clear();retry[key]=Environment.TickCount64+25000;}return found;
 }
 public static async Task<BitmapSource?> Image(Uri url,CancellationToken token,HttpClient? client=null){
  try{if(url.Scheme!="https"||url.UserInfo.Length>0)return null;using var response=await (client??http).GetAsync(url,HttpCompletionOption.ResponseHeadersRead,token);if(!response.IsSuccessStatusCode||response.Content.Headers.ContentLength>15*1024*1024)return null;
   using var stream=await response.Content.ReadAsStreamAsync(token);using var bytes=new MemoryStream();var buffer=new byte[32768];int n;while((n=await stream.ReadAsync(buffer,token))>0){if(bytes.Length+n>15*1024*1024)return null;bytes.Write(buffer,0,n);}var data=bytes.ToArray();
   return await Task.Run(()=>{using var input=new MemoryStream(data);var bmp=new BitmapImage();bmp.BeginInit();bmp.CacheOption=BitmapCacheOption.OnLoad;bmp.DecodePixelWidth=512;bmp.StreamSource=input;bmp.EndInit();bmp.Freeze();return (BitmapSource)bmp;},token);
  }catch{return null;}
 }
}
