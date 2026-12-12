
use serde::Deserialize;
use serde_json::Value;
use std::ffi::c_void;
#[derive(Deserialize)]
struct Account { id:String,email:String,is_admin:Option<bool> }
#[derive(Deserialize)]
struct Identity { user:Option<Account>,csrf:Option<String>,catalog_revision:Option<i64> }
#[derive(Deserialize)]
struct Challenge {id:String,action:String,email_hint:String,expires_at:f64,resend_at:f64}
#[derive(Deserialize)]
struct EmailAuth {user:Option<Account>,csrf:Option<String>,challenge:Option<Challenge>}
#[derive(Deserialize)]
struct Likes {ids:Vec<String>}
#[derive(Deserialize)]
struct Playlist {id:String,name:String}
#[derive(Deserialize)]
struct Playlists {playlists:Vec<Playlist>}
#[derive(Deserialize)]
struct Okay {ok:Option<bool>}
// Keep optional fields typed, including the distinction between absent and empty.
#[derive(Deserialize)]
struct WireTrack {
    id:String,title:String,artist:String,album:Option<String>,isrc:Option<String>,
    duration:Option<f64>,cover_url:Option<String>,source:Option<String>,source_url:Option<String>,
    is_remote:Option<bool>,_offline:Option<bool>,_offline_account:Option<String>,
    _offline_lyrics:Option<Value>,uploader:Option<String>,performer:Option<String>,
    artist_credit:Option<String>,metadata_artist:Option<String>,metadata_title:Option<String>,
    _artist_attribution_version:Option<i64>,_raw_title:Option<String>,_raw_artist:Option<String>,
    explicit:Option<bool>,catalog_revision:Option<i64>,
}
#[derive(Deserialize)]
struct Tracks {
    tracks:Vec<WireTrack>,message:Option<String>,search_pending:Option<bool>,
    search_limited:Option<bool>,search_retry_after:Option<f64>,search_message:Option<String>,
    fast_index_ready:Option<bool>,fast_index_sufficient:Option<bool>,playlist_order_version:Option<i64>,
}
#[derive(Deserialize)]
struct Mutation {ok:bool,tracks:Option<Vec<WireTrack>>,playlist_order_version:Option<i64>}
#[derive(Default)]
struct Response{
    strings:Vec<Option<String>>, numbers:Vec<Option<f64>>,
    integers:Vec<Option<i64>>,flags:Vec<Option<bool>>,rows:Vec<Vec<String>>,
    tracks:Vec<WireTrack>,
}
fn account_fields(user:Option<Account>,csrf:Option<String>)->Response{
    if let Some(user)=user{
        Response{strings:vec![Some(user.id),Some(user.email),csrf],flags:vec![Some(true),user.is_admin],..Default::default()}
    }else{
        Response{strings:vec![None,None,csrf],flags:vec![Some(false),None],..Default::default()}
    }
}
fn parse(kind:u32,bytes:&[u8])->Option<Response>{
    let mut r=Response::default();
    match kind{
        0=>{
            let value:Value=serde_json::from_slice(bytes).ok()?;
            let object=value.as_object()?;
            let text=|name:&str|object.get(name).and_then(Value::as_str).map(str::to_owned);
            r.strings=vec![text("error").or_else(||text("detail")),text("code")];
        }
        1=>{let v:Likes=serde_json::from_slice(bytes).ok()?;r.rows=v.ids.into_iter().map(|id|vec![id]).collect();}
        2=>{let v:Playlists=serde_json::from_slice(bytes).ok()?;r.rows=v.playlists.into_iter().map(|p|vec![p.id,p.name]).collect();}
        3=>{let v:Okay=serde_json::from_slice(bytes).ok()?;r.flags=vec![v.ok];}
        4=>{let v:Identity=serde_json::from_slice(bytes).ok()?;r=account_fields(v.user,v.csrf);r.integers=vec![v.catalog_revision];}
        5=>{
            let v:EmailAuth=serde_json::from_slice(bytes).ok()?;r=account_fields(v.user,v.csrf);
            r.flags.push(Some(v.challenge.is_some()));
            if let Some(c)=v.challenge{
                r.strings.extend([Some(c.id),Some(c.action),Some(c.email_hint)]);
                r.numbers=vec![Some(c.expires_at),Some(c.resend_at)];
            }
        }
        6=>{
            let v:Tracks=serde_json::from_slice(bytes).ok()?;
            r.tracks=v.tracks;
            r.strings=vec![v.message,v.search_message];
            r.numbers=vec![v.search_retry_after];
            r.flags=vec![v.search_pending,v.search_limited,v.fast_index_ready,v.fast_index_sufficient];
            r.integers=vec![v.playlist_order_version];
        }
        7=>{let v:WireTrack=serde_json::from_slice(bytes).ok()?;r.tracks=vec![v];}
        8=>{
            let v:Mutation=serde_json::from_slice(bytes).ok()?;
            r.flags=vec![Some(v.ok),Some(v.tracks.is_some())];
            r.tracks=v.tracks.unwrap_or_default();
            r.integers=vec![v.playlist_order_version];
        }
        9=>{r.tracks=serde_json::from_slice(bytes).ok()?;}
        _=>return None,
    }
    // Offline lyrics use the existing full Codable decoder until their
    // nested schema is migrated. Never silently discard them.
    if r.tracks.iter().any(|t|t._offline_lyrics.is_some()){return None;}
    Some(r)
}
type Ptr=*mut c_void;
#[no_mangle]pub unsafe extern "C" fn nw_wire_parse(kind:u32,bytes:*const u8,n:usize)->Ptr{
    if bytes.is_null()||n==0||n>64*1024*1024{return std::ptr::null_mut();}
    parse(kind,std::slice::from_raw_parts(bytes,n)).map_or(std::ptr::null_mut(),|r|Box::into_raw(Box::new(r)).cast())
}
#[no_mangle]pub unsafe extern "C" fn nw_wire_free(p:Ptr){if !p.is_null(){drop(Box::from_raw(p.cast::<Response>()));}}
fn string_ptr(value:Option<&String>,length:*mut usize)->*const u8{
    if length.is_null(){return std::ptr::null();}
    unsafe{*length=0;}
    if let Some(s)=value{unsafe{*length=s.len();}s.as_ptr()}else{std::ptr::null()}
}
#[no_mangle]pub unsafe extern "C" fn nw_wire_string(p:Ptr,field:usize,length:*mut usize)->*const u8{
    let value=p.cast::<Response>().as_ref().and_then(|r|r.strings.get(field)).and_then(Option::as_ref);
    string_ptr(value,length)
}
#[no_mangle]pub unsafe extern "C" fn nw_wire_rows(p:Ptr)->usize{p.cast::<Response>().as_ref().map_or(0,|r|r.rows.len())}
#[no_mangle]pub unsafe extern "C" fn nw_wire_row(p:Ptr,row:usize,column:usize,length:*mut usize)->*const u8{
    let value=p.cast::<Response>().as_ref().and_then(|r|r.rows.get(row)).and_then(|r|r.get(column));
    string_ptr(value,length)
}
#[no_mangle]pub unsafe extern "C" fn nw_wire_flag(p:Ptr,field:usize)->i32{
    p.cast::<Response>().as_ref().and_then(|r|r.flags.get(field)).copied().flatten().map_or(-1,i32::from)
}
#[no_mangle]pub unsafe extern "C" fn nw_wire_integer(p:Ptr,field:usize,out:*mut i64)->bool{
    if out.is_null(){return false;}
    let Some(value)=p.cast::<Response>().as_ref().and_then(|r|r.integers.get(field)).copied().flatten()else{return false;};
    *out=value;true
}
#[no_mangle]pub unsafe extern "C" fn nw_wire_number(p:Ptr,field:usize,out:*mut f64)->bool{
    if out.is_null(){return false;}
    let Some(value)=p.cast::<Response>().as_ref().and_then(|r|r.numbers.get(field)).copied().flatten()else{return false;};
    *out=value;true
}
#[no_mangle]pub unsafe extern "C" fn nw_wire_track_count(p:Ptr)->usize{
    p.cast::<Response>().as_ref().map_or(0,|r|r.tracks.len())
}
#[no_mangle]pub unsafe extern "C" fn nw_wire_track_string(p:Ptr,row:usize,field:u32,length:*mut usize)->*const u8{
    let t=p.cast::<Response>().as_ref().and_then(|r|r.tracks.get(row));
    let value=t.and_then(|t|match field{
        0=>Some(&t.id),1=>Some(&t.title),2=>Some(&t.artist),3=>t.album.as_ref(),
        4=>t.isrc.as_ref(),5=>t.cover_url.as_ref(),6=>t.source.as_ref(),7=>t.source_url.as_ref(),
        8=>t._offline_account.as_ref(),9=>t.uploader.as_ref(),10=>t.performer.as_ref(),
        11=>t.artist_credit.as_ref(),12=>t.metadata_artist.as_ref(),13=>t.metadata_title.as_ref(),
        14=>t._raw_title.as_ref(),15=>t._raw_artist.as_ref(),_=>None,
    });
    string_ptr(value,length)
}
#[no_mangle]pub unsafe extern "C" fn nw_wire_track_flag(p:Ptr,row:usize,field:u32)->i32{
    p.cast::<Response>().as_ref().and_then(|r|r.tracks.get(row)).and_then(|t|match field{
        0=>t.is_remote,1=>t._offline,2=>t.explicit,_=>None,
    }).map_or(-1,i32::from)
}
#[no_mangle]pub unsafe extern "C" fn nw_wire_track_integer(p:Ptr,row:usize,field:u32,out:*mut i64)->bool{
    if out.is_null(){return false;}
    let Some(value)=p.cast::<Response>().as_ref().and_then(|r|r.tracks.get(row)).and_then(|t|match field{
        0=>t._artist_attribution_version,1=>t.catalog_revision,_=>None,
    })else{return false;};
    *out=value;true
}
#[no_mangle]pub unsafe extern "C" fn nw_wire_track_duration(p:Ptr,row:usize,out:*mut f64)->bool{
    if out.is_null(){return false;}
    let Some(value)=p.cast::<Response>().as_ref().and_then(|r|r.tracks.get(row)).and_then(|t|t.duration)else{return false;};
    *out=value;true
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn required_fields_and_unicode(){
        let r=parse(1,br#"{"ids":["a","a","b"]}"#).unwrap();
        assert_eq!(r.rows.len(),3);
        assert!(parse(1,br#"{"ids":[null]}"#).is_none());
        let r=parse(2,"{\"playlists\":[{\"id\":\"1\",\"name\":\"Музыка\"}]}".as_bytes()).unwrap();
        assert_eq!(r.rows[0][1],"Музыка");
        assert!(parse(2,br#"{"playlists":[{"id":"1"}]}"#).is_none());
    }
    #[test]fn tracks_and_playlist_mutations(){
        let r=parse(6,br#"{"tracks":[{"id":"x","title":"Song","artist":"Artist","duration":180.5,"explicit":false,"catalog_revision":12}],"search_pending":true,"playlist_order_version":2}"#).unwrap();
        assert_eq!(r.tracks[0].duration,Some(180.5));
        assert_eq!(r.tracks[0].explicit,Some(false));
        assert_eq!(r.tracks[0].catalog_revision,Some(12));
        assert_eq!(r.flags[0],Some(true));
        assert_eq!(r.integers[0],Some(2));
        assert!(parse(7,br#"{"id":"x","title":"Song"}"#).is_none());
        assert!(parse(7,br#"{"id":"x","title":"Song","artist":"Artist","_offline_lyrics":{"plain":"text"}}"#).is_none());
        let r=parse(8,br#"{"ok":true,"tracks":[]}"#).unwrap();assert_eq!(r.flags[1],Some(true));
        let r=parse(8,br#"{"ok":true}"#).unwrap();assert_eq!(r.flags[1],Some(false));
        assert!(parse(9,b"[]").unwrap().tracks.is_empty());
    }
    #[test]fn authentication_and_errors(){
        let r=parse(4,br#"{"user":{"id":"a","email":"a@example.test","is_admin":false},"csrf":"csrf","catalog_revision":8}"#).unwrap();
        assert_eq!(r.flags,vec![Some(true),Some(false)]);assert_eq!(r.integers,vec![Some(8)]);
        let r=parse(5,br#"{"challenge":{"id":"x","action":"login","email_hint":"a","expires_at":100,"resend_at":50}}"#).unwrap();
        assert_eq!(r.flags[2],Some(true));assert_eq!(r.numbers[0],Some(100.0));
        let r=parse(0,br#"{"error":12,"detail":"fallback","code":"denied"}"#).unwrap();
        assert_eq!(r.strings[0].as_deref(),Some("fallback"));
        assert_eq!(parse(3,b"{}").unwrap().flags,vec![None]);
    }
}
