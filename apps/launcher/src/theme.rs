use eframe::egui::{self, Color32, Margin, RichText, Rounding, Stroke, Vec2};

pub const BG_MAIN: Color32 = Color32::from_rgb(8, 9, 12);
pub const BG_SIDEBAR: Color32 = Color32::from_rgb(12, 13, 18);
pub const BG_CARD: Color32 = Color32::from_rgb(17, 18, 24);
pub const BG_CTRL: Color32 = Color32::from_rgb(24, 25, 33);
pub const LINE: Color32 = Color32::from_rgb(54, 20, 26);
pub const ORANGE: Color32 = Color32::from_rgb(136, 8, 8);
pub const BLOOD_EDGE: Color32 = Color32::from_rgb(209, 0, 28);
pub const ORANGE_DIM: Color32 = Color32::from_rgb(46, 8, 12);
pub const SEL_BG: Color32 = Color32::from_rgb(136, 8, 8);
pub const TEXT_HI: Color32 = Color32::from_rgb(246, 242, 243);
pub const TEXT_LO: Color32 = Color32::from_rgb(165, 155, 160);
pub const GREEN: Color32 = Color32::from_rgb(34, 197, 94);
pub const RED: Color32 = Color32::from_rgb(209, 0, 28);
pub const CYAN: Color32 = Color32::from_rgb(209, 0, 28);

pub fn apply_svicide_theme(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(10.0, 8.0);
    style.spacing.button_padding = Vec2::new(11.0, 6.0);

    let mut v = egui::Visuals::dark();
    v.window_fill = BG_MAIN;
    v.panel_fill = BG_MAIN;
    v.extreme_bg_color = BG_CTRL;
    v.faint_bg_color = BG_CARD;
    v.widgets.noninteractive.bg_fill = BG_MAIN;
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_HI);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, LINE);
    v.widgets.inactive.bg_fill = BG_CTRL;
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_HI);
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, LINE);
    v.widgets.inactive.rounding = Rounding::same(6.0);
    v.widgets.hovered.bg_fill = Color32::from_rgb(34, 14, 18);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT_HI);
    v.widgets.hovered.bg_stroke = Stroke::new(1.2_f32, BLOOD_EDGE);
    v.widgets.hovered.rounding = Rounding::same(6.0);
    v.widgets.active.bg_fill = ORANGE;
    v.widgets.active.fg_stroke = Stroke::new(1.0_f32, TEXT_HI);
    v.widgets.active.bg_stroke = Stroke::new(1.2_f32, BLOOD_EDGE);
    v.widgets.active.rounding = Rounding::same(6.0);
    v.selection.bg_fill = SEL_BG;
    v.selection.stroke = Stroke::new(1.0_f32, BLOOD_EDGE);

    style.visuals = v;
    ctx.set_style(style);
}

pub fn card_frame() -> egui::Frame {
    egui::Frame::none()
        .fill(BG_CARD)
        .stroke(Stroke::new(1.0_f32, LINE))
        .rounding(Rounding::same(8.0))
        .inner_margin(Margin::same(18.0))
}

pub fn status_chip(ui: &mut egui::Ui, label: &str, color: Color32) {
    egui::Frame::none()
        .fill(Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 32))
        .stroke(Stroke::new(1.0_f32, BLOOD_EDGE))
        .rounding(Rounding::same(4.0))
        .inner_margin(Margin::symmetric(7.0, 2.0))
        .show(ui, |ui| {
            ui.label(RichText::new(label).size(10.5).strong().color(color));
        });
}

pub fn pill_badge(ui: &mut egui::Ui, count: usize) {
    if count == 0 {
        return;
    }
    status_chip(ui, &count.to_string(), BLOOD_EDGE);
}

pub fn callout_banner(ui: &mut egui::Ui, title: &str, body: &str) {
    egui::Frame::none()
        .fill(ORANGE_DIM)
        .stroke(Stroke::new(1.0_f32, BLOOD_EDGE))
        .rounding(Rounding::same(6.0))
        .inner_margin(Margin::symmetric(12.0, 9.0))
        .show(ui, |ui| {
            ui.label(RichText::new(title).strong().size(12.5).color(TEXT_HI));
            if !body.is_empty() {
                ui.label(RichText::new(body).size(11.5).color(TEXT_LO));
            }
        });
}

pub fn toggle_pill(ui: &mut egui::Ui, value: &mut bool, off_label: &str, on_label: &str) {
    let (bg, border_col, txt, label) = if *value {
        (ORANGE, BLOOD_EDGE, TEXT_HI, on_label)
    } else {
        (BG_CTRL, Color32::from_rgb(58, 32, 36), TEXT_LO, off_label)
    };
    let resp = ui.add(
        egui::Button::new(RichText::new(label).size(11.5).strong().color(txt))
            .fill(bg)
            .stroke(Stroke::new(1.0_f32, border_col))
            .rounding(Rounding::same(5.0)),
    );
    if resp.clicked() {
        *value = !*value;
    }
}

pub fn option_row<R>(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: &str,
    modified: bool,
    badge: Option<(&str, Color32)>,
    add_control: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let frame_bg = if modified { ORANGE_DIM } else { BG_CTRL };
    let border = if modified {
        Stroke::new(1.0_f32, BLOOD_EDGE)
    } else {
        Stroke::new(1.0_f32, LINE)
    };
    let mut out = None;
    egui::Frame::none()
        .fill(frame_bg)
        .stroke(border)
        .rounding(Rounding::same(6.0))
        .inner_margin(Margin::symmetric(14.0, 11.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_max_width((ui.available_width() - 320.0).max(200.0));
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(title).strong().size(13.0).color(TEXT_HI));
                        if modified {
                            status_chip(ui, "MOD", BLOOD_EDGE);
                        }
                        if let Some((b_text, b_col)) = badge {
                            status_chip(ui, b_text, b_col);
                        }
                    });
                    if !subtitle.is_empty() {
                        ui.label(RichText::new(subtitle).size(11.5).color(TEXT_LO));
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    out = Some(add_control(ui));
                });
            });
        });
    out.unwrap()
}
