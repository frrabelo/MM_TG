use crate::state::{DesktopModel, Message};
use crate::theme::{panel_box, ACCENT_CYAN, TEXT_MUTED};
use iced::widget::{column, container, scrollable, text};
use iced::Element;

pub fn view(model: &DesktopModel) -> Element<'_, Message> {
    let s = &model.snapshot;
    let info = container(
        column![
            text("Sincronizacao (/Telegram) & Pastas = Canais Privados").size(18).color(ACCENT_CYAN),
            text("Pastas na raiz da unidade principal (#teledisco-v1) mapeiam automaticamente canais privados broadcast com Merge de 3 Vias entre PCs Windows e Linux.").size(13).color(TEXT_MUTED),
            text(format!("Conversas carregadas atualmente: {} · Montagens ativas: {}", s.dialogs.len(), s.active_mounts.len())).size(13),
        ]
        .spacing(8),
    )
    .padding(16)
    .style(panel_box);

    scrollable(column![info].spacing(12).padding(16)).into()
}
