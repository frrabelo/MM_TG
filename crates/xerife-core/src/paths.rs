use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub is_portable: bool,
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub logs_dir: PathBuf,
    pub runtime_dir: PathBuf,
    pub default_mount_root: PathBuf,
    pub ipc_endpoint: String,
    pub daemon_bin: PathBuf,
    pub rclone_bin: PathBuf,
    pub winfsp_msi: Option<PathBuf>,
}

impl AppPaths {
    pub fn resolve(force_portable: bool) -> anyhow::Result<Self> {
        let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
        let exe_dir = exe.parent().map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));

        let portable_env = std::env::var_os("TELEDISCO_PORTABLE_DIR").map(PathBuf::from);
        let portable_marker = exe_dir.join(".portable").exists();
        let is_portable = force_portable || portable_env.is_some() || portable_marker;

        let (config_dir, data_dir, cache_dir, logs_dir, runtime_dir, default_mount_root) = if is_portable {
            let root = portable_env.unwrap_or_else(|| exe_dir.join("TeleDisco-dados"));
            (
                root.clone(),
                root.clone(),
                root.join("cache"),
                root.join("logs"),
                root.join("run"),
                root.join("mounts"),
            )
        } else {
            Self::resolve_installed()
        };

        for dir in [&config_dir, &data_dir, &cache_dir, &logs_dir, &runtime_dir] {
            fs::create_dir_all(dir)?;
        }

        let ipc_endpoint = if cfg!(windows) {
            format!(r"\\.\pipe\maumaugram-mtproto-{}", std::process::id())
        } else {
            runtime_dir
                .join(format!("mtproto-{}.sock", std::process::id()))
                .to_string_lossy()
                .into_owned()
        };

        let daemon_bin = Self::locate_binary(&exe_dir, "teledisco-mtproto", "/usr/libexec/xerife-teledisco/teledisco-mtproto");
        let rclone_bin = Self::locate_vendor_rclone(&exe_dir);
        let winfsp_msi = if cfg!(windows) {
            Some(exe_dir.join("vendor").join("winfsp.msi"))
        } else {
            None
        };

        Ok(Self {
            is_portable,
            config_dir,
            data_dir,
            cache_dir,
            logs_dir,
            runtime_dir,
            default_mount_root,
            ipc_endpoint,
            daemon_bin,
            rclone_bin,
            winfsp_msi,
        })
    }

    #[cfg(windows)]
    fn resolve_installed() -> (PathBuf, PathBuf, PathBuf, PathBuf, PathBuf, PathBuf) {
        let appdata = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        let base = appdata.join("MauMauGram").join("dados");
        (
            base.clone(),
            base.clone(),
            base.join("cache"),
            base.join("logs"),
            base.join("run"),
            PathBuf::from("T:\\"),
        )
    }

    #[cfg(not(windows))]
    fn resolve_installed() -> (PathBuf, PathBuf, PathBuf, PathBuf, PathBuf, PathBuf) {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/tmp"));
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"))
            .join("xerife-teledisco");
        let data = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".local").join("share"))
            .join("xerife-teledisco");
        let cache = std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".cache"))
            .join("xerife-teledisco");
        let logs = std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".local").join("state"))
            .join("xerife-teledisco")
            .join("logs");
        let runtime = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join("xerife-teledisco");
        let mount_root = home.join("TeleDisco");
        (config, data, cache, logs, runtime, mount_root)
    }

    fn locate_binary(exe_dir: &std::path::Path, name: &str, linux_libexec: &str) -> PathBuf {
        let file = if cfg!(windows) {
            format!("{name}.exe")
        } else {
            name.to_string()
        };
        let beside = exe_dir.join(&file);
        if beside.exists() {
            return beside;
        }
        let dev_bin = exe_dir.join("..").join("..").join("mtproto-daemon").join("bin").join(&file);
        if dev_bin.exists() {
            return dev_bin;
        }
        if cfg!(target_os = "linux") {
            let p = PathBuf::from(linux_libexec);
            if p.exists() {
                return p;
            }
        }
        PathBuf::from(file)
    }

    fn locate_vendor_rclone(exe_dir: &std::path::Path) -> PathBuf {
        let file = if cfg!(windows) { "rclone.exe" } else { "rclone" };
        let v1 = exe_dir.join("vendor").join(file);
        if v1.exists() {
            return v1;
        }
        if cfg!(target_os = "linux") {
            let sys = PathBuf::from("/usr/libexec/xerife-teledisco/rclone");
            if sys.exists() {
                return sys;
            }
        }
        PathBuf::from(file)
    }
}
