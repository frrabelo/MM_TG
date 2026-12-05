use crate::hub::TelemetryHub;
use crate::redactor::LogRedactor;
use chrono::Utc;
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

/// Exports sanitized runtime logs, segregated error logs, crash dumps, and live metrics
/// into a portable `.zip` archive safe to share for troubleshooting and maintenance.
pub fn export_sanitized_zip(
    hub: &TelemetryHub,
    logs_dir: &Path,
    dest_zip: &Path,
) -> anyhow::Result<()> {
    if let Some(parent) = dest_zip.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp_zip = dest_zip.with_extension("zip.tmp");
    let file = File::create(&tmp_zip)?;
    let mut zip = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let redactor = LogRedactor::global();

    // 1. Metadata & Hardware Snapshot
    let diag_summary = serde_json::json!({
        "app": "MauMauGram (Xerife TeleDisco + CloneChat)",
        "version": env!("CARGO_PKG_VERSION"),
        "exported_at_utc": Utc::now().to_rfc3339(),
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "metrics": hub.metrics_snapshot(),
        "flight_recorder": hub.flight_recorder_snapshot(),
    });
    zip.start_file("diagnostic-summary.json", opts)?;
    zip.write_all(serde_json::to_string_pretty(&diag_summary)?.as_bytes())?;

    // 2. Collect rotated .jsonl and crash_*.json from logs_dir applying final redaction sweep
    if logs_dir.exists() {
        let mut entries: Vec<_> = fs::read_dir(logs_dir)?.filter_map(Result::ok).collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let p = entry.path();
            if !p.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.contains(".jsonl") || (name.starts_with("crash_") && name.ends_with(".json")) {
                if let Ok(raw) = fs::read_to_string(&p) {
                    let sanitized = redactor.redact_str(&raw);
                    zip.start_file(format!("logs/{name}"), opts)?;
                    zip.write_all(sanitized.as_bytes())?;
                }
            }
        }
    }

    zip.finish()?;
    fs::rename(&tmp_zip, dest_zip)?;
    Ok(())
}
