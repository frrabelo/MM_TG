#![allow(non_snake_case)]
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod state;
mod theme;
mod views;

use iced::widget::{button, column, container, qr_code, row, text};
use iced::{window, Element, Length, Subscription, Task};
use state::{AuthSubTab, CloneSubTab, DesktopModel, MainTab, Message, UiToast};
use std::sync::Arc;
use std::time::Duration;
use theme::{neon_theme, panel_box, sidebar_box, ACCENT_CYAN, ACCENT_GREEN, ACCENT_PINK, TEXT_MUTED};
use maumaugram_core::db::{CloneJobRecord, MountProfile};
use maumaugram_core::thumbs::open_in_file_manager;
use maumaugram_core::{Engine, SessionStatus, VaultSecrets};
use maumaugram_debug::DebugLevel;

pub fn main() -> iced::Result {
    let args: Vec<String> = std::env::args().collect();
    let force_portable = args.iter().any(|a| a == "--portable");
    let headless = args.iter().any(|a| a == "--headless");

    let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
    let (engine, init_snapshot) = rt.block_on(async {
        let eng = Engine::init(force_portable).expect("init engine");
        eng.startup().await;
        let snap = eng.snapshot().await;
        (eng, snap)
    });

    if headless {
        rt.block_on(async {
            let _ = engine.connect_saved_or_start(None).await;
            let _ = tokio::signal::ctrl_c().await;
            engine.shutdown().await;
        });
        return Ok(());
    }

    // Keep the core Tokio runtime alive on a dedicated background thread so WebDAV/IPC tasks
    // keep running without nesting inside iced's own Tokio runtime on the UI main thread.
    let (stop_rt_tx, stop_rt_rx) = std::sync::mpsc::channel::<()>();
    std::thread::spawn(move || {
        let _ = stop_rt_rx.recv();
        drop(rt);
    });

    let eng_for_app = Arc::clone(&engine);
    let init_snap_opt = std::sync::Mutex::new(Some(init_snapshot));
    let res = iced::application(
        "MauMauGram — TeleDisco + CloneChat",
        DesktopApp::update,
        DesktopApp::view,
    )
    .theme(DesktopApp::theme)
    .subscription(DesktopApp::subscription)
    .window_size(iced::Size::new(1040.0, 700.0))
    .exit_on_close_request(false)
    .run_with(move || {
        let snap = init_snap_opt
            .lock()
            .unwrap()
            .take()
            .expect("boot called once");
        DesktopApp::boot(Arc::clone(&eng_for_app), snap)
    });

    let _ = stop_rt_tx.send(());
    res
}

struct DesktopApp {
    engine: Arc<Engine>,
    model: DesktopModel,
}

impl DesktopApp {
    fn boot(engine: Arc<Engine>, snapshot: maumaugram_core::UiSnapshot) -> (Self, Task<Message>) {
        let init_opts = engine.options.read().clone();
        let model = DesktopModel {
            cache_gb_input: init_opts.cache_size_gb.to_string(),
            previas_gb_input: init_opts.previas_limit_gb.to_string(),
            options_draft: init_opts,
            snapshot,
            main_tab: MainTab::Unidade,
            clone_tab: CloneSubTab::Direta,
            auth_tab: AuthSubTab::QrCode,
            api_id_input: String::new(),
            api_hash_input: String::new(),
            phone_input: String::new(),
            otp_input: String::new(),
            twofa_input: String::new(),
            qr_data: None,
            new_mount: Default::default(),
            clone_draft: Default::default(),
            loaded_topics: Vec::new(),
            debug_events: engine.hub.recent_events(),
            debug_level: DebugLevel::Info,
            debug_origin_filter: String::new(),
            debug_search: String::new(),
            debug_paused: false,
            debug_selected_seq: None,
            toast: None,
        };

        let eng = Arc::clone(&engine);
        let startup_task = Task::perform(
            async move {
                let _ = eng.connect_saved_or_start(None).await;
                eng.snapshot().await
            },
            Message::SnapshotReady,
        );

        (Self { engine, model }, startup_task)
    }

    fn theme(&self) -> iced::Theme {
        neon_theme()
    }

    fn subscription(&self) -> Subscription<Message> {
        let tick = iced::time::every(Duration::from_millis(120)).map(|_| Message::Tick);
        let close = window::close_requests().map(Message::WindowCloseRequested);
        Subscription::batch([tick, close])
    }

    fn update(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::Tick => {
                if !self.model.debug_paused {
                    self.model.debug_events = self.engine.hub.recent_events();
                    if self.model.qr_data.is_none() {
                        if let Some(url) = self.model.debug_events.iter().rev().find_map(|e| {
                            e.context.get("qr_url").and_then(|v| v.as_str()).map(|s| s.to_string())
                        }) {
                            if let Ok(d) = qr_code::Data::new(&url) {
                                self.model.qr_data = Some(d);
                            }
                        }
                    }
                }
                let eng = Arc::clone(&self.engine);
                return Task::perform(async move { eng.snapshot().await }, Message::SnapshotReady);
            }
            Message::SnapshotReady(s) => {
                self.model.snapshot = s;
                Task::none()
            }
            Message::WindowCloseRequested(_) => {
                let eng = Arc::clone(&self.engine);
                Task::perform(async move { eng.shutdown().await }, |_| Message::ForceQuit)
            }
            Message::ForceQuit => iced::exit(),
            Message::ActionFeedback(res) => {
                match res {
                    Ok(ok) => {
                        self.model.toast = Some(UiToast { text: ok, is_error: false });
                    }
                    Err(e) => {
                        self.model.toast = Some(UiToast { text: e, is_error: true });
                    }
                }
                Task::none()
            }
            Message::SwitchAuthTab(t) => {
                self.model.auth_tab = t;
                Task::none()
            }
            Message::SwitchMainTab(t) => {
                self.model.main_tab = t;
                Task::none()
            }
            Message::SwitchCloneSubTab(t) => {
                self.model.clone_tab = t;
                Task::none()
            }
            Message::ApiIdChanged(v) => {
                self.model.api_id_input = v;
                Task::none()
            }
            Message::ApiHashChanged(v) => {
                self.model.api_hash_input = v;
                Task::none()
            }
            Message::PhoneChanged(v) => {
                self.model.phone_input = v;
                Task::none()
            }
            Message::OtpCodeChanged(v) => {
                self.model.otp_input = v;
                Task::none()
            }
            Message::Password2FAChanged(v) => {
                self.model.twofa_input = v;
                Task::none()
            }
            Message::StartConnect => {
                let api_id: i32 = self.model.api_id_input.trim().parse().unwrap_or(0);
                let api_hash = self.model.api_hash_input.trim().to_string();
                let eng = Arc::clone(&self.engine);
                Task::perform(
                    async move {
                        let mut sec = VaultSecrets::default();
                        sec.api_id = api_id;
                        sec.api_hash = api_hash;
                        if api_id > 0 {
                            let _ = eng.vault.save(&sec, None).await;
                        }
                        eng.connect_saved_or_start(Some(sec))
                            .await
                            .map(|_| "Cliente MTProto conectado.".to_string())
                            .map_err(|e| e.to_string())
                    },
                    Message::ActionFeedback,
                )
            }
            Message::StartQrLogin => {
                let eng = Arc::clone(&self.engine);
                Task::perform(
                    async move {
                        let r = eng.daemon.call("start_qr", serde_json::json!({})).await;
                        match r {
                            Ok(resp) if resp.ok => Ok("QR Code solicitado...".to_string()),
                            Ok(resp) => Err(resp.error),
                            Err(e) => Err(e.to_string()),
                        }
                    },
                    Message::ActionFeedback,
                )
            }
            Message::SendPhoneCode => {
                let phone = self.model.phone_input.clone();
                let eng = Arc::clone(&self.engine);
                Task::perform(
                    async move {
                        match eng.daemon.call("send_code", serde_json::json!({ "phone": phone })).await {
                            Ok(r) if r.ok => {
                                *eng.status.write() = SessionStatus::AguardandoCodigo;
                                Ok("Codigo enviado!".to_string())
                            }
                            Ok(r) => Err(r.error),
                            Err(e) => Err(e.to_string()),
                        }
                    },
                    Message::ActionFeedback,
                )
            }
            Message::SubmitOtpCode => {
                let code = self.model.otp_input.clone();
                let eng = Arc::clone(&self.engine);
                Task::perform(
                    async move {
                        match eng.daemon.call("sign_in", serde_json::json!({ "code": code })).await {
                            Ok(r) if r.ok => {
                                let need_pw = r.payload.get("need_password").and_then(|v| v.as_bool()).unwrap_or(false);
                                *eng.status.write() = if need_pw {
                                    SessionStatus::AguardandoSenha2FA
                                } else {
                                    SessionStatus::Conectado
                                };
                                let _ = eng.refresh_dialogs().await;
                                Ok("Autenticado!".to_string())
                            }
                            Ok(r) => Err(r.error),
                            Err(e) => Err(e.to_string()),
                        }
                    },
                    Message::ActionFeedback,
                )
            }
            Message::SubmitPassword2FA => {
                let pw = self.model.twofa_input.clone();
                self.model.twofa_input.clear();
                let eng = Arc::clone(&self.engine);
                Task::perform(
                    async move {
                        match eng.daemon.call("check_2fa", serde_json::json!({ "password": pw })).await {
                            Ok(r) if r.ok => {
                                *eng.status.write() = SessionStatus::Conectado;
                                let _ = eng.refresh_dialogs().await;
                                Ok("2FA validado!".to_string())
                            }
                            Ok(r) => Err(r.error),
                            Err(e) => Err(e.to_string()),
                        }
                    },
                    Message::ActionFeedback,
                )
            }
            Message::LogoutClicked => {
                let eng = Arc::clone(&self.engine);
                Task::perform(
                    async move {
                        eng.mounts.lock().await.unmount_all();
                        let _ = eng.daemon.call("logout", serde_json::json!({})).await;
                        eng.vault.clear();
                        *eng.status.write() = SessionStatus::Desconectado;
                        Ok("Sessao encerrada.".to_string())
                    },
                    Message::ActionFeedback,
                )
            }
            Message::MountMainClicked => {
                let eng = Arc::clone(&self.engine);
                let target = self.model.snapshot.options.main_letter_or_dir.clone();
                Task::perform(
                    async move {
                        let resp = eng.daemon.call("ensure_main_channel", serde_json::json!({})).await.map_err(|e| e.to_string())?;
                        if !resp.ok {
                            return Err(resp.error);
                        }
                        let ch_id = resp.payload.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
                        let ch_hash = resp.payload.get("access_hash").and_then(|v| v.as_i64()).unwrap_or(0);
                        let profile = MountProfile {
                            mount_id: "main-teledisco".to_string(),
                            display_name: "TeleDisco".to_string(),
                            kind: "teledisco_main".to_string(),
                            chat_id: ch_id,
                            access_hash: ch_hash,
                            topic_id: 0,
                            access_mode: "rw".to_string(),
                            mount_target: target,
                            auto_mount: true,
                            layout_mode: "categorized".to_string(),
                            last_indexed_msg_id: 0,
                        };
                        eng.mount_custom_target(profile)
                            .await
                            .map(|p| format!("Unidade montada em {p}"))
                            .map_err(|e| e.to_string())
                    },
                    Message::ActionFeedback,
                )
            }
            Message::UnmountClicked(id) => {
                let eng = Arc::clone(&self.engine);
                Task::perform(
                    async move {
                        eng.unmount_profile(&id).await;
                        Ok(format!("Unidade '{id}' desmontada."))
                    },
                    Message::ActionFeedback,
                )
            }
            Message::OpenMountClicked(p) => {
                open_in_file_manager(&p);
                Task::none()
            }
            Message::RefreshDialogsClicked => {
                let eng = Arc::clone(&self.engine);
                Task::perform(
                    async move {
                        eng.refresh_dialogs()
                            .await
                            .map(|l| format!("{} chats carregados.", l.len()))
                            .map_err(|e| e.to_string())
                    },
                    Message::ActionFeedback,
                )
            }
            Message::ToggleNewMountForm => {
                self.model.new_mount.open = !self.model.new_mount.open;
                Task::none()
            }
            Message::NewMountDialogSelected(idx) => {
                self.model.new_mount.selected_dialog_idx = Some(idx);
                Task::none()
            }
            Message::NewMountReadWriteToggled(v) => {
                self.model.new_mount.allow_rw = v;
                Task::none()
            }
            Message::NewMountTopicChanged(v) => {
                self.model.new_mount.topic_id_text = v;
                Task::none()
            }
            Message::NewMountTargetChanged(v) => {
                self.model.new_mount.target_input = v;
                Task::none()
            }
            Message::BrowseLinuxMountDir => {
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    self.model.new_mount.target_input = dir.to_string_lossy().into_owned();
                }
                Task::none()
            }
            Message::MountCustomSubmit => {
                let Some(idx) = self.model.new_mount.selected_dialog_idx else {
                    self.model.toast = Some(UiToast { text: "Selecione um canal/forum.".into(), is_error: true });
                    return Task::none();
                };
                let Some(d) = self.model.snapshot.dialogs.get(idx).cloned() else {
                    return Task::none();
                };
                let topic_id: i64 = self.model.new_mount.topic_id_text.trim().parse().unwrap_or(0);
                let rw = self.model.new_mount.allow_rw && d.can_post;
                let target = self.model.new_mount.target_input.clone();
                let profile = MountProfile {
                    mount_id: format!("custom-{}-{topic_id}", d.key),
                    display_name: d.title.clone(),
                    kind: d.kind.clone(),
                    chat_id: d.id,
                    access_hash: d.access_hash,
                    topic_id,
                    access_mode: if rw { "rw".to_string() } else { "ro".to_string() },
                    mount_target: target,
                    auto_mount: false,
                    layout_mode: if d.forum && topic_id == 0 { "forum_topics".to_string() } else { "categorized".to_string() },
                    last_indexed_msg_id: 0,
                };
                self.model.new_mount.open = false;
                let eng = Arc::clone(&self.engine);
                Task::perform(
                    async move {
                        eng.mount_custom_target(profile)
                            .await
                            .map(|p| format!("Canal/Forum montado em {p}"))
                            .map_err(|e| e.to_string())
                    },
                    Message::ActionFeedback,
                )
            }
            Message::CloneSourceSelected(idx) => {
                self.model.clone_draft.source_idx = Some(idx);
                Task::none()
            }
            Message::CloneDestKindChanged(k) => {
                self.model.clone_draft.dest_kind = k;
                Task::none()
            }
            Message::CloneDestChannelSelected(idx) => {
                self.model.clone_draft.dest_channel_idx = Some(idx);
                Task::none()
            }
            Message::CloneDestLocalChanged(v) => {
                self.model.clone_draft.dest_local_dir = v;
                Task::none()
            }
            Message::BrowseCloneDestDir => {
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    self.model.clone_draft.dest_local_dir = dir.to_string_lossy().into_owned();
                }
                Task::none()
            }
            Message::CloneDestSubpathChanged(v) => {
                self.model.clone_draft.dest_vfs_subpath = v;
                Task::none()
            }
            Message::CloneForumSrcLinkChanged(v) => {
                self.model.clone_draft.forum_src_link = v;
                Task::none()
            }
            Message::CloneForumDstLinkChanged(v) => {
                self.model.clone_draft.forum_dst_link = v;
                Task::none()
            }
            Message::ToggleMediaFilter(i) => {
                if i == 0 {
                    let nv = !self.model.clone_draft.media_filters[0];
                    self.model.clone_draft.media_filters[0] = nv;
                } else {
                    self.model.clone_draft.media_filters[0] = false;
                    self.model.clone_draft.media_filters[i] = !self.model.clone_draft.media_filters[i];
                }
                Task::none()
            }
            Message::ToggleTruncate1024(v) => { self.model.clone_draft.truncate_1024 = v; Task::none() }
            Message::ToggleExtractInline(v) => { self.model.clone_draft.extract_inline = v; Task::none() }
            Message::ToggleExtractTextLinks(v) => { self.model.clone_draft.extract_text_links = v; Task::none() }
            Message::ToggleDumpJson(v) => { self.model.clone_draft.dump_json = v; Task::none() }
            Message::ToggleRefetchFileRef(v) => { self.model.clone_draft.refetch_file_ref = v; Task::none() }
            Message::ToggleExtractFFmpeg(v) => { self.model.clone_draft.extract_ffmpeg = v; Task::none() }
            Message::ToggleSequentialRename(v) => { self.model.clone_draft.sequential_rename = v; Task::none() }
            Message::ToggleForceReupload(v) => { self.model.clone_draft.force_reupload = v; Task::none() }
            Message::CustomCaptionChanged(v) => { self.model.clone_draft.custom_caption = v; Task::none() }
            Message::SplitSizeChanged(v) => { self.model.clone_draft.split_mib = v; Task::none() }
            Message::DelayUserChanged(v) => { self.model.clone_draft.user_delay_s = v; Task::none() }
            Message::DelayBotChanged(v) => { self.model.clone_draft.bot_delay_s = v; Task::none() }
            Message::StartCloneJob => {
                let job_id = format!("job-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
                let src = self.model.clone_draft.source_idx.and_then(|i| self.model.snapshot.dialogs.get(i).cloned());
                let Some(src_dialog) = src else {
                    self.model.toast = Some(UiToast { text: "Escolha um canal de origem.".into(), is_error: true });
                    return Task::none();
                };
                let dst = self.model.clone_draft.dest_channel_idx.and_then(|i| self.model.snapshot.dialogs.get(i).cloned());
                let job_mode = match self.model.clone_tab {
                    CloneSubTab::Direta => "direct_forward",
                    CloneSubTab::Protegidos => "protected_hybrid",
                    CloneSubTab::ForunsTopicos => "forum_topic",
                    CloneSubTab::BaixarOuVfs if self.model.clone_draft.dest_kind == "local_dir" => "offline_download",
                    CloneSubTab::BaixarOuVfs => "clone_to_mount",
                    CloneSubTab::FilaCadencia => "protected_hybrid",
                };
                let types: Vec<usize> = if self.model.clone_draft.media_filters[0] {
                    vec![0]
                } else {
                    (1..10).filter(|i| self.model.clone_draft.media_filters[*i]).collect()
                };
                let spec_json = serde_json::json!({
                    "job_id": job_id,
                    "mode": job_mode,
                    "auth_role": "user",
                    "source_chat_id": src_dialog.id,
                    "source_access_hash": src_dialog.access_hash,
                    "dest_kind": self.model.clone_draft.dest_kind,
                    "dest_chat_id": dst.as_ref().map(|d| d.id).unwrap_or(0),
                    "dest_access_hash": dst.as_ref().map(|d| d.access_hash).unwrap_or(0),
                    "dest_local_dir": self.model.clone_draft.dest_local_dir,
                    "dest_subpath": self.model.clone_draft.dest_vfs_subpath,
                    "media_types": types,
                    "split_size_mib": self.model.clone_draft.split_mib.parse::<i64>().unwrap_or(1900),
                    "force_reupload": self.model.clone_draft.force_reupload,
                    "refetch_file_ref": self.model.clone_draft.refetch_file_ref,
                    "extract_ffmpeg": self.model.clone_draft.extract_ffmpeg,
                    "sequential_rename": self.model.clone_draft.sequential_rename,
                    "caption": {
                        "truncate_1024": self.model.clone_draft.truncate_1024,
                        "extract_inline_links": self.model.clone_draft.extract_inline,
                        "extract_text_links": self.model.clone_draft.extract_text_links,
                        "custom_caption": self.model.clone_draft.custom_caption,
                    },
                    "cadence": {
                        "user_delay_seconds": self.model.clone_draft.user_delay_s.parse::<i32>().unwrap_or(10),
                        "bot_delay_seconds": self.model.clone_draft.bot_delay_s.parse::<i32>().unwrap_or(1),
                        "skip_delay_seconds": 3,
                        "batch_pause_every_n": 1000,
                        "batch_pause_seconds": 480,
                        "auto_restart_min": 60,
                    },
                    "perm_policy": "pause"
                });

                let now = chrono::Utc::now().timestamp_millis();
                let rec = CloneJobRecord {
                    job_id: job_id.clone(),
                    job_mode: job_mode.to_string(),
                    source_spec_json: format!("{}", src_dialog.id),
                    dest_spec_json: self.model.clone_draft.dest_kind.clone(),
                    options_json: spec_json.to_string(),
                    auth_role: "user".to_string(),
                    status: "running".to_string(),
                    last_contiguous_id: 0,
                    processed_count: 0,
                    skipped_count: 0,
                    error_count: 0,
                    created_at: now,
                    updated_at: now,
                };
                let eng = Arc::clone(&self.engine);
                Task::perform(
                    async move {
                        let _ = eng.db.upsert_clone_job(&rec);
                        let resp = eng
                            .daemon
                            .call("start_clone", serde_json::json!({ "spec": spec_json, "start_after_id": 0 }))
                            .await
                            .map_err(|e| e.to_string())?;
                        if !resp.ok {
                            return Err(resp.error);
                        }
                        Ok(format!("Clonagem {job_id} iniciada."))
                    },
                    Message::ActionFeedback,
                )
            }
            Message::CancelCloneJob(id) => {
                let eng = Arc::clone(&self.engine);
                Task::perform(
                    async move {
                        let _ = eng.daemon.call("cancel_clone", serde_json::json!({ "job_id": id })).await;
                        Ok(format!("Cancelamento enviado para {id}."))
                    },
                    Message::ActionFeedback,
                )
            }
            Message::OptAutoMount(v) => { self.model.options_draft.auto_mount = v; Task::none() }
            Message::OptAutoStart(v) => { self.model.options_draft.auto_start = v; Task::none() }
            Message::OptMiniaturas(v) => { self.model.options_draft.miniaturas = v; Task::none() }
            Message::OptAllowOtherLinux(v) => { self.model.options_draft.allow_other_linux = v; Task::none() }
            Message::OptCacheGbChanged(v) => { self.model.cache_gb_input = v; Task::none() }
            Message::OptPreviasGbChanged(v) => { self.model.previas_gb_input = v; Task::none() }
            Message::SaveOptionsClicked => {
                let mut opts = self.model.options_draft.clone();
                opts.cache_size_gb = self.model.cache_gb_input.parse().unwrap_or(10).clamp(1, 500);
                opts.previas_limit_gb = self.model.previas_gb_input.parse().unwrap_or(1).clamp(1, 50);
                let eng = Arc::clone(&self.engine);
                Task::perform(
                    async move {
                        eng.save_options(opts).await.map(|_| "Opcoes salvas.".to_string()).map_err(|e| e.to_string())
                    },
                    Message::ActionFeedback,
                )
            }
            Message::ClearPreviasClicked => {
                let n = self.engine.previas.clear();
                self.model.toast = Some(UiToast { text: format!("{n} arquivos de previa limpos."), is_error: false });
                Task::none()
            }
            Message::DebugLevelChanged(lvl) => {
                self.model.debug_level = lvl;
                self.engine.hub.set_min_ui_level(lvl);
                Task::none()
            }
            Message::DebugSearchChanged(s) => {
                self.model.debug_search = s;
                Task::none()
            }
            Message::DebugTogglePause(v) => {
                self.model.debug_paused = v;
                Task::none()
            }
            Message::DebugClearScreen => {
                self.engine.hub.clear_ui_ring();
                self.model.debug_events.clear();
                Task::none()
            }
            Message::DebugSelectEvent(seq) => {
                self.model.debug_selected_seq = Some(seq);
                Task::none()
            }
            Message::OpenLogsFolder => {
                open_in_file_manager(&self.engine.paths.logs_dir.to_string_lossy());
                Task::none()
            }
            Message::ExportDiagnosticZip => {
                if let Some(save_path) = rfd::FileDialog::new()
                    .set_file_name("maumaugram-diagnostico.zip")
                    .save_file()
                {
                    match maumaugram_debug::export_sanitized_zip(&self.engine.hub, &self.engine.paths.logs_dir, &save_path) {
                        Ok(()) => {
                            self.model.toast = Some(UiToast {
                                text: format!("Diagnostico sanitizado salvo em {}", save_path.display()),
                                is_error: false,
                            });
                        }
                        Err(e) => {
                            self.model.toast = Some(UiToast { text: e.to_string(), is_error: true });
                        }
                    }
                }
                Task::none()
            }
            _ => Task::none(),
        }
    }

    fn view(&self) -> Element<'_, Message> {
        let s = &self.model.snapshot;
        let logged_in = matches!(s.status, SessionStatus::Conectado | SessionStatus::Montado);

        let base: Element<'_, Message> = if !logged_in {
            views::login::view(&self.model)
        } else {
            let sidebar = container(
                column![
                    text("MauMauGram").size(20).color(ACCENT_CYAN),
                    text("Telegram HD & Clonador").size(11).color(TEXT_MUTED),
                    button("Unidade & Montagens")
                        .on_press(Message::SwitchMainTab(MainTab::Unidade))
                        .style(theme::nav_button(self.model.main_tab == MainTab::Unidade))
                        .width(Length::Fill),
                    button("Clonador (Menu)")
                        .on_press(Message::SwitchMainTab(MainTab::Clonador))
                        .style(theme::nav_button(self.model.main_tab == MainTab::Clonador))
                        .width(Length::Fill),
                    button("Sincronizar")
                        .on_press(Message::SwitchMainTab(MainTab::Sincronizar))
                        .style(theme::nav_button(self.model.main_tab == MainTab::Sincronizar))
                        .width(Length::Fill),
                    button("Opcoes")
                        .on_press(Message::SwitchMainTab(MainTab::Opcoes))
                        .style(theme::nav_button(self.model.main_tab == MainTab::Opcoes))
                        .width(Length::Fill),
                    button(text(format!("Debug Realtime ({})", s.metrics.error_count)))
                        .on_press(Message::SwitchMainTab(MainTab::DebugRealtime))
                        .style(theme::nav_button(self.model.main_tab == MainTab::DebugRealtime))
                        .width(Length::Fill),
                    container(
                        column![
                            text(&s.user_display).size(12).color(ACCENT_GREEN),
                            text("Rust + Go · Sem JS").size(10).color(TEXT_MUTED),
                        ]
                        .spacing(2),
                    )
                    .padding(10)
                    .style(panel_box)
                    .width(Length::Fill),
                ]
                .spacing(10)
                .padding(14),
            )
            .width(Length::Fixed(225.0))
            .height(Length::Fill)
            .style(sidebar_box);

            let content = match self.model.main_tab {
                MainTab::Unidade => views::unidade::view(&self.model),
                MainTab::Clonador => views::clonador::view(&self.model),
                MainTab::Sincronizar => views::sincronizar::view(&self.model),
                MainTab::Opcoes => views::opcoes::view(&self.model),
                MainTab::DebugRealtime => views::debug::view(&self.model),
            };

            row![sidebar, container(content).width(Length::Fill).height(Length::Fill)].into()
        };

        if let Some(ref t) = self.model.toast {
            let banner = container(
                text(&t.text)
                    .size(13)
                    .color(if t.is_error { ACCENT_PINK } else { ACCENT_GREEN }),
            )
            .padding(10)
            .style(panel_box)
            .width(Length::Fill);
            column![base, banner].into()
        } else {
            base
        }
    }
}
