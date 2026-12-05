use crate::model::{DebugEvent, DebugLevel, HardwareMetrics};
use crate::recorder::{BoundedRing, RotatingJsonlWriter};
use crate::redactor::LogRedactor;
use chrono::Utc;
use parking_lot::Mutex;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use sysinfo::{Pid, System};
use tokio::sync::broadcast;

pub struct TelemetryConfig {
    pub logs_dir: PathBuf,
    pub ring_capacity: usize,
    pub flight_capacity: usize,
    pub runtime_max_mb: u64,
    pub runtime_rotations: usize,
    pub errors_max_mb: u64,
    pub errors_rotations: usize,
}

impl TelemetryConfig {
    pub fn default_in(logs_dir: PathBuf) -> Self {
        Self {
            logs_dir,
            ring_capacity: 10_000,
            flight_capacity: 200,
            runtime_max_mb: 10,
            runtime_rotations: 5,
            errors_max_mb: 5,
            errors_rotations: 5,
        }
    }
}

struct InnerState {
    min_ui_level: DebugLevel,
    min_disk_level: DebugLevel,
    ring: BoundedRing<DebugEvent>,
    flight: BoundedRing<DebugEvent>,
    runtime_writer: Option<RotatingJsonlWriter>,
    errors_writer: Option<RotatingJsonlWriter>,
    metrics: HardwareMetrics,
}

pub struct TelemetryHub {
    logs_dir: PathBuf,
    seq: AtomicU64,
    warn_count: AtomicU64,
    error_count: AtomicU64,
    daemon_pid: Mutex<Option<u32>>,
    inner: Mutex<InnerState>,
    tx: broadcast::Sender<DebugEvent>,
}

impl TelemetryHub {
    pub fn new(cfg: TelemetryConfig) -> Arc<Self> {
        let runtime_writer = RotatingJsonlWriter::new(
            cfg.logs_dir.join("runtime.jsonl"),
            cfg.runtime_max_mb,
            cfg.runtime_rotations,
        )
        .ok();
        let errors_writer = RotatingJsonlWriter::new(
            cfg.logs_dir.join("errors.jsonl"),
            cfg.errors_max_mb,
            cfg.errors_rotations,
        )
        .ok();

        let (tx, _) = broadcast::channel(2048);

        Arc::new(Self {
            logs_dir: cfg.logs_dir,
            seq: AtomicU64::new(1),
            warn_count: AtomicU64::new(0),
            error_count: AtomicU64::new(0),
            daemon_pid: Mutex::new(None),
            inner: Mutex::new(InnerState {
                min_ui_level: DebugLevel::Info,
                min_disk_level: DebugLevel::Info,
                ring: BoundedRing::new(cfg.ring_capacity),
                flight: BoundedRing::new(cfg.flight_capacity),
                runtime_writer,
                errors_writer,
                metrics: HardwareMetrics::default(),
            }),
            tx,
        })
    }

    pub fn logs_dir(&self) -> &Path {
        &self.logs_dir
    }

    pub fn set_daemon_pid(&self, pid: Option<u32>) {
        *self.daemon_pid.lock() = pid;
    }

    pub fn set_min_ui_level(&self, level: DebugLevel) {
        self.inner.lock().min_ui_level = level;
    }

    pub fn min_ui_level(&self) -> DebugLevel {
        self.inner.lock().min_ui_level
    }

    pub fn subscribe(&self) -> broadcast::Receiver<DebugEvent> {
        self.tx.subscribe()
    }

    pub fn emit(
        &self,
        level: DebugLevel,
        origin: &str,
        message: impl Into<String>,
        error_code: impl Into<String>,
        context: BTreeMap<String, serde_json::Value>,
    ) {
        let ev = DebugEvent {
            seq: 0,
            ts_utc: Utc::now().to_rfc3339(),
            level,
            origin: origin.to_string(),
            trace_id: String::new(),
            job_id: String::new(),
            mount_id: String::new(),
            dc_id: 0,
            chat_id: 0,
            topic_id: 0,
            msg_id: 0,
            error_code: error_code.into(),
            latency_ms: 0,
            message: message.into(),
            context,
        };
        self.ingest_event(ev);
    }

    pub fn ingest_event(&self, mut ev: DebugEvent) {
        ev.seq = self.seq.fetch_add(1, Ordering::Relaxed);
        if ev.ts_utc.is_empty() {
            ev.ts_utc = Utc::now().to_rfc3339();
        }
        LogRedactor::global().sanitize_event(&mut ev);

        match ev.level {
            DebugLevel::Warn => {
                self.warn_count.fetch_add(1, Ordering::Relaxed);
            }
            DebugLevel::Error | DebugLevel::Fatal => {
                self.error_count.fetch_add(1, Ordering::Relaxed);
            }
            _ => {}
        }

        let mut guard = self.inner.lock();
        guard.flight.push(ev.clone());

        if ev.level >= guard.min_ui_level {
            guard.ring.push(ev.clone());
        }
        if ev.level >= guard.min_disk_level {
            if let Some(ref mut w) = guard.runtime_writer {
                w.write_event(&ev);
            }
        }
        if ev.level.is_error_stream() {
            if let Some(ref mut w) = guard.errors_writer {
                w.write_event(&ev);
            }
        }
        drop(guard);

        let _ = self.tx.send(ev);
    }

    pub fn recent_events(&self) -> Vec<DebugEvent> {
        self.inner.lock().ring.to_vec_cloned()
    }

    pub fn flight_recorder_snapshot(&self) -> Vec<DebugEvent> {
        self.inner.lock().flight.to_vec_cloned()
    }

    pub fn clear_ui_ring(&self) {
        self.inner.lock().ring.clear();
    }

    pub fn update_app_metrics<F>(&self, f: F)
    where
        F: FnOnce(&mut HardwareMetrics),
    {
        let mut g = self.inner.lock();
        f(&mut g.metrics);
        g.metrics.warn_count = self.warn_count.load(Ordering::Relaxed);
        g.metrics.error_count = self.error_count.load(Ordering::Relaxed);
    }

    pub fn metrics_snapshot(&self) -> HardwareMetrics {
        let mut m = self.inner.lock().metrics.clone();
        m.warn_count = self.warn_count.load(Ordering::Relaxed);
        m.error_count = self.error_count.load(Ordering::Relaxed);
        m
    }

    /// Spawns a lightweight 1-second hardware telemetry sampler for CPU & RSS RAM.
    pub fn start_hardware_sampler(self: &Arc<Self>) {
        let hub = Arc::clone(self);
        tokio::spawn(async move {
            let mut sys = System::new_all();
            let self_pid = Pid::from_u32(std::process::id());
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                sys.refresh_all();

                let cpu = sys.global_cpu_usage();
                let core_rss = sys
                    .process(self_pid)
                    .map(|p| p.memory() as f64 / (1024.0 * 1024.0))
                    .unwrap_or(0.0);

                let daemon_pid_opt = *hub.daemon_pid.lock();
                let daemon_rss = daemon_pid_opt
                    .and_then(|id| sys.process(Pid::from_u32(id)))
                    .map(|p| p.memory() as f64 / (1024.0 * 1024.0))
                    .unwrap_or(0.0);

                let free_mb = sys.available_memory() / (1024 * 1024);

                hub.update_app_metrics(|m| {
                    m.cpu_percent = cpu;
                    m.core_rss_mb = core_rss;
                    m.daemon_rss_mb = daemon_rss;
                    m.system_free_mb = free_mb;
                });
            }
        });
    }
}
