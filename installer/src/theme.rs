//! Visual primitives for the Nightwell desktop installer. No network or signing logic.
use eframe::egui::{self, Align, Color32, CornerRadius, FontId, Layout, Margin, RichText, Stroke, StrokeKind, Vec2};

pub const BG: Color32 = Color32::from_rgb(12, 12, 15);
pub const CARD: Color32 = Color32::from_rgb(23, 23, 29);
pub const INPUT: Color32 = Color32::from_rgb(17, 17, 22);
pub const EDGE: Color32 = Color32::from_rgb(44, 44, 53);
pub const TEXT: Color32 = Color32::from_rgb(242, 240, 246);
pub const MUTED: Color32 = Color32::from_rgb(167, 164, 178);
pub const DIM: Color32 = Color32::from_rgb(122, 120, 139);
pub const ACCENT: Color32 = Color32::from_rgb(226, 221, 246);
pub const INK: Color32 = Color32::from_rgb(23, 20, 33);
pub const OK: Color32 = Color32::from_rgb(153, 223, 185);
pub const WARN: Color32 = Color32::from_rgb(250, 184, 159);
pub const ERROR: Color32 = Color32::from_rgb(255, 166, 164);

pub fn configure(ctx: &egui::Context) {
    let mut s = (*ctx.style()).clone();
    s.visuals = egui::Visuals::dark();
    s.visuals.panel_fill = BG;
    s.visuals.window_fill = CARD;
    s.visuals.extreme_bg_color = INPUT;
    s.visuals.faint_bg_color = CARD;
    s.visuals.override_text_color = Some(TEXT);
    s.visuals.selection.bg_fill = Color32::from_rgb(80, 68, 113);
    s.visuals.selection.stroke = Stroke::new(1.0, ACCENT);
    s.visuals.hyperlink_color = ACCENT;
    s.visuals.warn_fg_color = WARN;
    s.visuals.error_fg_color = ERROR;
    s.visuals.widgets.noninteractive.bg_fill = CARD;
    s.visuals.widgets.noninteractive.weak_bg_fill = CARD;
    s.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, EDGE);
    s.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, MUTED);
    for (w, fill, border) in [
        (&mut s.visuals.widgets.inactive, Color32::from_rgb(32,32,40), EDGE),
        (&mut s.visuals.widgets.hovered, Color32::from_rgb(43,42,53), Color32::from_rgb(77,72,93)),
        (&mut s.visuals.widgets.active, Color32::from_rgb(55,51,70), ACCENT),
        (&mut s.visuals.widgets.open, Color32::from_rgb(43,42,53), EDGE),
    ] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.bg_stroke = Stroke::new(1.0, border);
        w.fg_stroke = Stroke::new(1.0, TEXT);
        w.corner_radius = CornerRadius::same(11);
        w.expansion = 0.0;
    }
    s.visuals.widgets.noninteractive.corner_radius = CornerRadius::same(11);
    s.text_styles.insert(egui::TextStyle::Small, FontId::proportional(12.0));
    s.text_styles.insert(egui::TextStyle::Body, FontId::proportional(14.0));
    s.text_styles.insert(egui::TextStyle::Button, FontId::proportional(14.0));
    s.text_styles.insert(egui::TextStyle::Heading, FontId::proportional(22.0));
    s.spacing.item_spacing = Vec2::new(8.0, 7.0);
    s.spacing.button_padding = Vec2::new(13.0, 10.0);
    s.spacing.interact_size.y = 28.0;
    s.spacing.indent = 14.0;
    ctx.set_style(s);
}

/// Low-contrast ambient highlight. The mesh contains no assets and is DPI-independent.
pub fn backdrop(ui: &egui::Ui) {
    let rect = ui.max_rect();
    if rect.width() <= 0.0 || rect.height() <= 0.0 || !rect.is_finite() { return; }
    let nx = 18usize;
    let ny = 22usize;
    let mut mesh = egui::Mesh::default();
    for y in 0..=ny {
        for x in 0..=nx {
            let u = x as f32 / nx as f32;
            let v = y as f32 / ny as f32;
            let d = ((u-0.44)/0.70).powi(2) + ((v-0.02)/0.44).powi(2);
            let glow = (-d*2.7).exp();
            let side = (-(((u-0.96)/0.45).powi(2)+((v-0.60)/0.48).powi(2))*3.2).exp();
            let color = Color32::from_rgb((12.0+15.0*glow+3.0*side) as u8,
                                          (12.0+11.0*glow+3.0*side) as u8,
                                          (15.0+23.0*glow+7.0*side) as u8);
            mesh.colored_vertex(egui::pos2(rect.left()+rect.width()*u,rect.top()+rect.height()*v),color);
        }
    }
    for y in 0..ny {
        for x in 0..nx {
            let a=(y*(nx+1)+x) as u32;
            let b=a+(nx+1) as u32;
            mesh.add_triangle(a,a+1,b);
            mesh.add_triangle(a+1,b+1,b);
        }
    }
    ui.painter().add(egui::Shape::mesh(mesh));
}

pub fn card<R>(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui)->R) -> R {
    let width=ui.available_width();
    egui::Frame::new().fill(CARD).stroke(Stroke::new(1.0,EDGE)).corner_radius(18)
        .inner_margin(Margin::same(15)).show(ui, |ui| {
            ui.set_min_width((width-32.0).max(0.0));
            content(ui)
        }).inner
}

pub fn message<R>(ui: &mut egui::Ui, accent: Color32, content: impl FnOnce(&mut egui::Ui)->R) -> R {
    let width=ui.available_width();
    let fill=Color32::from_rgb((accent.r() as f32*0.075+22.0) as u8,
        (accent.g() as f32*0.075+22.0) as u8,(accent.b() as f32*0.075+26.0) as u8);
    egui::Frame::new().fill(fill).corner_radius(12).inner_margin(Margin::same(12)).show(ui,|ui|{
        ui.set_min_width((width-24.0).max(0.0));
        content(ui)
    }).inner
}

pub fn heading(ui: &mut egui::Ui, text: &str) { ui.label(RichText::new(text).size(17.0).strong().color(TEXT)); }
pub fn body(ui: &mut egui::Ui, text: impl Into<String>) { ui.add(egui::Label::new(RichText::new(text.into()).size(14.0).color(TEXT)).wrap()); }
pub fn muted(ui: &mut egui::Ui, text: impl Into<String>) { ui.add(egui::Label::new(RichText::new(text.into()).size(12.5).color(MUTED)).wrap()); }
pub fn field_label(ui: &mut egui::Ui, text: &str) { ui.label(RichText::new(text).size(12.5).color(MUTED).strong()); }

pub fn field(ui: &mut egui::Ui, edit: egui::TextEdit<'_>) -> egui::Response {
    let w=ui.available_width();
    ui.add_sized([w,43.0], edit.margin(Margin::symmetric(12,10)))
}

pub fn primary(ui: &mut egui::Ui, text: &str, enabled: bool) -> bool {
    let fill = if enabled { ACCENT } else { Color32::from_rgb(44,43,53) };
    let color = if enabled { INK } else { DIM };
    let width=ui.available_width();
    ui.vertical_centered(|ui|ui.add_enabled(enabled, egui::Button::new(RichText::new(text).size(15.5).strong().color(color))
        .fill(fill).stroke(Stroke::NONE).corner_radius(13).min_size(Vec2::new(width,48.0))).clicked()).inner
}

pub fn secondary(ui: &mut egui::Ui, text: &str) -> bool {
    let width=ui.available_width();
    ui.vertical_centered(|ui|ui.add(egui::Button::new(RichText::new(text).size(13.5)).corner_radius(11)
        .min_size(Vec2::new(width,38.0))).clicked()).inner
}

pub fn danger(ui: &mut egui::Ui, text: &str, enabled: bool) -> bool {
    ui.add_enabled(enabled,egui::Button::new(RichText::new(text).size(13.5).color(if enabled {ERROR}else{DIM}))
        .fill(if enabled {Color32::from_rgb(54,34,41)}else{INPUT}).corner_radius(11)
        .min_size(Vec2::new(ui.available_width(),42.0))).clicked()
}

pub fn logo(ui: &mut egui::Ui, size:f32) {
    let (r,_)=ui.allocate_exact_size(Vec2::splat(size),egui::Sense::hover());
    let p=ui.painter();
    p.rect_filled(r.expand(3.0),18.0,Color32::from_rgba_unmultiplied(205,190,255,15));
    p.rect_filled(r,15.0,ACCENT);
    p.rect_stroke(r,15.0,Stroke::new(1.0,Color32::from_rgb(250,249,255)),StrokeKind::Inside);
    let c=r.center();
    let k=size/52.0;
    let pts=[(-13.,11.),(-13.,-11.),(4.,11.),(4.,-11.),(13.,-11.)];
    p.add(egui::Shape::line(pts.iter().map(|(x,y)| c+Vec2::new(x*k,y*k)).collect(),Stroke::new(3.1*k,INK)));
}

/// Native window icon (same original monogram, rasterized at 4x for antialiasing).
pub fn window_icon() -> egui::IconData {
    let size=64u32;
    let mut rgba=Vec::with_capacity((size*size*4) as usize);
    let lines=[((-13.,11.),(-13.,-11.)),((-13.,-11.),(4.,11.)),((4.,11.),(4.,-11.)),((4.,-11.),(13.,-11.))];
    for y in 0..size {for x in 0..size {
        let mut a=0.;let mut rr=0.;let mut gg=0.;let mut bb=0.;
        for sy in 0..4 {for sx in 0..4 {
            let px=(x as f32+(sx as f32+0.5)/4.0)-32.0;
            let py=(y as f32+(sy as f32+0.5)/4.0)-32.0;
            let qx=(px.abs()-17.0).max(0.0);let qy=(py.abs()-17.0).max(0.0);
            if qx*qx+qy*qy>13.0*13.0 {continue;}
            let p=Vec2::new(px/1.12,py/1.12);
            let mut ink=false;
            for &((ax,ay),(bx,by)) in &lines {
                let a=Vec2::new(ax,ay);let d=Vec2::new(bx-ax,by-ay);
                let t=((p-a).dot(d)/d.length_sq()).clamp(0.0,1.0);
                if (p-a-d*t).length_sq()<1.65*1.65 {ink=true;break;}
            }
            let color=if ink{INK}else{ACCENT};a+=1.0;rr+=color.r() as f32;gg+=color.g() as f32;bb+=color.b() as f32;
        }}
        if a==0.0 {rgba.extend_from_slice(&[0,0,0,0]);}
        else {rgba.extend_from_slice(&[(rr/a) as u8,(gg/a) as u8,(bb/a) as u8,(a/16.0*255.0) as u8]);}
    }}
    egui::IconData { rgba, width:size, height:size }
}

pub fn result_icon(ui: &mut egui::Ui, success:bool) {
    let (r,_)=ui.allocate_exact_size(Vec2::splat(72.0),egui::Sense::hover());
    let c=r.center();let p=ui.painter();let color=if success{OK}else{ERROR};
    p.circle_filled(c,34.0,Color32::from_rgba_unmultiplied(color.r(),color.g(),color.b(),20));
    p.circle_stroke(c,33.0,Stroke::new(1.0,Color32::from_rgba_unmultiplied(color.r(),color.g(),color.b(),65)));
    if success {
        p.add(egui::Shape::line(vec![c+egui::vec2(-13.,0.),c+egui::vec2(-4.,9.),c+egui::vec2(15.,-11.)],Stroke::new(3.0,color)));
    } else {
        p.line_segment([c+egui::vec2(0.,-13.),c+egui::vec2(0.,3.)],Stroke::new(3.6,color));
        p.circle_filled(c+egui::vec2(0.,12.),2.1,color);
    }
}

pub fn adaptive_column(ui:&mut egui::Ui, content:impl FnOnce(&mut egui::Ui)) {
    let width=(ui.available_width()-40.0).max(120.0).min(510.0);
    ui.vertical_centered(|ui|{
        ui.allocate_ui_with_layout(Vec2::new(width,0.0),Layout::top_down(Align::Min),|ui|{
            ui.set_width(width);
            content(ui);
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn icon_is_valid_rgba() {
        let icon=window_icon();
        assert_eq!(icon.rgba.len(),(icon.width*icon.height*4) as usize);
        assert_eq!(icon.rgba[3],0);
        assert_eq!(icon.rgba[((32*64+32)*4+3) as usize],255);
    }
}
