#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem="windows")]
mod package;
mod engine;
mod theme;

use eframe::egui::{self, RichText, Vec2};
use engine::{Event, AnisetteChoice, CertificateOption};
use isideload::auth::apple_account::{TwoFactorCallbackParams, TwoFactorCallbackResponse};
use package::Source;
use std::{sync::mpsc::{self, Receiver, Sender}, time::Duration};
use zeroize::{Zeroize, Zeroizing};

fn main() -> eframe::Result<()> {
    // Never log Apple account data, including panic payloads.
    std::panic::set_hook(Box::new(|_| {}));
    let init_ok=rustls::crypto::ring::default_provider().install_default().is_ok();
    let init_ok=isideload::init().is_ok() && init_ok;
    let options=eframe::NativeOptions {
        viewport:egui::ViewportBuilder::default()
            .with_inner_size([600.0,790.0]).with_min_inner_size([480.0,580.0])
            .with_icon(theme::window_icon()),
        ..Default::default()
    };
    eframe::run_native("Nightwell Installer",options,Box::new(move |cc|Ok(Box::new(Installer::new(&cc.egui_ctx,init_ok)))))
}

enum Prompt {
    TwoFactor(TwoFactorCallbackParams, Sender<TwoFactorCallbackResponse>),
    Team(Vec<(String,String)>, Sender<Option<String>>),
    Certificates(Vec<CertificateOption>, Sender<Option<String>>),
}
struct Installer {
    source:Source,email:String,password:String,consent:bool,choice:AnisetteChoice,reset_anisette:bool,
    rx:Option<Receiver<Event>>,prompt:Option<Prompt>,code:String,status:String,progress:f32,
    result:Option<Result<String,String>>,ready:bool,busy:bool,confirm_revocation:bool,
    advanced:bool,show_password:bool,copied:bool,attempt:u64,
}

/// The engine supplies real progress. These ranges are presentation-only.
fn stage_index(progress:f32) -> usize {
    if progress < 0.32 {0} else if progress < 0.37 {1} else if progress < 0.54 {2} else if progress < 0.84 {3} else {4}
}
const STAGES:[&str;5]=["Подготовка приложения","Подключение iPhone","Вход в Apple Account","Подпись приложения","Установка на iPhone"];

impl Installer {
    fn new(ctx:&egui::Context,ready:bool)->Self {
        theme::configure(ctx);
        let source=std::env::current_exe().ok().and_then(|p|p.parent().map(|p|p.join("Nightwell-Music.ipa")))
            .filter(|p|p.is_file()).map(Source::Local).unwrap_or(Source::Online);
        Self{source,email:String::new(),password:String::new(),consent:false,choice:AnisetteChoice::Iloader,reset_anisette:false,
            rx:None,prompt:None,code:String::new(),status:"Готов к установке".into(),progress:0.0,result:None,ready,busy:false,
            confirm_revocation:false,advanced:false,show_password:false,copied:false,attempt:0}
    }
    fn receive(&mut self){
        let Some(rx)=&self.rx else{return;};
        let messages:Vec<_>=rx.try_iter().collect();
        for e in messages{
            match e {
                Event::Status(s,p)=>{self.status=s;self.progress=p;}
                Event::TwoFactor(p,tx)=>{self.prompt=Some(Prompt::TwoFactor(p,tx));self.code.zeroize();}
                Event::Team(t,tx)=>{self.prompt=Some(Prompt::Team(t,tx));}
                Event::Certificates(c,tx)=>{self.prompt=Some(Prompt::Certificates(c,tx));self.confirm_revocation=false;}
                Event::Complete(r)=>{self.busy=false;self.prompt=None;self.code.zeroize();self.result=Some(r);self.rx=None;self.copied=false;}
            }
        }
    }
    fn begin(&mut self){
        if self.busy || !self.ready || !self.consent || self.email.trim().is_empty() || self.password.is_empty(){return;}
        let (tx,rx)=mpsc::channel();
        self.rx=Some(rx);self.busy=true;self.result=None;self.progress=0.01;self.attempt=self.attempt.wrapping_add(1);
        self.status="Подготавливаем установку".into();self.show_password=false;self.copied=false;
        engine::start(self.source.clone(),self.email.trim().into(),Zeroizing::new(std::mem::take(&mut self.password)),self.choice,std::mem::take(&mut self.reset_anisette),tx);
    }
    fn header(&self,ui:&mut egui::Ui){
        ui.add_space(19.0);
        ui.horizontal(|ui|{
            theme::logo(ui,54.0);
            ui.add_space(7.0);
            ui.vertical(|ui|{
                ui.label(RichText::new("Nightwell Studio").size(12.5).color(theme::MUTED));
                ui.label(RichText::new("Nightwell Installer").size(26.0).strong().color(theme::TEXT));
            });
        });
        ui.add_space(18.0);
    }
    fn source_card(&mut self,ui:&mut egui::Ui){
        theme::card(ui,|ui|{
            ui.horizontal(|ui|{
                let (r,_)=ui.allocate_exact_size(Vec2::splat(42.0),egui::Sense::hover());
                let p=ui.painter();let c=r.center();
                p.rect_filled(r,10.0,egui::Color32::from_rgb(44,40,59));
                // A simple musical note as an application source icon.
                let a=c+egui::vec2(4.,-10.);let b=c+egui::vec2(4.,7.);
                p.line_segment([a,b],egui::Stroke::new(2.4,theme::ACCENT));
                p.line_segment([a,c+egui::vec2(12.,-7.)],egui::Stroke::new(2.4,theme::ACCENT));
                p.circle_filled(c+egui::vec2(0.,8.),4.4,theme::ACCENT);
                ui.vertical(|ui|{
                    ui.label(RichText::new("Nightwell Music").size(15.0).strong());
                    match &self.source {
                        Source::Online=>theme::muted(ui,"Основная версия с сервера"),
                        Source::Local(p)=>theme::muted(ui,p.file_name().unwrap_or_default().to_string_lossy().into_owned()),
                    }
                });
            });
            ui.add_space(2.0);
            ui.columns(2,|columns|{
                if theme::secondary(&mut columns[0],"Выбрать IPA"){
                    if let Some(p)=rfd::FileDialog::new().add_filter("Nightwell IPA",&["ipa"]).pick_file(){self.source=Source::Local(p);}
                }
                if theme::secondary(&mut columns[1],"Скачать с сервера"){self.source=Source::Online;}
            });
        });
    }
    fn account_card(&mut self,ui:&mut egui::Ui){
        theme::card(ui,|ui|{
            theme::heading(ui,"Apple Account");
            theme::field_label(ui,"Email Apple Account");
            theme::field(ui,egui::TextEdit::singleline(&mut self.email).hint_text("name@example.com"));
            ui.horizontal(|ui|{
                theme::field_label(ui,"Пароль");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                    if ui.small_button(if self.show_password{"Скрыть"}else{"Показать"}).clicked(){self.show_password=!self.show_password;}
                });
            });
            theme::field(ui,egui::TextEdit::singleline(&mut self.password).hint_text("Введите пароль").password(!self.show_password));
            theme::muted(ui,"Пароль и код подтверждения не передаются на сервер Nightwell. Ключи хранятся в системном хранилище; Anisette получает служебные данные.");
        });
    }
    fn advanced_card(&mut self,ui:&mut egui::Ui){
        theme::card(ui,|ui|{
            ui.horizontal(|ui|{
                ui.vertical(|ui|{
                    ui.label(RichText::new("Параметры подключения").size(14.5).strong());
                    theme::muted(ui,self.choice.label());
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                    let label=if self.advanced{"Свернуть"}else{"Открыть"};
                    if ui.button(label).clicked(){self.advanced=!self.advanced;}
                });
            });
            if self.advanced {
                ui.add_space(7.0);
                theme::field_label(ui,"Anisette-сервер");
                egui::ComboBox::from_id_salt("anisette-choice").selected_text(self.choice.label()).width(ui.available_width())
                    .show_ui(ui,|ui|{for c in AnisetteChoice::all(){ui.selectable_value(&mut self.choice,c,c.label());}});
                theme::muted(ui,self.choice.url());
                ui.checkbox(&mut self.reset_anisette,"Сбросить кэш Anisette перед входом");
                theme::muted(ui,"Сброс касается только выбранного сервера Anisette и не удаляет сертификаты или приложения.");
            }
        });
    }
    fn setup(&mut self,ui:&mut egui::Ui){
        ui.label(RichText::new("Музыка на iPhone").size(28.0).strong());
        theme::body(ui,"Подключите разблокированный iPhone кабелем и подтвердите доверие.");
        if cfg!(windows){theme::muted(ui,"Windows: необходимы драйверы Apple Mobile Device (iTunes).");}
        ui.add_space(9.0);
        self.source_card(ui);ui.add_space(3.0);
        self.account_card(ui);ui.add_space(3.0);
        self.advanced_card(ui);
    }
    fn setup_actions(&mut self,ui:&mut egui::Ui){
        ui.checkbox(&mut self.consent,"Понимаю, что подпись бесплатного аккаунта действует до 7 дней.");
        if !self.ready {
            theme::message(ui,theme::ERROR,|ui|theme::body(ui,"Не удалось инициализировать ядро подписи."));
        }
        let enabled=self.ready && self.consent && !self.email.trim().is_empty() && !self.password.is_empty();
        if theme::primary(ui,"Установить Nightwell Music",enabled){self.begin();}
        self.version_label(ui);
    }
    fn version_label(&self,ui:&mut egui::Ui){
        ui.vertical_centered(|ui|{
            ui.label(RichText::new(format!("Nightwell Studio  ·  {}  ·  USB-установка",env!("CARGO_PKG_VERSION"))).size(11.5).color(theme::DIM));
        });
    }
    fn progress_panel(&self,ui:&mut egui::Ui){
        theme::card(ui,|ui|{
            ui.horizontal(|ui|{
                ui.label(RichText::new("Установка").size(17.0).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                    ui.label(RichText::new(format!("{}%",(self.progress.clamp(0.0,1.0)*100.0).round() as u32)).size(20.0).strong().color(theme::ACCENT));
                });
            });
            let progress=ui.ctx().animate_value_with_time(egui::Id::new(("install-progress",self.attempt)),self.progress.clamp(0.0,1.0),0.28);
            let (r,_)=ui.allocate_exact_size(Vec2::new(ui.available_width(),7.0),egui::Sense::hover());
            ui.painter().rect_filled(r,4.0,egui::Color32::from_rgb(46,45,56));
            if progress>0.0 {ui.painter().rect_filled(egui::Rect::from_min_size(r.min,Vec2::new(r.width()*progress.clamp(0.,1.),r.height())),4.0,theme::ACCENT);}
            ui.add_space(3.0);
            theme::body(ui,&self.status);
            ui.add_space(8.0);
            let active=stage_index(self.progress);
            for (i,name) in STAGES.iter().enumerate(){
                ui.horizontal(|ui|{
                    let (r,_)=ui.allocate_exact_size(Vec2::splat(21.0),egui::Sense::hover());
                    let c=r.center();let p=ui.painter();
                    if i<active {
                        p.circle_filled(c,9.0,egui::Color32::from_rgb(43,70,56));
                        p.add(egui::Shape::line(vec![c+egui::vec2(-4.,0.),c+egui::vec2(-1.,3.),c+egui::vec2(5.,-4.)],egui::Stroke::new(1.7,theme::OK)));
                    } else if i==active {
                        p.circle_stroke(c,9.0,egui::Stroke::new(1.5,theme::ACCENT));
                        p.circle_filled(c,3.8,theme::ACCENT);
                    } else {p.circle_stroke(c,8.5,egui::Stroke::new(1.0,theme::EDGE));}
                    ui.label(RichText::new(*name).size(13.5).color(if i==active{theme::TEXT}else if i<active{theme::MUTED}else{theme::DIM}));
                });
            }
        });
    }
    fn prompts(&mut self,ui:&mut egui::Ui){
        let Some(prompt)=self.prompt.take() else{return;};
        let mut finished=false;
        theme::card(ui,|ui|match &prompt{
            Prompt::TwoFactor(p,tx)=>{
                theme::heading(ui,"Подтверждение Apple");
                if p.last_error.is_some(){theme::message(ui,theme::ERROR,|ui|theme::body(ui,"Apple не приняла код. Попробуйте ещё раз."));}
                theme::body(ui,if p.unknown {"Выберите способ подтверждения."}else if p.sms{"Введите код из SMS."}else{"Подтвердите вход на доверенном устройстве Apple."});
                let mut action=None;
                if !p.unknown {
                    theme::field_label(ui,"Код подтверждения");
                    theme::field(ui,egui::TextEdit::singleline(&mut self.code).hint_text("6-значный код").char_limit(6).password(true));
                    let valid=self.code.len()==6 && self.code.bytes().all(|c|c.is_ascii_digit());
                    if theme::primary(ui,"Подтвердить",valid){action=Some(TwoFactorCallbackResponse::SubmitCode(std::mem::take(&mut self.code)));}
                    if theme::secondary(ui,"Отправить код повторно"){action=Some(TwoFactorCallbackResponse::ResendCode);}
                }
                if p.sms||p.unknown {
                    if theme::secondary(ui,"Код на доверенное устройство"){action=Some(TwoFactorCallbackResponse::SendToDevices);}
                }
                for n in &p.numbers {
                    if Some(n.id)!=p.selected_number_id && theme::secondary(ui,&format!("SMS на номер •••• {}",n.last_two_digits)){action=Some(TwoFactorCallbackResponse::SendSms(n.id));}
                }
                if theme::secondary(ui,"Отменить вход"){action=Some(TwoFactorCallbackResponse::Abort);}
                if let Some(a)=action{let _=tx.send(a);self.code.zeroize();finished=true;}
            }
            Prompt::Team(teams,tx)=>{
                theme::heading(ui,"Команда разработчика");
                theme::body(ui,"Для личной установки выберите свою Personal Team.");
                for (id,name) in teams{
                    if theme::secondary(ui,&format!("{name} · {id}")){let _=tx.send(Some(id.clone()));finished=true;break;}
                }
                if !finished && theme::secondary(ui,"Отмена"){let _=tx.send(None);finished=true;}
            }
            Prompt::Certificates(certs,tx)=>{
                theme::heading(ui,"Лимит сертификатов Apple");
                theme::body(ui,"Для нового сертификата Apple просит освободить место. Без вашего подтверждения ничего не отзывается.");
                theme::message(ui,theme::WARN,|ui|{
                    ui.label(RichText::new("Важно").strong().color(theme::WARN));
                    theme::body(ui,"Приложения, подписанные отозванным сертификатом, могут перестать запускаться. Это может затронуть AltStore и другие приложения.");
                });
                ui.checkbox(&mut self.confirm_revocation,"Я понимаю последствия отзыва сертификата");
                for cert in certs{
                    let suffix=cert.serial.chars().rev().take(8).collect::<Vec<_>>().into_iter().rev().collect::<String>();
                    if theme::danger(ui,&format!("Отозвать: {} · ••••{}",cert.name,suffix),self.confirm_revocation){
                        let _=tx.send(Some(cert.serial.clone()));self.confirm_revocation=false;finished=true;break;
                    }
                }
                if !finished && theme::secondary(ui,"Не отзывать / отменить установку"){let _=tx.send(None);self.confirm_revocation=false;finished=true;}
            }
        });
        if !finished{self.prompt=Some(prompt);}
    }
    fn installing(&mut self,ui:&mut egui::Ui){
        if self.prompt.is_some(){self.prompts(ui);ui.add_space(8.0);self.progress_panel(ui);}
        else{
            self.progress_panel(ui);ui.add_space(4.0);
            ui.horizontal(|ui|{ui.spinner();theme::muted(ui,"Не отключайте iPhone до завершения установки.");});
        }
    }
    fn outcome(&mut self,ui:&mut egui::Ui){
        let Some(result)=&self.result else{return;};
        theme::card(ui,|ui|{
            ui.vertical_centered(|ui|{
                ui.add_space(10.0);
                theme::result_icon(ui,result.is_ok());
                ui.add_space(5.0);
                let (headline,color)=if result.is_ok(){("Nightwell Music установлена",theme::OK)}else{("Установка не завершена",theme::ERROR)};
                ui.label(RichText::new(headline).size(24.0).strong().color(color));
                if let Ok(version)=result{theme::muted(ui,format!("Версия {version}"));}
                ui.add_space(10.0);
            });
            match result{
                Ok(_)=>{
                    theme::heading(ui,"Откройте приложение на iPhone");
                    theme::body(ui,"Если iOS запрашивает доверие, в «Настройки» откройте «Основные», затем «VPN и управление устройством» и подтвердите профиль. При необходимости включите режим разработчика.");
                    theme::message(ui,theme::ACCENT,|ui|{
                        theme::heading(ui,"Обновление подписи");
                        theme::muted(ui,"Бесплатная подпись действует до 7 дней. Повторите установку с тем же Apple Account до её истечения.");
                    });
                }
                Err(message)=>{
                    theme::message(ui,theme::ERROR,|ui|{
                        for line in message.lines(){
                            if line.starts_with("Этап:")||line.starts_with("Диагностика:")||line.starts_with("Код Apple:"){
                                ui.add(egui::Label::new(RichText::new(line).size(13.5).strong().color(theme::TEXT)).wrap());
                            }else{theme::body(ui,line);}
                        }
                    });
                    if theme::secondary(ui,if self.copied{"Диагностика скопирована"}else{"Скопировать диагностику"}){
                        ui.ctx().copy_text(message.clone()); self.copied=true;
                    }
                }
            }
        });
        ui.add_space(6.0);
        if theme::primary(ui,if result.is_ok(){"Обновить подпись"}else{"Попробовать снова"},true){self.result=None;self.copied=false;}
    }
    fn render(&mut self,ctx:&egui::Context){
        let setup=!self.busy && self.result.is_none();
        if setup {
            egui::TopBottomPanel::bottom("setup-actions").resizable(false).default_height(120.0)
                .frame(egui::Frame::new().fill(theme::BG).inner_margin(egui::Margin::symmetric(0,11)))
                .show(ctx,|ui|theme::adaptive_column(ui,|ui|self.setup_actions(ui)));
        }
        egui::CentralPanel::default().frame(egui::Frame::new().fill(theme::BG)).show(ctx,|ui|{
            theme::backdrop(ui);
            egui::ScrollArea::vertical().auto_shrink([false,false]).show(ui,|ui|{
                theme::adaptive_column(ui,|ui|{
                    self.header(ui);
                    if self.busy{self.installing(ui);}else if self.result.is_some(){self.outcome(ui);}else{self.setup(ui);}
                    if !setup {ui.add_space(10.0);self.version_label(ui);}
                    ui.add_space(12.0);
                });
            });
        });
    }
}
impl eframe::App for Installer {
    fn update(&mut self,ctx:&egui::Context,_:&mut eframe::Frame){
        self.receive();
        if self.busy{ctx.request_repaint_after(Duration::from_millis(100));}
        self.render(ctx);
    }
}
impl Drop for Installer{
    fn drop(&mut self){self.password.zeroize();self.code.zeroize();}
}

#[cfg(test)]
mod ui_tests {
    use super::*;
    // Export actual egui tessellation and font atlas on CI for offline visual QA.
    // These frames are synthetic, use no Apple account, and are not part of the executable.
    #[test] fn export_demo_frames() {
        let Ok(dest)=std::env::var("NWLL_UI_SNAPSHOT_DIR") else{return;};
        let dest=std::path::Path::new(&dest);
        std::fs::create_dir_all(dest).unwrap();
        for (name,w,h) in [("setup",600.,790.),("progress",600.,790.),("success",600.,790.),("error-small",480.,580.),("advanced-small",480.,580.)] {
            let ctx=egui::Context::default();
            let mut app=Installer::new(&ctx,true);
            app.source=Source::Local("Nightwell-Music.ipa".into());
            match name {
                "progress"=>{app.busy=true;app.progress=0.63;app.status="Регистрируем App ID и группы приложения".into();},
                "success"=>{app.result=Some(Ok("1.3.12 (158)".into()));},
                "error-small"=>{app.result=Some(Err("Этап: Получение сертификата\nДиагностика: INSTALL-CERT-LIMIT\nДостигнут лимит сертификатов Apple. Выберите другой аккаунт.\nКод Apple: 7460".into()));},
                "advanced-small"=>{app.advanced=true;},
                _=>{},
            }
            let input=||egui::RawInput{screen_rect:Some(egui::Rect::from_min_size(egui::Pos2::ZERO,Vec2::new(w,h))),..Default::default()};
            let mut out=ctx.run(input(),|ctx|app.render(ctx));
            out.append(ctx.run(input(),|ctx|app.render(ctx)));
            let textures=out.textures_delta.set.iter().map(|(id,delta)|{
                let pixels: Vec<u8>=match &delta.image {
                    egui::epaint::ImageData::Color(im)=>im.pixels.iter().flat_map(|c|c.to_array()).collect(),
                    egui::epaint::ImageData::Font(im)=>im.srgba_pixels(None).flat_map(|c|c.to_array()).collect(),
                };
                serde_json::json!({"id":format!("{id:?}"),"size":delta.image.size(),"pos":delta.pos,"rgba":hex::encode(pixels)})
            }).collect::<Vec<_>>();
            let meshes=ctx.tessellate(out.shapes,out.pixels_per_point).into_iter().filter_map(|p|{
                let egui::epaint::Primitive::Mesh(m)=p.primitive else{return None;};
                let vertices=m.vertices.iter().map(|v|serde_json::json!([v.pos.x,v.pos.y,v.uv.x,v.uv.y,v.color.to_array()])).collect::<Vec<_>>();
                Some(serde_json::json!({"clip":[p.clip_rect.min.x.max(0.),p.clip_rect.min.y.max(0.),p.clip_rect.max.x.min(w),p.clip_rect.max.y.min(h)],"texture":format!("{:?}",m.texture_id),"vertices":vertices,"indices":m.indices}))
            }).collect::<Vec<_>>();
            let snapshot=serde_json::json!({"width":w,"height":h,"textures":textures,"meshes":meshes});
            std::fs::write(dest.join(format!("{name}.json")),serde_json::to_vec(&snapshot).unwrap()).unwrap();
        }
    }
    #[test] fn stage_matches_engine_progress() {
        assert_eq!([0.05,0.34,0.40,0.59,0.84,1.0].map(stage_index),[0,1,2,3,4,4]);
    }
    #[test] fn render_all_windows_without_device() {
        let ctx=egui::Context::default();
        let mut app=Installer::new(&ctx,true);
        let render=|app:&mut Installer,w:f32,h:f32| {
            let input=egui::RawInput{screen_rect:Some(egui::Rect::from_min_size(egui::Pos2::ZERO,Vec2::new(w,h))),..Default::default()};
            let out=ctx.run(input,|ctx|app.render(ctx));
            assert!(!out.shapes.is_empty());
        };
        render(&mut app,600.,790.);
        app.advanced=true;render(&mut app,480.,580.);
        app.busy=true;app.progress=0.6;render(&mut app,600.,790.);
        let (tx,_)=mpsc::channel();
        app.prompt=Some(Prompt::Certificates(vec![CertificateOption{name:"Test certificate".into(),serial:"12345678".into()}],tx));
        render(&mut app,480.,580.);
        app.prompt=None;app.busy=false;app.result=Some(Ok("1.3.12 (158)".into()));render(&mut app,600.,790.);
        app.result=Some(Err("Этап: Получение сертификата\nДиагностика: INSTALL-CERT-LIMIT\nКод Apple: 7460".into()));render(&mut app,480.,580.);
    }
}
