#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem="windows")]
mod package;
mod engine;
use eframe::egui::{self,Color32,CornerRadius,RichText,Stroke,Vec2};
use engine::{Event,AnisetteChoice,CertificateOption};
use isideload::auth::apple_account::{TwoFactorCallbackParams,TwoFactorCallbackResponse};
use package::Source;
use std::{path::PathBuf,sync::mpsc::{self,Receiver,Sender},time::Duration};
use zeroize::{Zeroize,Zeroizing};

fn main() -> eframe::Result<()> {
    // No application logs containing Apple account data.
    std::panic::set_hook(Box::new(|_| {}));
    let init_ok=rustls::crypto::ring::default_provider().install_default().is_ok();
    let init_ok=isideload::init().is_ok() && init_ok;
    let options=eframe::NativeOptions {
        viewport:egui::ViewportBuilder::default().with_inner_size([570.0,720.0]).with_min_inner_size([500.0,650.0]),
        ..Default::default()
    };
    eframe::run_native("Nightwell Installer",options,Box::new(move |cc|Ok(Box::new(Installer::new(cc,init_ok)))))
}

enum Prompt {
    TwoFactor(TwoFactorCallbackParams,Sender<TwoFactorCallbackResponse>),
    Team(Vec<(String,String)>,Sender<Option<String>>),
    Certificates(Vec<CertificateOption>,Sender<Option<String>>),
}
struct Installer {
    source:Source,email:String,password:String,consent:bool,choice:AnisetteChoice,reset_anisette:bool,
    rx:Option<Receiver<Event>>,prompt:Option<Prompt>,code:String,status:String,progress:f32,
    result:Option<Result<String,String>>,ready:bool,busy:bool,confirm_revocation:bool,
}
impl Installer {
    fn new(cc:&eframe::CreationContext<'_>,ready:bool)->Self {
        let mut style=(*cc.egui_ctx.style()).clone();
        style.visuals=egui::Visuals::dark();
        style.visuals.panel_fill=Color32::from_rgb(12,12,16);
        style.visuals.extreme_bg_color=Color32::from_rgb(25,25,31);
        style.visuals.widgets.inactive.bg_fill=Color32::from_rgb(35,35,43);
        style.visuals.widgets.hovered.bg_fill=Color32::from_rgb(47,47,59);
        style.visuals.widgets.active.bg_fill=Color32::from_rgb(61,61,73);
        style.visuals.selection.bg_fill=Color32::from_rgb(91,74,134);
        style.visuals.widgets.inactive.corner_radius=CornerRadius::same(9);
        style.visuals.widgets.hovered.corner_radius=CornerRadius::same(9);
        style.visuals.widgets.active.corner_radius=CornerRadius::same(9);
        style.spacing.item_spacing=Vec2::new(10.0,10.0);
        style.spacing.button_padding=Vec2::new(14.0,10.0);
        cc.egui_ctx.set_style(style);
        let source=std::env::current_exe().ok().and_then(|p|p.parent().map(|p|p.join("Nightwell-Music.ipa")))
            .filter(|p|p.is_file()).map(Source::Local).unwrap_or(Source::Online);
        Self{source,email:String::new(),password:String::new(),consent:false,choice:AnisetteChoice::Iloader,reset_anisette:false,rx:None,prompt:None,code:String::new(),
            status:"Готов к установке".into(),progress:0.0,result:None,ready,busy:false,confirm_revocation:false}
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
                Event::Complete(r)=>{self.busy=false;self.prompt=None;self.code.zeroize();self.result=Some(r);self.rx=None;}
            }
        }
    }
    fn begin(&mut self){
        if self.busy || !self.ready || !self.consent || self.email.trim().is_empty() || self.password.is_empty(){return;}
        let (tx,rx)=mpsc::channel();
        self.rx=Some(rx);self.busy=true;self.result=None;self.progress=0.01;
        self.status="Подготавливаем установку".into();
        engine::start(self.source.clone(),self.email.trim().into(),Zeroizing::new(std::mem::take(&mut self.password)),self.choice,std::mem::take(&mut self.reset_anisette),tx);
    }
    fn button(ui:&mut egui::Ui,text:&str,enabled:bool)->bool{
        ui.add_enabled(enabled,egui::Button::new(RichText::new(text).size(16.0).strong().color(Color32::from_rgb(22,20,27)))
            .fill(Color32::from_rgb(224,219,240)).corner_radius(12).min_size(Vec2::new(ui.available_width(),46.0))).clicked()
    }
    fn prompts(&mut self,ui:&mut egui::Ui){
        let Some(prompt)=self.prompt.take() else{return;};
        match &prompt {
            Prompt::TwoFactor(p,tx)=>{
                ui.heading("Подтверждение Apple");
                if p.last_error.is_some(){ui.colored_label(Color32::from_rgb(251,170,152),"Apple не приняла код. Попробуйте ещё раз.");}
                ui.label(if p.unknown {"Выберите способ подтверждения."}else if p.sms {"Введите код из SMS."}else{"Подтвердите вход на доверенном устройстве Apple."});
                let mut action=None;
                if !p.unknown {
                    ui.add(egui::TextEdit::singleline(&mut self.code).hint_text("6-значный код").char_limit(6).password(true));
                    if Self::button(ui,"Подтвердить",self.code.len()==6 && self.code.bytes().all(|c|c.is_ascii_digit())){
                        action=Some(TwoFactorCallbackResponse::SubmitCode(std::mem::take(&mut self.code)));
                    }
                    if ui.button("Отправить код повторно").clicked(){action=Some(TwoFactorCallbackResponse::ResendCode);}
                }
                if p.sms || p.unknown {
                    if ui.button("Код на доверенное устройство").clicked(){action=Some(TwoFactorCallbackResponse::SendToDevices);}
                }
                for n in &p.numbers{
                    if Some(n.id)!=p.selected_number_id && ui.button(format!("SMS на номер •••• {}",n.last_two_digits)).clicked(){
                        action=Some(TwoFactorCallbackResponse::SendSms(n.id));
                    }
                }
                if ui.button("Отменить вход").clicked(){action=Some(TwoFactorCallbackResponse::Abort);}
                if let Some(a)=action{let _=tx.send(a);self.code.zeroize();return;}
            }
            Prompt::Team(teams,tx)=>{
                ui.heading("Выберите команду разработчика");
                ui.label("Для личной установки выберите свою Personal Team.");
                for (id,name) in teams{
                    if ui.button(format!("{name} · {id}")).clicked(){let _=tx.send(Some(id.clone()));return;}
                }
                if ui.button("Отмена").clicked(){let _=tx.send(None);return;}
            }
            Prompt::Certificates(certs,tx)=>{
                ui.heading("Лимит сертификатов Apple");
                ui.label("Для выпуска нового сертификата Apple просит освободить место. Без вашего подтверждения ничего не отзывается.");
                ui.colored_label(Color32::from_rgb(251,170,152), "Приложения, подписанные отозванным сертификатом, могут перестать запускаться. Это может затронуть AltStore и другие приложения.");
                ui.checkbox(&mut self.confirm_revocation,"Я понимаю последствия отзыва сертификата");
                for cert in certs {
                    let suffix=cert.serial.chars().rev().take(8).collect::<Vec<_>>().into_iter().rev().collect::<String>();
                    if ui.add_enabled(self.confirm_revocation,egui::Button::new(format!("Отозвать: {} · ••••{}",cert.name,suffix))).clicked(){
                        let _=tx.send(Some(cert.serial.clone()));self.confirm_revocation=false;return;
                    }
                }
                if ui.button("Не отзывать / отменить установку").clicked(){let _=tx.send(None);self.confirm_revocation=false;return;}
            }
        }
        self.prompt=Some(prompt);
    }
}
impl eframe::App for Installer {
    fn update(&mut self,ctx:&egui::Context,_:&mut eframe::Frame){
        self.receive();
        if self.busy{ctx.request_repaint_after(Duration::from_millis(100));}
        egui::CentralPanel::default().show(ctx,|ui|{
            egui::ScrollArea::vertical().auto_shrink([false,false]).show(ui,|ui|{
                ui.add_space(13.0);
                ui.horizontal(|ui|{
                    let (rect,_)=ui.allocate_exact_size(Vec2::splat(52.0),egui::Sense::hover());
                    ui.painter().rect_filled(rect,14.0,Color32::from_rgb(242,240,246));
                    let c=rect.center();
                    let points=[(c.x-13.0,c.y+11.0),(c.x-13.0,c.y-11.0),(c.x+4.0,c.y+11.0),(c.x+4.0,c.y-11.0),(c.x+13.0,c.y-11.0)];
                    ui.painter().add(egui::Shape::line(points.iter().map(|&(x,y)|egui::pos2(x,y)).collect(),Stroke::new(3.2,Color32::from_rgb(20,19,25))));
                    ui.vertical(|ui|{
                        ui.label(RichText::new("Nightwell Studio").size(14.0).color(Color32::from_gray(170)));
                        ui.label(RichText::new("Nightwell Installer").size(25.0).strong());
                    });
                });
                ui.add_space(12.0);
                ui.label(RichText::new("Установите музыку на iPhone").size(19.0).strong());
                ui.label("Подключите iPhone кабелем, разблокируйте его и подтвердите доверие компьютеру.");
                if cfg!(windows){ ui.small("Windows: для подключения iPhone нужны драйверы Apple Mobile Device (iTunes).");}
                ui.add_space(2.0);
                ui.separator();
                if self.busy{
                    ui.label(RichText::new(&self.status).size(17.0).strong());
                    ui.add(egui::ProgressBar::new(self.progress.clamp(0.0,1.0)).show_percentage().animate(true));
                    if self.prompt.is_some(){self.prompts(ui);}
                    else{ui.spinner();ui.small("Не отключайте iPhone до завершения установки.");}
                }else if let Some(result)=&self.result{
                    match result{
                        Ok(version)=>{
                            ui.colored_label(Color32::from_rgb(146,227,183),RichText::new("Nightwell Music установлена").size(20.0).strong());
                            ui.label(format!("Версия: {version}"));
                            ui.label("Если iOS требует подтверждение, откройте Настройки → Основные → VPN и управление устройством и доверьте профилю. При необходимости включите Режим разработчика в разделе «Конфиденциальность и безопасность».");
                            ui.label("Бесплатная подпись действует до 7 дней. Повторите установку с тем же Apple Account до её истечения.");
                        }
                        Err(message)=>{
                            ui.colored_label(Color32::from_rgb(250,158,145),RichText::new("Установка не завершена").size(19.0).strong());
                            ui.label(message);
                            if ui.button("Скопировать диагностику").clicked(){ui.ctx().copy_text(message.clone());}
                        }
                    }
                    if Self::button(ui,"Повторить / обновить подпись",true){self.result=None;}
                }else{
                    ui.label(RichText::new("Источник приложения").size(16.0).strong());
                    match &self.source{
                        Source::Online=>{ui.label("Последняя основная версия с сервера Nightwell");}
                        Source::Local(p)=>{ui.label(p.file_name().unwrap_or_default().to_string_lossy());}
                    }
                    ui.horizontal(|ui|{
                        if ui.button("Выбрать IPA").clicked(){
                            if let Some(p)=rfd::FileDialog::new().add_filter("Nightwell IPA",&["ipa"]).pick_file(){self.source=Source::Local(p);}
                        }
                        if ui.button("Скачать с сервера").clicked(){self.source=Source::Online;}
                    });
                    ui.separator();
                    ui.label(RichText::new("Apple Account для личной подписи").size(16.0).strong());
                    ui.add_sized([ui.available_width(),34.0],egui::TextEdit::singleline(&mut self.email).hint_text("Email Apple Account"));
                    ui.add_sized([ui.available_width(),34.0],egui::TextEdit::singleline(&mut self.password).hint_text("Пароль").password(true));
                    ui.small("Вход выполняется локально через Apple. Nightwell не получает пароль или код. Сертификаты хранятся в системном хранилище. Anisette получает служебные данные.");
                    egui::ComboBox::from_id_salt("anisette-choice").selected_text(self.choice.label()).width(ui.available_width())
                        .show_ui(ui,|ui|{
                            for c in AnisetteChoice::all(){ui.selectable_value(&mut self.choice,c,c.label());}
                        });
                    ui.small(self.choice.url());
                    ui.checkbox(&mut self.reset_anisette,"Сбросить кэш Anisette перед входом");
                    ui.small("Сброс касается только выбранного сервера Anisette, не удаляет сертификаты и приложения.");
                    ui.checkbox(&mut self.consent,"Понимаю, что подпись бесплатного аккаунта действует до 7 дней.");
                    if !self.ready{ui.colored_label(Color32::LIGHT_RED,"Не удалось инициализировать ядро подписи.");}
                    let enabled=self.ready && self.consent && !self.email.trim().is_empty() && !self.password.is_empty();
                    ui.add_space(5.0);
                    if Self::button(ui,"Установить Nightwell Music",enabled){self.begin();}
                }
                ui.add_space(10.0);
                ui.separator();
                ui.small("Nightwell Studio · v0.1.2 · USB-установка");
                ui.add_space(8.0);
            });
        });
    }
}
impl Drop for Installer{
    fn drop(&mut self){ self.password.zeroize();self.code.zeroize(); }
}
