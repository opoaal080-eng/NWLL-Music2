use crate::package::{self,Source};
use idevice::usbmuxd::{UsbmuxdAddr, UsbmuxdConnection};
use isideload::{
    anisette::{AnisetteProvider, remote_v3::RemoteV3AnisetteProvider},
    auth::apple_account::{AppleAccount, TwoFactorCallbackParams,TwoFactorCallbackResponse},
    dev::{developer_session::DeveloperSession, teams::DeveloperTeam, devices::DevicesApi, certificates::DevelopmentCertificate},
    sideload::{SideloaderBuilder,TeamSelection,builder::MaxCertsBehavior},
    util::{callbacks::{ExtensionsBehaviorCallbackBox, MaxCertsCallbackBox}, keyring_storage::KeyringStorage, device::IdeviceInfo},
    SideloadError,
};
use std::{cell::RefCell,sync::{Arc,atomic::{AtomicBool,AtomicU32,Ordering},mpsc::{Sender,channel}},time::Duration};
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
    for marker in ["auth error ", "auth error: ", "apple error ", "apple error: ", "authwithmessage("] {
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
        Some(-20970)=>("AUTH-20970","Apple отклонила запрос входа. Этот код сам по себе не означает неверный пароль. Проверьте вход на account.apple.com и версию Nightwell Installer. Если вход на сайте работает, отправьте эту диагностику в поддержку."),
        Some(-29004)=>("AUTH-29004","Apple отклонила параметры среды авторизации. Проверьте версию установщика. Если ошибка повторяется, отправьте эту диагностику в поддержку. Не повторяйте вход многократно."),
        Some(-22410)=>("AUTH-22410","Apple отклонила запрос входа. Отметьте «Сбросить кэш Anisette» и попробуйте один раз. Если ошибка повторится, выберите другой Anisette-сервер."),
        Some(-20101)|Some(-20100)|Some(-20209)=>("AUTH-CREDENTIALS","Apple отклонила данные входа. Проверьте вход на account.apple.com. Не повторяйте попытки многократно."),
        Some(_)=>("AUTH-APPLE","Apple вернула ошибку авторизации. Проверьте состояние аккаунта и двухфакторную авторизацию."),
        None if d.contains("url bag") && (d.contains("parse") || d.contains("missing"))=>("AUTH-APPLE-LOOKUP-RESPONSE","Apple вернула неожиданный ответ на запрос конфигурации авторизации. Проверьте другой интернет, VPN или прокси."),
        None if d.contains("url bag")=>("AUTH-APPLE-LOOKUP","Не удалось получить конфигурацию авторизации от gsa.apple.com. Смена Anisette может не помочь; проверьте сеть."),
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
// Use only fixed descriptions and numeric Apple codes in copied diagnostics.
fn developer_error_code(report: &rootcause::Report) -> Option<i64> {
    report.iter_reports().find_map(|node| match node.downcast_current_context::<SideloadError>() {
        Some(SideloadError::DeveloperError(code, _)) => Some(*code),
        _ => None,
    })
}
fn install_diagnostic(stage: &str, detail: &str, code: Option<i64>) -> String {
    let d = detail.to_ascii_lowercase();
    let contains = |terms: &[&str]| terms.iter().any(|term| d.contains(term));
    let (id, help) = if code == Some(7460) || contains(&["maximum number of certificates", "max attempts to request certificate", "user did not select any certificates"]) {
        ("INSTALL-CERT-LIMIT", "Достигнут лимит сертификатов Apple. Можно использовать другой Apple Account. Если выбран отзыв, подтвердите только конкретный ненужный сертификат: связанные с ним приложения могут перестать запускаться.")
    } else if contains(&["not enough available app ids", "maximum number of app ids", "app id limit"]) {
        ("INSTALL-APP-ID-LIMIT", "Не хватает App ID. Основной клиент Nightwell и его виджет требуют отдельные App ID. Дождитесь освобождения лимита или используйте другой аккаунт.")
    } else if contains(&["no developer teams", "no team selected", "no team found"]) {
        ("INSTALL-TEAM", "Не удалось выбрать команду разработчика. Проверьте, что у Apple Account доступна личная команда Personal Team.")
    } else if contains(&["pairing", "lockdown", "not trusted", "invalidhostid", "passwordprotected", "device locked"]) {
        ("INSTALL-PAIRING", "Не удалось открыть доверенное USB-соединение. Разблокируйте iPhone, переподключите его и подтвердите «Доверять».")
    } else if contains(&["applicationverificationfailed", "0xe8008015", "0xe8008016", "0xe8008018", "0xe8008029", "misagent", "integrity could not be verified"]) {
        ("INSTALL-VERIFY", "iPhone отклонил подпись, entitlements или профиль. Не удаляйте прежнюю версию Nightwell, пока не выясним причину.")
    } else if contains(&["maximum number of apps", "maximum number of free", "0xe8008021", "0xe8008022"]) {
        ("INSTALL-APP-LIMIT", "iPhone сообщил об ограничении установки приложений. Проверьте количество уже установленных приложений с личной подписью.")
    } else if contains(&["keyring", "credential manager", "credential store", "platform secure storage", "failed to retrieve private key"]) {
        ("INSTALL-STORAGE", "Не удалось использовать хранилище ключей. Проверьте системный диспетчер учётных данных. Не удаляйте существующие ключи.")
    } else if contains(&["certificate identity", "development csr", "issuer certificate", "certificate chain", "cert request", "find certificate"]) {
        ("INSTALL-CERT", "Не удалось получить или использовать сертификат подписи. Проверьте доступные сертификаты разработчика.")
    } else if contains(&["provisioning profile", "provisioningprofile", "mobileprovision"]) {
        ("INSTALL-PROFILE", "Apple не предоставила подходящий профиль подписи: проверьте аккаунт и зарегистрированное устройство.")
    } else if contains(&["app group", "appgroup", "group feature"]) {
        ("INSTALL-APP-GROUP", "Не удалось настроить группу приложения. Отправьте код диагностики в поддержку.")
    } else if contains(&["macho", "mach-o", "code signature", "lc_code_signature", "failed to sign app", "invalid bundle"]) {
        ("INSTALL-CODESIGN", "Не удалось подписать исполняемые файлы IPA. Отправьте код диагностики в поддержку.")
    } else if code.is_some() {
        ("INSTALL-APPLE", "Apple отклонила операцию разработчика. Отправьте числовой код в поддержку.")
    } else if stage == "Подключение и доверие iPhone" {
        ("INSTALL-USB", "iPhone найден, но не удалось открыть сеанс USB. Разблокируйте телефон и подтвердите доверие компьютеру.")
    } else if stage == "Передача и установка на iPhone" {
        ("INSTALL-DEVICE", "Подпись создана, но телефон не принял приложение. Проверьте USB-подключение, свободное место и режим разработчика.")
    } else {
        ("INSTALL-UNKNOWN", "Операция не завершилась. Отправьте указанный этап и код диагностики в поддержку.")
    };
    let mut msg = format!("Этап: {stage}\nДиагностика: {id}\n{help}");
    if let Some(code) = code { msg.push_str(&format!("\nКод Apple: {code}")); }
    msg
}
fn diagnose_install(stage: &str, e: &rootcause::Report) -> String {
    install_diagnostic(stage, &format!("{e}\n{e:?}"), developer_error_code(e))
}

#[derive(Clone)]
pub struct CertificateOption {
    pub name: String,
    pub serial: String,
}
pub enum Event {
    Status(String, f32),
    TwoFactor(TwoFactorCallbackParams, Sender<TwoFactorCallbackResponse>),
    Team(Vec<(String,String)>,Sender<Option<String>>),
    Certificates(Vec<CertificateOption>,Sender<Option<String>>),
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
    send(events,"Проверяем доверие iPhone",0.34);
    let device_info = IdeviceInfo::from_device(&provider).await
        .map_err(|e| diagnose_install("Подключение и доверие iPhone", &e))?;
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
        .map_err(|e|diagnose_auth("Создание Anisette",choice,&format!("{e}\n{e:?}"),false))?;
    if reset_anisette {
        anisette.reset_anisette_state().map_err(|_|"Диагностика: AUTH-RESET. Не удалось сбросить локальный кэш Anisette. Проверьте системное хранилище учётных данных.".to_string())?;
    }
    // A provider switch uses its own state; no automatic password retries or hidden fallback.
    let mut account=AppleAccount::builder(&email).anisette_provider(anisette).err_429_retries(None).build().await
        .map_err(|e|diagnose_auth("Подготовка авторизации",choice,&format!("{e}\n{e:?}"),false))?;
    send(events,"Входим в Apple Account",0.40);
    account.login(&password,tf_callback).await
        .map_err(|e|diagnose_auth("Вход в Apple Account",choice,&format!("{e}\n{e:?}"),two_factor.load(Ordering::Relaxed)))?;
    drop(password);
    send(events,"Получаем профиль разработчика",0.51);
    let session=DeveloperSession::from_account(&mut account).await
        .map_err(|e|diagnose_auth("Сессия разработчика",choice,&format!("{e}\n{e:?}"),two_factor.load(Ordering::Relaxed)))?;
    let cert_events = events.clone();
    // Never automatically revoke certificates. Only return the exact one selected by the user.
    let cert_callback: MaxCertsCallbackBox = Box::new(move |certs: Vec<DevelopmentCertificate>| {
        let events = cert_events.clone();
        Box::pin(async move {
            let options: Vec<_> = certs.into_iter().filter_map(|cert| {
                let serial = cert.serial_number?;
                if serial.is_empty() { return None; }
                let name = cert.machine_name.filter(|s| !s.is_empty())
                    .or(cert.name).unwrap_or_else(|| "Сертификат неизвестного устройства".into());
                Some(CertificateOption { name, serial })
            }).collect();
            if options.is_empty() { return Ok(None); }
            let allowed = options.clone();
            let (tx, rx) = channel();
            if events.send(Event::Certificates(options, tx)).is_err() { return Ok(None); }
            let selection = rx.recv_timeout(Duration::from_secs(300)).ok().flatten();
            Ok(selection.filter(|id| allowed.iter().any(|c| &c.serial == id)).map(|id| vec![id]))
        })
    });
    let mut signer=SideloaderBuilder::<MaxCertsCallbackBox,ExtensionsBehaviorCallbackBox>::new(session,email)
        .team_selection(TeamSelection::PromptAlways(choose_team))
        .storage(Box::new(KeyringStorage::new("nightwell-installer".into())))
        .machine_name("Nightwell Installer".into())
        .max_certs_behavior(MaxCertsBehavior::Prompt(cert_callback))
        .build();
    send(events,"Проверяем команду разработчика",0.54);
    let team = signer.get_team().await.map_err(|e| diagnose_install("Выбор команды разработчика", &e))?;
    send(events,"Регистрируем iPhone в Apple",0.56);
    signer.get_dev_session().ensure_device_registered(&team, &device_info.name, &device_info.udid, None).await
        .map_err(|e| diagnose_install("Регистрация iPhone", &e))?;
    send(events,"Проверяем сертификат подписи",0.59);
    let sign_step = Arc::new(AtomicU32::new(0));
    let step = sign_step.clone();
    let progress_tx=events.clone();
    let update=move |p:f32| {
        let n = (p * 100.0).round() as u32;
        step.store(n, Ordering::Relaxed);
        let label = if n < 15 { "Регистрируем App ID и группы приложения" }
            else if n < 20 { "Получаем профили подписи" }
            else if n < 40 { "Подготавливаем файлы приложения" }
            else { "Подписываем приложение и виджеты" };
        send(&progress_tx,label,0.59 + p.clamp(0.0,0.5)*0.46);
        std::future::ready(())
    };
    let (signed_path, _) = signer.sign_app(path, Some(team), Some(update), None, Some(&device_info.udid)).await
        .map_err(|e| {
            let stage = match sign_step.load(Ordering::Relaxed) {
                0..=9 => "Получение сертификата",
                10..=14 => "Регистрация App ID и групп",
                15..=19 => "Получение профилей подписи",
                20..=39 => "Подготовка файлов подписи",
                _ => "Подпись приложения и виджетов",
            };
            diagnose_install(stage, &e)
        })?;
    send(events,"Передаём подписанное приложение на iPhone",0.84);
    let transfer_events = events.clone();
    isideload::sideload::install::install_app(&provider, &signed_path, move |p| {
        let label = if p < 70 { "Передаём приложение на iPhone" } else { "iPhone проверяет и устанавливает приложение" };
        send(&transfer_events,label,0.84 + (p.min(100) as f32)*0.15/100.0);
    }).await.map_err(|e| diagnose_install("Передача и установка на iPhone", &e))?;
    send(events,"Установка завершена",1.0);
    Ok(())
}


#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn auth_client_errors_are_not_password_errors() {
        for choice in AnisetteChoice::all() {
            for code in [-20970,-29004] {
                let err = SideloadError::AuthWithMessage(code, "REDACT_ME".to_owned());
                let result = diagnose_auth("Вход в Apple Account",choice,&err.to_string(),false);
                assert!(result.contains(&format!("Диагностика: AUTH{code}\n")));
                assert!(result.contains(&format!("Код Apple: {code}")));
                assert!(result.contains("2FA: ещё не запрашивалась"));
                assert!(!result.contains("REDACT_ME"));
                assert!(!result.contains("AUTH-CREDENTIALS"));
            }
        }
    }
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
    #[test] fn install_cert_limit_is_classified_and_private() {
        let result=install_diagnostic("Получение сертификата", "secret@example.test session_TOKEN", Some(7460));
        assert!(result.contains("INSTALL-CERT-LIMIT"));
        assert!(result.contains("7460"));
        assert!(!result.contains("secret@example"));
        assert!(!result.contains("session_TOKEN"));
    }
    #[test] fn installation_steps_are_distinguished() {
        assert!(install_diagnostic("Регистрация App ID и групп", "Not enough available app IDs", None).contains("INSTALL-APP-ID-LIMIT"));
        assert!(install_diagnostic("Подключение и доверие iPhone", "Failed to get device pairing file", None).contains("INSTALL-PAIRING"));
        assert!(install_diagnostic("Передача и установка на iPhone", "ApplicationVerificationFailed", None).contains("INSTALL-VERIFY"));
        assert!(install_diagnostic("Передача и установка на iPhone", "some unknown failure", None).contains("INSTALL-DEVICE"));
    }
    #[test] fn apple_preparation_is_distinguished() {
        assert!(diagnose_auth("Подготовка авторизации", AnisetteChoice::SideStore, "Failed to parse URL Bag plist", false).contains("AUTH-APPLE-LOOKUP-RESPONSE"));
    }
    #[test] fn provider_storage_separate(){
        assert_ne!(AnisetteChoice::Iloader.storage(),AnisetteChoice::SideStore.storage());
        assert_ne!(AnisetteChoice::SideStore.storage(),AnisetteChoice::Jkcoxson.storage());
    }
}
