use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum DebugLevel {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
    Fatal,
}

impl DebugLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Trace => "TRACE",
            Self::Debug => "DEBUG",
            Self::Info => "INFO",
            Self::Warn => "WARN",
            Self::Error => "ERROR",
            Self::Fatal => "FATAL",
        }
    }

    pub fn is_error_stream(self) -> bool {
        matches!(self, Self::Warn | Self::Error | Self::Fatal)
    }

    pub fn all() -> &'static [DebugLevel] {
        &[
            Self::Trace,
            Self::Debug,
            Self::Info,
            Self::Warn,
            Self::Error,
            Self::Fatal,
        ]
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EventOrigin {
    RustUi,
    RustCore,
    RustWebdav,
    RustVfs,
    GoMtproto,
    GoCloner,
    GoForum,
    ExtMedia,
}

impl EventOrigin {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::RustUi => "rust-ui",
            Self::RustCore => "rust-core",
            Self::RustWebdav => "rust-webdav",
            Self::RustVfs => "rust-vfs",
            Self::GoMtproto => "go-mtproto",
            Self::GoCloner => "go-cloner",
            Self::GoForum => "go-forum",
            Self::ExtMedia => "ext-media",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum KnownErrorCode {
    #[serde(rename = "MTPROTO_FLOOD_WAIT")]
    MtprotoFloodWait,
    #[serde(rename = "MTPROTO_FILE_REF_EXPIRED")]
    MtprotoFileRefExpired,
    #[serde(rename = "MTPROTO_CHAT_ADMIN_REQUIRED")]
    MtprotoChatAdminRequired,
    #[serde(rename = "MTPROTO_SESSION_REVOKED")]
    MtprotoSessionRevoked,
    #[serde(rename = "VFS_WINFSP_NOT_FOUND")]
    VfsWinfspNotFound,
    #[serde(rename = "VFS_FUSE3_UNAVAILABLE")]
    VfsFuse3Unavailable,
    #[serde(rename = "VFS_RCLONE_EXITED")]
    VfsRcloneExited,
    #[serde(rename = "WEBDAV_UNAUTHORIZED")]
    WebdavUnauthorized,
    #[serde(rename = "SQLITE_BUSY_LOCK")]
    SqliteBusyLock,
    #[serde(rename = "FFMPEG_UNAVAILABLE")]
    FfmpegUnavailable,
    #[serde(rename = "IPC_DAEMON_DISCONNECTED")]
    IpcDaemonDisconnected,
}

impl KnownErrorCode {
    pub fn hint(&self) -> &'static str {
        match self {
            Self::MtprotoFloodWait => "Limite de taxa do Telegram atingido; aumente os atrasos anti-ban.",
            Self::MtprotoFileRefExpired => "Referencia temporal expirou; sistema realiza re-fetch automatico.",
            Self::MtprotoChatAdminRequired => "Sem permissao de envio/admin no canal de destino.",
            Self::MtprotoSessionRevoked => "Sessao encerrada pelo usuario no Telegram; refaca login.",
            Self::VfsWinfspNotFound => "Driver WinFsp nao encontrado; clique em Instalar WinFsp.",
            Self::VfsFuse3Unavailable => "FUSE3 ausente ou sem permissao em /dev/fuse (sudo apt install fuse3).",
            Self::VfsRcloneExited => "Processo rclone encerrou; verifique logs capturados.",
            Self::WebdavUnauthorized => "Token Bearer loopback ausente ou invalido.",
            Self::SqliteBusyLock => "Contencao transitoria no state.db; verifique antivirus/disco.",
            Self::FfmpegUnavailable => "ffmpeg/ffprobe ausentes no PATH/vendor; usando fallback sem extracao local.",
            Self::IpcDaemonDisconnected => "Conexao IPC com teledisco-mtproto interrompida; reinicio automatico.",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DebugEvent {
    pub seq: u64,
    pub ts_utc: String,
    pub level: DebugLevel,
    pub origin: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub trace_id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub job_id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub mount_id: String,
    #[serde(default)]
    pub dc_id: i32,
    #[serde(default)]
    pub chat_id: i64,
    #[serde(default)]
    pub topic_id: i64,
    #[serde(default)]
    pub msg_id: i64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub error_code: String,
    #[serde(default)]
    pub latency_ms: u64,
    pub message: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub context: BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HardwareMetrics {
    pub cpu_percent: f32,
    pub core_rss_mb: f64,
    pub daemon_rss_mb: f64,
    pub rclone_rss_mb: f64,
    pub system_free_mb: u64,
    pub download_mbps: f64,
    pub upload_mbps: f64,
    pub previas_used_mb: f64,
    pub previas_limit_mb: f64,
    pub active_jobs: usize,
    pub active_mounts: usize,
    pub rpc_latency_ms: u64,
    pub warn_count: u64,
    pub error_count: u64,
}
