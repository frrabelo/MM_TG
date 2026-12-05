use crate::state::{CloneSubTab, DesktopModel, Message};
use crate::theme::{dark_input, nav_button, panel_box, ACCENT_CYAN, ACCENT_GREEN, ACCENT_YELLOW, TEXT_MUTED};
use iced::widget::{button, checkbox, column, container, pick_list, row, scrollable, text, text_input};
use iced::{Alignment, Element, Length};

const FILTER_NAMES: [&str; 10] = [
    "Tudo (0)",
    "Fotos (1)",
    "Texto (2)",
    "Docs (3)",
    "Stickers (4)",
    "GIFs (5)",
    "Audios (6)",
    "Voz (7)",
    "Videos (8)",
    "Enquetes (9)",
];

pub fn view(model: &DesktopModel) -> Element<'_, Message> {
    let sub_bar = row![
        button("Clonagem Direta").on_press(Message::SwitchCloneSubTab(CloneSubTab::Direta)).style(nav_button(model.clone_tab == CloneSubTab::Direta)),
        button("Canais Protegidos").on_press(Message::SwitchCloneSubTab(CloneSubTab::Protegidos)).style(nav_button(model.clone_tab == CloneSubTab::Protegidos)),
        button("Foruns & Topicos").on_press(Message::SwitchCloneSubTab(CloneSubTab::ForunsTopicos)).style(nav_button(model.clone_tab == CloneSubTab::ForunsTopicos)),
        button("Baixar / Unidade TeleDisco").on_press(Message::SwitchCloneSubTab(CloneSubTab::BaixarOuVfs)).style(nav_button(model.clone_tab == CloneSubTab::BaixarOuVfs)),
        button("Fila & Cadencia").on_press(Message::SwitchCloneSubTab(CloneSubTab::FilaCadencia)).style(nav_button(model.clone_tab == CloneSubTab::FilaCadencia)),
    ]
    .spacing(6);

    let labels = DesktopModel::dialog_labels(&model.snapshot.dialogs);
    let src_sel = model.clone_draft.source_idx.and_then(|i| labels.get(i).cloned());
    let dst_sel = model.clone_draft.dest_channel_idx.and_then(|i| labels.get(i).cloned());

    let origin_picker = row![
        column![
            text("Canal / Chat de Origem").size(12).color(TEXT_MUTED),
            pick_list(labels.clone(), src_sel, {
                let labels_c = labels.clone();
                move |p| Message::CloneSourceSelected(labels_c.iter().position(|x| x == &p).unwrap_or(0))
            })
            .placeholder("Selecione origem...")
            .width(Length::Fill),
        ]
        .spacing(4)
        .width(Length::Fill),
        button("Recarregar Lista").on_press(Message::RefreshDialogsClicked).style(nav_button(false)),
    ]
    .spacing(8)
    .align_y(Alignment::Bottom);

    let mut filter_row1 = row![].spacing(10);
    let mut filter_row2 = row![].spacing(10);
    for (i, label) in FILTER_NAMES.iter().enumerate() {
        let cb = checkbox(*label, model.clone_draft.media_filters[i]).on_toggle(move |_| Message::ToggleMediaFilter(i));
        if i < 5 {
            filter_row1 = filter_row1.push(cb);
        } else {
            filter_row2 = filter_row2.push(cb);
        }
    }

    let filters_box = container(column![text("Filtros de Conteudo (CloneChat [0..9])").size(13).color(ACCENT_CYAN), filter_row1, filter_row2].spacing(6))
        .padding(12)
        .style(panel_box);

    let sub_body: Element<'_, Message> = match model.clone_tab {
        CloneSubTab::Direta => column![
            origin_picker,
            filters_box,
            container(
                column![
                    text("Destino da Clonagem Direta (file_id / copy)").size(14).color(ACCENT_CYAN),
                    dest_selector(model, labels.clone(), dst_sel),
                    text_input("Legenda personalizada opcional (custom_caption)", &model.clone_draft.custom_caption)
                        .on_input(Message::CustomCaptionChanged)
                        .style(dark_input)
                        .padding(8),
                    row![
                        checkbox("Truncar legenda (1024)", model.clone_draft.truncate_1024).on_toggle(Message::ToggleTruncate1024),
                        checkbox("Links botoes inline", model.clone_draft.extract_inline).on_toggle(Message::ToggleExtractInline),
                        checkbox("Links text_link", model.clone_draft.extract_text_links).on_toggle(Message::ToggleExtractTextLinks),
                        checkbox("Exportar dump JSON", model.clone_draft.dump_json).on_toggle(Message::ToggleDumpJson),
                    ]
                    .spacing(12),
                ]
                .spacing(10),
            )
            .padding(14)
            .style(panel_box),
            button("Iniciar Clonagem Direta").on_press(Message::StartCloneJob).style(nav_button(true)),
        ]
        .spacing(12)
        .into(),

        CloneSubTab::Protegidos => column![
            origin_picker,
            filters_box,
            container(
                column![
                    text("Espelhamento Protegido Hibrido (Contorno CHAT_FORWARDS_RESTRICTED)").size(14).color(ACCENT_YELLOW),
                    dest_selector(model, labels.clone(), dst_sel),
                    row![
                        text("Split Streaming (MiB):").size(13),
                        text_input("1900 ou 2000", &model.clone_draft.split_mib)
                            .on_input(Message::SplitSizeChanged)
                            .style(dark_input)
                            .width(Length::Fixed(100.0)),
                        checkbox("Re-upload forcado", model.clone_draft.force_reupload).on_toggle(Message::ToggleForceReupload),
                        checkbox("Refresh FILE_REFERENCE", model.clone_draft.refetch_file_ref).on_toggle(Message::ToggleRefetchFileRef),
                        checkbox("Thumb/Duracao FFmpeg", model.clone_draft.extract_ffmpeg).on_toggle(Message::ToggleExtractFFmpeg),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                ]
                .spacing(10),
            )
            .padding(14)
            .style(panel_box),
            button("Iniciar Espelhamento Protegido").on_press(Message::StartCloneJob).style(nav_button(true)),
        ]
        .spacing(12)
        .into(),

        CloneSubTab::ForunsTopicos => column![
            origin_picker,
            container(
                column![
                    text("Clonagem de Foruns e Topicos (t.me/c/<id>/<topic_id>)").size(14).color(ACCENT_CYAN),
                    text_input("Link do Topico Origem (https://t.me/c/.../...) ou selecione origem acima", &model.clone_draft.forum_src_link)
                        .on_input(Message::CloneForumSrcLinkChanged)
                        .style(dark_input)
                        .padding(8),
                    text_input("Link do Topico Destino", &model.clone_draft.forum_dst_link)
                        .on_input(Message::CloneForumDstLinkChanged)
                        .style(dark_input)
                        .padding(8),
                    if !model.loaded_topics.is_empty() {
                        text(format!("Topicos carregados do forum selecionado: {}", model.loaded_topics.len())).size(12).color(ACCENT_GREEN)
                    } else {
                        text("Checkpoint simetrico ativo: leitura e gravacao indexam (origem, topico_orig, destino, topico_dest).").size(12).color(TEXT_MUTED)
                    }
                ]
                .spacing(10),
            )
            .padding(14)
            .style(panel_box),
            button("Iniciar Clonagem de Topico").on_press(Message::StartCloneJob).style(nav_button(true)),
        ]
        .spacing(12)
        .into(),

        CloneSubTab::BaixarOuVfs => column![
            origin_picker,
            filters_box,
            container(
                column![
                    text("Destino: Pasta Local (Windows / Linux) ou Unidade TeleDisco Montada").size(14).color(ACCENT_GREEN),
                    row![
                        button("Pasta Local Windows/Linux")
                            .on_press(Message::CloneDestKindChanged("local_dir".into()))
                            .style(nav_button(model.clone_draft.dest_kind == "local_dir")),
                        button("Direto na Unidade TeleDisco")
                            .on_press(Message::CloneDestKindChanged("mount".into()))
                            .style(nav_button(model.clone_draft.dest_kind == "mount")),
                    ]
                    .spacing(8),
                    if model.clone_draft.dest_kind == "local_dir" {
                        row![
                            text_input("Caminho da pasta local...", &model.clone_draft.dest_local_dir)
                                .on_input(Message::CloneDestLocalChanged)
                                .style(dark_input)
                                .padding(8),
                            button("Selecionar Pasta").on_press(Message::BrowseCloneDestDir).style(nav_button(false)),
                            checkbox("Renomear sequencial (001_...)", model.clone_draft.sequential_rename).on_toggle(Message::ToggleSequentialRename),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center)
                    } else {
                        row![
                            text_input("Subpasta na Unidade TeleDisco (ex.: /Acervo/Cursos)", &model.clone_draft.dest_vfs_subpath)
                                .on_input(Message::CloneDestSubpathChanged)
                                .style(dark_input)
                                .padding(8),
                        ]
                        .spacing(8)
                    },
                ]
                .spacing(10),
            )
            .padding(14)
            .style(panel_box),
            button("Iniciar Exportacao / Envio").on_press(Message::StartCloneJob).style(nav_button(true)),
        ]
        .spacing(12)
        .into(),

        CloneSubTab::FilaCadencia => {
            let cadence_box = container(
                column![
                    text("Cadencia Anti-Ban & Watchdog").size(14).color(ACCENT_CYAN),
                    row![
                        text("Delay Usuario (s):").size(12),
                        text_input("10", &model.clone_draft.user_delay_s)
                            .on_input(Message::DelayUserChanged)
                            .style(dark_input)
                            .width(Length::Fixed(70.0)),
                        text("Delay Bot (s):").size(12),
                        text_input("1", &model.clone_draft.bot_delay_s)
                            .on_input(Message::DelayBotChanged)
                            .style(dark_input)
                            .width(Length::Fixed(70.0)),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                ]
                .spacing(8),
            )
            .padding(12)
            .style(panel_box);

            let mut jobs_col = column![text("Jobs de Clonagem (state.db multi-canal)").size(14)].spacing(8);
            for j in &model.snapshot.clone_jobs {
                jobs_col = jobs_col.push(
                    container(
                        row![
                            column![
                                text(format!("{} [{}] — {}", j.job_id, j.job_mode, j.status)).size(13).color(ACCENT_GREEN),
                                text(format!("High-watermark ID={} | Processados={} | Ignorados={} | Falhas={}", j.last_contiguous_id, j.processed_count, j.skipped_count, j.error_count)).size(12).color(TEXT_MUTED),
                            ]
                            .width(Length::Fill),
                            button("Cancelar").on_press(Message::CancelCloneJob(j.job_id.clone())).style(nav_button(false)),
                        ]
                        .align_y(Alignment::Center),
                    )
                    .padding(10)
                    .style(panel_box),
                );
            }
            column![cadence_box, jobs_col].spacing(12).into()
        }
    };

    scrollable(column![sub_bar, sub_body].spacing(14).padding(16)).into()
}

fn dest_selector<'a>(
    model: &'a DesktopModel,
    labels: Vec<String>,
    dst_sel: Option<String>,
) -> Element<'a, Message> {
    row![
        button("Outro Canal / Grupo")
            .on_press(Message::CloneDestKindChanged("channel".into()))
            .style(nav_button(model.clone_draft.dest_kind == "channel")),
        button("Unidade TeleDisco")
            .on_press(Message::CloneDestKindChanged("mount".into()))
            .style(nav_button(model.clone_draft.dest_kind == "mount")),
        if model.clone_draft.dest_kind == "channel" {
            Element::from(
                pick_list(labels.clone(), dst_sel, {
                    let labels_c = labels.clone();
                    move |p| Message::CloneDestChannelSelected(labels_c.iter().position(|x| x == &p).unwrap_or(0))
                })
                .placeholder("Selecione destino...")
                .width(Length::Fill),
            )
        } else {
            Element::from(
                text_input("Subpasta TeleDisco (ex.: /Clonados)", &model.clone_draft.dest_vfs_subpath)
                    .on_input(Message::CloneDestSubpathChanged)
                    .style(dark_input)
                    .width(Length::Fill),
            )
        }
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}
