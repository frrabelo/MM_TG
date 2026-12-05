use iced::widget::qr_code;
use serde::{Deserialize, Serialize};
use maumaugram_core::{AppOptions, DialogItem, ForumTopicItem, UiSnapshot};
use maumaugram_debug::{DebugEvent, DebugLevel};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MainTab {
    Unidade,
    Clonador,
    Sincronizar,
    Opcoes,
    DebugRealtime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloneSubTab {
    Direta,
    Protegidos,
    ForunsTopicos,
    BaixarOuVfs,
    FilaCadencia,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthSubTab {
    QrCode,
    Telefone,
}

#[derive(Debug, Clone)]
pub enum Message {
    Tick,
    ForceQuit,
    WindowCloseRequested(iced::window::Id),
    SwitchAuthTab(AuthSubTab),
    SwitchMainTab(MainTab),
    SwitchCloneSubTab(CloneSubTab),

    // Auth inputs & actions
    ApiIdChanged(String),
    ApiHashChanged(String),
    PhoneChanged(String),
    OtpCodeChanged(String),
    Password2FAChanged(String),
    StartConnect,
    SendPhoneCode,
    SubmitOtpCode,
    SubmitPassword2FA,
    StartQrLogin,
    LogoutClicked,

    // Unidade & Multi-Mount (Montar qualquer Canal/Forum)
    MountMainClicked,
    UnmountClicked(String),
    OpenMountClicked(String),
    RefreshDialogsClicked,
    ToggleNewMountForm,
    NewMountDialogSelected(usize),
    NewMountReadWriteToggled(bool),
    NewMountTopicChanged(String),
    NewMountTargetChanged(String),
    BrowseLinuxMountDir,
    MountCustomSubmit,

    // Clonador (Menu Personalizado Doadora)
    CloneSourceSelected(usize),
    CloneDestKindChanged(String), // channel | local_dir | mount
    CloneDestChannelSelected(usize),
    CloneDestLocalChanged(String),
    BrowseCloneDestDir,
    CloneDestSubpathChanged(String),
    CloneForumSrcLinkChanged(String),
    CloneForumDstLinkChanged(String),
    LoadForumTopics(i64, i64),
    ToggleMediaFilter(usize),
    ToggleTruncate1024(bool),
    ToggleExtractInline(bool),
    ToggleExtractTextLinks(bool),
    ToggleDumpJson(bool),
    ToggleRefetchFileRef(bool),
    ToggleExtractFFmpeg(bool),
    ToggleSequentialRename(bool),
    ToggleForceReupload(bool),
    CustomCaptionChanged(String),
    SplitSizeChanged(String),
    DelayUserChanged(String),
    DelayBotChanged(String),
    StartCloneJob,
    CancelCloneJob(String),

    // Opcoes
    OptAutoMount(bool),
    OptAutoStart(bool),
    OptMiniaturas(bool),
    OptCacheGbChanged(String),
    OptPreviasGbChanged(String),
    OptAllowOtherLinux(bool),
    SaveOptionsClicked,
    ClearPreviasClicked,

    // Debug Realtime
    DebugLevelChanged(DebugLevel),
    DebugSearchChanged(String),
    DebugOriginChanged(String),
    DebugTogglePause(bool),
    DebugClearScreen,
    DebugSelectEvent(u64),
    ExportDiagnosticZip,
    OpenLogsFolder,

    // Async completions
    SnapshotReady(UiSnapshot),
    DebugBatchReady(Vec<DebugEvent>),
    ActionFeedback(Result<String, String>),
    QrGenerated(Option<String>),
    TopicsLoaded(Result<Vec<ForumTopicItem>, String>),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewMountDraft {
    pub open: bool,
    pub selected_dialog_idx: Option<usize>,
    pub topic_id_text: String,
    pub allow_rw: bool,
    pub target_input: String,
}

impl Default for NewMountDraft {
    fn default() -> Self {
        Self {
            open: false,
            selected_dialog_idx: None,
            topic_id_text: String::new(),
            allow_rw: false,
            target_input: if cfg!(windows) {
                "M:".to_string()
            } else {
                String::new()
            },
        }
    }
}

#[derive(Debug, Clone)]
pub struct CloneDraft {
    pub source_idx: Option<usize>,
    pub dest_kind: String, // channel | local_dir | mount
    pub dest_channel_idx: Option<usize>,
    pub dest_local_dir: String,
    pub dest_vfs_subpath: String,
    pub forum_src_link: String,
    pub forum_dst_link: String,
    pub media_filters: [bool; 10], // 0 = All, 1..9 individual
    pub truncate_1024: bool,
    pub extract_inline: bool,
    pub extract_text_links: bool,
    pub dump_json: bool,
    pub refetch_file_ref: bool,
    pub extract_ffmpeg: bool,
    pub sequential_rename: bool,
    pub force_reupload: bool,
    pub custom_caption: String,
    pub split_mib: String,
    pub user_delay_s: String,
    pub bot_delay_s: String,
}

impl Default for CloneDraft {
    fn default() -> Self {
        let mut mf = [false; 10];
        mf[0] = true;
        Self {
            source_idx: None,
            dest_kind: "channel".to_string(),
            dest_channel_idx: None,
            dest_local_dir: String::new(),
            dest_vfs_subpath: "/Clonados".to_string(),
            forum_src_link: String::new(),
            forum_dst_link: String::new(),
            media_filters: mf,
            truncate_1024: true,
            extract_inline: true,
            extract_text_links: true,
            dump_json: false,
            refetch_file_ref: true,
            extract_ffmpeg: true,
            sequential_rename: false,
            force_reupload: false,
            custom_caption: String::new(),
            split_mib: "1900".to_string(),
            user_delay_s: "10".to_string(),
            bot_delay_s: "1".to_string(),
        }
    }
}

pub struct UiToast {
    pub text: String,
    pub is_error: bool,
}

pub struct DesktopModel {
    pub snapshot: UiSnapshot,
    pub main_tab: MainTab,
    pub clone_tab: CloneSubTab,
    pub auth_tab: AuthSubTab,

    pub api_id_input: String,
    pub api_hash_input: String,
    pub phone_input: String,
    pub otp_input: String,
    pub twofa_input: String,
    pub qr_data: Option<qr_code::Data>,

    pub new_mount: NewMountDraft,
    pub clone_draft: CloneDraft,
    pub loaded_topics: Vec<ForumTopicItem>,
    pub options_draft: AppOptions,
    pub cache_gb_input: String,
    pub previas_gb_input: String,

    pub debug_events: Vec<DebugEvent>,
    pub debug_level: DebugLevel,
    pub debug_origin_filter: String,
    pub debug_search: String,
    pub debug_paused: bool,
    pub debug_selected_seq: Option<u64>,

    pub toast: Option<UiToast>,
}

impl DesktopModel {
    pub fn dialog_labels(dialogs: &[DialogItem]) -> Vec<String> {
        dialogs
            .iter()
            .map(|d| format!("{} [{}]", d.title, d.kind))
            .collect()
    }
}
