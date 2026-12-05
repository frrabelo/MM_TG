use crate::db::MountProfile;
use crate::paths::AppPaths;
use crate::webdav::{start_webdav_server, DriveServerHandle, WebDavMountState};
use std::collections::HashMap;
use std::path::Path;
#[cfg(not(windows))]
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use maumaugram_debug::{DebugLevel, TelemetryHub};

pub struct ActiveMount {
    pub profile: MountProfile,
    pub port: u16,
    pub mode: String, // rclone_winfsp | rclone_fuse3 | netuse
    pub server: DriveServerHandle,
    pub child: Option<Child>,
    pub target_path: String,
}

/// Manages simultaneous mounting of the main #teledisco-v1 disk PLUS
/// any user-chosen Channel, Supergroup, or Forum/Topic on Windows (WinFsp) and Debian/ZorinOS (fuse3).
pub struct MultiMountManager {
    paths: AppPaths,
    hub: Arc<TelemetryHub>,
    active: HashMap<String, ActiveMount>,
}

impl MultiMountManager {
    pub fn new(paths: AppPaths, hub: Arc<TelemetryHub>) -> Self {
        Self {
            paths,
            hub,
            active: HashMap::new(),
        }
    }

    pub fn active_list(&self) -> Vec<(&MountProfile, &str, u16)> {
        self.active
            .values()
            .map(|a| (&a.profile, a.target_path.as_str(), a.port))
            .collect()
    }

    pub fn is_mounted(&self, mount_id: &str) -> bool {
        self.active.contains_key(mount_id)
    }

    pub async fn mount_profile(
        &mut self,
        profile: MountProfile,
        index: Arc<parking_lot::RwLock<crate::index::IndexStore>>,
        cache_size_gb: u32,
        #[cfg_attr(windows, allow(unused_variables))] allow_other_linux: bool,
    ) -> anyhow::Result<String> {
        if let Some(existing) = self.active.get(&profile.mount_id) {
            return Ok(existing.target_path.clone());
        }

        let token = format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple());
        let read_only = profile.access_mode != "rw";

        #[cfg(windows)]
        let use_winfsp = winfsp_installed() && self.paths.rclone_bin.exists();
        #[cfg(not(windows))]
        let use_winfsp = false;

        // If Windows fallback net use is needed, also attach ephemeral loopback Basic credentials
        let (basic_user, basic_pass) = if cfg!(windows) && !use_winfsp {
            (Some("teledisco".to_string()), Some(uuid::Uuid::new_v4().simple().to_string()))
        } else {
            (None, None)
        };

        let server = start_webdav_server(WebDavMountState {
            mount_id: profile.mount_id.clone(),
            display_name: profile.display_name.clone(),
            read_only,
            bearer_token: token.clone(),
            basic_user: basic_user.clone(),
            basic_pass: basic_pass.clone(),
            index,
            hub: Arc::clone(&self.hub),
        })
        .await?;

        let port = server.port;
        let cache_gb = cache_size_gb.clamp(1, 500);
        let mount_cache = self.paths.cache_dir.join("vfs").join(&profile.mount_id);
        let _ = std::fs::create_dir_all(&mount_cache);

        #[cfg(windows)]
        let (child, mode, target) = if use_winfsp {
            let letter = sanitize_drive_letter(&profile.mount_target).unwrap_or_else(|| "T:".to_string());
            let c = spawn_rclone_mount(
                &self.paths.rclone_bin,
                port,
                &token,
                &letter,
                &mount_cache,
                &profile.display_name,
                cache_gb,
                read_only,
                false,
                &self.paths.runtime_dir,
            )?;
            wait_for_mount_ready_windows(&letter).await?;
            (Some(c), "rclone_winfsp".to_string(), format!("{letter}\\"))
        } else {
            let letter = sanitize_drive_letter(&profile.mount_target).unwrap_or_else(|| "T:".to_string());
            mount_net_use_authenticated(&letter, port, basic_user.as_deref().unwrap(), basic_pass.as_deref().unwrap())?;
            (None, "netuse".to_string(), format!("{letter}\\"))
        };

        #[cfg(not(windows))]
        let (child, mode, target) = {
            if !fuse3_available() {
                self.hub.emit(
                    DebugLevel::Error,
                    "rust-vfs",
                    "fuse3/fusermount3 nao disponivel no Linux; instale com: sudo apt install fuse3",
                    "VFS_FUSE3_UNAVAILABLE",
                    Default::default(),
                );
                anyhow::bail!("FUSE3 ausente. Execute: sudo apt install fuse3");
            }
            let target_dir = if profile.mount_target.trim().is_empty() {
                self.paths.default_mount_root.join(crate::sanitizer::safe_name(&profile.display_name, &profile.mount_id))
            } else {
                PathBuf::from(&profile.mount_target)
            };
            std::fs::create_dir_all(&target_dir)?;
            let target_str = target_dir.to_string_lossy().into_owned();
            let c = spawn_rclone_mount(
                &self.paths.rclone_bin,
                port,
                &token,
                &target_str,
                &mount_cache,
                &profile.display_name,
                cache_gb,
                read_only,
                allow_other_linux,
                &self.paths.runtime_dir,
            )?;
            wait_for_mount_ready_linux(&target_str).await?;
            (Some(c), "rclone_fuse3".to_string(), target_str)
        };

        self.hub.emit(
            DebugLevel::Info,
            "rust-vfs",
            format!("Montagem ativa '{}' ({mode}) em {target}", profile.display_name),
            "",
            Default::default(),
        );

        self.active.insert(
            profile.mount_id.clone(),
            ActiveMount {
                profile,
                port,
                mode,
                server,
                child,
                target_path: target.clone(),
            },
        );
        Ok(target)
    }

    pub fn unmount(&mut self, mount_id: &str) {
        if let Some(mut act) = self.active.remove(mount_id) {
            #[cfg(windows)]
            if act.mode == "netuse" {
                let letter = act.target_path.trim_end_matches('\\');
                let _ = Command::new("net").args(["use", letter, "/delete", "/y"]).output();
            }

            if let Some(mut c) = act.child.take() {
                #[cfg(windows)]
                {
                    let pid = c.id().to_string();
                    let _ = c.kill();
                    let _ = Command::new("taskkill").args(["/PID", &pid, "/T", "/F"]).output();
                }
                #[cfg(target_os = "linux")]
                {
                    unsafe {
                        libc::kill(c.id() as libc::pid_t, libc::SIGTERM);
                    }
                    std::thread::sleep(std::time::Duration::from_millis(600));
                    let _ = c.kill();
                    let _ = c.wait();
                    let _ = Command::new("fusermount3").args(["-uz", &act.target_path]).output();
                }
            }
            act.server.stop();
        }
    }

    pub fn unmount_all(&mut self) {
        let ids: Vec<String> = self.active.keys().cloned().collect();
        for id in ids {
            self.unmount(&id);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_rclone_mount(
    rclone_bin: &Path,
    port: u16,
    token: &str,
    target: &str,
    cache_dir: &Path,
    volname: &str,
    cache_gb: u32,
    read_only: bool,
    #[cfg_attr(windows, allow(unused_variables))] allow_other: bool,
    runtime_dir: &Path,
) -> anyhow::Result<Child> {
    let empty_conf = runtime_dir.join("rclone-empty.conf");
    if !empty_conf.exists() {
        let _ = std::fs::write(&empty_conf, "");
    }

    let mut cmd = Command::new(rclone_bin);
    cmd.args([
        "mount",
        ":webdav:",
        target,
        &format!("--webdav-url=http://127.0.0.1:{port}/"),
        "--webdav-vendor=other",
        "--vfs-cache-mode=full",
        &format!("--vfs-cache-max-size={cache_gb}G"),
        "--vfs-cache-max-age=168h",
        "--vfs-write-back=3s",
        "--vfs-read-chunk-size=16M",
        "--vfs-read-chunk-size-limit=256M",
        "--buffer-size=1M",
        "--dir-cache-time=10s",
        "--poll-interval=0",
        "--timeout=2h",
        "--contimeout=30s",
        "--low-level-retries=20",
        "--transfers=2",
        &format!("--cache-dir={}", cache_dir.display()),
        &format!("--volname={volname}"),
        "--log-level=NOTICE",
        "--no-checksum",
        &format!("--config={}", empty_conf.display()),
    ])
    .env("RCLONE_WEBDAV_BEARER_TOKEN", token)
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::piped());

    if read_only {
        cmd.arg("--read-only");
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.args(["-o", "FileSystemName=TeleDisco"]);
        cmd.creation_flags(0x08000000);
    }

    #[cfg(not(windows))]
    {
        cmd.args(["--daemon=false", "--umask=0022", "--default-permissions"]);
        if allow_other {
            cmd.arg("--allow-other");
        }
    }

    Ok(cmd.spawn()?)
}

pub fn winfsp_installed() -> bool {
    #[cfg(windows)]
    {
        Path::new(r"C:\Program Files (x86)\WinFsp\bin\winfsp-x64.dll").exists()
            || Path::new(r"C:\Program Files\WinFsp\bin\winfsp-x64.dll").exists()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

pub fn fuse3_available() -> bool {
    #[cfg(target_os = "linux")]
    {
        Path::new("/dev/fuse").exists()
            && (Path::new("/usr/bin/fusermount3").exists() || Path::new("/bin/fusermount3").exists())
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

pub fn free_windows_letters() -> Vec<String> {
    #[cfg(windows)]
    {
        ('D'..='Z')
            .filter(|c| !Path::new(&format!("{c}:\\")).exists())
            .map(|c| format!("{c}:"))
            .collect()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

#[cfg(windows)]
fn sanitize_drive_letter(raw: &str) -> Option<String> {
    let ch = raw.trim().chars().next()?.to_ascii_uppercase();
    if ('D'..='Z').contains(&ch) {
        Some(format!("{ch}:"))
    } else {
        None
    }
}

#[cfg(windows)]
fn mount_net_use_authenticated(letter: &str, port: u16, user: &str, pass: &str) -> anyhow::Result<()> {
    let _ = Command::new("sc").args(["start", "WebClient"]).output();
    let url = format!("http://127.0.0.1:{port}/");
    let out = Command::new("net")
        .args(["use", letter, &url, pass, &format!("/user:{user}"), "/persistent:no"])
        .output()?;
    if !out.status.success() {
        anyhow::bail!("net use falhou: {}", String::from_utf8_lossy(&out.stderr));
    }
    Ok(())
}

#[cfg(windows)]
async fn wait_for_mount_ready_windows(letter: &str) -> anyhow::Result<()> {
    let target = format!("{letter}\\");
    for _ in 0..40 {
        if tokio::fs::metadata(&target).await.is_ok() {
            return Ok(());
        }
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
    }
    Ok(())
}

#[cfg(not(windows))]
async fn wait_for_mount_ready_linux(path: &str) -> anyhow::Result<()> {
    for _ in 0..40 {
        if let Ok(mounts) = tokio::fs::read_to_string("/proc/mounts").await {
            if mounts.contains(path) {
                return Ok(());
            }
        }
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
    }
    Ok(())
}
