//! Темы оформления и акцентные цвета. Минимализм: плоские поверхности,
//! тонкие бордеры, один акцент, много воздуха.

use egui::{Color32, Context};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    Dark,
    Light,
    Midnight,
}

impl Theme {
    pub fn from_str(s: &str) -> Theme {
        match s {
            "light" => Theme::Light,
            "midnight" => Theme::Midnight,
            _ => Theme::Dark,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Theme::Dark => "dark",
            Theme::Light => "light",
            Theme::Midnight => "midnight",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Accent {
    Blue,
    Purple,
    Green,
    Red,
    Orange,
    Pink,
}

impl Accent {
    pub fn from_str(s: &str) -> Accent {
        match s {
            "purple" => Accent::Purple,
            "green" => Accent::Green,
            "red" => Accent::Red,
            "orange" => Accent::Orange,
            "pink" => Accent::Pink,
            _ => Accent::Blue,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Accent::Blue => "blue",
            Accent::Purple => "purple",
            Accent::Green => "green",
            Accent::Red => "red",
            Accent::Orange => "orange",
            Accent::Pink => "pink",
        }
    }

    pub fn color(&self) -> Color32 {
        match self {
            Accent::Blue => Color32::from_rgb(79, 124, 255),
            Accent::Purple => Color32::from_rgb(139, 92, 246),
            Accent::Green => Color32::from_rgb(16, 185, 129),
            Accent::Red => Color32::from_rgb(239, 68, 68),
            Accent::Orange => Color32::from_rgb(245, 158, 11),
            Accent::Pink => Color32::from_rgb(236, 72, 153),
        }
    }

    pub fn all() -> [Accent; 6] {
        [
            Accent::Blue,
            Accent::Purple,
            Accent::Green,
            Accent::Red,
            Accent::Orange,
            Accent::Pink,
        ]
    }
}

/// Цвета для кастомных виджетов (карточки, тоглы, слайдеры).
#[derive(Debug, Clone, Copy)]
pub struct ThemeColors {
    pub accent: Color32,
    pub card_bg: Color32,
    pub card_border: Color32,
    pub sidebar_bg: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub danger: Color32,
    pub track: Color32,
}

impl ThemeColors {
    fn for_theme(theme: Theme, accent: Color32) -> ThemeColors {
        match theme {
            Theme::Dark => ThemeColors {
                accent,
                card_bg: Color32::from_rgb(20, 24, 33),
                card_border: Color32::from_rgb(39, 46, 61),
                sidebar_bg: Color32::from_rgb(13, 16, 23),
                text: Color32::from_rgb(240, 243, 250),
                muted: Color32::from_rgb(143, 153, 173),
                success: Color32::from_rgb(69, 215, 164),
                warning: Color32::from_rgb(255, 193, 92),
                danger: Color32::from_rgb(255, 111, 128),
                track: Color32::from_rgb(46, 53, 69),
            },
            Theme::Light => ThemeColors {
                accent,
                card_bg: Color32::from_rgb(255, 255, 255),
                card_border: Color32::from_rgb(226, 229, 236),
                sidebar_bg: Color32::from_rgb(243, 244, 248),
                text: Color32::from_rgb(26, 29, 36),
                muted: Color32::from_rgb(107, 114, 128),
                success: Color32::from_rgb(5, 150, 105),
                warning: Color32::from_rgb(217, 119, 6),
                danger: Color32::from_rgb(220, 38, 38),
                track: Color32::from_rgb(209, 213, 219),
            },
            Theme::Midnight => ThemeColors {
                accent,
                card_bg: Color32::from_rgb(18, 23, 43),
                card_border: Color32::from_rgb(30, 39, 72),
                sidebar_bg: Color32::from_rgb(10, 14, 26),
                text: Color32::from_rgb(230, 233, 245),
                muted: Color32::from_rgb(124, 134, 168),
                success: Color32::from_rgb(52, 211, 153),
                warning: Color32::from_rgb(251, 191, 36),
                danger: Color32::from_rgb(248, 113, 113),
                track: Color32::from_rgb(45, 55, 95),
            },
        }
    }
}

/// Применить тему к контексту и вернуть цвета для кастомных виджетов.
pub fn apply(ctx: &Context, theme: Theme, accent: Accent) -> ThemeColors {
    let accent_color = accent.color();
    let mut visuals = match theme {
        Theme::Dark => egui::Visuals::dark(),
        Theme::Light => egui::Visuals::light(),
        Theme::Midnight => {
            let mut v = egui::Visuals::dark();
            v.panel_fill = Color32::from_rgb(10, 14, 26);
            v.window_fill = Color32::from_rgb(13, 18, 38);
            v.extreme_bg_color = Color32::from_rgb(7, 10, 20);
            v.faint_bg_color = Color32::from_rgb(20, 27, 51);
            v.text_edit_bg_color = Some(Color32::from_rgb(13, 18, 38));
            v
        }
    };
    let colors = ThemeColors::for_theme(theme, accent_color);
    visuals.panel_fill = match theme {
        Theme::Dark => Color32::from_rgb(16, 19, 27),
        Theme::Light => Color32::from_rgb(247, 248, 251),
        Theme::Midnight => Color32::from_rgb(8, 11, 21),
    };
    visuals.window_fill = colors.card_bg;
    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(
        accent_color.r(),
        accent_color.g(),
        accent_color.b(),
        90,
    );
    visuals.hyperlink_color = accent_color;
    visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(10);
    visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(10);
    visuals.widgets.active.corner_radius = egui::CornerRadius::same(10);
    visuals.widgets.noninteractive.corner_radius = egui::CornerRadius::same(10);
    visuals.widgets.inactive.weak_bg_fill = colors.card_bg;
    visuals.widgets.hovered.weak_bg_fill = colors.card_bg;
    visuals.widgets.active.weak_bg_fill = colors.card_bg;
    visuals.widgets.noninteractive.weak_bg_fill = colors.card_bg;
    visuals.widgets.inactive.bg_fill = colors.card_bg;
    visuals.widgets.hovered.bg_fill = colors.card_bg;
    visuals.widgets.active.bg_fill = colors.card_bg;
    visuals.widgets.noninteractive.bg_fill = colors.card_bg;
    visuals.text_edit_bg_color = Some(colors.card_bg);
    visuals.faint_bg_color = colors.card_bg;

    ctx.set_visuals(visuals);
    colors
}
