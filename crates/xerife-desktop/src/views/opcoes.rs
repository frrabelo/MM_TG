use crate::state::{DesktopModel, Message};
use crate::theme::{dark_input, nav_button, panel_box, ACCENT_CYAN, ACCENT_GREEN, ACCENT_PINK, TEXT_MUTED};
use iced::widget::{button, checkbox, column, container, row, scrollable, text, text_input};
use iced::{Alignment, Element, Length};

pub fn view(model: &DesktopModel) -> Element<'_, Message> {
    let s = &model.snapshot;
    let opts = &model.options_draft;

    let prefs = container(
        column![
            text("Preferencias de Sistema & Cache").size(18).color(ACCENT_CYAN),
            checkbox("Auto-montar unidade principal ao conectar", opts.auto_mount).on_toggle(Message::OptAutoMount),
            checkbox("Iniciar minimizado na bandeja com Windows / Linux", opts.auto_start).on_toggle(Message::OptAutoStart),
            checkbox("Extrair miniaturas em segundo plano", opts.miniaturas).on_toggle(Message::OptMiniaturas),
            if cfg!(target_os = "linux") {
                Element::from(checkbox("Habilitar --allow-other no FUSE3 (requer /etc/fuse.conf)", opts.allow_other_linux).on_toggle(Message::OptAllowOtherLinux))
            } else {
                Element::from(text("").size(1))
            },
            row![
                text("Cache rclone VFS (1..500 GiB):").size(13),
                text_input("10", &model.cache_gb_input).on_input(Message::OptCacheGbChanged).style(dark_input).width(Length::Fixed(80.0)),
                text("Limite Previas LRU (GiB):").size(13),
                text_input("1", &model.previas_gb_input).on_input(Message::OptPreviasGbChanged).style(dark_input).width(Length::Fixed(80.0)),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
            row![
                button("Salvar Opcoes").on_press(Message::SaveOptionsClicked).style(nav_button(true)),
                button(text(format!("Limpar Previas ({} arqs / {:.1} MB)", s.previas_files, s.previas_bytes as f64 / (1024.0 * 1024.0))))
                    .on_press(Message::ClearPreviasClicked)
                    .style(nav_button(false)),
            ]
            .spacing(10),
        ]
        .spacing(10),
    )
    .padding(16)
    .style(panel_box);

    let legal = container(
        column![
            text("Licencas e Atribuicoes Legais").size(16).color(ACCENT_GREEN),
            text("• WinFsp — Copyright (C) Bill Zissimopoulos (https://winfsp.dev | https://github.com/winfsp/winfsp) — GPLv3 c/ FLOSS Special Exception").size(12).color(TEXT_MUTED),
            text("• rclone (MIT) · gotd/td (MIT) · iced (MIT) · fuse3 (LGPL/GPL Linux) · FFmpeg/FFprobe").size(12).color(TEXT_MUTED),
        ]
        .spacing(6),
    )
    .padding(14)
    .style(panel_box);

    let danger = container(
        row![
            text("Sessao autenticada no cofre do sistema operacional.").size(13).width(Length::Fill),
            button("Desconectar Conta").on_press(Message::LogoutClicked).style(nav_button(false)),
        ]
        .align_y(Alignment::Center),
    )
    .padding(14)
    .style(panel_box);

    let _ = ACCENT_PINK;
    scrollable(column![prefs, legal, danger].spacing(14).padding(16)).into()
}
