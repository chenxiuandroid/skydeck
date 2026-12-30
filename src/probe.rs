use super::*;
use skydeck::{Enrollment, Sample, secret};
use std::io::Cursor;
use tokio_rustls::{
    TlsAcceptor,
    rustls::{
        ServerConfig,
        pki_types::{CertificateDer, PrivatePkcs8KeyDer},
    },
};
use zip::{ZipWriter, write::SimpleFileOptions};

#[derive(Clone, Serialize, Deserialize)]
pub struct Receiver {
    pub host: String,
    pub port: u16,
    pub enabled: bool,
    cert: Vec<u8>,
    key: Vec<u8>,
}
impl Receiver {
    pub fn endpoint(&self) -> String {
        format!("https://{}:{}", self.host, self.port)
    }
    fn local(&self) -> bool {
        matches!(self.host.as_str(), "127.0.0.1" | "localhost")
    }
    pub fn create(host: &str, port: u16, allow_remote: bool) -> Result<Self, String> {
        if port < 1024
            || host.len() > 253
            || host.is_empty()
            || matches!(host, "0.0.0.0" | "*")
            || !host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
            || host.split('.').any(|part| {
                part.is_empty() || part.starts_with('-') || part.ends_with('-') || part.len() > 63
            })
        {
            return Err("请填写可达的 IPv4 或域名，端口需在 1024 至 65535 之间".into());
        }
        if !matches!(host, "127.0.0.1" | "localhost") && !allow_remote {
            return Err("请确认启用远程探针上报".into());
        }
        let rcgen::CertifiedKey { cert, signing_key } =
            rcgen::generate_simple_self_signed(vec![host.to_owned()])
                .map_err(|_| "无法为此地址创建证书")?;
        Ok(Self {
            host: host.into(),
            port,
            enabled: true,
            cert: cert.der().to_vec(),
            key: signing_key.serialize_der(),
        })
    }
    pub async fn listen(&self, app: Arc<App>) -> Result<tokio::task::JoinHandle<()>, String> {
        let config = ServerConfig::builder_with_provider(Arc::new(
            tokio_rustls::rustls::crypto::ring::default_provider(),
        ))
        .with_safe_default_protocol_versions()
        .map_err(|_| "TLS 初始化失败")?
        .with_no_client_auth()
        .with_single_cert(
            vec![CertificateDer::from(self.cert.clone())],
            PrivatePkcs8KeyDer::from(self.key.clone()).into(),
        )
        .map_err(|_| "上报证书不可用")?;
        let tls = TlsAcceptor::from(Arc::new(config));
        let listener = TcpListener::bind((
            if self.local() { "127.0.0.1" } else { "0.0.0.0" },
            self.port,
        ))
        .await
        .map_err(|_| "上报端口不可用，请检查是否占用")?;
        let limit = Arc::new(tokio::sync::Semaphore::new(48));
        let cert = Arc::new(self.cert.clone());
        Ok(tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    sleep(Duration::from_millis(500)).await;
                    continue;
                };
                let Ok(permit) = limit.clone().try_acquire_owned() else {
                    continue;
                };
                let (tls, app, cert) = (tls.clone(), app.clone(), cert.clone());
                tokio::spawn(async move {
                    let _permit = permit;
                    let _ = tokio::time::timeout(Duration::from_secs(10), async move {
                        let Ok(stream) = tls.accept(stream).await else {
                            return;
                        };
                        let _ = http1::Builder::new()
                            .keep_alive(false)
                            .serve_connection(
                                TokioIo::new(stream),
                                service_fn(move |req| {
                                    let (app, cert) = (app.clone(), cert.clone());
                                    async move { Ok::<_, Infallible>(ingest(req, app, cert).await) }
                                }),
                            )
                            .await;
                    })
                    .await;
                });
            }
        }))
    }
}
fn hash(token: &str) -> String {
    hex::encode(ring::digest::digest(&ring::digest::SHA256, token.as_bytes()).as_ref())
}
fn now() -> i64 {
    chrono::Utc::now().timestamp()
}
pub fn bundle(s: &mut State, b: &Value) -> Result<Vec<u8>, String> {
    let cfg = s
        .vault
        .receiver
        .as_ref()
        .filter(|r| r.enabled && s.listener.is_some())
        .ok_or("请先启用上报服务")?;
    let id = b["id"].as_str().unwrap_or("");
    if !id.is_empty()
        && !s
            .list
            .iter()
            .any(|r| r.id == id && r.config.node.is_empty())
    {
        return Err("目标已绑定或不存在，请先解除原探针".into());
    }
    let (file, bin): (&str, &[u8]) = match b["os"].as_str() {
        Some("Windows") => (
            "SkydeckAgent.exe",
            include_bytes!(concat!(env!("OUT_DIR"), "/agent.exe")),
        ),
        Some("Linux") => (
            "skydeck-agent",
            include_bytes!(concat!(env!("OUT_DIR"), "/agent-linux")),
        ),
        _ => return Err("请选择系统".into()),
    };
    if bin.is_empty() {
        return Err("此构建未内置探针，请使用完整发行版".into());
    }
    let code = secret();
    let enrollment = Enrollment {
        endpoint: cfg.endpoint(),
        certificate: cfg.cert.clone(),
        pairing: code.clone(),
        credential: String::new(),
    };
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let fail = |_| "探针打包失败";
    zip.start_file(file, options.unix_permissions(0o700))
        .map_err(fail)?;
    zip.write_all(bin).map_err(|_| "写入探针失败")?;
    zip.start_file("agent.json", options.unix_permissions(0o600))
        .map_err(fail)?;
    zip.write_all(&serde_json::to_vec(&enrollment).unwrap())
        .map_err(|_| "写入配对信息失败")?;
    let data = zip.finish().map_err(fail)?.into_inner();
    s.tickets
        .retain(|_, (target, until)| *until > now() && (id.is_empty() || target != id));
    if s.tickets.len() >= 100 {
        return Err("等待激活的配对包过多".into());
    }
    s.tickets.insert(hash(&code), (id.into(), now() + 1800));
    Ok(data)
}
#[derive(Deserialize)]
struct Report {
    pair: String,
    sample: Sample,
}
async fn ingest(req: Request<Incoming>, app: Arc<App>, cert: Arc<Vec<u8>>) -> Reply {
    if req.method() != "POST" || req.uri().path() != "/report" {
        return api(404, json!({}));
    }
    let Some(raw) = req
        .headers()
        .get("authorization")
        .and_then(|h| h.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
    else {
        return api(401, json!({}));
    };
    if raw.len() != 64 || !raw.bytes().all(|b| b.is_ascii_hexdigit()) {
        return api(401, json!({}));
    }
    let node = hash(raw);
    let Ok(body) = Limited::new(req.into_body(), 8192).collect().await else {
        return api(413, json!({}));
    };
    let Ok(Report { pair, sample }) = serde_json::from_slice(&body.to_bytes()) else {
        return api(400, json!({}));
    };
    if sample.host.trim().is_empty()
        || sample.host.len() > 150
        || !matches!(sample.os.as_str(), "Windows" | "Linux")
        || !(0.0..=100.0).contains(&sample.cpu)
        || sample.ram > sample.ram_total
        || sample.disk > sample.disk_total
    {
        return api(400, json!({}));
    }
    let mut s = app.state.lock().await;
    if !s
        .vault
        .receiver
        .as_ref()
        .is_some_and(|r| r.enabled && r.cert == *cert)
    {
        return api(403, json!({}));
    }
    if !s.list.iter().any(|r| r.config.node == node) {
        let key = hash(&pair);
        let Some((id, _)) = s
            .tickets
            .get(&key)
            .filter(|(_, until)| *until > now())
            .cloned()
        else {
            return api(401, json!({}));
        };
        let mut list = s.list.clone();
        if id.is_empty() {
            list.push(Entry {
                id: unique(),
                rev: unique(),
                config: Config {
                    name: sample.host.clone(),
                    product: "other".into(),
                    os: sample.os.clone(),
                    node: node.clone(),
                    ..Default::default()
                },
                cloud: None,
                error: String::new(),
            })
        } else {
            let Some(r) = list
                .iter_mut()
                .find(|r| r.id == id && r.config.node.is_empty())
            else {
                return api(401, json!({}));
            };
            r.config.node = node.clone();
            r.config.os = sample.os.clone();
            r.rev = unique();
        }
        if persist(&app.path, &list).is_err() {
            return api(500, json!({}));
        }
        s.list = list;
        s.tickets.remove(&key);
    }
    let mut data = json!(sample);
    data["seen"] = json!(now());
    s.metrics[&node] = data;
    s.changed();
    api(200, json!({"ok":true}))
}
pub fn live(s: &State) -> Value {
    let mut data = json!({});
    for r in &s.list {
        let key = &r.config.node;
        if key.is_empty() {
            continue;
        }
        let row = &s.metrics[key];
        if row["seen"]
            .as_i64()
            .is_some_and(|ts| now().abs_diff(ts) <= 55)
        {
            data[key] = row.clone();
            data[key]["online"] = json!(true);
        } else {
            data[key] = json!({"online":false,"seen":row["seen"]})
        }
    }
    data
}
