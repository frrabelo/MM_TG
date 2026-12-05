use crate::index::{FsError, IndexStore};
use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Router;
use base64::Engine as _;
use parking_lot::RwLock;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::net::TcpListener;
use maumaugram_debug::{DebugLevel, TelemetryHub};

#[derive(Clone)]
pub struct WebDavMountState {
    pub mount_id: String,
    pub display_name: String,
    pub read_only: bool,
    pub bearer_token: String,
    pub basic_user: Option<String>,
    pub basic_pass: Option<String>,
    pub index: Arc<RwLock<IndexStore>>,
    pub hub: Arc<TelemetryHub>,
}

pub struct DriveServerHandle {
    pub port: u16,
    shutdown_tx: Option<tokio::sync::oneshot::Sender<()>>,
}

impl DriveServerHandle {
    pub fn stop(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
    }
}

pub async fn start_webdav_server(state: WebDavMountState) -> anyhow::Result<DriveServerHandle> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr: SocketAddr = listener.local_addr()?;
    let port = addr.port();

    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    let app = Router::new().fallback(handle_webdav).with_state(state.clone());

    tokio::spawn(async move {
        let server = axum::serve(listener, app).with_graceful_shutdown(async {
            let _ = rx.await;
        });
        let _ = server.await;
    });

    state.hub.emit(
        DebugLevel::Info,
        "rust-webdav",
        format!("WebDAV mount='{}' (ro={}) ouvindo em 127.0.0.1:{}", state.mount_id, state.read_only, port),
        "",
        Default::default(),
    );

    Ok(DriveServerHandle {
        port,
        shutdown_tx: Some(tx),
    })
}

async fn handle_webdav(State(st): State<WebDavMountState>, req: Request) -> Response {
    if !authorize(&st, req.headers()) {
        st.hub.emit(
            DebugLevel::Warn,
            "rust-webdav",
            format!("Requisicao nao autorizada em mount={}", st.mount_id),
            "WEBDAV_UNAUTHORIZED",
            Default::default(),
        );
        return (
            StatusCode::UNAUTHORIZED,
            [(header::WWW_AUTHENTICATE, r#"Bearer realm="TeleDisco", Basic realm="TeleDisco""#)],
            "Unauthorized",
        )
            .into_response();
    }

    let method = req.method().as_str().to_string();
    let uri_path = urlencoding::decode(req.uri().path())
        .map(|c| c.into_owned())
        .unwrap_or_else(|_| req.uri().path().to_string());

    // Enforce strict Read-Only protection for arbitrary user-mounted external channels/forums
    if st.read_only
        && matches!(
            method.as_str(),
            "PUT" | "DELETE" | "MKCOL" | "MOVE" | "COPY" | "PROPPATCH" | "LOCK" | "UNLOCK"
        )
    {
        return (StatusCode::FORBIDDEN, "Montagem configurada em modo Somente Leitura (RO)").into_response();
    }

    match method.as_str() {
        "OPTIONS" => (
            StatusCode::OK,
            [
                ("DAV", "1,2"),
                ("MS-Author-Via", "DAV"),
                (
                    "Allow",
                    "OPTIONS, GET, HEAD, PUT, DELETE, PROPFIND, PROPPATCH, MKCOL, MOVE, COPY, LOCK, UNLOCK",
                ),
            ],
            "",
        )
            .into_response(),
        "PROPFIND" => handle_propfind(&st, &uri_path, req.headers()),
        "PROPPATCH" => (
            StatusCode::MULTI_STATUS,
            [(header::CONTENT_TYPE, "application/xml; charset=utf-8")],
            r#"<?xml version="1.0" encoding="utf-8"?><D:multistatus xmlns:D="DAV:"><D:response><D:propstat><D:status>HTTP/1.1 200 OK</D:status></D:propstat></D:response></D:multistatus>"#,
        )
            .into_response(),
        "MKCOL" => {
            let mut idx = st.index.write();
            match idx.mkdir(&uri_path) {
                Ok(()) => StatusCode::CREATED.into_response(),
                Err(e) => map_fs_error(e),
            }
        }
        "DELETE" => {
            let mut idx = st.index.write();
            match idx.remove(&uri_path) {
                Ok(_) => StatusCode::NO_CONTENT.into_response(),
                Err(e) => map_fs_error(e),
            }
        }
        "LOCK" => {
            let tok = uuid::Uuid::new_v4();
            Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, "application/xml; charset=utf-8")
                .header("Lock-Token", format!("<urn:uuid:{tok}>"))
                .body(Body::from(format!(
                    r#"<?xml version="1.0" encoding="utf-8"?><D:prop xmlns:D="DAV:"><D:lockdiscovery><D:activelock><D:locktype><D:write/></D:locktype><D:lockscope><D:exclusive/></D:lockscope><D:depth>0</D:depth><D:timeout>Second-3600</D:timeout><D:locktoken><D:href>urn:uuid:{tok}</D:href></D:locktoken></D:activelock></D:lockdiscovery></D:prop>"#
                )))
                .unwrap()
        }
        "UNLOCK" => StatusCode::NO_CONTENT.into_response(),
        "GET" | "HEAD" => {
            let idx = st.index.read();
            let Some(node) = idx.get(&uri_path) else {
                return StatusCode::NOT_FOUND.into_response();
            };
            if node.kind == "dir" {
                let items = idx.list_dir(&uri_path).unwrap_or_default();
                let mut html = format!("<html><body><h1>{}</h1><ul>", xml_escape(&st.display_name));
                for item in items {
                    let href = urlencoding::encode(&item.path).replace("%2F", "/");
                    html.push_str(&format!("<li><a href=\"{}\">{}</a></li>", href, xml_escape(&item.path)));
                }
                html.push_str("</ul></body></html>");
                if method == "HEAD" {
                    return (StatusCode::OK, [(header::CONTENT_TYPE, "text/html; charset=utf-8")]).into_response();
                }
                return (StatusCode::OK, [(header::CONTENT_TYPE, "text/html; charset=utf-8")], html).into_response();
            }
            (
                StatusCode::OK,
                [
                    (header::CONTENT_LENGTH, node.size.to_string()),
                    (header::ACCEPT_RANGES, "bytes".to_string()),
                ],
                "",
            )
                .into_response()
        }
        _ => StatusCode::METHOD_NOT_ALLOWED.into_response(),
    }
}

fn authorize(st: &WebDavMountState, headers: &HeaderMap) -> bool {
    let Some(auth) = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()) else {
        return false;
    };
    if let Some(bearer) = auth.strip_prefix("Bearer ").or_else(|| auth.strip_prefix("bearer ")) {
        return bearer.trim() == st.bearer_token;
    }
    // Supports ephemeral Basic credentials ONLY for Windows net use fallback loopback
    if let (Some(u), Some(p)) = (&st.basic_user, &st.basic_pass) {
        if let Some(b64) = auth.strip_prefix("Basic ").or_else(|| auth.strip_prefix("basic ")) {
            if let Ok(decoded) = base64::engine::general_purpose::STANDARD.decode(b64.trim()) {
                if let Ok(cred) = std::str::from_utf8(&decoded) {
                    return cred == format!("{u}:{p}");
                }
            }
        }
    }
    false
}

fn handle_propfind(st: &WebDavMountState, uri_path: &str, headers: &HeaderMap) -> Response {
    let depth = headers.get("depth").and_then(|v| v.to_str().ok()).unwrap_or("1");
    let idx = st.index.read();
    let Some(node) = idx.get(uri_path).cloned() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let (_, _, used_bytes) = idx.stats();

    let mut entries = vec![node.clone()];
    if node.kind == "dir" && depth != "0" {
        if let Ok(children) = idx.list_dir(uri_path) {
            entries.extend(children);
        }
    }

    let mut xml = String::from(r#"<?xml version="1.0" encoding="utf-8"?><D:multistatus xmlns:D="DAV:">"#);
    for nd in entries {
        let encoded_href = nd
            .path
            .split('/')
            .map(|seg| urlencoding::encode(seg).into_owned())
            .collect::<Vec<_>>()
            .join("/");
        let href = if encoded_href.is_empty() { "/".to_string() } else { encoded_href };
        let name = if nd.path == "/" {
            st.display_name.clone()
        } else {
            nd.path.rsplit('/').next().unwrap_or(&nd.path).to_string()
        };

        let is_dir = nd.kind == "dir";
        xml.push_str("<D:response><D:href>");
        xml.push_str(&href);
        if is_dir && !href.ends_with('/') {
            xml.push('/');
        }
        xml.push_str("</D:href><D:propstat><D:prop>");
        xml.push_str(&format!("<D:displayname>{}</D:displayname>", xml_escape(&name)));
        if is_dir {
            xml.push_str("<D:resourcetype><D:collection/></D:resourcetype>");
            if nd.path == "/" {
                let avail: u64 = if st.read_only { 0 } else { 1024u64.pow(5) };
                xml.push_str(&format!("<D:quota-used-bytes>{used_bytes}</D:quota-used-bytes>"));
                xml.push_str(&format!("<D:quota-available-bytes>{avail}</D:quota-available-bytes>"));
            }
        } else {
            xml.push_str("<D:resourcetype/>");
            xml.push_str(&format!("<D:getcontentlength>{}</D:getcontentlength>", nd.size));
        }
        xml.push_str("</D:prop><D:status>HTTP/1.1 200 OK</D:status></D:propstat></D:response>");
    }
    xml.push_str("</D:multistatus>");

    (
        StatusCode::MULTI_STATUS,
        [(header::CONTENT_TYPE, "application/xml; charset=utf-8")],
        xml,
    )
        .into_response()
}

fn map_fs_error(e: FsError) -> Response {
    let code = match e {
        FsError::NotFound => StatusCode::NOT_FOUND,
        FsError::AlreadyExists => StatusCode::PRECONDITION_FAILED,
        FsError::IsDir => StatusCode::METHOD_NOT_ALLOWED,
        FsError::NotDir => StatusCode::CONFLICT,
        FsError::PermissionDenied => StatusCode::FORBIDDEN,
        FsError::InvalidInput => StatusCode::BAD_REQUEST,
    };
    code.into_response()
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

#[allow(dead_code)]
fn mime_map_lookup(ext: &str) -> &'static str {
    let mut m: HashMap<&str, &str> = HashMap::new();
    m.insert("mp4", "video/mp4");
    m.insert("mkv", "video/x-matroska");
    m.insert("pdf", "application/pdf");
    m.insert("jpg", "image/jpeg");
    m.insert("png", "image/png");
    m.get(ext).copied().unwrap_or("application/octet-stream")
}
