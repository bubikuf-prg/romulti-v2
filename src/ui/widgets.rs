//! Кастомные виджеты: тогл, слайдер, сегмент-контрол, кнопки, точки статуса.
//! Анимации — через ctx.animate_value_with_time (плавные переходы).

use egui::{Color32, Ui};

use crate::ui::theme::ThemeColors;

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    Color32::from_rgb(
        (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t) as u8,
        (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t) as u8,
        (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t) as u8,
    )
}

/// Переключатель с анимированной ручкой. Возвращает true, если значение изменилось.
pub fn toggle(ui: &mut Ui, id: &str, value: &mut bool, accent: Color32) -> bool {
    let size = egui::vec2(46.0, 26.0);
    let resp = ui.allocate_response(size, egui::Sense::click());
    let rect = resp.rect;
    let t = ui.ctx().animate_value_with_time(
        egui::Id::new(id),
        if *value { 1.0 } else { 0.0 },
        0.18,
    );
    let mut changed = false;
    if resp.clicked() {
        *value = !*value;
        changed = true;
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let painter = ui.painter();
    let bg = lerp_color(Color32::from_rgb(60, 64, 78), accent, t);
    painter.rect_filled(rect, egui::CornerRadius::same(13), bg);
    let knob_x = rect.left() + 13.0 + t * (rect.width() - 26.0);
    painter.circle_filled(egui::pos2(knob_x, rect.center().y), 10.0, Color32::WHITE);
    changed
}

/// Слайдер с перетаскиванием. Возвращает true, если значение изменилось.
pub fn slider(ui: &mut Ui, value: &mut f32, min: f32, max: f32, accent: Color32, track: Color32) -> bool {
    let width = ui.available_width().max(140.0);
    let size = egui::vec2(width, 26.0);
    let resp = ui.allocate_response(size, egui::Sense::click_and_drag());
    let rect = resp.rect;
    let mut changed = false;
    if resp.dragged() || resp.clicked() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let t = ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
            let new = min + t * (max - min);
            if (new - *value).abs() > 0.001 {
                *value = new;
                changed = true;
            }
        }
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let track_y = rect.center().y;
    let track_rect = egui::Rect::from_min_size(
        egui::pos2(rect.left(), track_y - 2.0),
        egui::vec2(rect.width(), 4.0),
    );
    let painter = ui.painter();
    painter.rect_filled(track_rect, egui::CornerRadius::same(2), track);
    let t = ((*value - min) / (max - min)).clamp(0.0, 1.0);
    let fill_rect = egui::Rect::from_min_size(track_rect.min, egui::vec2(track_rect.width() * t, 4.0));
    painter.rect_filled(fill_rect, egui::CornerRadius::same(2), accent);
    let knob_x = rect.left() + rect.width() * t;
    painter.circle_filled(egui::pos2(knob_x, track_y), 9.0, Color32::WHITE);
    painter.circle_stroke(egui::pos2(knob_x, track_y), 9.0, egui::Stroke::new(2.0, accent));
    changed
}

/// Сегмент-контрол: ряд кнопок, активная подсвечена акцентом.
pub fn segmented(
    ui: &mut Ui,
    options: &[&str],
    selected: usize,
    colors: &ThemeColors,
) -> Option<usize> {
    let mut result = None;
    ui.horizontal(|ui| {
        for (i, opt) in options.iter().enumerate() {
            let active = i == selected;
            let text_color = if active {
                Color32::WHITE
            } else {
                colors.muted
            };
            let btn = egui::Button::new(egui::RichText::new(*opt).color(text_color))
                .fill(if active {
                    colors.accent
                } else {
                    colors.card_bg
                })
                .corner_radius(egui::CornerRadius::same(8))
                .min_size(egui::vec2(0.0, 30.0));
            if ui.add(btn).clicked() {
                result = Some(i);
            }
        }
    });
    result
}

/// Точка статуса с пульсацией (pulse: 0..1 — фаза).
pub fn status_dot(ui: &mut Ui, color: Color32, pulse: f32) {
    let resp = ui.allocate_response(egui::vec2(12.0, 12.0), egui::Sense::hover());
    let rect = resp.rect;
    let c = rect.center();
    let r = 4.0 + pulse * 1.5;
    ui.painter().circle_filled(c, r, color);
}

pub fn primary_button(ui: &mut Ui, text: &str, accent: Color32, enabled: bool) -> bool {
    let btn = egui::Button::new(
        egui::RichText::new(text)
            .color(Color32::WHITE)
            .strong(),
    )
    .fill(accent)
    .corner_radius(egui::CornerRadius::same(10))
    .min_size(egui::vec2(0.0, 34.0));
    ui.add_enabled(enabled, btn).clicked()
}

pub fn ghost_button(ui: &mut Ui, text: &str, colors: &ThemeColors, enabled: bool) -> bool {
    let btn = egui::Button::new(egui::RichText::new(text).color(colors.text))
        .fill(colors.card_bg)
        .corner_radius(egui::CornerRadius::same(10))
        .min_size(egui::vec2(0.0, 34.0));
    ui.add_enabled(enabled, btn).clicked()
}

pub fn danger_button(ui: &mut Ui, text: &str, colors: &ThemeColors, enabled: bool) -> bool {
    let btn = egui::Button::new(
        egui::RichText::new(text)
            .color(Color32::WHITE)
            .strong(),
    )
    .fill(colors.danger)
    .corner_radius(egui::CornerRadius::same(10))
    .min_size(egui::vec2(0.0, 34.0));
    ui.add_enabled(enabled, btn).clicked()
}

pub fn section_title(ui: &mut Ui, text: &str, colors: &ThemeColors) {
    ui.add_space(20.0);
    ui.label(
        egui::RichText::new(text.to_uppercase())
            .size(11.0)
            .color(colors.muted)
            .strong(),
    );
    ui.add_space(8.0);
}

pub fn hint_text(ui: &mut Ui, text: &str, colors: &ThemeColors) {
    ui.label(egui::RichText::new(text).size(12.0).color(colors.muted));
}
