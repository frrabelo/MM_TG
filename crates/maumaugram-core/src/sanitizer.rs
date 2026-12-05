use regex::Regex;
use std::path::Path;
use std::sync::OnceLock;

/// Windows+Linux cross-platform filename sanitizer preserving compatibility across Merge 3 Vias:
/// eliminates invalid Windows characters, device names (CON, PRN, NUL...), trims length <= 150 chars.
pub fn safe_name(raw: &str, fallback: &str) -> String {
    static RX_BAD: OnceLock<Regex> = OnceLock::new();
    static RX_WS: OnceLock<Regex> = OnceLock::new();
    static RX_RES: OnceLock<Regex> = OnceLock::new();

    let rx_bad = RX_BAD.get_or_init(|| Regex::new(r#"[<>:"/\\|?*\x00-\x1f]+"#).unwrap());
    let rx_ws = RX_WS.get_or_init(|| Regex::new(r"\s+").unwrap());
    let rx_res = RX_RES.get_or_init(|| Regex::new(r"(?i)^(CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])$").unwrap());

    let fb = if fallback.trim().is_empty() { "sem nome" } else { fallback };
    let step1 = rx_bad.replace_all(raw, "_");
    let step2 = rx_ws.replace_all(&step1, " ");
    let clean = step2.trim().trim_end_matches(&['.', ' '][..]);
    let clean = if clean.is_empty() { fb } else { clean };

    let ext = Path::new(clean)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| format!(".{e}"))
        .filter(|e| e.chars().count() <= 12)
        .unwrap_or_default();

    let stem_raw = if !ext.is_empty() {
        &clean[..clean.len().saturating_sub(ext.len())]
    } else {
        clean
    };

    let stem_guarded = if rx_res.is_match(stem_raw) {
        format!("_{stem_raw}")
    } else {
        stem_raw.to_string()
    };

    let max_stem = 150usize.saturating_sub(ext.chars().count()).max(1);
    let stem: String = stem_guarded.chars().take(max_stem).collect();
    let stem = stem.trim_end_matches(&['.', ' '][..]);
    let stem = if stem.is_empty() { fb } else { stem };

    format!("{stem}{ext}")
}

/// Preserves the 7 Sync /Telegram categories from MauMauGram TeleDisco src/sync.js.
pub fn categorize_media(file_name: &str, mime_type: &str) -> &'static str {
    let ext = Path::new(file_name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    match ext.as_str() {
        "jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp" | "heic" | "heif" | "tif" | "tiff"
        | "svg" | "ico" | "raw" | "cr2" | "nef" | "dng" | "psd" => return "Fotos",
        "mp4" | "mkv" | "avi" | "mov" | "wmv" | "flv" | "webm" | "m4v" | "3gp" | "ts"
        | "mts" | "m2ts" | "mpg" | "mpeg" | "vob" => return "Vídeos",
        "mp3" | "wav" | "flac" | "aac" | "ogg" | "oga" | "opus" | "m4a" | "wma" | "aif"
        | "aiff" | "mid" | "midi" => return "Músicas",
        "pdf" | "doc" | "docx" | "xls" | "xlsx" | "xlsm" | "ppt" | "pptx" | "txt" | "rtf"
        | "odt" | "ods" | "odp" | "csv" | "epub" | "mobi" | "azw" | "azw3" | "md" | "json"
        | "xml" | "htm" | "html" | "srt" | "ass" => return "Documentos",
        "exe" | "msi" | "msix" | "appx" | "apk" | "apks" | "xapk" | "apkm" | "aab" | "dmg"
        | "pkg" | "deb" | "rpm" | "appimage" | "bat" | "cmd" | "ps1" | "jar" | "sh" | "reg" => {
            return "Programas"
        }
        "zip" | "rar" | "7z" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "zst" | "iso" | "img"
        | "cab" => return "Compactados",
        _ => {}
    }

    let m = mime_type.to_ascii_lowercase();
    if m.starts_with("image/") {
        "Fotos"
    } else if m.starts_with("video/") {
        "Vídeos"
    } else if m.starts_with("audio/") {
        "Músicas"
    } else if m.contains("pdf") || m.contains("msword") || m.contains("officedocument") || m.starts_with("text/") {
        "Documentos"
    } else if m.contains("android.package") || m.contains("msdownload") || m.contains("x-msi") {
        "Programas"
    } else if m.contains("zip") || m.contains("rar") || m.contains("7z") || m.contains("compressed") || m.contains("tar") {
        "Compactados"
    } else {
        "Outros"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_name_guards_reserved_and_length() {
        assert!(safe_name("PRN.pdf", "").starts_with("_PRN"));
        assert!(!safe_name("a:b*c?.mp4", "").contains(':'));
        let long = format!("{}.zip", "z".repeat(200));
        let out = safe_name(&long, "");
        assert!(out.chars().count() <= 150 && out.ends_with(".zip"));
    }

    #[test]
    fn categorizes_correctly() {
        assert_eq!(categorize_media("foto.HEIC", ""), "Fotos");
        assert_eq!(categorize_media("aula.mkv", ""), "Vídeos");
        assert_eq!(categorize_media("pacote.deb", ""), "Programas");
        assert_eq!(categorize_media("semext", "application/pdf"), "Documentos");
        assert_eq!(categorize_media("blob.xyz", ""), "Outros");
    }
}
