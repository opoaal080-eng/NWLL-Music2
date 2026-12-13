//! Native desktop layout ported from the WPF reference: transparent workspace,
//! compact centered navigation, artwork-led ambient gradient and persistent queue.
use super::{App,Page,Command,Job,Track,clock,Buffer};
use eframe::egui::{self,Color32,Pos2,Rect,Vec2,Stroke,StrokeKind,RichText,Align2,Sense,Shape,Mesh,FontId};
use serde_json::json;
use std::time::Duration;
// Shared visual tokens: transparent content, soft floating controls and rounded media.
const CONTROL_RADIUS:u8=14;
const ROW_RADIUS:u8=16;
const PANEL_RADIUS:u8=24;
const SMALL_COVER:f32=12.;
const LARGE_COVER:f32=26.;
const WHITE:Color32=Color32::from_rgb(245,245,248);
const MUTED:Color32=Color32::from_rgb(168,173,185);
const DEFAULT:[Color32;2]=[Color32::from_rgb(90,120,165),Color32::from_rgb(75,85,130)];
#[derive(Clone,Copy,PartialEq,Eq)]
enum Pane{Profile,Settings}
pub struct Desktop{
    pub full:bool, sidebar:bool, pane:Option<Pane>, terminal:bool, motion:bool, monochrome:bool, terminal_color:Color32, karaoke:bool, lyric_marker:Option<(String,usize)>, nickname_edit:Option<String>, remove_device:Option<String>,
    palette:[Color32;2], target:[Color32;2], page_key:String, reveal:f32,
    search_at:Option<std::time::Instant>, search_kind:u8, artist_filter:String,
}
impl Default for Desktop{
    fn default()->Self{Self{full:false,sidebar:false,pane:None,terminal:false,motion:true,monochrome:false,terminal_color:Color32::from_rgb(55,255,140),karaoke:false,lyric_marker:None,nickname_edit:None,remove_device:None,palette:DEFAULT,target:DEFAULT,page_key:String::new(),reveal:1.,search_at:None,search_kind:0,artist_filter:String::new()}}
}
pub fn configure(ctx:&egui::Context){
    let mut v=egui::Visuals::dark();v.panel_fill=Color32::TRANSPARENT;v.window_fill=Color32::from_rgb(26,29,37);v.window_stroke=Stroke::NONE;v.extreme_bg_color=Color32::from_white_alpha(15);
    v.widgets.noninteractive.bg_fill=Color32::TRANSPARENT;v.widgets.noninteractive.bg_stroke=Stroke::NONE;
    v.widgets.inactive.bg_fill=Color32::TRANSPARENT;v.widgets.inactive.weak_bg_fill=Color32::TRANSPARENT;v.widgets.inactive.bg_stroke=Stroke::NONE;
    v.widgets.hovered.bg_fill=Color32::from_white_alpha(20);v.widgets.hovered.weak_bg_fill=Color32::from_white_alpha(20);v.widgets.hovered.bg_stroke=Stroke::NONE;
    v.widgets.active.bg_fill=Color32::from_white_alpha(33);v.widgets.active.weak_bg_fill=Color32::from_white_alpha(33);v.widgets.active.bg_stroke=Stroke::NONE;
    v.widgets.noninteractive.corner_radius=egui::CornerRadius::same(CONTROL_RADIUS);
    v.widgets.inactive.corner_radius=egui::CornerRadius::same(CONTROL_RADIUS);
    v.widgets.hovered.corner_radius=egui::CornerRadius::same(CONTROL_RADIUS);
    v.widgets.active.corner_radius=egui::CornerRadius::same(CONTROL_RADIUS);
    v.widgets.open.corner_radius=egui::CornerRadius::same(CONTROL_RADIUS);
    v.widgets.open.bg_fill=Color32::from_white_alpha(24);v.widgets.open.bg_stroke=Stroke::NONE;
    v.window_corner_radius=egui::CornerRadius::same(PANEL_RADIUS);
    v.menu_corner_radius=egui::CornerRadius::same(18);
    v.selection.bg_fill=Color32::from_white_alpha(22);v.selection.stroke=Stroke::new(1.,Color32::from_white_alpha(90));v.override_text_color=Some(WHITE);
    ctx.set_visuals(v);ctx.style_mut(|s|{s.spacing.item_spacing=egui::vec2(8.,8.);s.spacing.button_padding=egui::vec2(12.,8.);s.spacing.interact_size.y=34.;s.spacing.menu_margin=egui::Margin::same(8);s.animation_time=0.18;});
}
fn transparent(m:i8)->egui::Frame{egui::Frame::default().fill(Color32::TRANSPARENT).inner_margin(egui::Margin::same(m))}
// Main workspace stays clear; only floating utility surfaces receive a faint tint.
fn floating(m:i8,outer:i8)->egui::Frame{
    egui::Frame::default().fill(Color32::from_white_alpha(7))
        .corner_radius(egui::CornerRadius::same(PANEL_RADIUS))
        .inner_margin(egui::Margin::same(m)).outer_margin(egui::Margin::same(outer))
}
fn modal()->egui::Frame{
    egui::Frame::default().fill(Color32::from_rgb(29,32,41))
        .corner_radius(egui::CornerRadius::same(PANEL_RADIUS))
        .inner_margin(egui::Margin::same(20))
}
fn soft_hover(ui:&egui::Ui,rect:Rect,id:egui::Id,hovered:bool,selected:bool){
    let a=ui.ctx().animate_bool(id.with("soft-hover"),hovered);
    let alpha=((if selected{11.}else{0.})+a*13.).min(28.) as u8;
    if alpha>0{ui.painter().rect_filled(rect,egui::CornerRadius::same(ROW_RADIUS),Color32::from_white_alpha(alpha));}
}
fn mix(a:Color32,b:Color32,t:f32)->Color32{
    let c=|a:u8,b:u8|(a as f32+(b as f32-a as f32)*t.clamp(0.,1.)).round() as u8;
    Color32::from_rgb(c(a.r(),b.r()),c(a.g(),b.g()),c(a.b(),b.b()))
}
fn gradient_color(p:[Color32;2],x:f32,y:f32)->Color32{
    let dark=Color32::from_rgb(10,13,20);let top=mix(dark,p[0],0.38);let middle=mix(dark,p[1],0.17);let bottom=Color32::from_rgb(8,10,15);
    let t=(x*0.15+y*0.85).clamp(0.,1.);
    if t<0.5{mix(top,middle,t*2.)}else{mix(middle,bottom,(t-0.5)*2.)}
}
fn background(ctx:&egui::Context,d:&mut Desktop){
    let dt=ctx.input(|i|i.stable_dt).clamp(0.001,0.1);
    let k=if d.motion{1.-(-dt*7.).exp()}else{1.};
    for i in 0..2{d.palette[i]=mix(d.palette[i],d.target[i],k.max(0.14));}
    let rect=ctx.screen_rect();let painter=ctx.layer_painter(egui::LayerId::background());
    if d.terminal{
        painter.rect_filled(rect,0.,Color32::from_rgb(5,12,10));
        let phase=if d.motion{ctx.input(|i|i.time)}else{0.};let width=rect.width();let height=rect.height();
        for x in 0..(width/38.) as usize{for y in 0..(height/24.) as usize{
            let yy=((y as f64*24.+phase*10.+(x*17) as f64)%height.max(1.) as f64) as f32;
            let ch=if (x*7+y*13)%3==0{"1"}else{"0"};
            painter.text(rect.min+egui::vec2(x as f32*38.,yy),Align2::LEFT_TOP,ch,FontId::monospace(11.),Color32::from_rgba_unmultiplied(d.terminal_color.r(),d.terminal_color.g(),d.terminal_color.b(),20));
        }}
        if d.motion{ctx.request_repaint_after(Duration::from_millis(40));}return
    }
    let mut mesh=Mesh::default();let n=20;
    for y in 0..=n{for x in 0..=n{let (u,v)=(x as f32/n as f32,y as f32/n as f32);mesh.colored_vertex(rect.min+egui::vec2(rect.width()*u,rect.height()*v),gradient_color(if d.monochrome{[Color32::from_gray(100),Color32::from_gray(65)]}else{d.palette},u,v));}}
    for y in 0..n{for x in 0..n{let i=(y*(n+1)+x) as u32;let row=(n+1) as u32;mesh.add_triangle(i,i+1,i+row);mesh.add_triangle(i+1,i+row+1,i+row);}}
    painter.add(Shape::mesh(mesh));
    if d.palette!=d.target{ctx.request_repaint_after(Duration::from_millis(16));}
}
#[derive(Clone,Copy)]
enum Icon{Home,Search,Library,User,Sidebar,More,Play,Pause,Next,Prev,Heart,Queue,Music,Back,Shuffle,Repeat,Close,Settings,Download,Chevron}
fn icon_draw(p:&egui::Painter,r:Rect,icon:Icon,c:Color32){
    let f=|x:f32,y:f32|r.min+egui::vec2(x*r.width()/24.,y*r.height()/24.);
    let s=Stroke::new(1.7,c);let line=|a:(f32,f32),b:(f32,f32)|{p.line_segment([f(a.0,a.1),f(b.0,b.1)],s);};
    let path=|pts:&[(f32,f32)]|{p.add(Shape::line(pts.iter().map(|&(x,y)|f(x,y)).collect(),s));};
    match icon{
        Icon::Home=>{path(&[(3.,11.),(12.,3.),(21.,11.),(19.,11.),(19.,21.),(14.,21.),(14.,15.),(10.,15.),(10.,21.),(5.,21.),(5.,11.),(3.,11.)]);}
        Icon::Search=>{p.circle_stroke(f(10.,10.),r.width()*0.27,s);line((15.,15.),(21.,21.));}
        Icon::Library=>{for x in [5.,10.,15.]{line((x,4.),(x,20.));}line((18.,4.),(21.,20.));}
        Icon::User=>{p.circle_stroke(f(12.,7.),r.width()*0.18,s);path(&[(4.,21.),(4.,18.),(6.,15.),(9.,13.),(15.,13.),(18.,15.),(20.,18.),(20.,21.)]);}
        Icon::Sidebar=>{p.rect_stroke(Rect::from_min_max(f(3.,5.),f(21.,19.)),2.,s,StrokeKind::Inside);line((9.,5.),(9.,19.));}
        Icon::More=>{for x in [5.,12.,19.]{p.circle_filled(f(x,12.),r.width()*0.065,c);}}
        Icon::Play|Icon::Next|Icon::Prev=>{
            let (a,b)=match icon{Icon::Prev=>(15.,5.),Icon::Next=>(6.,16.),_=>(7.,20.)};
            p.add(Shape::convex_polygon(vec![f(a,4.),f(a,20.),f(b,12.)],c,Stroke::NONE));
            if matches!(icon,Icon::Next){line((19.,4.),(19.,20.));}if matches!(icon,Icon::Prev){line((3.,4.),(3.,20.));}
        }
        Icon::Pause=>{for x in [6.,14.]{p.rect_filled(Rect::from_min_max(f(x,4.),f(x+4.,20.)),1.,c);}}
        Icon::Heart=>{path(&[(12.,21.),(4.,13.),(3.,8.),(5.,5.),(9.,5.),(12.,8.),(15.,5.),(19.,5.),(21.,8.),(20.,13.),(12.,21.)]);}
        Icon::Queue=>{for y in [6.,12.,18.]{line((4.,y),(19.,y));}}
        Icon::Music=>{line((10.,5.),(10.,18.));line((10.,5.),(20.,3.));line((20.,3.),(20.,15.));p.circle_filled(f(7.,18.),r.width()*0.13,c);p.circle_filled(f(17.,15.),r.width()*0.13,c);}
        Icon::Back=>{path(&[(14.,5.),(7.,12.),(14.,19.)]);}
        Icon::Chevron=>{path(&[(8.,5.),(15.,12.),(8.,19.)]);}
        Icon::Close=>{line((5.,5.),(19.,19.));line((19.,5.),(5.,19.));}
        Icon::Shuffle=>{path(&[(3.,6.),(7.,6.),(17.,18.),(21.,18.)]);path(&[(3.,18.),(7.,18.),(17.,6.),(21.,6.)]);path(&[(18.,3.),(21.,6.),(18.,9.)]);path(&[(18.,15.),(21.,18.),(18.,21.)]);}
        Icon::Repeat=>{path(&[(5.,8.),(5.,5.),(19.,5.),(21.,8.)]);path(&[(17.,11.),(21.,8.),(17.,5.)]);path(&[(19.,16.),(19.,19.),(5.,19.),(3.,16.)]);path(&[(7.,13.),(3.,16.),(7.,19.)]);}
        Icon::Settings=>{for (y,x) in [(5.,8.),(12.,16.),(19.,10.)]{line((3.,y),(21.,y));p.circle_filled(f(x,y),2.8,c);}}
        Icon::Download=>{line((12.,3.),(12.,16.));path(&[(6.,10.),(12.,16.),(18.,10.)]);path(&[(4.,18.),(4.,21.),(20.,21.),(20.,18.)]);}
    }
}
fn icon(ui:&mut egui::Ui,i:Icon,tip:&str,size:f32,selected:bool,filled:bool)->egui::Response{
    let (r,response)=ui.allocate_exact_size(Vec2::splat(size),Sense::click());
    let p=ui.painter();let a=ui.ctx().animate_bool(response.id.with("hover"),response.hovered());let press=ui.ctx().animate_bool(response.id.with("press"),response.is_pointer_button_down_on());
    let target=r.shrink(2.+press*1.7);if filled{p.circle_filled(target.center(),target.width()/2.,WHITE);}else if selected||a>0.01{p.rect_filled(target,egui::CornerRadius::same((target.width()/2.).clamp(0.,24.) as u8),Color32::from_white_alpha(((if selected{10.}else{0.})+a*17.) as u8));}
    let ir=Rect::from_center_size(target.center(),Vec2::splat((size*0.52).clamp(18.,32.)));
    icon_draw(p,ir,i,if filled{Color32::from_rgb(15,18,24)}else if selected||response.hovered(){WHITE}else{MUTED});
    response.on_hover_text(tip)
}
fn heading(ui:&mut egui::Ui,s:&str,size:f32){ui.label(RichText::new(s).size(size).strong());}
fn subtitle(ui:&mut egui::Ui,s:&str){ui.label(RichText::new(s).size(12.).color(MUTED));}
fn label_line(ui:&mut egui::Ui,s:&str,size:f32,color:Color32){ui.add(egui::Label::new(RichText::new(s).size(size).color(color)).truncate());}
fn place(ui:&mut egui::Ui,r:Rect,f:impl FnOnce(&mut egui::Ui)){ui.allocate_ui_at_rect(r,|ui|{ui.set_min_size(r.size());f(ui);});}
fn cover(app:&mut App,ui:&mut egui::Ui,t:&Track,size:f32,radius:f32)->egui::Response{
    if app.art.request(&t.id){app.send(Command::Cover(t.id.clone(),t.cover_url.clone()));}
    let (r,response)=ui.allocate_exact_size(Vec2::splat(size),Sense::click());
    if let Some(texture)=app.art.texture(&t.id){
        let s=texture.size_vec2();let (u,v)=if s.x>s.y{(s.y/s.x,1.)}else{(1.,s.x/s.y)};
        let uv=Rect::from_center_size(Pos2::new(0.5,0.5),Vec2::new(u,v));
        egui::Image::new((texture.id(),r.size())).uv(uv).corner_radius(radius).paint_at(ui,r);
    }else{
        ui.painter().rect_filled(r,radius,Color32::from_white_alpha(10));
        icon_draw(ui.painter(),Rect::from_center_size(r.center(),Vec2::splat(size*0.35)),Icon::Music,MUTED);
    }response
}
fn utf16_boundary(s:&str,n:usize)->usize{
    let mut total=0;for (i,c) in s.char_indices(){total+=c.len_utf16();if total>n{return i}}
    s.len()
}
#[cfg(test)]
mod tests{
    #[test]fn word_boundaries(){assert_eq!(super::utf16_boundary("я😀",1),2);assert_eq!(super::utf16_boundary("я😀",2),2);assert_eq!(super::utf16_boundary("я😀",3),6);}
}
fn duration(t:&Track)->String{t.duration.filter(|x|x.is_finite()&&*x>0.).map(clock).unwrap_or_default()}
impl App{
    fn paused(&self)->bool{self.player.as_ref().and_then(|p|p.sink.as_ref()).map(|s|s.is_paused()).unwrap_or(true)}
    fn toggle(&mut self){
        if let Some(s)=self.player.as_ref().and_then(|p|p.sink.as_ref()){if s.is_paused(){s.play()}else{s.pause()}}
        else if !self.loading{if self.db.queue.current().is_some(){self.start()}else{self.request(Job::Wave(self.db.wave_settings.clone()),json!({}));}}
    }
    fn previous(&mut self){self.db.queue.position=self.position();self.db.queue.previous();self.start();}
    fn open(&mut self,page:Page){self.desktop.pane=None;self.desktop.artist_filter.clear();self.desktop.lyric_marker=None;self.show(page);}
    fn lyrics_toggle(&mut self){self.desktop.full=true;self.desktop.karaoke=false;self.desktop.lyric_marker=None;self.lyrics_visible=!self.lyrics_visible;if self.lyrics_visible{if let Some(id)=self.db.queue.current().map(str::to_owned){self.request(Job::Lyrics(id),json!({}));}}}
    fn current_like(&mut self){if let Some(id)=self.db.queue.current().map(str::to_owned){self.request(Job::Like(id.clone(),!self.db.likes.contains(&id)),json!({}));}}
    fn karaoke_toggle(&mut self){
        self.desktop.full=true;
        self.desktop.karaoke=!self.desktop.karaoke;self.lyrics_visible=self.desktop.karaoke;self.desktop.lyric_marker=None;
        if self.lyrics_visible{if let Some(id)=self.db.queue.current().map(str::to_owned){self.request(Job::Lyrics(id),json!({}));}}
    }
    fn seek_ui(&mut self,ui:&mut egui::Ui,width:f32){
        let mut pos=self.position();let total=self.current().and_then(|t|t.duration).filter(|d|d.is_finite()&&*d>0.).unwrap_or(0.);
        ui.horizontal(|ui|{
            subtitle(ui,&clock(pos));ui.spacing_mut().slider_width=(width-100.).max(60.);
            let enabled=total>0.&&self.player.as_ref().and_then(|p|p.buffer.as_ref()).is_some_and(Buffer::complete);
            let res=ui.add_enabled(enabled,egui::Slider::new(&mut pos,0.0..=total.max(0.001)).show_value(false));
            if res.drag_stopped()||res.clicked(){if let Some(s)=self.player.as_ref().and_then(|p|p.sink.as_ref()){let _=s.try_seek(Duration::from_secs_f64(pos.max(0.)));}}
            subtitle(ui,&format!("−{}",clock((total-pos).max(0.))));
        });
    }
    fn volume_ui(&mut self,ui:&mut egui::Ui,width:f32){
        ui.spacing_mut().slider_width=width;
        if ui.add(egui::Slider::new(&mut self.volume,0.0..=1.0).show_value(false)).changed(){if let Some(s)=self.player.as_ref().and_then(|p|p.sink.as_ref()){s.set_volume(self.volume);}}
    }
    fn header(&mut self,ctx:&egui::Context){
        egui::TopBottomPanel::top("desktop_header").exact_height(60.).frame(transparent(8)).show(ctx,|ui|{
            let r=ui.available_rect_before_wrap();let w=r.width();
            place(ui,Rect::from_min_size(r.min+egui::vec2(14.,0.),egui::vec2(150.,40.)),|ui|{
                if ui.add(egui::Button::new(RichText::new("Nightwell").size(21.).strong()).frame(false)).clicked(){self.open(Page::Home)}
            });
            let nav=Rect::from_center_size(r.center(),egui::vec2(164.,44.));
            ui.painter().rect_filled(nav,22.,Color32::from_white_alpha(7));
            place(ui,nav.shrink(2.),|ui|{ui.horizontal(|ui|{
                for (p,i,t) in [(Page::Home,Icon::Home,"Главная"),(Page::Search,Icon::Search,"Поиск"),(Page::Library,Icon::Library,"Медиатека")]{
                    let selected=if p==Page::Library{!matches!(self.page,Page::Home|Page::Search)}else{self.page==p};
                    if icon(ui,i,t,44.,selected,false).clicked(){self.open(p);}
                }
            });});
            place(ui,Rect::from_min_size(r.right_top()-egui::vec2(104.,0.),egui::vec2(104.,40.)),|ui|{ui.horizontal(|ui|{
                if icon(ui,Icon::User,"Профиль",40.,false,false).clicked(){self.desktop.pane=if self.desktop.pane==Some(Pane::Profile){None}else{Some(Pane::Profile)};}
                if w>=1040.{if icon(ui,Icon::Sidebar,"Боковая панель",40.,self.desktop.sidebar,false).clicked(){self.desktop.sidebar=!self.desktop.sidebar;}}
                else if icon(ui,Icon::Settings,"Настройки",40.,false,false).clicked(){self.desktop.pane=Some(Pane::Settings);}
            });});
        });
    }
    fn sidebar(&mut self,ctx:&egui::Context){
        if !self.desktop.sidebar||self.desktop.full||ctx.screen_rect().width()<1040.{return}
        egui::SidePanel::left("desktop_rail").exact_width(240.).resizable(false).frame(floating(12,6)).show(ctx,|ui|{
            heading(ui,"NIGHTWELL MUSIC",13.);ui.add_space(16.);subtitle(ui,"ОБЗОР");
            for (p,n) in [(Page::Home,"Главная"),(Page::Search,"Поиск"),(Page::Library,"Медиатека"),(Page::Likes,"Избранное"),(Page::Playlists,"Плейлисты"),(Page::Artists,"Исполнители"),(Page::History,"Недавно слушали")]{
                if ui.add_sized([ui.available_width(),38.],egui::Button::new(RichText::new(n).color(if self.page==p{WHITE}else{MUTED})).frame(false)).clicked(){self.open(p);}
            }
            ui.add_space(12.);
            if ui.button("Настройки").clicked(){self.desktop.pane=Some(Pane::Settings)}
            if ui.button("Профиль").clicked(){self.desktop.pane=Some(Pane::Profile)}
        });
    }
    fn mini(&mut self,ctx:&egui::Context){
        egui::TopBottomPanel::bottom("desktop_mini").exact_height(112.).frame(floating(10,6)).show(ctx,|ui|{
            let r=ui.available_rect_before_wrap();let w=r.width();let row=Rect::from_min_size(r.min,egui::vec2(w,52.));
            let left=Rect::from_min_size(row.min,egui::vec2((w/3.-15.).max(180.),52.));
            place(ui,left,|ui|{ui.horizontal(|ui|{
                if let Some(t)=self.current().cloned(){
                    if cover(self,ui,&t,46.,SMALL_COVER).clicked(){self.desktop.full=true;}
                    let text_width=(left.width()-112.).max(65.);
                    ui.allocate_ui_with_layout(egui::vec2(text_width,46.),egui::Layout::top_down(egui::Align::Min),|ui|{
                        if ui.add(egui::Label::new(RichText::new(format!("{}{}",t.title,if t.explicit==Some(true){"  E"}else{""})).size(15.).strong()).truncate().sense(Sense::click())).clicked(){self.desktop.full=true;}
                        label_line(ui,&t.artist,12.,MUTED);
                    });
                    if icon(ui,Icon::Heart,"Избранное",34.,self.db.likes.contains(&t.id),false).clicked(){self.current_like();}
                }else{subtitle(ui,"Выбери трек и начни слушать");}
            });});
            place(ui,Rect::from_center_size(row.center(),egui::vec2(170.,52.)),|ui|{ui.horizontal(|ui|{
                if icon(ui,Icon::Prev,"Предыдущий",42.,true,false).clicked(){self.previous();}
                if icon(ui,if self.paused(){Icon::Play}else{Icon::Pause},"Воспроизведение",48.,true,true).clicked(){self.toggle();}
                if icon(ui,Icon::Next,"Следующий",42.,true,false).clicked(){self.advance(false);}
            });});
            place(ui,Rect::from_min_size(row.right_top()-egui::vec2(218.,0.),egui::vec2(218.,52.)),|ui|{ui.horizontal(|ui|{
                if icon(ui,Icon::Music,"Текст песни",34.,self.lyrics_visible,false).clicked(){self.lyrics_toggle();}
                if icon(ui,Icon::Queue,"Очередь",34.,self.queue_visible,false).clicked(){self.queue_visible=!self.queue_visible;}
                self.volume_ui(ui,80.);
                subtitle(ui,&format!("{}%",(self.volume*100.) as u32));
            });});
            place(ui,Rect::from_min_size(r.min+egui::vec2(4.,54.),egui::vec2(w-8.,24.)),|ui|self.seek_ui(ui,w-12.));
        });
    }
    fn track_menu(&mut self,ui:&mut egui::Ui,t:&Track){
        ui.menu_button("···",|ui|{
            if ui.button("Играть следующим").clicked(){self.db.queue.insert(&t.id,true);ui.close_menu();}
            if ui.button("Добавить в очередь").clicked(){self.db.queue.insert(&t.id,false);ui.close_menu();}
            if ui.button("Открыть исполнителя").clicked(){self.open(Page::Artist(t.artist.clone()));ui.close_menu();}
            if ui.button(if self.db.likes.contains(&t.id){"Убрать из избранного"}else{"В избранное"}).clicked(){self.request(Job::Like(t.id.clone(),!self.db.likes.contains(&t.id)),json!({}));ui.close_menu();}
            ui.menu_button("Добавить в плейлист",|ui|{for p in self.db.lists.clone(){
                if ui.button(&p.name).clicked(){self.request(Job::Edit(p.id),json!({"add":true,"track":t.id}));ui.close_menu();}
            }});
            if let Page::Playlist(p)=self.page.clone(){if ui.button("Убрать из плейлиста").clicked(){self.request(Job::Edit(p),json!({"add":false,"track":t.id}));ui.close_menu();}}
        });
    }
    fn rows_desktop(&mut self,ui:&mut egui::Ui,ids:Vec<String>){
        if ids.is_empty(){subtitle(ui,"Здесь пока нет треков");return}
        egui::ScrollArea::vertical().id_salt("desktop_tracks").auto_shrink([false,false]).show_rows(ui,58.,ids.len(),|ui,range|{
            for index in range{
                let Some(t)=self.db.tracks.get(&ids[index]).cloned()else{ui.allocate_ui(egui::vec2(ui.available_width(),58.),|ui|{subtitle(ui,"Загрузка данных трека…");});continue};
                let active=self.db.queue.current()==Some(t.id.as_str());let w=ui.available_width();
                let row_rect=Rect::from_min_size(ui.next_widget_position(),egui::vec2(w,58.));
                let hovered=ui.rect_contains_pointer(row_rect);
                soft_hover(ui,row_rect,ui.id().with(("track-row",index,&t.id)),hovered,active);
                ui.allocate_ui_with_layout(egui::vec2(w,58.),egui::Layout::left_to_right(egui::Align::Center),|ui|{
                    let cover_clicked=cover(self,ui,&t,44.,SMALL_COVER).clicked();
                    let textw=(w-178.).max(70.);
                    let (r,hit)=ui.allocate_exact_size(egui::vec2(textw,50.),Sense::click());
                    
                    place(ui,r,|ui|{ui.vertical(|ui|{
                        ui.horizontal(|ui|{
                            if active{
                                let (r,_)=ui.allocate_exact_size(egui::vec2(14.,14.),Sense::hover());let time=ui.input(|i|i.time) as f32;
                                for j in 0..3{let h=if self.paused(){6.}else{4.+8.*((time*8.+j as f32*1.7).sin()+1.)*0.5};ui.painter().rect_filled(Rect::from_min_size(Pos2::new(r.left()+j as f32*4.,r.bottom()-h),egui::vec2(2.,h)),1.,WHITE);}
                            }
                            label_line(ui,&format!("{}{}",t.title,if t.explicit==Some(true){"  E"}else{""}),15.,WHITE);
                        });
                        label_line(ui,&t.artist,12.,MUTED);
                    });});
                    if cover_clicked||hit.clicked(){self.start_rows(&ids,index);}
                    label_line(ui,&duration(&t),12.,MUTED);
                    self.track_menu(ui,&t);
                });
            }
        });
    }
    fn home(&mut self,ui:&mut egui::Ui){
        egui::ScrollArea::vertical().id_salt("home").show(ui,|ui|{
            heading(ui,"Главная",34.);ui.add_space(18.);
            ui.horizontal(|ui|{
                ui.vertical(|ui|{subtitle(ui,"ТВОЯ МУЗЫКА");heading(ui,"Твой ритм",44.);ui.label(RichText::new("Музыка под твоё настроение").size(15.).color(MUTED));subtitle(ui,"•  ТВОЙ ПОТОК");});
                ui.add_space(24.);
                if icon(ui,if self.paused(){Icon::Play}else{Icon::Pause},"Твой ритм",64.,true,true).clicked(){self.toggle();}
                ui.menu_button("···",|ui|{
                    if ui.button("Новая подборка").clicked(){self.request(Job::Wave(self.db.wave_settings.clone()),json!({}));ui.close_menu();}
                    for i in 0..3{if ui.button(self.db.wave_settings.label(i)).clicked(){self.db.wave_settings.cycle(i);}}
                });
            });
            ui.add_space(30.);heading(ui,"Быстрый доступ",24.);
            let entries=[(Page::Likes,Icon::Heart,"Избранное"),(Page::Playlists,Icon::Library,"Плейлисты"),(Page::Artists,Icon::User,"Исполнители"),(Page::Daily,Icon::Music,"Подборки дня")];
            let cols=if ui.available_width()>=900.{4}else if ui.available_width()>=620.{3}else{2};
            egui::Grid::new("shortcuts").num_columns(cols).spacing(egui::vec2(12.,12.)).show(ui,|ui|{
                for (index,(p,i,label)) in entries.into_iter().enumerate(){
                    let width=((ui.available_width()-30.)/((cols-index%cols) as f32)).clamp(130.,240.);
                    let (r,hit)=ui.allocate_exact_size(egui::vec2(width,64.),Sense::click());
                    soft_hover(ui,r,hit.id,hit.hovered(),false);
                    icon_draw(ui.painter(),Rect::from_min_size(r.min+egui::vec2(12.,16.),Vec2::splat(28.)),i,WHITE);
                    ui.painter().text(r.left_center()+egui::vec2(54.,0.),Align2::LEFT_CENTER,label,FontId::proportional(15.),WHITE);
                    if hit.clicked(){self.open(p);}if (index+1)%cols==0{ui.end_row();}
                }
            });
            ui.add_space(26.);heading(ui,"Недавно слушали",24.);
            let ids:Vec<_>=self.db.history.iter().take(6).cloned().collect();
            if ids.is_empty(){subtitle(ui,"Здесь появится музыка, которую ты слушаешь.");}
            let size=((ui.available_width()-50.)/6.).clamp(112.,160.);
            ui.horizontal_wrapped(|ui|{for (index,id) in ids.iter().enumerate(){
                if let Some(t)=self.db.tracks.get(id).cloned(){ui.allocate_ui_with_layout(egui::vec2(size,size+48.),egui::Layout::top_down(egui::Align::Min),|ui|{
                    if cover(self,ui,&t,size,18.).clicked(){self.start_rows(&ids,index);}
                    label_line(ui,&t.title,14.,WHITE);label_line(ui,&t.artist,12.,MUTED);
                });}
            }});
        });
    }
    fn directory(&mut self,ui:&mut egui::Ui){
        heading(ui,"Плейлисты",34.);
        ui.horizontal(|ui|{
            ui.add(egui::TextEdit::singleline(&mut self.new_list).margin(egui::Margin::symmetric(12,8)).hint_text("Название нового плейлиста").desired_width(260.));
            if ui.button("Создать").clicked()&&!self.new_list.trim().is_empty(){self.request(Job::Create,json!({"name":self.new_list.trim()}));self.new_list.clear();}
        });
        egui::ScrollArea::vertical().show(ui,|ui|for p in self.db.lists.clone(){
            ui.horizontal(|ui|{
                if ui.add_sized([(ui.available_width()-48.).max(100.),46.],egui::Button::new(&p.name).frame(false)).clicked(){self.open(Page::Playlist(p.id.clone()));}
                ui.menu_button("···",|ui|{
                    if ui.button("Переименовать").clicked(){self.rename=Some((p.id.clone(),p.name.clone()));ui.close_menu();}
                    if ui.button("Удалить").clicked(){self.delete=Some(p.id.clone());ui.close_menu();}
                });
            });
        });
    }
    fn dialogs(&mut self,ctx:&egui::Context){
        if let Some(id)=self.desktop.remove_device.take(){
            let mut keep=true;egui::Window::new("Отключить устройство?").frame(modal()).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER,[0.,0.]).show(ctx,|ui|{
                ui.label("Потребуется повторный вход на этом устройстве.");ui.horizontal(|ui|{
                    if ui.button("Отключить").clicked(){
                        if self.db.session.devices["devices"].as_array().is_some_and(|rows|rows.iter().any(|d|nightwell_ios::api::removable_device(d)==Some(id.as_str()))){self.request(Job::RemoveDevice(id.clone()),json!({}));}
                        keep=false;
                    }
                    if ui.button("Отмена").clicked(){keep=false;}
                });
            });if keep{self.desktop.remove_device=Some(id);}
        }
        if let Some((id,mut name))=self.rename.take(){
            let mut keep=true;egui::Window::new("Переименовать плейлист").frame(modal()).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER,[0.,0.]).show(ctx,|ui|{
                ui.text_edit_singleline(&mut name);ui.horizontal(|ui|{
                    if ui.button("Сохранить").clicked()&&!name.trim().is_empty(){self.request(Job::Rename(id.clone()),json!({"name":name.trim()}));keep=false;}
                    if ui.button("Отмена").clicked(){keep=false;}
                });
            });if keep{self.rename=Some((id,name));}
        }
        if let Some(id)=self.delete.take(){
            let mut keep=true;egui::Window::new("Удалить плейлист?").frame(modal()).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER,[0.,0.]).show(ctx,|ui|{
                ui.label("Плейлист будет удалён из медиатеки.");ui.horizontal(|ui|{
                    if ui.button("Удалить").clicked(){self.request(Job::DeleteList(id.clone()),json!({}));self.open(Page::Playlists);keep=false;}
                    if ui.button("Отмена").clicked(){keep=false;}
                });
            });if keep{self.delete=Some(id);}
        }
    }
    fn portrait(&mut self,ui:&mut egui::Ui,name:&str,fallback:Option<&Track>,size:f32)->egui::Response{
        self.ensure_portrait(name);
        if let Some(url)=self.portraits.get(name).and_then(|v|v.clone()){
            let t=Track{id:format!("portrait:{name}"),title:name.to_owned(),cover_url:Some(url),..Default::default()};
            cover(self,ui,&t,size,size/2.)
        }else if let Some(t)=fallback{cover(self,ui,t,size,size/2.)}
        else{let (r,hit)=ui.allocate_exact_size(Vec2::splat(size),Sense::click());icon_draw(ui.painter(),r.shrink(size*0.25),Icon::User,MUTED);hit}
    }
    fn artists(&mut self,ui:&mut egui::Ui,ids:&[String]){
        let mut groups=std::collections::BTreeMap::<String,Option<Track>>::new();
        if self.page==Page::Artists{
            for name in &self.db.artists.names{groups.insert(name.clone(),None);}
        }
        for id in ids{if let Some(t)=self.db.tracks.get(id){for name in nightwell_ios::collections::performers(&t.artist){
            if self.page!=Page::Artists||self.db.artists.contains(&name){groups.insert(name,Some(t.clone()));}
        }}}
        if groups.is_empty()&&self.page==Page::Artists{subtitle(ui,"Добавляй любимых исполнителей на их страницах.");}
        let query=self.desktop.artist_filter.to_lowercase();ui.add(egui::TextEdit::singleline(&mut self.desktop.artist_filter).margin(egui::Margin::symmetric(12,8)).hint_text("Найти исполнителя").desired_width(300.));
        egui::ScrollArea::vertical().show(ui,|ui|{ui.horizontal_wrapped(|ui|for (name,t) in groups.into_iter().filter(|(n,_)|n.to_lowercase().contains(&query)).take(250){
            ui.allocate_ui_with_layout(egui::vec2(138.,174.),egui::Layout::top_down(egui::Align::Min),|ui|{
                if self.portrait(ui,&name,t.as_ref(),132.).clicked(){self.open(Page::Artist(name.clone()));}
                if ui.add(egui::Label::new(RichText::new(&name).size(14.)).truncate().sense(Sense::click())).clicked(){self.open(Page::Artist(name));}
            });
        });});
    }
    fn workspace(&mut self,ui:&mut egui::Ui){
        match self.page.clone(){
            Page::Home=>self.home(ui),
            Page::Library=>{
                subtitle(ui,"ТВОЯ МУЗЫКА");heading(ui,"Медиатека",34.);ui.add_space(14.);
                for (p,i,n) in [(Page::Likes,Icon::Heart,"Избранное"),(Page::Playlists,Icon::Library,"Плейлисты"),(Page::Artists,Icon::User,"Исполнители"),(Page::History,Icon::Music,"Недавно слушали"),(Page::Catalog,Icon::Music,"Все треки")]{
                    ui.horizontal(|ui|{if icon(ui,i,n,40.,true,false).clicked(){self.open(p.clone());}
                        if ui.add_sized([(ui.available_width()-32.).max(60.),42.],egui::Button::new(RichText::new(n).size(19.)).frame(false)).clicked(){self.open(p.clone());}
                        if icon(ui,Icon::Chevron,n,28.,false,false).clicked(){self.open(p);}
                    });
                }
            }
            Page::Playlists=>self.directory(ui),
            Page::Artists=>{heading(ui,"Любимые артисты",34.);let ids=self.db.catalog.clone();self.artists(ui,&ids);}
            Page::Artist(name)=>{
                let key=nightwell_ios::collections::key(&name);
                let mut ids=self.artist_tracks.get(&key).cloned().unwrap_or_default();
                let mut seen:std::collections::HashSet<_>=ids.iter().cloned().collect();
                for id in &self.db.catalog{if self.db.tracks.get(id).is_some_and(|t|nightwell_ios::collections::performers(&t.artist).iter().any(|a|nightwell_ios::collections::key(a)==key))&&seen.insert(id.clone()){ids.push(id.clone());}}
                ui.horizontal(|ui|{if icon(ui,Icon::Back,"Назад",36.,true,false).clicked(){self.open(Page::Artists);}
                    let fallback=ids.first().and_then(|id|self.db.tracks.get(id)).cloned();self.portrait(ui,&name,fallback.as_ref(),156.);
                    ui.vertical(|ui|{heading(ui,&name,32.);subtitle(ui,&format!("{} треков",ids.len()));ui.horizontal(|ui|{
                    if icon(ui,Icon::Heart,"Любимый исполнитель",40.,self.db.artists.contains(&name),false).clicked(){if self.db.artists.toggle(&name){self.sync_artists();}}
                    if icon(ui,Icon::Shuffle,"Перемешать",40.,true,false).clicked()&&!ids.is_empty(){self.db.queue.shuffle=true;self.start_rows(&ids,0);}
                    if icon(ui,Icon::Play,"Слушать всё",52.,true,true).clicked()&&!ids.is_empty(){self.start_rows(&ids,0);}
                    });});
                });ui.add_space(16.);heading(ui,"Все треки",20.);
                ui.add(egui::TextEdit::singleline(&mut self.desktop.artist_filter).hint_text("Найти трек исполнителя").desired_width(300.));
                let q=self.desktop.artist_filter.to_lowercase();if !q.is_empty(){ids.retain(|id|self.db.tracks.get(id).is_some_and(|t|t.title.to_lowercase().contains(&q)));}
                self.rows_desktop(ui,ids);
            }
            Page::Daily=>{
                heading(ui,"Подборки дня",34.);subtitle(ui,&self.db.daily.date);
                let rows:Vec<_>=self.db.daily.playlists.iter().map(|p|(p.id.clone(),p.name.clone(),p.ids.len(),p.saved_playlist_id.clone())).collect();
                if rows.is_empty(){subtitle(ui,"Нет доступных подборок");}
                for (id,name,count,saved) in rows{ui.horizontal(|ui|{
                    if ui.add(egui::Button::new(RichText::new(name).size(18.)).frame(false)).clicked(){self.open(Page::Selection(id.clone()));}
                    subtitle(ui,&format!("{count} треков"));
                    if ui.button(if saved.is_some(){"Убрать из медиатеки"}else{"Сохранить"}).clicked(){self.request(Job::SaveDaily(id,saved),json!({}));}
                });}
            }
            Page::Selection(id)=>{
                let item=self.db.daily.playlists.iter().find(|p|p.id==id).map(|p|(p.name.clone(),p.ids.clone(),p.saved_playlist_id.clone()));
                if let Some((name,ids,saved))=item{
                    ui.horizontal(|ui|{if icon(ui,Icon::Back,"Назад",36.,true,false).clicked(){self.open(Page::Daily);}heading(ui,&name,34.);});
                    if ui.button(if saved.is_some(){"Убрать из медиатеки"}else{"Сохранить подборку"}).clicked(){self.request(Job::SaveDaily(id,saved),json!({}));}
                    self.rows_desktop(ui,ids);
                }
            }
            Page::Devices=>self.devices(ui),
            page=>{
                let (title,mut ids)=match &page{
                    Page::Likes=>("Избранное".to_owned(),self.db.likes.clone()),Page::History=>("Недавно слушали".to_owned(),self.db.history.clone()),Page::Catalog=>("Все треки".to_owned(),self.db.catalog.clone()),
                    Page::Playlist(id)=>(self.db.lists.iter().find(|p|p.id==*id).map(|p|p.name.clone()).unwrap_or_else(||"Плейлист".into()),self.db.contents.get(id).cloned().unwrap_or_default()),
                    Page::Search=>("Поиск".to_owned(),self.results.clone()),_=>unreachable!()};
                subtitle(ui,if page==Page::Search{"НАХОДИ НОВОЕ"}else{"ТВОЯ МУЗЫКА"});heading(ui,&title,34.);
                if page==Page::Search{
                    ui.horizontal(|ui|{
                        let response=ui.add_sized([(ui.available_width()-40.).max(100.),44.],egui::TextEdit::singleline(&mut self.search).margin(egui::Margin::symmetric(14,10)).hint_text("Трек или исполнитель"));
                        if response.changed(){self.desktop.search_at=Some(std::time::Instant::now());}
                        if icon(ui,Icon::Close,"Очистить поиск",36.,false,false).clicked(){self.search.clear();self.pending_search.clear();self.results.clear();self.desktop.search_at=None;ids.clear();}
                    });
                    ui.horizontal(|ui|for (i,n) in ["Треки","Исполнители","Плейлисты"].into_iter().enumerate(){if ui.selectable_label(self.desktop.search_kind==i as u8,n).clicked(){self.desktop.search_kind=i as u8;}});
                    if self.desktop.search_at.is_some_and(|t|t.elapsed()>=Duration::from_millis(300)){
                        self.desktop.search_at=None;self.pending_search=self.search.trim().to_owned();self.results.clear();ids.clear();
                        if !self.pending_search.is_empty(){self.request(Job::Search(self.pending_search.clone()),json!({}));}
                    }
                    if self.desktop.search_kind==1{self.artists(ui,&ids);return}
                    if self.desktop.search_kind==2{
                        let q=self.search.to_lowercase();for p in self.db.lists.clone().into_iter().filter(|p|p.name.to_lowercase().contains(&q)){if ui.button(p.name).clicked(){self.open(Page::Playlist(p.id));}}return
                    }
                }
                ui.horizontal(|ui|{
                    subtitle(ui,&format!("{} треков",ids.len()));
                    use nightwell_ios::browse::Order;
                    let order=match page{Page::Likes=>&mut self.db.browse.likes_order,Page::Playlist(_)=>&mut self.db.browse.playlist_order,_=>return};
                    ui.menu_button("Сортировка",|ui|for (o,n) in [(Order::Original,"По порядку"),(Order::Title,"По названию"),(Order::Artist,"По исполнителю")]{if ui.selectable_label(*order==o,n).clicked(){*order=o;ui.close_menu();}});
                });
                use nightwell_ios::browse::Order;
                let order=match page{Page::Likes=>self.db.browse.likes_order,Page::Playlist(_)=>self.db.browse.playlist_order,_=>Order::Original};
                if order!=Order::Original{ids.sort_by_cached_key(|id|self.db.tracks.get(id).map(|t|if order==Order::Title{t.title.to_lowercase()}else{t.artist.to_lowercase()}).unwrap_or_default());}
                ui.add_space(8.);self.rows_desktop(ui,ids);
            }
        }
    }
    fn full_player(&mut self,ui:&mut egui::Ui){
        ui.horizontal(|ui|{
            if icon(ui,Icon::Back,"Свернуть плеер",40.,true,false).clicked(){self.desktop.full=false;self.lyrics_visible=false;}
            subtitle(ui,"СЕЙЧАС ИГРАЕТ");
        });
        let Some(t)=self.current().cloned()else{heading(ui,"Выбери трек",32.);return};
        let w=ui.available_width();let h=ui.available_height();
        let size=(w*0.43).min(h*0.82).clamp(190.,520.);
        ui.horizontal(|ui|{
            ui.allocate_ui_with_layout(egui::vec2(size+12.,h.max(size)),egui::Layout::top_down(egui::Align::Center),|ui|{
                ui.add_space(((h-size)/2.).max(0.));cover(self,ui,&t,size,LARGE_COVER);
            });
            ui.add_space(18.);
            ui.vertical(|ui|{
                if self.lyrics_visible{
                    heading(ui,if self.desktop.karaoke{"Караоке"}else{"Текст песни"},24.);
                    if let Some(l)=self.db.lyrics.get(&t.id){
                        let pos=self.position();let active=l.active(pos);let marker=active.map(|i|(t.id.clone(),i));let moved=self.desktop.lyric_marker!=marker;self.desktop.lyric_marker=marker;
                        egui::ScrollArea::vertical().max_height((h-180.).max(100.)).show(ui,|ui|{
                            if l.timed().is_empty(){ui.label(l.plain.as_deref().unwrap_or("Текст недоступен"));}
                            else{for (i,line) in l.timed().iter().enumerate(){
                                let response=if self.desktop.karaoke&&active==Some(i){
                                    let n=l.cues(i,t.duration.unwrap_or(0.)).highlighted(pos);
                                    let split=utf16_boundary(&line.text,n);
                                    let mut job=egui::text::LayoutJob::default();
                                    job.append(&line.text[..split],0.,egui::TextFormat{font_id:FontId::proportional(27.),color:WHITE,..Default::default()});
                                    job.append(&line.text[split..],0.,egui::TextFormat{font_id:FontId::proportional(27.),color:MUTED,..Default::default()});
                                    ui.label(job)
                                }else{ui.label(RichText::new(&line.text).size(24.).color(if active==Some(i){WHITE}else{MUTED}))};
                                if moved&&active==Some(i){response.scroll_to_me(Some(egui::Align::Center));}
                            }}
                        });
                    }else{subtitle(ui,"Загружаем текст…");}
                }else{
                    ui.add_space((h*0.17).max(12.));heading(ui,&format!("{}{}",t.title,if t.explicit==Some(true){"  E"}else{""}),32.);
                    if ui.add(egui::Label::new(RichText::new(&t.artist).size(16.).color(MUTED)).sense(Sense::click())).clicked(){self.open(Page::Artist(t.artist.clone()));}
                }
                ui.add_space(12.);self.seek_ui(ui,ui.available_width().min(460.));
                ui.horizontal(|ui|{
                    if icon(ui,Icon::Shuffle,"Перемешать",38.,self.db.queue.shuffle,false).clicked(){self.db.queue.cycle_shuffle();}
                    if icon(ui,Icon::Prev,"Предыдущий",48.,true,false).clicked(){self.previous();}
                    if icon(ui,if self.paused(){Icon::Play}else{Icon::Pause},"Воспроизведение",72.,true,true).clicked(){self.toggle();}
                    if icon(ui,Icon::Next,"Следующий",48.,true,false).clicked(){self.advance(false);}
                    if icon(ui,Icon::Repeat,"Повтор",38.,self.db.queue.repeat!=0,false).clicked(){self.db.queue.repeat=(self.db.queue.repeat+1)%3;}
                });
                ui.horizontal(|ui|{
                    if icon(ui,Icon::Heart,"Избранное",36.,self.db.likes.contains(&t.id),false).clicked(){self.current_like();}
                    if icon(ui,Icon::Music,"Текст",36.,self.lyrics_visible,false).clicked(){self.lyrics_toggle();}
                    if ui.selectable_label(self.desktop.karaoke,"Караоке").clicked(){self.karaoke_toggle();}
                    if icon(ui,Icon::Queue,"Очередь",36.,self.queue_visible,false).clicked(){self.queue_visible=!self.queue_visible;}
                    self.volume_ui(ui,100.);
                });
            });
        });
    }
    fn queue(&mut self,ctx:&egui::Context){
        if !self.queue_visible{return}
        egui::SidePanel::right("desktop_queue").default_width(280.).width_range(240.0..=360.).frame(floating(12,6)).show(ctx,|ui|{
            ui.horizontal(|ui|{heading(ui,"Очередь",22.);if icon(ui,Icon::Close,"Закрыть",30.,false,false).clicked(){self.queue_visible=false;}});
            let ids=self.db.queue.ids.clone();
            egui::ScrollArea::vertical().show_rows(ui,50.,ids.len().saturating_sub(self.db.queue.index),|ui,range|{
                for i in range.map(|i|i+self.db.queue.index).collect::<Vec<_>>(){
                    let Some(t)=ids.get(i).and_then(|id|self.db.tracks.get(id)).cloned()else{continue};
                    ui.horizontal(|ui|{
                        let clicked=cover(self,ui,&t,40.,SMALL_COVER).clicked();let mut clicked=clicked;
                        ui.allocate_ui_with_layout(egui::vec2((ui.available_width()-28.).max(50.),45.),egui::Layout::top_down(egui::Align::Min),|ui|{
                            clicked|=ui.add(egui::Label::new(RichText::new(&t.title).color(if i==self.db.queue.index{WHITE}else{MUTED})).truncate().sense(Sense::click())).clicked();label_line(ui,&t.artist,11.,MUTED);
                        });
                        if clicked{self.db.queue.select(i);self.start();}
                        if i>self.db.queue.index&&icon(ui,Icon::Close,"Удалить из очереди",24.,false,false).clicked(){self.db.queue.remove(i);}
                    });
                }
            });
        });
    }
    fn devices(&mut self,ui:&mut egui::Ui){
        ui.horizontal(|ui|{if icon(ui,Icon::Back,"Назад",36.,true,false).clicked(){self.desktop.pane=Some(Pane::Profile);self.page=Page::Library;}heading(ui,"Устройства",34.);});
        if ui.button("Обновить").clicked(){self.request(Job::Devices,json!({}));}
        let rows=self.db.session.devices["devices"].as_array().cloned().unwrap_or_default();
        for d in rows{
            ui.horizontal(|ui|{
                ui.vertical(|ui|{heading(ui,d["name"].as_str().unwrap_or("Устройство"),18.);subtitle(ui,d["platform"].as_str().unwrap_or(""));if d["current"]==true{subtitle(ui,"Это устройство");}});
                if let Some(id)=nightwell_ios::api::removable_device(&d){if ui.button("Отключить").clicked(){self.desktop.remove_device=Some(id.to_owned());}}
            });
        }
    }
    fn pane(&mut self,ui:&mut egui::Ui,pane:Pane){
        ui.horizontal(|ui|{if icon(ui,Icon::Back,"Назад",36.,true,false).clicked(){self.desktop.pane=None;}heading(ui,if pane==Pane::Profile{"Профиль"}else{"Настройки"},34.);});
        if pane==Pane::Profile{
            subtitle(ui,"Аккаунт Nightwell Music");
            heading(ui,if self.db.nickname.is_empty(){"Твой профиль"}else{&self.db.nickname},28.);
            if ui.button("Изменить имя").clicked(){self.desktop.nickname_edit=Some(self.db.nickname.clone());}
            if let Some(mut name)=self.desktop.nickname_edit.take(){
                ui.text_edit_singleline(&mut name);if ui.button("Сохранить").clicked()&&!name.trim().is_empty(){self.request(Job::Nickname,json!({"nickname":name.trim()}));}
                else if !ui.button("Отмена").clicked(){self.desktop.nickname_edit=Some(name);}
            }
            if ui.button("Устройства").clicked(){self.open(Page::Devices);}
            if ui.button("Обновить медиатеку").clicked(){self.hydrating.clear();self.send(Command::Refresh);}
            if ui.button("Настройки").clicked(){self.desktop.pane=Some(Pane::Settings);}
            if ui.button("Выйти из аккаунта").clicked(){self.send(Command::Logout);}
        }else{
            heading(ui,"Оформление",22.);ui.horizontal(|ui|{
                if ui.selectable_label(!self.desktop.terminal&&!self.desktop.monochrome,"Nightwell").clicked(){self.desktop.terminal=false;self.desktop.monochrome=false;}
                if ui.selectable_label(self.desktop.monochrome&&!self.desktop.terminal,"Чёрно-белая").clicked(){self.desktop.monochrome=true;self.desktop.terminal=false;}
                if ui.selectable_label(self.desktop.terminal,"Терминал").clicked(){self.desktop.terminal=true;}
            });
            if self.desktop.terminal{ui.horizontal(|ui|{ui.label("Цвет кода");ui.color_edit_button_srgba(&mut self.desktop.terminal_color);});}
            ui.checkbox(&mut self.desktop.motion,"Плавные анимации");
            heading(ui,"Воспроизведение",22.);ui.horizontal(|ui|{ui.label("Громкость");self.volume_ui(ui,180.);});
            if ui.button("Перемешивание").clicked(){self.db.queue.cycle_shuffle();}
            if ui.button("Профиль").clicked(){self.desktop.pane=Some(Pane::Profile);}
        }
    }
}
impl eframe::App for App{
    fn update(&mut self,ctx:&egui::Context,_:&mut eframe::Frame){
        self.events();self.art.upload(ctx);
        self.desktop.target=self.db.queue.current().and_then(|id|self.art.palette(id)).unwrap_or(DEFAULT);
        background(ctx,&mut self.desktop);
        if ctx.input(|i|i.key_pressed(egui::Key::Escape)){
            if self.desktop.pane.is_some(){self.desktop.pane=None;}else if self.desktop.full{self.desktop.full=false;self.lyrics_visible=false;}else if self.queue_visible{self.queue_visible=false;}
        }
        ctx.request_repaint_after(Duration::from_millis(if self.paused(){100}else{32}));
        if self.account.is_empty(){
            egui::CentralPanel::default().frame(transparent(28)).show(ctx,|ui|{
                ui.vertical_centered(|ui|{ui.add_space((ui.available_height()*0.24).max(20.));ui.set_max_width(360.);self.login(ui);if !self.status.is_empty(){subtitle(ui,&self.status);}});
            });return
        }
        if !self.desktop.full{self.header(ctx);self.mini(ctx);}
        self.sidebar(ctx);self.queue(ctx);
        egui::CentralPanel::default().frame(transparent(28)).show(ctx,|ui|{
            let key=format!("{:?}:{}:{}",std::mem::discriminant(&self.page),self.desktop.full,self.desktop.pane.is_some());
            if key!=self.desktop.page_key{self.desktop.page_key=key;self.desktop.reveal=0.;}
            self.desktop.reveal=(self.desktop.reveal+ctx.input(|i|i.stable_dt)*5.).min(1.);
            if self.desktop.motion{ui.set_opacity(0.65+0.35*self.desktop.reveal);}
            if !self.status.is_empty(){subtitle(ui,&self.status);}
            if let Some(pane)=self.desktop.pane{self.pane(ui,pane);}
            else if self.desktop.full{self.full_player(ui);}
            else{self.workspace(ui);}
        });
        self.dialogs(ctx);
    }
}
