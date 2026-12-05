use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::Mutex;
use maumaugram_debug::{DebugEvent, DebugLevel, TelemetryHub};

#[derive(Debug, Serialize)]
struct RpcReq<'a, T: Serialize> {
    id: String,
    token: &'a str,
    method: &'a str,
    payload: T,
}

#[derive(Debug, Deserialize)]
pub struct RpcResp {
    pub id: String,
    pub ok: bool,
    #[serde(default)]
    pub error: String,
    #[serde(default)]
    pub code: String,
    #[serde(default)]
    pub payload: serde_json::Value,
}

pub struct DaemonClient {
    endpoint: String,
    token: String,
    hub: Arc<TelemetryHub>,
    child: Mutex<Option<Child>>,
}

impl DaemonClient {
    pub fn new(endpoint: String, token: String, hub: Arc<TelemetryHub>) -> Self {
        Self {
            endpoint,
            token,
            hub,
            child: Mutex::new(None),
        }
    }

    pub async fn spawn_daemon(&self, daemon_bin: &Path, staging_dir: &Path) -> anyhow::Result<()> {
        let mut cmd = Command::new(daemon_bin);
        cmd.arg("--endpoint")
            .arg(&self.endpoint)
            .arg("--token")
            .arg(&self.token)
            .arg("--staging")
            .arg(staging_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());

        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x08000000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let child = cmd.spawn()?;
        let pid = child.id();
        self.hub.set_daemon_pid(Some(pid));
        *self.child.lock().await = Some(child);

        self.hub.emit(
            DebugLevel::Info,
            "rust-core",
            format!("Daemon MTProto Go iniciado (PID {pid}) em {}", self.endpoint),
            "",
            Default::default(),
        );
        Ok(())
    }

    pub async fn stop_daemon(&self) {
        let _ = self.call("logout", serde_json::json!({})).await;
        if let Some(mut c) = self.child.lock().await.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        self.hub.set_daemon_pid(None);
    }

    pub async fn call<T: Serialize>(&self, method: &str, payload: T) -> anyhow::Result<RpcResp> {
        let req_id = uuid::Uuid::new_v4().to_string();
        let req = RpcReq {
            id: req_id.clone(),
            token: &self.token,
            method,
            payload,
        };
        let bytes = serde_json::to_vec(&req)?;
        let (resp, _chunks) = self.roundtrip_frame(bytes).await?;
        Ok(resp)
    }

    async fn roundtrip_frame(&self, req_json: Vec<u8>) -> anyhow::Result<(RpcResp, Vec<Vec<u8>>)> {
        #[cfg(windows)]
        let mut stream = {
            use tokio::net::windows::named_pipe::ClientOptions;
            let mut attempts = 0;
            loop {
                match ClientOptions::new().open(&self.endpoint) {
                    Ok(c) => break c,
                    Err(e) if attempts < 10 => {
                        attempts += 1;
                        tokio::time::sleep(std::time::Duration::from_millis(120)).await;
                        let _ = e;
                    }
                    Err(e) => return Err(e.into()),
                }
            }
        };

        #[cfg(not(windows))]
        let mut stream = {
            use tokio::net::UnixStream;
            let mut attempts = 0;
            loop {
                match UnixStream::connect(&self.endpoint).await {
                    Ok(c) => break c,
                    Err(e) if attempts < 10 => {
                        attempts += 1;
                        tokio::time::sleep(std::time::Duration::from_millis(120)).await;
                        let _ = e;
                    }
                    Err(e) => return Err(e.into()),
                }
            }
        };

        let mut hdr = [0u8; 5];
        hdr[..4].copy_from_slice(&(req_json.len() as u32).to_be_bytes());
        hdr[4] = 1; // FrameControlReq
        stream.write_all(&hdr).await?;
        stream.write_all(&req_json).await?;

        let mut chunks = Vec::new();
        loop {
            let mut rhdr = [0u8; 5];
            stream.read_exact(&mut rhdr).await?;
            let len = u32::from_be_bytes([rhdr[0], rhdr[1], rhdr[2], rhdr[3]]) as usize;
            let kind = rhdr[4];
            let mut body = vec![0u8; len];
            if len > 0 {
                stream.read_exact(&mut body).await?;
            }
            match kind {
                2 => {
                    let resp: RpcResp = serde_json::from_slice(&body)?;
                    return Ok((resp, chunks));
                }
                3 => chunks.push(body),
                4 => {
                    if let Ok(ev) = serde_json::from_slice::<DebugEvent>(&body) {
                        self.hub.ingest_event(ev);
                    }
                }
                _ => {}
            }
        }
    }
}
