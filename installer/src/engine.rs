use crate::package::{self,Source};
use idevice::usbmuxd::{UsbmuxdAddr, UsbmuxdConnection};
use isideload::{
    anisette::remote_v3::RemoteV3AnisetteProvider,
    auth::apple_account::{AppleAccount, TwoFactorCallbackParams,TwoFactorCallbackResponse},
    dev::{developer_session::DeveloperSession, teams::DeveloperTeam},
    sideload::{SideloaderBuilder,TeamSelection,builder::MaxCertsBehavior},
    util::{callbacks::{ExtensionsBehaviorCallbackBox, MaxCertsCallbackBox}, keyring_storage::KeyringStorage},
};
use std::{cell::RefCell,sync::mpsc::{Sender,channel},time::Duration};
use zeroize::Zeroizing;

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

pub fn start(source:Source,email:String, password:Zeroizing<String>,events:Sender<Event>) {
    std::thread::spawn(move || {
        let result=std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            send(&events,"Проверяем IPA Nightwell Music",0.05);
            let pack=package::fetch(source, |p| send(&events,"Загружаем Nightwell Music",0.05 + p*0.25))?;
            send(&events,"Подключаемся к iPhone",0.32);
            let rt=tokio::runtime::Builder::new_current_thread().enable_all().build()
                .map_err(|_|"Не удалось запустить ядро установки.".to_string())?;
            TEAM_EVENTS.with(|v| *v.borrow_mut()=Some(events.clone()));
            let install=rt.block_on(install(pack.path.clone(),email,password,&events));
            TEAM_EVENTS.with(|v| *v.borrow_mut()=None);
            install?;
            Ok(pack.version)
        })).unwrap_or_else(|_|Err("Ядро подписи завершилось с ошибкой. Перезапустите установщик.".into()));
        let _=events.send(Event::Complete(result));
    });
}
async fn install(path:std::path::PathBuf,email:String,password:Zeroizing<String>,events:&Sender<Event>)->Result<(),String> {
    let mut usb=UsbmuxdConnection::default().await.map_err(|_|"Не удалось подключиться к Apple Mobile Device. На Windows установите iTunes, затем переподключите iPhone.")?;
    let devs=usb.get_devices().await.map_err(|_|"Не удалось получить список устройств.")?;
    if devs.is_empty(){return Err("iPhone не найден. Подключите кабель, разблокируйте телефон и нажмите «Доверять».".into());}
    if devs.len()!=1 {return Err("Подключено несколько устройств. Отключите остальные iPhone и iPad.".into());}
    let provider=devs.first().unwrap().to_provider(UsbmuxdAddr::from_env_var().map_err(|_|"Служба USB Apple недоступна.")?,"nightwell-installer");
    send(events,"Входим в Apple Account",0.40);
    let tf_events=events.clone();
    let tf_callback=move |p:TwoFactorCallbackParams| {
        let events=tf_events.clone();
        async move {
            let (tx,rx)=channel();
            if events.send(Event::TwoFactor(p,tx)).is_err(){return Ok(TwoFactorCallbackResponse::Abort);}
            Ok(rx.recv_timeout(Duration::from_secs(300)).unwrap_or(TwoFactorCallbackResponse::Abort))
        }
    };
    let anisette=RemoteV3AnisetteProvider::default_provider()
        .map_err(|_|"Сервис Anisette недоступен.")?
        .set_storage(Box::new(KeyringStorage::new("nightwell-installer-anisette".into())));
    let mut account=AppleAccount::builder(&email).anisette_provider(anisette).login(&password,tf_callback).await
        .map_err(|_|"Не удалось войти в Apple Account. Проверьте пароль, двухфакторную авторизацию и подключение к Apple и Anisette.")?;
    drop(password);
    send(events,"Получаем профиль разработчика",0.51);
    let session=DeveloperSession::from_account(&mut account).await
        .map_err(|_|"Apple не выдала сессию разработчика. Проверьте доступ к developer.apple.com и принятые соглашения.")?;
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
