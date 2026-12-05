use crate::state::{DesktopModel, Message};
use crate::theme::{dark_input, nav_button, panel_box, ACCENT_CYAN, ACCENT_GREEN, ACCENT_PINK, ACCENT_YELLOW, TEXT_MAIN, TEXT_MUTED};
use iced::widget::{button, checkbox, column, container, pick_list, row, scrollable, text, text_input};
use iced::{Alignment, Element, Length};
use maumaugram_debug::DebugLevel;

pub fn view(model: &DesktopModel) -> Element<'_, Message> {
    let m = &model.snapshot.metrics;

    let metrics_bar = container(
        row![
            column![
                text(format!("CPU: {:.1}%", m.cpu_percent)).size(13).color(ACCENT_CYAN),
                text(format!("RAM Core: {:.1} MB | Go Daemon: {:.1} MB", m.core_rss_mb, m.daemon_rss_mb)).size(12).color(TEXT_MUTED),
            ]
            .width(Length::Fill),
            column![
                text(format!("Jobs Ativos: {} | Montagens: {}", m.active_jobs, m.active_mounts)).size(13).color(ACCENT_GREEN),
                text(format!("WARN: {} | ERROR/FATAL: {} | Previas: {:.1} MB", m.warn_count, m.error_count, m.previas_used_mb))
                    .size(12)
                    .color(if m.error_count > 0 { ACCENT_PINK } else { TEXT_MUTED }),
            ]
            .width(Length::Fill),
        ]
        .spacing(12),
    )
    .padding(12)
    .style(panel_box);

    let levels = vec![
        "TRACE".to_string(),
        "DEBUG".to_string(),
        "INFO".to_string(),
        "WARN".to_string(),
        "ERROR".to_string(),
        "FATAL".to_string(),
    ];

    let controls = row![
        pick_list(levels, Some(model.debug_level.as_str().to_string()), |picked| {
            let lvl = match picked.as_str() {
                "TRACE" => DebugLevel::Trace,
                "DEBUG" => DebugLevel::Debug,
                "INFO" => DebugLevel::Info,
                "WARN" => DebugLevel::Warn,
                "ERROR" => DebugLevel::Error,
                _ => DebugLevel::Fatal,
            };
            Message::DebugLevelChanged(lvl)
        })
        .width(Length::Fixed(110.0)),
        text_input("Buscar por mensagem, error_code ou job_id...", &model.debug_search)
            .on_input(Message::DebugSearchChanged)
            .style(dark_input)
            .padding(6),
        checkbox("Pausar", model.debug_paused).on_toggle(Message::DebugTogglePause),
        button("Limpar Tela").on_press(Message::DebugClearScreen).style(nav_button(false)),
        button("Abrir logs/").on_press(Message::OpenLogsFolder).style(nav_button(false)),
        button("Exportar .ZIP Sanitizado").on_press(Message::ExportDiagnosticZip).style(nav_button(true)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let needle = model.debug_search.to_ascii_lowercase();
    let mut rows_col = column![].spacing(4);

    // Virtualize viewport cleanly by showing the latest 180 matching events to keep CPU minimal
    let filtered: Vec<_> = model
        .debug_events
        .iter()
        .rev()
        .filter(|e| e.level >= model.debug_level)
        .filter(|e| {
            needle.is_empty()
                || e.message.to_ascii_lowercase().contains(&needle)
                || e.error_code.to_ascii_lowercase().contains(&needle)
                || e.job_id.to_ascii_lowercase().contains(&needle)
                || e.origin.to_ascii_lowercase().contains(&needle)
        })
        .take(180)
        .collect();

    for ev in filtered {
        let lvl_col = match ev.level {
            DebugLevel::Fatal | DebugLevel::Error => ACCENT_PINK,
            DebugLevel::Warn => ACCENT_YELLOW,
            DebugLevel::Info => ACCENT_GREEN,
            DebugLevel::Debug | DebugLevel::Trace => ACCENT_CYAN,
        };
        let code_badge = if ev.error_code.is_empty() {
            String::new()
        } else {
            format!("[{}] ", ev.error_code)
        };
        let line = button(
            row![
                text(format!("#{}", ev.seq)).size(11).color(TEXT_MUTED).width(Length::Fixed(52.0)),
                text(ev.level.as_str()).size(11).color(lvl_col).width(Length::Fixed(54.0)),
                text(&ev.origin).size(11).color(ACCENT_CYAN).width(Length::Fixed(92.0)),
                text(format!("{}{}", code_badge, ev.message)).size(12).color(TEXT_MAIN),
            ]
            .spacing(6),
        )
        .on_press(Message::DebugSelectEvent(ev.seq))
        .style(nav_button(model.debug_selected_seq == Some(ev.seq)))
        .width(Length::Fill);

        rows_col = rows_col.push(line);
    }

    let log_box = container(scrollable(rows_col).height(Length::FillPortion(3)))
        .padding(8)
        .style(panel_box)
        .height(Length::FillPortion(3));

    let inspector: Element<'_, Message> = if let Some(seq) = model.debug_selected_seq {
        if let Some(ev) = model.debug_events.iter().find(|e| e.seq == seq) {
            let pretty = serde_json::to_string_pretty(ev).unwrap_or_default();
            container(
                column![
                    text(format!("Inspetor Forense — Evento #{}", ev.seq)).size(13).color(ACCENT_CYAN),
                    scrollable(text(pretty).size(11).color(TEXT_MAIN)).height(Length::Fixed(110.0)),
                ]
                .spacing(6),
            )
            .padding(10)
            .style(panel_box)
            .into()
        } else {
            text("").size(1).into()
        }
    } else {
        container(text("Clique em qualquer linha para inspecionar JSON forense completo (Flight Recorder ativo).").size(12).color(TEXT_MUTED))
            .padding(8)
            .style(panel_box)
            .into()
    };

    column![metrics_bar, controls, log_box, inspector]
        .spacing(10)
        .padding(16)
        .into()
}
