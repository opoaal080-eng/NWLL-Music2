using System.Text.Json;
using Nightwell.Native;
using var doc=JsonDocument.Parse(File.ReadAllText(Path.Combine(AppContext.BaseDirectory,"model.json")));
foreach(var row in doc.RootElement.GetProperty("parity").EnumerateArray()){var actual=TransferNeuralModel.Predict(row.GetProperty("features").Deserialize<double[]>()!);if(Math.Abs(actual-row.GetProperty("probability").GetDouble())>1e-6)throw new Exception("Model parity");}
var q=new List<LocalTransferInput.Row>{new("Офишлбывший.mp3","А4",178)};
TransferRecord R(string id,string title,double duration=179)=>new(id,title,"Uploader",duration,null,null,null,null,null,null,null);
foreach(var mode in new[]{"safe","balanced","wide"}){var result=TransferV2.MatchAll(q,new(){R("a","A4–офишлбывший"),R("b","А4-Офишлбывший.mp3"),R("c","Офишлбывший (А4) (Cover)")},mode,default);if(result[0].Found?.id!="a")throw new Exception("Compact title "+mode);if(TransferV2.MatchAll(q,new(){R("cover","Офишлбывший (А4) (Cover)")},mode,default)[0].Found!=null)throw new Exception("Wrong version");if(TransferV2.MatchAll(q,new(){R("bracket","Офишлбывший (А4).mp3")},mode,default)[0].Found?.id!="bracket")throw new Exception("Bracket");}
Console.WriteLine("Model parity and transfer guards passed");
namespace Nightwell.Native {internal sealed class NativeAPI {public static string Storage=>Path.GetTempPath();public Uri Origin=>new("https://example.invalid/");public Task<JsonElement> Request(string p,string method="GET",object? body=null,CancellationToken cancellation=default)=>throw new NotSupportedException();}}
