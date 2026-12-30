use serde_json::json;
use skydeck::{Enrollment, Sample, secret};
use std::{
    io::Write,
    path::Path,
    time::{Duration, Instant},
};
use sysinfo::{Disks, Networks, System};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn save(file: &Path, c: &Enrollment) -> Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(file.parent().unwrap())?;
    tmp.write_all(&serde_json::to_vec(c)?)?;
    tmp.as_file().sync_all()?;
    tmp.persist(file)?;
    Ok(())
}
struct Collector {
    system: System,
    networks: Networks,
    disks: Disks,
    last: Instant,
}
impl Collector {
    fn new() -> Self {
        let mut system = System::new();
        system.refresh_cpu_usage();
        Self {
            system,
            networks: Networks::new_with_refreshed_list(),
            disks: Disks::new_with_refreshed_list(),
            last: Instant::now(),
        }
    }
    fn sample(&mut self) -> Sample {
        self.system.refresh_cpu_usage();
        self.system.refresh_memory();
        self.networks.refresh(true);
        let seconds = self.last.elapsed().as_secs_f64().max(0.1);
        self.last = Instant::now();
        let (mut down, mut up) = (0u64, 0u64);
        for (name, n) in &self.networks {
            if name == "lo" || name.to_lowercase().contains("loopback") {
                continue;
            }
            down = down.saturating_add(n.received());
            up = up.saturating_add(n.transmitted());
        }
        self.disks.refresh(true);
        let (mut disk, mut total) = (0u64, 0u64);
        for d in &self.disks {
            if d.is_removable() {
                continue;
            }
            total = total.saturating_add(d.total_space());
            disk = disk.saturating_add(d.total_space().saturating_sub(d.available_space()));
        }
        Sample {
            host: System::host_name()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "Skydeck node".into())
                .chars()
                .take(48)
                .collect(),
            os: if cfg!(windows) { "Windows" } else { "Linux" }.into(),
            cpu: self.system.global_cpu_usage().clamp(0., 100.) as f64,
            ram: self.system.used_memory(),
            ram_total: self.system.total_memory(),
            disk,
            disk_total: total,
            net_in: (down as f64 / seconds) as u64,
            net_out: (up as f64 / seconds) as u64,
            uptime: System::uptime(),
        }
    }
}
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let path = std::env::current_exe()?.with_file_name("agent.json");
    let mut cfg: Enrollment = serde_json::from_slice(
        &std::fs::read(&path).map_err(|_| "请解压面板生成的探针包，将 agent.json 放在探针旁")?,
    )?;
    if cfg.credential.is_empty() {
        if cfg.pairing.is_empty() {
            return Err("需要重新配对".into());
        }
        cfg.credential = secret();
        save(&path, &cfg)?;
    }
    let client = reqwest::Client::builder()
        .https_only(true)
        .tls_built_in_root_certs(false)
        .add_root_certificate(reqwest::Certificate::from_der(&cfg.certificate)?)
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .timeout(Duration::from_secs(8))
        .build()?;
    let mut collector = Collector::new();
    println!("Skydeck Agent 0.2  |  {}  |  Ctrl+C 停止", cfg.endpoint);
    tokio::time::sleep(Duration::from_secs(1)).await;
    let mut sent = 0;
    loop {
        let sample = collector.sample();
        let response = client
            .post(format!("{}/report", cfg.endpoint))
            .bearer_auth(&cfg.credential)
            .json(&json!({"pair":cfg.pairing,"sample":sample}))
            .send()
            .await;
        match response {
            Ok(r) if r.status().is_success() => {
                if !cfg.pairing.is_empty() {
                    cfg.pairing.clear();
                    save(&path, &cfg)?;
                }
                if sent % 60 == 0 {
                    println!(
                        "{} 已上报  CPU {:.1}% · 内存 {} MiB",
                        sample.host,
                        sample.cpu,
                        sample.ram / 1048576
                    )
                }
                sent += 1;
            }
            Ok(r) if r.status().as_u16() == 401 => {
                eprintln!("配对包已失效或授权已解除，请重新下载。");
                tokio::time::sleep(Duration::from_secs(8)).await;
                return Err("未获授权".into());
            }
            _ => eprintln!("上报失败，将自动重试。请核对管理机地址、证书和上报端口。"),
        }
        tokio::time::sleep(Duration::from_secs(15)).await;
    }
}
