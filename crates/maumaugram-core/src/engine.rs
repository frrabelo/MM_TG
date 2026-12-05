use crate::db::{CloneJobRecord, MountProfile, StateDb};
use crate::index::IndexStore;
use crate::ipc::DaemonClient;
use crate::mount::{free_windows_letters, fuse3_available, winfsp_installed, MultiMountManager};
use crate::paths::AppPaths;
use crate::previas::PreviasLru;
use crate::vault::{SecretVault, VaultSecrets};
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::Mutex;
use maumaugram_debug::{DebugLevel, HardwareMetrics, TelemetryConfig, TelemetryHub};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SessionStatus {
    Desconectado,
    Reconectando,
    AguardandoQR,
    AguardandoCodigo,
    AguardandoSenha2FA,
    Conectado,
    Montado,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppOptions {
    pub auto_mount: bool,
    pub auto_start: bool,
    pub miniaturas: bool,
    pub cache_size_gb: u32,
    pub previas_limit_gb: u32,
    pub allow_other_linux: bool,
    pub winfsp_asked: bool,
    pub main_letter_or_dir: String,
}

impl Default for AppOptions {
    fn default() -> Self {
        Self {
            auto_mount: true,
            auto_start: false,
            miniaturas: true,
            cache_size_gb: 10,
            previas_limit_gb: 1,
            allow_other_linux: false,
            winfsp_asked: false,
            main_letter_or_dir: if cfg!(windows) {
                "T:".to_string()
            } else {
                String::new()
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DialogItem {
    pub key: String,
    pub id: i64,
    pub access_hash: i64,
    pub title: String,
    #[serde(default)]
    pub username: String,
    pub kind: String,
    pub creator: bool,
    pub can_post: bool,
    pub can_delete: bool,
    pub noforwards: bool,
    pub forum: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForumTopicItem {
    pub topic_id: i32,
    pub title: String,
    pub closed: bool,
    pub pinned: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActiveMountView {
    pub mount_id: String,
    pub display_name: String,
    pub kind: String,
    pub access_mode: String,
    pub target_path: String,
    pub port: u16,
    pub mounted: bool,
}

#[derive(Debug, Clone)]
pub struct UiSnapshot {
    pub status: SessionStatus,
    pub qr_url: Option<String>,
    pub user_display: String,
    pub error_banner: Option<String>,
    pub options: AppOptions,
    pub free_letters: Vec<String>,
    pub winfsp_ready: bool,
    pub fuse3_ready: bool,
    pub stats_files: usize,
    pub stats_dirs: usize,
    pub stats_bytes: u64,
    pub previas_files: usize,
    pub previas_bytes: u64,
    pub dialogs: Vec<DialogItem>,
    pub mount_profiles: Vec<MountProfile>,
    pub active_mounts: Vec<ActiveMountView>,
    pub clone_jobs: Vec<CloneJobRecord>,
    pub metrics: HardwareMetrics,
}

pub struct Engine {
    pub paths: AppPaths,
    pub db: Arc<StateDb>,
    pub vault: SecretVault,
    pub previas: Arc<PreviasLru>,
    pub hub: Arc<TelemetryHub>,
    pub daemon: DaemonClient,
    pub mounts: Mutex<MultiMountManager>,
    pub indices: RwLock<HashMap<String, Arc<RwLock<IndexStore>>>>,
    pub status: RwLock<SessionStatus>,
    pub qr_url: RwLock<Option<String>>,
    pub user_display: RwLock<String>,
    pub options: RwLock<AppOptions>,
    pub dialogs: RwLock<Vec<DialogItem>>,
}

impl Engine {
    pub fn init(force_portable: bool) -> anyhow::Result<Arc<Self>> {
        let paths = AppPaths::resolve(force_portable)?;
        let hub = TelemetryHub::new(TelemetryConfig::default_in(paths.logs_dir.clone()));
        maumaugram_debug::install_panic_hook(Arc::clone(&hub), paths.logs_dir.clone());

        let db = Arc::new(StateDb::open(&paths.data_dir.join("state.db"))?);
        let vault = SecretVault::new(&paths.config_dir);

        let options: AppOptions = db
            .get_setting("app_options")?
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        let previas_limit_bytes = (options.previas_limit_gb.max(1) as u64) * 1024 * 1024 * 1024;
        let previas = Arc::new(PreviasLru::open(paths.cache_dir.join("previas"), previas_limit_bytes)?);

        let ipc_token = uuid::Uuid::new_v4().simple().to_string();
        let daemon = DaemonClient::new(paths.ipc_endpoint.clone(), ipc_token, Arc::clone(&hub));
        let mounts = Mutex::new(MultiMountManager::new(paths.clone(), Arc::clone(&hub)));

        let mut indices = HashMap::new();
        indices.insert("main-teledisco".to_string(), Arc::new(RwLock::new(IndexStore::empty())));

        Ok(Arc::new(Self {
            paths,
            db,
            vault,
            previas,
            hub,
            daemon,
            mounts,
            indices: RwLock::new(indices),
            status: RwLock::new(SessionStatus::Desconectado),
            qr_url: RwLock::new(None),
            user_display: RwLock::new(String::new()),
            options: RwLock::new(options),
            dialogs: RwLock::new(Vec::new()),
        }))
    }

    pub async fn startup(&self) {
        self.hub.start_hardware_sampler();
        let staging = self.paths.cache_dir.join("staging");
        if self.paths.daemon_bin.exists() {
            if let Err(e) = self.daemon.spawn_daemon(&self.paths.daemon_bin, &staging).await {
                self.hub.emit(
                    DebugLevel::Error,
                    "rust-core",
                    format!("Falha ao iniciar teledisco-mtproto: {e}"),
                    "IPC_DAEMON_DISCONNECTED",
                    Default::default(),
                );
            }
        } else {
            self.hub.emit(
                DebugLevel::Warn,
                "rust-core",
                format!("Binario daemon nao encontrado em {}; UI em modo offline/preview", self.paths.daemon_bin.display()),
                "IPC_DAEMON_DISCONNECTED",
                Default::default(),
            );
        }
    }

    pub async fn connect_saved_or_start(&self, secrets: Option<VaultSecrets>) -> anyhow::Result<()> {
        let sec = match secrets {
            Some(s) => s,
            None => self.vault.load(None).await.unwrap_or_default(),
        };
        *self.status.write() = SessionStatus::Reconectando;
        let resp = self
            .daemon
            .call(
                "connect",
                serde_json::json!({
                    "api_id": sec.api_id,
                    "api_hash": sec.api_hash,
                    "session_base64": sec.session_user_b64
                }),
            )
            .await?;

        if !resp.ok {
            *self.status.write() = SessionStatus::Desconectado;
            anyhow::bail!("{}", resp.error);
        }

        let auth = resp.payload.get("authorized").and_then(|v| v.as_bool()).unwrap_or(false);
        if auth {
            let name = resp.payload.get("name").and_then(|v| v.as_str()).unwrap_or("Conectado").to_string();
            *self.user_display.write() = name;
            *self.status.write() = SessionStatus::Conectado;
            let _ = self.refresh_dialogs().await;
        } else {
            *self.status.write() = SessionStatus::Desconectado;
        }
        Ok(())
    }

    pub async fn refresh_dialogs(&self) -> anyhow::Result<Vec<DialogItem>> {
        let resp = self.daemon.call("list_dialogs", serde_json::json!({})).await?;
        if !resp.ok {
            anyhow::bail!("{}", resp.error);
        }
        let list: Vec<DialogItem> = serde_json::from_value(resp.payload)?;
        *self.dialogs.write() = list.clone();
        Ok(list)
    }

    pub async fn save_options(&self, opts: AppOptions) -> anyhow::Result<()> {
        let json = serde_json::to_string(&opts)?;
        self.db.set_setting("app_options", &json)?;
        self.previas
            .set_limit_bytes((opts.previas_limit_gb.max(1) as u64) * 1024 * 1024 * 1024);
        *self.options.write() = opts;
        Ok(())
    }

    pub async fn mount_custom_target(&self, mut profile: MountProfile) -> anyhow::Result<String> {
        // Ensure a matching IndexStore exists for this mount_id
        let idx = {
            let mut map = self.indices.write();
            map.entry(profile.mount_id.clone())
                .or_insert_with(|| Arc::new(RwLock::new(IndexStore::empty())))
                .clone()
        };

        // Never grant rw on custom channel/forum without permission flag verified
        if profile.access_mode != "rw" {
            profile.access_mode = "ro".to_string();
        }
        self.db.upsert_mount_profile(&profile)?;
        let opts = self.options.read().clone();
        let target = self
            .mounts
            .lock()
            .await
            .mount_profile(profile, idx, opts.cache_size_gb, opts.allow_other_linux)
            .await?;
        *self.status.write() = SessionStatus::Montado;
        Ok(target)
    }

    pub async fn unmount_profile(&self, mount_id: &str) {
        let mut mgr = self.mounts.lock().await;
        mgr.unmount(mount_id);
        if mgr.active_list().is_empty() && *self.status.read() == SessionStatus::Montado {
            *self.status.write() = SessionStatus::Conectado;
        }
    }

    pub async fn snapshot(&self) -> UiSnapshot {
        let opts = self.options.read().clone();
        let profiles = self.db.list_mount_profiles().unwrap_or_default();
        let jobs = self.db.list_clone_jobs().unwrap_or_default();
        let (pf, pb, _) = self.previas.info();

        let (sf, sd, sb) = {
            let map = self.indices.read();
            map.get("main-teledisco")
                .map(|i| i.read().stats())
                .unwrap_or((0, 0, 0))
        };

        let active_mounts: Vec<ActiveMountView> = {
            let mgr = self.mounts.lock().await;
            mgr.active_list()
                .into_iter()
                .map(|(p, t, port)| ActiveMountView {
                    mount_id: p.mount_id.clone(),
                    display_name: p.display_name.clone(),
                    kind: p.kind.clone(),
                    access_mode: p.access_mode.clone(),
                    target_path: t.to_string(),
                    port,
                    mounted: true,
                })
                .collect()
        };

        let mut metrics = self.hub.metrics_snapshot();
        metrics.active_mounts = active_mounts.len();
        metrics.active_jobs = jobs.iter().filter(|j| j.status == "running").count();
        metrics.previas_used_mb = pb as f64 / (1024.0 * 1024.0);

        UiSnapshot {
            status: self.status.read().clone(),
            qr_url: self.qr_url.read().clone(),
            user_display: self.user_display.read().clone(),
            error_banner: None,
            options: opts,
            free_letters: free_windows_letters(),
            winfsp_ready: winfsp_installed(),
            fuse3_ready: fuse3_available(),
            stats_files: sf,
            stats_dirs: sd,
            stats_bytes: sb,
            previas_files: pf,
            previas_bytes: pb,
            dialogs: self.dialogs.read().clone(),
            mount_profiles: profiles,
            active_mounts,
            clone_jobs: jobs,
            metrics,
        }
    }

    pub async fn shutdown(&self) {
        self.mounts.lock().await.unmount_all();
        self.daemon.stop_daemon().await;
    }
}
