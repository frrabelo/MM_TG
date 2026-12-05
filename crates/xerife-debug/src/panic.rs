use crate::hub::TelemetryHub;
use crate::redactor::LogRedactor;
use chrono::Utc;
use serde::Serialize;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Serialize)]
struct CrashReport {
    app: &'static str,
    version: &'static str,
    os: &'static str,
    arch: &'static str,
    ts_utc: String,
    panic_message: String,
    location: String,
    backtrace: String,
    flight_recorder_last_events: Vec<crate::model::DebugEvent>,
}

/// Installs a process-wide Rust panic hook that captures stack traces and the
/// last 200 Flight Recorder events into `logs/crash_<ts>.json` before exit.
pub fn install_panic_hook(hub: Arc<TelemetryHub>, logs_dir: PathBuf) {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let msg = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "panic sem payload textual".to_string()
        };

        let location = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown".to_string());

        let bt = format!("{:?}", backtrace::Backtrace::new());
        let redactor = LogRedactor::global();

        let report = CrashReport {
            app: "maumaugram",
            version: env!("CARGO_PKG_VERSION"),
            os: std::env::consts::OS,
            arch: std::env::consts::ARCH,
            ts_utc: Utc::now().to_rfc3339(),
            panic_message: redactor.redact_str(&msg),
            location,
            backtrace: redactor.redact_str(&bt),
            flight_recorder_last_events: hub.flight_recorder_snapshot(),
        };

        let _ = fs::create_dir_all(&logs_dir);
        let stamp = Utc::now().format("%Y%m%d_%H%M%S");
        let tmp = logs_dir.join(format!("crash_{stamp}.json.tmp"));
        let final_path = logs_dir.join(format!("crash_{stamp}.json"));

        if let Ok(json) = serde_json::to_vec_pretty(&report) {
            if fs::write(&tmp, &json).is_ok() {
                let _ = fs::rename(&tmp, &final_path);
            }
        }

        default_hook(info);
    }));
}
