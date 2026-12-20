use crate::package::{self,Source};
use idevice::usbmuxd::{UsbmuxdAddr, UsbmuxdConnection};
use isideload::{
    anisette::{AnisetteProvider, remote_v3::RemoteV3AnisetteProvider},
    auth::apple_account::{AppleAccount, TwoFactorCallbackParams,TwoFactorCallbackResponse},
    dev::{developer_session::DeveloperSession, teams::DeveloperTeam},
    sideload::{SideloaderBuilder,TeamSelection,builder::MaxCertsBehavior},
    util::{callbacks::{ExtensionsBehaviorCallbackBox, MaxCertsCallbackBox}, keyring_storage::KeyringStorage},
};
use std::{cell::RefCell,sync::{Arc,atomic::{AtomicBool,Ordering},mpsc::{Sender,channel}},time::Duration};
use zeroize::Zeroizing;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AnisetteChoice { Iloader, SideStore, Jkcoxson }
impl AnisetteChoice {
    pub fn all() -> [Self; 3] { [Self::Iloader, Self::SideStore, Self::Jkcoxson] }
    pub fn label(self) -> &'static str { match self {
        Self::Iloader => "iLoader (основной)",
        Self::SideStore => "SideStore (резервный)",
        Self::Jkcoxson => "Jkcoxson (резервный)",
    }}
    pub fn url(self) -> &'static str { match self {
        Self::Iloader => "https://ani.iloader.app",
        Self::SideStore => "https://ani.sidestore.io",
        Self::Jkcoxson => "https://ani.jkcoxson.com",
    }}
    fn storage(self) -> &'static str { match self {
        Self::Iloader => "nightwell-installer-anisette",
        Self::SideStore => "nightwell-installer-anisette-sidestore",
        Self::Jkcoxson => "nightwell-installer-anisette-jkcoxson",
    }}
}
// Never forward raw Apple/Anisette responses, passwords, sessions or error attachments.
fn apple_error_code(detail: &str) -> Option<i32> {
    let lower=detail.to_ascii_lowercase();
    for marker in ["auth error ", "auth error: ", "apple error ", "apple error: "] {
        if let Some((_,tail))=lower.split_once(marker) {
            let code:String=tail.trim_start().chars().take_while(|c|c.is_ascii_digit()||*c=='-').collect();
            if let Ok(n)=code.parse::<i32>() { return Some(n); }
        }
    }
    None
}
fn diagnose_auth(stage:&str, choice:AnisetteChoice, detail:&str, two_factor:bool)->String {
    let d=detail.to_ascii_lowercase();
    let code=apple_error_code(detail);
    let status=if d.contains("http status") || d.contains("status code") || d.contains("status:") {
        [401,403,429,500,502,503,504].into_iter().find(|c|d.contains(&format!(" {c} ")))
    }else{None};
    let (id,help)=match code {
        Some(-22410)=>("AUTH-22410","Apple отклонила запрос входа. Отметьте «Сбросить кэш Anisette» и попробуйте один раз. Если ошибка повторится, выберите другой Anisette-сервер."),
        Some(-20101)|Some(-20100)|Some(-20209)=>("AUTH-CREDENTIALS","Apple отклонила данные входа. Проверьте вход на account.apple.com. Не повторяйте попытки многократно."),
        Some(_)=>("AUTH-APPLE","Apple вернула ошибку авторизации. Проверьте состояние аккаунта и двухфакторную авторизацию."),
        None if d.contains("keyring")||d.contains("credential manager")||d.contains("credential store")||d.contains("platform secure storage")=>("AUTH-STORAGE","Недоступно системное хранилище Anisette. На Windows проверьте службу «Диспетчер учётных данных»."),
        None if status==Some(429)||d.contains("too many requests")=>("AUTH-RATE","Слишком много попыток. Подождите перед повторным входом."),
        None if d.contains("certificate")||d.contains("tls")||d.contains("ssl")=>("AUTH-TLS","Ошибка TLS. Проверьте дату и время Windows, обновления корневых сертификатов и сетевое подключение."),
        None if d.contains("/v3/")||d.contains("anisette headers")||d.contains("anisette data")||d.contains("failed to provision")||d.contains("anisette client info")=>("AUTH-ANISETTE","Не удалось получить данные Anisette. Сбросьте его кэш или выберите резервный сервер; проверьте доступ к HTTPS."),
        None if d.contains("timed out")||d.contains("timeout")||d.contains("error sending request")||d.contains("connection")||status.is_some()=>("AUTH-NETWORK","Не удалось связаться с сервисом авторизации. Проверьте интернет, системный прокси и доступ к Apple."),
        None if two_factor=>("AUTH-2FA","Вход не завершился после начала двухфакторной проверки. Проверьте подтверждение на доверенном устройстве."),
        None=>("AUTH-UNKNOWN","Авторизация не завершилась. Проверьте аккаунт и попробуйте другой Anisette-сервер; отправьте код диагностики в поддержку."),
    };
    let mut msg=format!("Этап: {stage}\nСервер: {}\nДиагностика: {id}\n{help}",choice.label());
    if let Some(code)=code{msg.push_str(&format!("\nКод Apple: {code}"));}
    if let Some(status)=status{msg.push_str(&format!("\nHTTP: {status}"));}
    msg.push_str(if two_factor {"\n2FA: запрашивалась"}else{"\n2FA: ещё не запрашивалась"});
    msg
}
pub enum Event {
    Status(String, f32),
    TwoFactor(TwoFactorCallbackParams, Sender<TwoFactorCallbackResponse>),
    Team(Vec<(String,String)>,Sender<Option<String>>),
    Complete(Result<String,String>),
}
thread_local! { static TEAM_EVENTS: RefCell<Option<Sender<Event>>> = const { RefCell::new(None) }; }
fn choose_team(teams: &Vec<DeveloperTeam>) -> Option<String> {
    let (tx,rx)=channel();
    TEAM_EVENTS.with(|current| {
        let sender=current.borrow();
        sender.as_ref()?.send(Event::Team(teams.iter().map(|t|(t.team_id.clone(),t.name.clone().unwrap_or_else(||"Personal Team".into()))).collect(), tx)).ok()?;
        rx.recv_timeout(Duration::from_secs(300)).ok().flatten()
    })
}
fn send(tx:&Sender<Event>,message:&str,progress:f32){let _=tx.send(Event::Status(message.into(),progress));}

pub fn start(source:Source,email:String, password:Zeroizing<String>, choice:AnisetteChoice, reset_anisette:bool,events:Sender<Event>) {
    std::thread::spawn(move || {
        let result=std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            send(&events,"Проверяем IPA Nightwell Music",0.05);
            let pack=package::fetch(source, |p| send(&events,"Загружаем Nightwell Music",0.05 + p*0.25))?;
            send(&events,"Подключаемся к iPhone",0.32);
            let rt=tokio::runtime::Builder::new_current_thread().enable_all().build()
                .map_err(|_|"Не удалось запустить ядро установки.".to_string())?;
            TEAM_EVENTS.with(|v| *v.borrow_mut()=Some(events.clone()));
            let install=rt.block_on(install(pack.path.clone(),email,password,choice,reset_anisette,&events));
            TEAM_EVENTS.with(|v| *v.borrow_mut()=None);
            install?;
            Ok(pack.version)
        })).unwrap_or_else(|_|Err("Ядро подписи завершилось с ошибкой. Перезапустите установщик.".into()));
        let _=events.send(Event::Complete(result));
    });
}
async fn install(path:std::path::PathBuf,email:String,password:Zeroizing<String>,choice:AnisetteChoice,reset_anisette:bool,events:&Sender<Event>)->Result<(),String> {
    let mut usb=UsbmuxdConnection::default().await.map_err(|_|"Не удалось подключиться к Apple Mobile Device. На Windows установите iTunes, затем переподключите iPhone.")?;
    let devs=usb.get_devices().await.map_err(|_|"Не удалось получить список устройств.")?;
    if devs.is_empty(){return Err("iPhone не найден. Подключите кабель, разблокируйте телефон и нажмите «Доверять».".into());}
    if devs.len()!=1 {return Err("Подключено несколько устройств. Отключите остальные iPhone и iPad.".into());}
    let provider=devs.first().unwrap().to_provider(UsbmuxdAddr::from_env_var().map_err(|_|"Служба USB Apple недоступна.")?,"nightwell-installer");
    send(events,"Подключаем Anisette",0.37);
    let tf_events=events.clone();
    let two_factor=Arc::new(AtomicBool::new(false));
    let tf_requested=two_factor.clone();
    let tf_callback=move |p:TwoFactorCallbackParams| {
        let events=tf_events.clone();
        tf_requested.store(true,Ordering::Relaxed);
        async move {
            let (tx,rx)=channel();
            if events.send(Event::TwoFactor(p,tx)).is_err(){return Ok(TwoFactorCallbackResponse::Abort);}
            Ok(rx.recv_timeout(Duration::from_secs(300)).unwrap_or(TwoFactorCallbackResponse::Abort))
        }
    };
    let anisette=RemoteV3AnisetteProvider::new(choice.url(),
        Box::new(KeyringStorage::new(choice.storage().into())), "0".into())
        .map_err(|e|diagnose_auth("Создание Anisette",choice,&format!("{e:?}"),false))?;
    if reset_anisette {
        anisette.reset_anisette_state().map_err(|_|"Диагностика: AUTH-RESET. Не удалось сбросить локальный кэш Anisette. Проверьте системное хранилище учётных данных.".to_string())?;
    }
    // A provider switch uses its own state; no automatic password retries or hidden fallback.
    let mut account=AppleAccount::builder(&email).anisette_provider(anisette).err_429_retries(None).build().await
        .map_err(|e|diagnose_auth("Подготовка авторизации",choice,&format!("{e:?}"),false))?;
    send(events,"Входим в Apple Account",0.40);
    account.login(&password,tf_callback).await
        .map_err(|e|diagnose_auth("Вход в Apple Account",choice,&format!("{e:?}"),two_factor.load(Ordering::Relaxed)))?;
    drop(password);
    send(events,"Получаем профиль разработчика",0.51);
    let session=DeveloperSession::from_account(&mut account).await
        .map_err(|e|diagnose_auth("Сессия разработчика",choice,&format!("{e:?}"),two_factor.load(Ordering::Relaxed)))?;
    let mut signer=SideloaderBuilder::<MaxCertsCallbackBox,ExtensionsBehaviorCallbackBox>::new(session,email)
        .team_selection(TeamSelection::PromptAlways(choose_team))
        .storage(Box::new(KeyringStorage::new("nightwell-installer".into())))
        .machine_name("Nightwell Installer".into())
        .max_certs_behavior(MaxCertsBehavior::Error)
        .build();
    send(events,"Подписываем и устанавливаем приложение",0.58);
    let progress_tx=events.clone();
    let update=move |p:f32| {
        let value=0.58 + p.clamp(0.0,1.0)*0.34;
        send(&progress_tx,if p>=0.95 {"Передаём приложение на iPhone"}else{"Подписываем Nightwell Music"},value);
        std::future::ready(())
    };
    signer.install_app(&provider,path,false,Some(update),None).await.map_err(|_|{
        "Подпись или установка не завершилась. Разблокируйте iPhone, проверьте режим разработчика, доступные App ID и сертификаты в Apple Account. Существующие сертификаты установщик не отзывает.".to_string()
    })?;
    send(events,"Установка завершена",1.0);
    Ok(())
}


#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn credential_details_not_exposed() {
        let detail="Auth error -22410: private-account@example.test TOKEN_SECRET_123";
        let result=diagnose_auth("Вход",AnisetteChoice::Iloader,detail,false);
        assert!(result.contains("AUTH-22410"));
        assert!(!result.contains("private-account"));
        assert!(!result.contains("TOKEN_SECRET"));
    }
    #[test] fn provider_failure_is_classified(){
        let result=diagnose_auth("Вход",AnisetteChoice::SideStore,"Failed to get anisette data for login: error sending request /v3/get_headers",false);
        assert!(result.contains("AUTH-ANISETTE"));
        assert!(result.contains("SideStore"));
    }
    #[test] fn provider_storage_separate(){
        assert_ne!(AnisetteChoice::Iloader.storage(),AnisetteChoice::SideStore.storage());
        assert_ne!(AnisetteChoice::SideStore.storage(),AnisetteChoice::Jkcoxson.storage());
    }
}
