use dioxus::prelude::*;
use nightwell_music_rust::{api::Api,state::{Track,Playlist,Queue,Lyrics,search_local}};
use std::collections::BTreeSet;

fn main() { dioxus::launch(App); }
#[derive(Clone,Copy,PartialEq,Eq)]
enum Tab { Home, Search, Library, Settings, Queue }
const CSS: &str = r#"
*{box-sizing:border-box}body{margin:0;background:#08080b;color:#fff;font-family:-apple-system,BlinkMacSystemFont,sans-serif}
.shell{min-height:100dvh;background:radial-gradient(ellipse at 70% 0%,#292938 0%,#101017 37%,#08080b 76%);padding:calc(18px + env(safe-area-inset-top)) 20px 210px}
h1{font-size:34px;letter-spacing:-1.6px;margin:12px 0 20px}h2{font-size:21px;margin:24px 0 12px}.brand{font-size:13px;font-weight:800;letter-spacing:3px;color:#b1b1b8}
button,input{font:inherit;color:inherit}button{border:none;background:#ffffff13;border-radius:20px;padding:12px 16px;cursor:pointer}button:active{background:#ffffff33}button:disabled{opacity:.4}
input{background:#ffffff12;border:1px solid #ffffff20;border-radius:24px;padding:16px;width:100%;margin:5px 0;outline:none}
.hero{border-radius:28px;padding:30px 20px;background:linear-gradient(140deg,#48485a,#1a1a22 75%);margin-bottom:20px}.hero h2{font-size:34px;margin:5px 0}.muted{color:#aaaab7;font-size:13px}.row{display:flex;align-items:center;gap:12px;min-height:67px;padding:6px 0}.row-main{display:flex;align-items:center;gap:12px;flex:1;min-width:0;background:transparent;text-align:left;padding:4px 0}.cover{width:53px;height:53px;border-radius:10px;background:linear-gradient(145deg,#42424b,#202027);object-fit:cover;flex-shrink:0;display:grid;place-items:center}.meta{flex:1;min-width:0}.title,.artist{display:block;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.title{font-weight:650}.artist{font-size:13px;color:#aaaab7;margin-top:4px}.active{color:#d8d0ff}.small{padding:9px;min-width:40px;background:transparent}.dock{position:fixed;left:12px;right:12px;bottom:calc(10px + env(safe-area-inset-bottom));border-radius:27px;background:#1b1b23ed;backdrop-filter:blur(24px);padding:10px;box-shadow:0 6px 28px #0008;z-index:10}.nav{display:flex;justify-content:space-around;gap:5px}.nav button{background:transparent;font-size:12px;padding:10px 4px;flex:1;color:#a6a6b0}.nav .selected{color:white;background:#ffffff15}.transport{display:flex;align-items:center;gap:8px}.transport button{padding:8px}.dock audio{width:100%;height:34px;margin:5px 0}.grid{display:grid;grid-template-columns:1fr 1fr;gap:10px}.tile{background:#ffffff0b;border-radius:22px;padding:20px;text-align:left}.notice{font-size:13px;color:#ffc6a4;overflow-wrap:anywhere}.panel{background:#ffffff0b;border-radius:24px;padding:18px;margin:12px 0}.actions{display:flex;gap:8px;flex-wrap:wrap}.lyrics{font-size:22px;font-weight:700;line-height:1.55}.lyrics p{margin:10px 0}.login{max-width:440px;margin:auto;padding-top:12vh}.login button{width:100%;margin-top:10px}.back{margin-bottom:12px}.playlist{display:flex;gap:8px;align-items:center;margin-bottom:8px}.playlist>button:first-child{flex:1;text-align:left}.subhead{display:flex;align-items:center;justify-content:space-between}
"#;

fn App() -> Element {
    let api = use_signal(Api::open);
    let mut tab = use_signal(|| Tab::Home);
    let mut logged = use_signal(|| false);
    let mut email = use_signal(String::new);
    let mut password = use_signal(String::new);
    let mut code = use_signal(String::new);
    let mut challenge = use_signal(String::new);
    let mut register = use_signal(|| false);
    let mut notice = use_signal(String::new);
    let mut busy = use_signal(|| false);
    let mut tracks = use_signal(Vec::<Track>::new);
    let mut favorites = use_signal(BTreeSet::<String>::new);
    let mut playlists = use_signal(Vec::<Playlist>::new);
    let mut query = use_signal(String::new);
    let mut found = use_signal(Vec::<Track>::new);
    let mut playlist_open = use_signal(|| None::<Playlist>);
    let mut playlist_tracks = use_signal(Vec::<Track>::new);
    let mut playlist_name = use_signal(String::new);
    let mut rename_target = use_signal(|| None::<Playlist>);
    let mut delete_target = use_signal(|| None::<Playlist>);
    let mut add_to_playlist = use_signal(|| None::<Track>);
    let mut only_favorites = use_signal(|| false);
    let mut queue = use_signal(Queue::default);
    let mut audio = use_signal(String::new);
    let mut load_generation = use_signal(|| 0u64);
    let mut lyrics = use_signal(|| None::<Lyrics>);
    let mut show_lyrics = use_signal(|| false);

    let refresh = move || {
        let client=api.read().clone();
        spawn(async move {
            let client=match client {Ok(v)=>v,Err(e)=>{notice.set(e);return;}};
            match client.catalog().await {Ok(v)=>tracks.set(v),Err(e)=>notice.set(e)}
            match client.favorites().await {Ok(v)=>favorites.set(v.into_iter().collect()),Err(e)=>notice.set(e)}
            match client.playlists().await {Ok(v)=>playlists.set(v),Err(e)=>notice.set(e)}
        });
    };
    let mut load_audio = move || {
        let current=queue.read().current().cloned();
        let generation=load_generation().wrapping_add(1);load_generation.set(generation);
        audio.set(String::new());lyrics.set(None);
        let Some(track)=current else{return;};
        let client=api.read().clone();
        spawn(async move{
            let Ok(client)=client else{return;};
            match client.preview_audio(&track.id).await {
                Ok(v) if load_generation()==generation=>audio.set(v),
                Err(e) if load_generation()==generation=>notice.set(e),_=>{}
            }
            if let Ok(v)=client.lyrics(&track.id).await {if load_generation()==generation{lyrics.set(Some(v));}}
        });
    };
    if !logged() {
        return rsx!{
            style { {CSS} }
            main { class:"shell",
                div { class:"login",
                    div { class:"brand", "NIGHTWELL STUDIO" }
                    h1 { "Nightwell Music" }
                    p { class:"muted", if register() {"Регистрация · Rust Preview"} else {"Вход в аккаунт · Rust Preview"} }
                    if challenge().is_empty() {
                        input { r#type:"email", placeholder:"Электронная почта", value:email(), oninput:move |e|email.set(e.value()) }
                        input { r#type:"password", placeholder:"Пароль", value:password(), oninput:move |e|password.set(e.value()) }
                    } else {
                        input { placeholder:"Код из письма", value:code(), oninput:move |e|code.set(e.value()) }
                    }
                    button { disabled:busy(), onclick:move |_|{
                        if busy(){return;} busy.set(true);notice.set(String::new());
                        let client=api.read().clone();let e=email();let p=password();let c=code();let id=challenge();let registration=register();
                        spawn(async move{
                            let result=match client{Ok(client)=>if id.is_empty(){client.login(&e,&p,registration).await}else{client.confirm_code(&id,&c,registration).await},Err(e)=>Err(e)};
                            match result{
                                Ok(v) if v["user"]["id"].as_str().is_some()=>{password.set(String::new());code.set(String::new());logged.set(true);refresh();}
                                Ok(v)=>{if let Some(id)=v["challenge_id"].as_str().or(v["challenge"]["id"].as_str()){challenge.set(id.into());}else{notice.set("Не удалось завершить вход".into());}},
                                Err(e)=>notice.set(e)
                            }busy.set(false);
                        });
                    }, if busy() {"Подключение…"}else{"Продолжить"} }
                    if challenge().is_empty(){button{disabled:busy(),onclick:move |_|register.set(!register()),if register(){"Уже есть аккаунт"}else{"Создать аккаунт"}}}
                    p { class:"notice", "{notice}" }
                }
            }
        };
    }

    let current=queue.read().current().cloned();
    let rows:Vec<Track>=match tab(){
        Tab::Home=>tracks.read().iter().take(40).cloned().collect(),
        Tab::Search=>found(),
        Tab::Library if playlist_open().is_some()=>playlist_tracks(),
        Tab::Library if only_favorites()=>tracks.read().iter().filter(|t|favorites.read().contains(&t.id)).cloned().collect(),
        Tab::Queue=>queue.read().tracks.iter().skip(queue.read().index+1).cloned().collect(),
        _=>Vec::new()
    };
    let current_id=current.as_ref().map(|t|t.id.clone()).unwrap_or_default();
    let source=rows.clone();
    rsx!{
        style { {CSS} }
        main { class:"shell",
            div {class:"brand","NIGHTWELL MUSIC"}
            if !notice().is_empty(){div{class:"notice", "{notice}"}}
            match tab(){
                Tab::Home=>rsx!{
                    h1{"Главная"}
                    div{class:"hero",div{class:"muted","NIGHTWELL MUSIC"}h2{"Твой ритм"}p{class:"muted","Музыка в твоём ритме"}button{onclick:move |_|{let list=tracks();if let Some(t)=list.first(){let id=t.id.clone();if queue.write().start(list,&id){load_audio();}}},"Слушать каталог"}}
                    div{class:"subhead",h2{"Треки"}button{class:"small",onclick:move |_|refresh(),"↻"}}
                },
                Tab::Search=>rsx!{
                    h1{"Поиск"}
                    input{placeholder:"Треки и исполнители",value:query(),oninput:move |e|{let v=e.value();query.set(v.clone());found.set(search_local(&tracks.read(),&v));}}
                    button{onclick:move |_|{let q=query();let client=api.read().clone();spawn(async move{if q.trim().is_empty(){return;}if let Ok(client)=client{match client.search(&q).await{Ok(v) if query()==q=>found.set(v),Err(e) if query()==q=>notice.set(e),_=>{}}}});},"Поиск в каталоге"}
                },
                Tab::Library=>rsx!{
                    h1{"Медиатека"}
                    if let Some(p)=playlist_open(){
                        button{class:"back",onclick:move |_|{playlist_open.set(None);playlist_tracks.set(Vec::new());},"‹ Назад"}
                        h2{"{p.name}"}
                    } else if only_favorites(){
                        button{class:"back",onclick:move |_|only_favorites.set(false),"‹ Назад"} h2{"Избранное"}
                    } else {
                        div{class:"grid",button{class:"tile",onclick:move |_|only_favorites.set(true),"♡ Избранное"}button{class:"tile",onclick:move |_|refresh(),"↻ Обновить"}}
                        h2{"Плейлисты"}
                        input{placeholder:"Название плейлиста",value:playlist_name(),oninput:move |e|playlist_name.set(e.value())}
                        button{onclick:move |_|{let n=playlist_name().trim().to_owned();if n.is_empty(){return;}let client=api.read().clone();let target=rename_target();spawn(async move{if let Ok(client)=client{let r=if let Some(p)=target{client.rename_playlist(&p.id,&n).await}else{client.create_playlist(&n).await};match r{Ok(_)=>{playlist_name.set(String::new());rename_target.set(None);if let Ok(v)=client.playlists().await{playlists.set(v);}},Err(e)=>notice.set(e)}}});},if rename_target().is_some(){"Сохранить имя"}else{"Создать плейлист"}}
                        if rename_target().is_some(){button{onclick:move |_|{rename_target.set(None);playlist_name.set(String::new());},"Отмена"}}
                        for p in playlists(){
                            {let open=p.clone();let rename=p.clone();let del=p.clone();rsx!{
                                div{class:"playlist",key:"{p.id}",
                                    button{onclick:move |_|{let p=open.clone();let client=api.read().clone();playlist_open.set(Some(p.clone()));playlist_tracks.set(Vec::new());spawn(async move{if let Ok(client)=client{match client.playlist_tracks(&p.id).await{Ok(v) if playlist_open().as_ref()==Some(&p)=>playlist_tracks.set(v),Err(e)=>notice.set(e),_=>{}}}});},"{p.name}"}
                                    button{class:"small",onclick:move |_|{playlist_name.set(rename.name.clone());rename_target.set(Some(rename.clone()));},"✎"}
                                    button{class:"small",onclick:move |_|delete_target.set(Some(del.clone())),"×"}
                                }
                            }}
                        }
                        if let Some(p)=delete_target(){
                            div{class:"panel",p{"Удалить плейлист «{p.name}»?"}div{class:"actions",
                                button{onclick:move |_|{let p=p.clone();let client=api.read().clone();spawn(async move{if let Ok(client)=client{match client.delete_playlist(&p.id).await{Ok(())=>{delete_target.set(None);if let Ok(v)=client.playlists().await{playlists.set(v);}},Err(e)=>notice.set(e)}}});},"Удалить"}
                                button{onclick:move |_|delete_target.set(None),"Отмена"}
                            }}
                        }
                    }
                },
                Tab::Settings=>rsx!{
                    h1{"Профиль"}div{class:"panel",h2{"Nightwell Music Rust"}p{class:"muted","Экспериментальная версия. Фоновое аудио, Premium и офлайн пока не перенесены."}button{onclick:move |_|refresh(),"Обновить библиотеку"}}
                },
                Tab::Queue=>rsx!{h1{"Очередь"}p{class:"muted","Следующие треки"}},
            }
            for t in rows{
                {let selected=t.id==current_id;let liked=favorites.read().contains(&t.id);let play=t.clone();let add=t.clone();let next=t.clone();let pick=t.clone();let heart=t.id.clone();let remove=t.id.clone();let list=source.clone();
                let cover=t.cover_url.clone().filter(|u|u.starts_with("https://")).unwrap_or_default();
                rsx!{div{class:"row",key:"{t.id}",
                    button{class:"row-main",onclick:move |_|{if queue.write().start(list.clone(),&play.id){load_audio();}},
                        if cover.is_empty(){div{class:"cover","♪"}}else{img{class:"cover",src:"{cover}"}}
                        div{class:"meta",span{class:if selected{"title active"}else{"title"},"{t.title}"}span{class:"artist","{t.artist}"}}
                    }
                    button{class:"small",onclick:move |_|{let client=api.read().clone();let id=heart.clone();let desired=!favorites.read().contains(&id);spawn(async move{if let Ok(client)=client{match client.like(&id,desired).await{Ok(())=>{if desired{favorites.write().insert(id);}else{favorites.write().remove(&id);}},Err(e)=>notice.set(e)}}});},if liked{"♥"}else{"♡"}}
                    if tab()==Tab::Queue{button{class:"small",onclick:move |_|{queue.write().remove(&remove);},"×"}}
                    else{
                        button{class:"small",title:"Играть следующим",onclick:move |_|{if !queue.write().insert(next.clone(),true,1000){notice.set("Сначала запусти воспроизведение".into());}},"↪"}
                        button{class:"small",title:"В очередь",onclick:move |_|{if !queue.write().insert(add.clone(),false,1000){notice.set("Сначала запусти воспроизведение".into());}},"＋"}
                        button{class:"small",title:"Добавить в плейлист",onclick:move |_|add_to_playlist.set(Some(pick.clone())),"⋯"}
                    }
                }}
                }
            }
            if let Some(track)=add_to_playlist(){
                div{class:"panel",h2{"В плейлист"}p{"{track.title}"}
                    for playlist in playlists(){
                        {let track_id=track.id.clone();let id=playlist.id.clone();rsx!{
                            button{key:"{playlist.id}",onclick:move |_|{
                                let client=api.read().clone();let track_id=track_id.clone();let id=id.clone();
                                spawn(async move{if let Ok(client)=client{match client.edit_playlist_track(&id,&track_id,false).await{
                                    Ok(v)=>{if playlist_open().as_ref().is_some_and(|p|p.id==id){playlist_tracks.set(v);}add_to_playlist.set(None);notice.set("Трек добавлен".into());}
                                    Err(e)=>notice.set(e)
                                }}});},"{playlist.name}"}
                        }}
                    }
                    if let Some(open)=playlist_open(){
                        button{onclick:move |_|{
                            let client=api.read().clone();let id=open.id.clone();let track_id=track.id.clone();
                            spawn(async move{if let Ok(client)=client{match client.edit_playlist_track(&id,&track_id,true).await{
                                Ok(v)=>{if playlist_open().as_ref().is_some_and(|p|p.id==id){playlist_tracks.set(v);}add_to_playlist.set(None);}
                                Err(e)=>notice.set(e)
                            }}});},"Убрать из открытого плейлиста"}
                    }
                    button{onclick:move |_|add_to_playlist.set(None),"Закрыть"}
                }
            }
            if show_lyrics(){
                div{class:"panel lyrics",button{onclick:move |_|show_lyrics.set(false),"Закрыть текст"}
                    if let Some(l)=lyrics(){
                        if let Some(lines)=l.lines{for line in lines{p{"{line.text}"}}}else{p{"{l.plain.as_deref().unwrap_or_default()}"}}
                    }else{p{class:"muted","Текст загружается или недоступен"}}
                }
            }
        }
        footer{class:"dock",
            if let Some(t)=current{
                div{class:"transport",div{class:"meta",span{class:"title","{t.title}"}span{class:"artist","{t.artist}"}}
                    button{onclick:move |_|{if queue.write().previous(){load_audio();}},"‹"}
                    button{onclick:move |_|{if queue.write().advance(){load_audio();}},"›"}
                    button{onclick:move |_|show_lyrics.set(!show_lyrics()),"♪"}
                }
                if !audio().is_empty(){audio{key:"{current_id}",src:audio(),controls:true,onended:move |_|{if queue.write().advance(){load_audio();}}}}
                else{p{class:"muted","Подготовка аудио…"}}
            }
            nav{class:"nav",
                for (target,label) in [(Tab::Home,"⌂ Главная"),(Tab::Search,"⌕ Поиск"),(Tab::Library,"▤ Медиатека"),(Tab::Queue,"≡ Очередь"),(Tab::Settings,"⚙ Профиль")]{
                    button{class:if tab()==target{"selected"}else{""},onclick:move |_|tab.set(target),"{label}"}
                }
            }
        }
    }
}
