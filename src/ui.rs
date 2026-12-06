//! Small immediate-mode UI kit used by the HUD and the world menu.

use macroquad::prelude::*;

pub const PANEL_BG: Color = Color::new(0.045, 0.058, 0.072, 0.95);
pub const PANEL_EDGE: Color = Color::new(0.78, 0.67, 0.43, 0.55);
pub const TEXT: Color = Color::new(0.90, 0.91, 0.88, 1.0);
pub const TEXT_DIM: Color = Color::new(0.62, 0.66, 0.66, 1.0);
pub const ACCENT: Color = Color::new(0.92, 0.76, 0.42, 1.0);

#[derive(Default)]
pub struct UiState {
    active_slider: Option<String>,
    pub hover: bool,
}

impl UiState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn slider(
        &mut self,
        id: &str,
        x: f32,
        y: f32,
        w: f32,
        label: &str,
        value: &mut f32,
        min: f32,
        max: f32,
        decimals: usize,
    ) -> bool {
        let (mx, my) = mouse_position();
        let track = Rect::new(x, y + 24.0, w, 6.0);
        let hit = Rect::new(x, y + 14.0, w, 26.0);
        let hovering = hit.contains(vec2(mx, my));
        if hovering {
            self.hover = true;
        }

        draw_text(label, x, y + 10.0, 16.0, TEXT_DIM);
        let value_text = format!("{:.*}", decimals, *value);
        let dims = measure_text(&value_text, None, 16, 1.0);
        draw_text(
            &value_text,
            x + w - dims.width,
            y + 10.0,
            16.0,
            ACCENT,
        );

        draw_rectangle(
            track.x,
            track.y,
            track.w,
            track.h,
            Color::new(0.14, 0.16, 0.18, 1.0),
        );
        let t = ((*value - min) / (max - min)).clamp(0.0, 1.0);
        draw_rectangle(track.x, track.y, track.w * t, track.h, ACCENT);
        let knob_x = track.x + track.w * t;
        draw_circle(knob_x, track.y + track.h * 0.5, 7.0, Color::new(0.98, 0.90, 0.70, 1.0));
        draw_circle(knob_x, track.y + track.h * 0.5, 4.0, Color::new(0.20, 0.16, 0.09, 1.0));

        let mut changed = false;
        if is_mouse_button_pressed(MouseButton::Left) && hovering {
            self.active_slider = Some(id.to_string());
        }
        if self.active_slider.as_deref() == Some(id) {
            if is_mouse_button_down(MouseButton::Left) {
                let nv = ((mx - track.x) / track.w).clamp(0.0, 1.0);
                let nv = min + nv * (max - min);
                if (nv - *value).abs() > 1e-6 {
                    *value = nv;
                    changed = true;
                }
            } else {
                self.active_slider = None;
            }
        }
        changed
    }

    pub fn button(&mut self, rect: Rect, label: &str, accent: bool) -> bool {
        let (mx, my) = mouse_position();
        let hover = rect.contains(vec2(mx, my));
        if hover {
            self.hover = true;
        }
        let base = if accent {
            Color::new(0.72, 0.56, 0.25, 1.0)
        } else {
            Color::new(0.13, 0.16, 0.19, 1.0)
        };
        let fill = if hover {
            Color::new(
                (base.r + 0.10).min(1.0),
                (base.g + 0.10).min(1.0),
                (base.b + 0.08).min(1.0),
                1.0,
            )
        } else {
            base
        };
        draw_rectangle(rect.x, rect.y, rect.w, rect.h, fill);
        let edge = if hover { ACCENT } else { PANEL_EDGE };
        draw_rectangle_lines(rect.x, rect.y, rect.w, rect.h, 1.5, edge);
        let size = 18.0;
        let dims = measure_text(label, None, size as u16, 1.0);
        draw_text(
            label,
            rect.x + (rect.w - dims.width) * 0.5,
            rect.y + (rect.h + dims.height) * 0.5 - 2.0,
            size,
            if accent {
                Color::new(0.08, 0.07, 0.05, 1.0)
            } else {
                TEXT
            },
        );
        hover && is_mouse_button_pressed(MouseButton::Left)
    }

    pub fn toggle(&mut self, rect: Rect, label: &str, value: &mut bool) -> bool {
        let (mx, my) = mouse_position();
        let hover = rect.contains(vec2(mx, my));
        if hover {
            self.hover = true;
        }
        let box_rect = Rect::new(rect.x, rect.y + 4.0, 22.0, 22.0);
        draw_rectangle(
            box_rect.x,
            box_rect.y,
            box_rect.w,
            box_rect.h,
            Color::new(0.12, 0.14, 0.16, 1.0),
        );
        draw_rectangle_lines(
            box_rect.x,
            box_rect.y,
            box_rect.w,
            box_rect.h,
            1.5,
            if hover { ACCENT } else { PANEL_EDGE },
        );
        if *value {
            draw_rectangle(
                box_rect.x + 5.0,
                box_rect.y + 5.0,
                box_rect.w - 10.0,
                box_rect.h - 10.0,
                ACCENT,
            );
        }
        draw_text(label, rect.x + 32.0, rect.y + 21.0, 18.0, TEXT);
        if hover && is_mouse_button_pressed(MouseButton::Left) {
            *value = !*value;
            return true;
        }
        false
    }
}

pub fn panel(rect: Rect) {
    draw_rectangle(
        rect.x + 5.0,
        rect.y + 7.0,
        rect.w,
        rect.h,
        Color::new(0.0, 0.0, 0.0, 0.35),
    );
    draw_rectangle(rect.x, rect.y, rect.w, rect.h, PANEL_BG);
    draw_rectangle_lines(rect.x, rect.y, rect.w, rect.h, 1.5, PANEL_EDGE);
    draw_rectangle(
        rect.x,
        rect.y,
        rect.w,
        2.0,
        Color::new(0.92, 0.76, 0.42, 0.9),
    );
}

pub fn centered_text(text: &str, y: f32, size: f32, color: Color) {
    let dims = measure_text(text, None, size as u16, 1.0);
    draw_text(text, (screen_width() - dims.width) * 0.5, y, size, color);
}

pub fn text_at(text: &str, x: f32, y: f32, size: f32, color: Color) {
    draw_text(text, x, y, size, color);
}

pub fn right_text(text: &str, right: f32, y: f32, size: f32, color: Color) {
    let dims = measure_text(text, None, size as u16, 1.0);
    draw_text(text, right - dims.width, y, size, color);
}

pub fn shadow_text(text: &str, x: f32, y: f32, size: f32, color: Color) {
    draw_text(text, x + 1.5, y + 1.5, size, Color::new(0.0, 0.0, 0.0, 0.65));
    draw_text(text, x, y, size, color);
}

pub fn time_string(hours: f32) -> String {
    let h = hours.rem_euclid(24.0);
    let hh = h.floor() as i32;
    let mm = ((h - hh as f32) * 60.0).floor() as i32;
    format!("{:02}:{:02}", hh, mm)
}
