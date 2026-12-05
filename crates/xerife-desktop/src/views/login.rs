use crate::state::{AuthSubTab, DesktopModel, Message};
use crate::theme::{dark_input, nav_button, panel_box, ACCENT_CYAN, ACCENT_GREEN, ACCENT_YELLOW, TEXT_MUTED};
use iced::widget::{button, column, container, qr_code, row, text, text_input};
use iced::{Alignment, Element, Length};
use xerife_core::SessionStatus;

pub fn view(model: &DesktopModel) -> Element<'_, Message> {
    let header = column![
        text("MauMauGram — Xerife TeleDisco + CloneChat").size(24).color(ACCENT_CYAN),
        text("Motor Nativo Rust + Go · Zero JavaScript / Electron").size(13).color(TEXT_MUTED),
    ]
    .spacing(4);

    let body: Element<'_, Message> = match model.snapshot.status {
        SessionStatus::Reconectando => container(
            column![
                text("Reconectando sessao segura MTProto...").size(18).color(ACCENT_YELLOW),
                text("Aguarde enquanto o daemon Go restabelece conexao com o Telegram.").size(13).color(TEXT_MUTED),
                button("Cancelar e usar outra conta").on_press(Message::LogoutClicked).style(nav_button(false)),
            ]
            .spacing(12)
            .align_x(Alignment::Center),
        )
        .padding(24)
        .style(panel_box)
        .into(),

        SessionStatus::AguardandoCodigo => container(
            column![
                text("Digite o codigo enviado ao seu Telegram").size(18),
                text_input("Codigo OTP", &model.otp_input)
                    .on_input(Message::OtpCodeChanged)
                    .on_submit(Message::SubmitOtpCode)
                    .style(dark_input)
                    .padding(10),
                row![
                    button("Entrar").on_press(Message::SubmitOtpCode).style(nav_button(true)),
                    button("Voltar").on_press(Message::SwitchAuthTab(AuthSubTab::Telefone)).style(nav_button(false)),
                ]
                .spacing(10),
            ]
            .spacing(12),
        )
        .padding(24)
        .style(panel_box)
        .into(),

        SessionStatus::AguardandoSenha2FA => container(
            column![
                text("Verificacao em Duas Etapas (2FA)").size(18).color(ACCENT_YELLOW),
                text_input("Senha da conta", &model.twofa_input)
                    .secure(true)
                    .on_input(Message::Password2FAChanged)
                    .on_submit(Message::SubmitPassword2FA)
                    .style(dark_input)
                    .padding(10),
                button("Confirmar 2FA").on_press(Message::SubmitPassword2FA).style(nav_button(true)),
            ]
            .spacing(12),
        )
        .padding(24)
        .style(panel_box)
        .into(),

        _ => {
            let tabs = row![
                button("QR Code")
                    .on_press(Message::SwitchAuthTab(AuthSubTab::QrCode))
                    .style(nav_button(model.auth_tab == AuthSubTab::QrCode)),
                button("Telefone (+DDD)")
                    .on_press(Message::SwitchAuthTab(AuthSubTab::Telefone))
                    .style(nav_button(model.auth_tab == AuthSubTab::Telefone)),
            ]
            .spacing(8);

            let tab_panel: Element<'_, Message> = match model.auth_tab {
                AuthSubTab::QrCode => {
                    let qr_area: Element<'_, Message> = if let Some(ref data) = model.qr_data {
                        qr_code(data).cell_size(5).into()
                    } else {
                        column![
                            text("Clique em Gerar QR Code para vincular via Dispositivos no Telegram.").size(13).color(TEXT_MUTED),
                            button("Gerar QR Code").on_press(Message::StartQrLogin).style(nav_button(true)),
                        ]
                        .spacing(10)
                        .into()
                    };
                    column![qr_area].spacing(12).into()
                }
                AuthSubTab::Telefone => column![
                    text("Numero com DDD (ex.: +55 11 98765-4321)").size(14),
                    text_input("+55 ...", &model.phone_input)
                        .on_input(Message::PhoneChanged)
                        .on_submit(Message::SendPhoneCode)
                        .style(dark_input)
                        .padding(10),
                    button("Enviar Codigo").on_press(Message::SendPhoneCode).style(nav_button(true)),
                ]
                .spacing(10)
                .into(),
            };

            let api_card = container(
                column![
                    text("Credenciais API (Cofre Seguro DPAPI / Secret Service)").size(13).color(ACCENT_GREEN),
                    row![
                        text_input("API ID (opcional se embutido)", &model.api_id_input)
                            .on_input(Message::ApiIdChanged)
                            .style(dark_input)
                            .padding(8),
                        text_input("API Hash (32 hex)", &model.api_hash_input)
                            .secure(true)
                            .on_input(Message::ApiHashChanged)
                            .style(dark_input)
                            .padding(8),
                    ]
                    .spacing(8),
                    button("Inicializar Sessao Segura").on_press(Message::StartConnect).style(nav_button(true)),
                ]
                .spacing(8),
            )
            .padding(14)
            .style(panel_box);

            column![tabs, container(tab_panel).padding(20).style(panel_box), api_card]
                .spacing(14)
                .into()
        }
    };

    container(
        column![header, body]
            .spacing(20)
            .max_width(560),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .center_x(Length::Fill)
    .center_y(Length::Fill)
    .padding(24)
    .into()
}
