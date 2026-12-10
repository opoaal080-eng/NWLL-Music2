namespace Nightwell.Native;
public sealed record Track : System.Text.Json.Serialization.IJsonOnDeserialized {
 [System.Text.Json.Serialization.JsonPropertyName("explicit")] public bool? Explicit {get;set;}
 [System.Text.Json.Serialization.JsonIgnore] public string DisplayTitle=>Explicit==true?title+" 🅴":title;
 [System.Text.Json.Serialization.JsonIgnore] public string DisplayDuration=>double.IsFinite(duration)&&duration>0?$"{(int)duration/60}:{(int)duration%60:00}":"";
 public string id {get;set;}="";public string title{get;set;}="";public string artist{get;set;}="";public string? cover_url{get;set;}public string? source{get;set;}public bool is_remote{get;set;}public double duration{get;set;}public string? LocalPath{get;set;}
 public string? metadata_title{get;set;}public string? metadata_artist{get;set;}public string? performer{get;set;}public string? artist_credit{get;set;}public string? uploader{get;set;}public string? source_url{get;set;}public string? isrc{get;set;}public string? genre{get;set;}
 public string? _raw_title{get;set;}public string? _raw_artist{get;set;}public string? _raw_uploader{get;set;}public int? _artist_attribution_version{get;set;}
 void System.Text.Json.Serialization.IJsonOnDeserialized.OnDeserialized()=>TrackAttribution.Normalize(this);
}
