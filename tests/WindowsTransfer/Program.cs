using System.Text.Json;
using Nightwell.Native;
using var doc=JsonDocument.Parse(File.ReadAllText(Path.Combine(AppContext.BaseDirectory,"model.json")));
foreach(var row in doc.RootElement.GetProperty("parity").EnumerateArray()){var actual=TransferNeuralModel.Predict(row.GetProperty("features").Deserialize<double[]>()!);if(Math.Abs(actual-row.GetProperty("probability").GetDouble())>1e-6)throw new Exception("Model parity");}
var q=new List<LocalTransferInput.Row>{new("Офишлбывший.mp3","А4",178)};
TransferRecord R(string id,string title,double duration=179)=>new(id,title,"Uploader",duration,null,null,null,null,null,null,null);
foreach(var mode in new[]{"safe","balanced","wide"}){var result=TransferV2.MatchAll(q,new(){R("a","A4–офишлбывший"),R("b","А4-Офишлбывший.mp3"),R("c","Офишлбывший (А4) (Cover)")},mode,default);if(result[0].Found?.id!="a")throw new Exception("Compact title "+mode);if(TransferV2.MatchAll(q,new(){R("cover","Офишлбывший (А4) (Cover)")},mode,default)[0].Found!=null)throw new Exception("Wrong version");if(TransferV2.MatchAll(q,new(){R("bracket","Офишлбывший (А4).mp3")},mode,default)[0].Found?.id!="bracket")throw new Exception("Bracket");}
Track Read(string json)=>JsonSerializer.Deserialize<Track>(json)!;
var normal=Read("""{"id":"normal","title":"Song.mp3","artist":"Real Artist","source":"soundcloud"}""");
if(normal.title!="Song"||normal.artist!="Real Artist")throw new Exception("artist field");
var embedded=Read("""{"id":"embedded","title":"A4–Офишлбывший.mp3","artist":"Uploader","source":"soundcloud"}""");
if(embedded.artist!="A4"||embedded.title!="Офишлбывший")throw new Exception("embedded title");
var guests=Read("""{"id":"guests","title":"Song (feat. Guest) (Remix)","artist":"Artist","source":"soundcloud"}""");
if(guests.title!="Song (Remix)"||guests.artist!="Artist, Guest")throw new Exception("guest artist");
var screenshot=Read("""{"id":"fbm","title":"asteria 9D audio","artist":"FBM, 6arelyhuman, kets4eki","source":"soundcloud"}""");
if(screenshot.title!="FBM (9D audio)"||screenshot.artist!="asteria, 6arelyhuman, kets4eki")throw new Exception("FBM");
var reference=Read("""{"id":"ref","title":"Northern Lights","artist":"Luna","metadata_title":"Northern Lights","metadata_artist":"Luna","duration":185}""");
var reversed=Read("""{"id":"wrong","title":"Luna","artist":"Northern Lights","source":"soundcloud","duration":186}""");
var index=new TrackAttribution.Index(new[]{reference});var corrected=index.Correct(reversed);
if(corrected.title!="Northern Lights"||corrected.artist!="Luna"||corrected._raw_title!="Luna")throw new Exception("reverse metadata");
if(index.Correct(normal).artist!="Real Artist")throw new Exception("preserve normal artist");
Console.WriteLine("Model parity, transfer and artist attribution guards passed");
namespace Nightwell.Native {internal sealed class NativeAPI {public static string Storage=>Path.GetTempPath();public Uri Origin=>new("https://example.invalid/");public Task<JsonElement> Request(string p,string method="GET",object? body=null,CancellationToken cancellation=default)=>throw new NotSupportedException();}}
