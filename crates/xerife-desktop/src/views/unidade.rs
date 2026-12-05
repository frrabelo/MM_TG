use crate::state::{DesktopModel, Message};
use crate::theme::{dark_input, nav_button, panel_box, ACCENT_CYAN, ACCENT_GREEN, ACCENT_PINK, ACCENT_YELLOW, TEXT_MUTED};
use iced::widget::{button, checkbox, column, container, pick_list, row, scrollable, text, text_input};
use iced::{Alignment, Element, Length};

pub fn view(model: &DesktopModel) -> Element<'_, Message> {
    let s = &model.snapshot;
    let main_mounted = s.active_mounts.iter().find(|m| m.mount_id == "main-teledisco");

    let driver_banner: Element<'_, Message> = if cfg!(windows) && !s.winfsp_ready {
        container(
            text("WinFsp nao detectado no Windows: modo fallback net use autenticado disponivel (ou instale WinFsp para arquivos > 50 MB).").size(13).color(ACCENT_YELLOW),
        )
        .padding(12)
        .style(panel_box)
        .into()
    } else if cfg!(target_os = "linux") && !s.fuse3_ready {
        container(
            text("FUSE3 indisponivel no Debian/ZorinOS: execute 'sudo apt install fuse3 ffmpeg' para habilitar montagens em ~/TeleDisco.").size(13).color(ACCENT_PINK),
        )
        .padding(12)
        .style(panel_box)
        .into()
    } else {
        container(
            text(if cfg!(windows) {
                "Driver VFS pronto: rclone + WinFsp ativo."
            } else {
                "Driver VFS pronto: rclone + FUSE3 ativo."
            })
            .size(12)
            .color(ACCENT_GREEN),
        )
        .padding(8)
        .style(panel_box)
        .into()
    };

    let main_card = container(
        column![
            row![
                column![
                    text(if let Some(m) = main_mounted {
                        format!("TeleDisco Principal ({})", m.target_path)
                    } else {
                        "TeleDisco Principal (#teledisco-v1)".to_string()
                    })
                    .size(18)
                    .color(if main_mounted.is_some() { ACCENT_GREEN } else { ACCENT_CYAN }),
                    text(format!("{} arquivos · {} pastas · {:.2} MB indexados", s.stats_files, s.stats_dirs, s.stats_bytes as f64 / (1024.0 * 1024.0))).size(12).color(TEXT_MUTED),
                ]
                .spacing(4)
                .width(Length::Fill),
                if let Some(m) = main_mounted {
                    row![
                        button("Abrir").on_press(Message::OpenMountClicked(m.target_path.clone())).style(nav_button(true)),
                        button("Desmontar").on_press(Message::UnmountClicked("main-teledisco".into())).style(nav_button(false)),
                    ]
                    .spacing(8)
                } else {
                    row![button("Montar Unidade Principal").on_press(Message::MountMainClicked).style(nav_button(true))]
                }
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(10),
    )
    .padding(16)
    .style(panel_box);

    // Custom Channel / Forum Arbitrary Mounting Section
    let custom_header = row![
        column![
            text("Montagens Customizadas de Canais e Foruns").size(17).color(ACCENT_CYAN),
            text("Monte qualquer Canal, Supergrupo ou Forum/Topico da sua conta em modo RO ou RW.").size(12).color(TEXT_MUTED),
        ]
        .width(Length::Fill),
        button("Atualizar Chats").on_press(Message::RefreshDialogsClicked).style(nav_button(false)),
        button(if model.new_mount.open { "Fechar Formulario" } else { "+ Montar Canal ou Forum" })
            .on_press(Message::ToggleNewMountForm)
            .style(nav_button(true)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let mut content = column![driver_banner, main_card, custom_header].spacing(14);

    if model.new_mount.open {
        let labels = DesktopModel::dialog_labels(&s.dialogs);
        let selected = model.new_mount.selected_dialog_idx.and_then(|i| labels.get(i).cloned());

        let form = container(
            column![
                text("Selecione o Canal, Supergrupo ou Forum para montar:").size(13),
                pick_list(labels.clone(), selected, move |picked| {
                    let idx = labels.iter().position(|x| x == &picked).unwrap_or(0);
                    Message::NewMountDialogSelected(idx)
                })
                .placeholder("Escolha um canal/forum...")
                .width(Length::Fill),
                row![
                    text_input("Topic ID (opcional, 0 = forum inteiro)", &model.new_mount.topic_id_text)
                        .on_input(Message::NewMountTopicChanged)
                        .style(dark_input)
                        .padding(8),
                    text_input(
                        if cfg!(windows) { "Letra Windows (ex.: M:)" } else { "Diretorio Linux (ex.: ~/TeleDisco/Canal)" },
                        &model.new_mount.target_input
                    )
                    .on_input(Message::NewMountTargetChanged)
                    .style(dark_input)
                    .padding(8),
                    if cfg!(not(windows)) {
                        button("Escolher Pasta").on_press(Message::BrowseLinuxMountDir).style(nav_button(false))
                    } else {
                        button("Usar Letra Livre").on_press(Message::RefreshDialogsClicked).style(nav_button(false))
                    }
                ]
                .spacing(8),
                row![
                    checkbox("Permitir escrita (RW) se tiver permissao de postar/admin (padrao seguro: Somente Leitura)", model.new_mount.allow_rw)
                        .on_toggle(Message::NewMountReadWriteToggled),
                ],
                button("Confirmar e Montar Agora").on_press(Message::MountCustomSubmit).style(nav_button(true)),
            ]
            .spacing(10),
        )
        .padding(14)
        .style(panel_box);

        content = content.push(form);
    }

    // List active custom mounts
    for m in s.active_mounts.iter().filter(|x| x.mount_id != "main-teledisco") {
        let card = container(
            row![
                column![
                    text(format!("{} [{}]", m.display_name, m.access_mode.to_uppercase())).size(15).color(ACCENT_GREEN),
                    text(format!("Ponto: {} · Tipo: {} · Porta local: {}", m.target_path, m.kind, m.port)).size(12).color(TEXT_MUTED),
                ]
                .width(Length::Fill),
                button("Abrir").on_press(Message::OpenMountClicked(m.target_path.clone())).style(nav_button(true)),
                button("Desmontar").on_press(Message::UnmountClicked(m.mount_id.clone())).style(nav_button(false)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding(12)
        .style(panel_box);
        content = content.push(card);
    }

    scrollable(content.padding(16)).into()
}
