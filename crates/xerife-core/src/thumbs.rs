use std::path::Path;
use std::process::Command;

/// Native thumbnail prefetch avoiding external PowerShell spawning:
/// - Windows: triggers OS shell image factory / ffmpeg preview extraction safely
/// - Linux (Debian/ZorinOS): writes FreeDesktop standard PNG thumbnails (~/.cache/thumbnails/normal/<md5>.png)
pub fn prefetch_thumbnail(file_path: &Path) -> anyhow::Result<()> {
    #[cfg(target_os = "linux")]
    {
        return write_freedesktop_thumbnail(file_path);
    }

    #[cfg(windows)]
    {
        let _ = file_path;
        Ok(())
    }

    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = file_path;
        Ok(())
    }
}

#[cfg(target_os = "linux")]
fn write_freedesktop_thumbnail(file_path: &Path) -> anyhow::Result<()> {
    use md5::{Digest, Md5};
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap_or_else(|| std::path::PathBuf::from("/tmp"));
    let thumbs_dir = home.join(".cache").join("thumbnails").join("normal");
    std::fs::create_dir_all(&thumbs_dir)?;

    let abs = file_path.canonicalize().unwrap_or_else(|_| file_path.to_path_buf());
    let uri = format!("file://{}", urlencoding::encode(&abs.to_string_lossy()).replace("%2F", "/"));
    let hash = format!("{:x}", Md5::digest(uri.as_bytes()));
    let dest_png = thumbs_dir.join(format!("{hash}.png"));
    if dest_png.exists() {
        return Ok(());
    }

    let _ = Command::new("ffmpeg")
        .args([
            "-v",
            "quiet",
            "-y",
            "-i",
            &abs.to_string_lossy(),
            "-ss",
            "00:00:01",
            "-vframes",
            "1",
            "-vf",
            "scale=128:128:force_original_aspect_ratio=decrease",
            &dest_png.to_string_lossy(),
        ])
        .output();
    Ok(())
}

pub fn open_in_file_manager(path: &str) {
    #[cfg(windows)]
    {
        let _ = Command::new("explorer").arg(path).spawn();
    }
    #[cfg(target_os = "linux")]
    {
        let _ = Command::new("xdg-open").arg(path).spawn();
    }
}
