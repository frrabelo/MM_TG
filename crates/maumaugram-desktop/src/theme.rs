use iced::widget::{button, container, text_input};
use iced::{Border, Color, Theme};

// Dark Neon Palette preserved for MauMauGram TeleDisco v0.9.2 (ZERO HTML/CSS/JS)
pub const BG_PRIMARY: Color = Color::from_rgb(0.027, 0.043, 0.071); // #070b12
pub const BG_PANEL: Color = Color::from_rgb(0.051, 0.078, 0.125);   // #0d1420
pub const BG_PANEL2: Color = Color::from_rgb(0.067, 0.106, 0.169);  // #111b2b
pub const BORDER_COL: Color = Color::from_rgb(0.110, 0.165, 0.251); // #1c2a40
pub const TEXT_MAIN: Color = Color::from_rgb(0.902, 0.945, 1.000);  // #e6f1ff
pub const TEXT_MUTED: Color = Color::from_rgb(0.557, 0.639, 0.749); // #8ea3bf
pub const ACCENT_CYAN: Color = Color::from_rgb(0.133, 0.882, 1.000);// #22e1ff
pub const ACCENT_GREEN: Color = Color::from_rgb(0.239, 1.000, 0.604);// #3dff9a
pub const ACCENT_PINK: Color = Color::from_rgb(1.000, 0.302, 0.490); // #ff4d7d
pub const ACCENT_YELLOW: Color = Color::from_rgb(1.000, 0.827, 0.302);// #ffd34d

pub fn neon_theme() -> Theme {
    Theme::custom(
        "MauMauGram Neon".to_string(),
        iced::theme::Palette {
            background: BG_PRIMARY,
            text: TEXT_MAIN,
            primary: ACCENT_CYAN,
            success: ACCENT_GREEN,
            danger: ACCENT_PINK,
        },
    )
}

pub fn panel_box(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(BG_PANEL.into()),
        border: Border {
            color: BORDER_COL,
            width: 1.0,
            radius: 8.0.into(),
        },
        text_color: Some(TEXT_MAIN),
        ..Default::default()
    }
}

pub fn sidebar_box(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(BG_PANEL2.into()),
        border: Border {
            color: BORDER_COL,
            width: 1.0,
            radius: 0.0.into(),
        },
        text_color: Some(TEXT_MAIN),
        ..Default::default()
    }
}

pub fn nav_button(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let bg = if active {
            BG_PANEL2
        } else if matches!(status, button::Status::Hovered) {
            Color::from_rgb(0.08, 0.12, 0.19)
        } else {
            Color::TRANSPARENT
        };
        let border_col = if active { ACCENT_CYAN } else { Color::TRANSPARENT };
        button::Style {
            background: Some(bg.into()),
            text_color: if active { ACCENT_CYAN } else { TEXT_MAIN },
            border: Border {
                color: border_col,
                width: if active { 1.0 } else { 0.0 },
                radius: 6.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn dark_input(_theme: &Theme, status: text_input::Status) -> text_input::Style {
    let border_col = match status {
        text_input::Status::Focused => ACCENT_CYAN,
        _ => BORDER_COL,
    };
    text_input::Style {
        background: BG_PANEL2.into(),
        border: Border {
            color: border_col,
            width: 1.0,
            radius: 6.0.into(),
        },
        icon: TEXT_MUTED,
        placeholder: TEXT_MUTED,
        value: TEXT_MAIN,
        selection: Color::from_rgba(0.133, 0.882, 1.0, 0.3),
    }
}
