#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod desktop;
use cloud::monitor;
mod cloud;
mod probe;
mod vault;
use chrono::NaiveDate;
use cloud::{Snapshot, setting, unique};
use http_body_util::{BodyExt, Full, Limited};
use hyper::{
    Request, Response,
    body::{Bytes, Incoming},
    server::conn::http1,
    service::service_fn,
};
use hyper_util::rt::TokioIo;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    convert::Infallible,
    io::Write,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::{
    net::TcpListener,
    sync::{Mutex, Notify},
    time::sleep,
};

#[derive(Serialize, Deserialize, Default, Debug, Clone)]
pub struct Config {
    name: String,
    os: String,
    product: String,
    region: String,
    instance: String,
    #[serde(default)]
    node: String,
    #[serde(default)]
    account: String,
    auto: bool,
    manual: String,
    note: String,
}
impl Config {
    fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty() || self.name.len() > 160 || self.note.len() > 512 {
            return Err("请检查名称和备注长度".into());
        }
        if !matches!(self.os.as_str(), "Linux" | "Windows" | "其他")
            || !matches!(
                self.product.as_str(),
                "ecs" | "swas" | "cvm" | "lighthouse" | "rcs" | "other"
            )
        {
            return Err("系统或产品无效".into());
        }
        for s in [&self.region, &self.instance, &self.node] {
            if s.len() > 100 || !s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
                return Err("地域代码、实例 ID 和节点 UUID 仅支持英文、数字、短横线".into());
            }
        }
        if self.auto
            && (self.instance.is_empty()
                || self.product == "other"
                || (self.product != "rcs" && self.region.is_empty())
                || (self.product == "rcs" && !self.instance.bytes().all(|b| b.is_ascii_digit())))
        {
            return Err("自动同步需填写准确的地域代码和实例 ID，雨云只需数字 ID".into());
        }
        if !self.manual.is_empty() && NaiveDate::parse_from_str(&self.manual, "%Y-%m-%d").is_err() {
            return Err("日期无效".into());
        }
        Ok(())
    }
    fn same_source(&self, other: &Self) -> bool {
        self.account == other.account && self.identity() == other.identity()
    }
    fn identity(&self) -> (&str, &str, &str) {
        (&self.product, &self.region, &self.instance)
    }
}
#[derive(Serialize, Deserialize, Clone, Debug)]
struct Entry {
    id: String,
    rev: String,
    config: Config,
    cloud: Option<Snapshot>,
    error: String,
}
impl Entry {
    fn apply(&mut self, result: Result<Snapshot, String>) {
        match result {
            Ok(data) => {
                self.cloud = Some(data);
                self.error.clear()
            }
            Err(e) => self.error = e,
        }
    }
}
#[derive(Default)]
struct State {
    list: Vec<Entry>,
    metrics: Value,
    readings: std::collections::HashMap<String, monitor::Reading>,
    measuring: bool,
    round: i64,
    paused: bool,
    generation: u64,
    monitor_error: String,
    revision: u64,
    window: Option<eframe::egui::Context>,
    busy: bool,
    disk_error: bool,
    vault: vault::Vault,
    jobs: Value,
    listener: Option<tokio::task::JoinHandle<()>>,
    tickets: std::collections::HashMap<String, (String, i64)>,
}
impl State {
    fn changed(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        if let Some(ctx) = &self.window {
            ctx.request_repaint();
        }
    }
}
struct App {
    path: PathBuf,
    state: Mutex<State>,
    wake: Notify,
    measure: Notify,
    vault_path: PathBuf,
    client: reqwest::Client,
}
fn persist(path: &Path, list: &[Entry]) -> std::io::Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    serde_json::to_writer_pretty(&mut tmp, list)?;
    tmp.flush()?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    Ok(())
}
fn change(list: &mut Vec<Entry>, op: &str, body: Value) -> Result<(), String> {
    let id = body["id"].as_str().unwrap_or("");
    let index = list.iter().position(|r| r.id == id);
    if !id.is_empty() && index.is_none_or(|i| body["rev"] != list[i].rev) {
        return Err("记录已变化，请关闭后重新打开".into());
    }
    if op == "/remove" {
        list.remove(index.ok_or("记录不存在")?);
        return Ok(());
    }
    let mut c: Config =
        serde_json::from_value(body["config"].clone()).map_err(|_| "记录格式错误")?;
    c.node = index
        .map(|i| list[i].config.node.clone())
        .unwrap_or_default();
    c.validate()?;
    if list.iter().any(|r| {
        r.id != id
            && ((!c.node.is_empty() && r.config.node == c.node)
                || (!c.instance.is_empty()
                    && c.product != "other"
                    && (r.config.account == c.account
                        || r.config.account.is_empty()
                        || c.account.is_empty())
                    && r.config.identity() == c.identity()))
    }) {
        return Err("实例或探针已绑定到其他服务器".into());
    }
    if let Some(i) = index {
        let row = &mut list[i];
        if !c.auto || row.config.account != c.account || row.config.identity() != c.identity() {
            row.cloud = None;
            row.error.clear()
        }
        row.rev = unique();
        row.config = c;
    } else {
        list.push(Entry {
            id: unique(),
            rev: unique(),
            config: c,
            cloud: None,
            error: String::new(),
        })
    }
    Ok(())
}

// Apply a completed poll to the current list, never to a copy made before edits.
fn apply_round(
    s: &mut State,
    results: Vec<(Entry, Result<Snapshot, String>)>,
    save: impl FnOnce(&[Entry]) -> std::io::Result<()>,
) {
    let mut dirty = s.disk_error;
    for (old, result) in results {
        if let Some(row) = s
            .list
            .iter_mut()
            .find(|r| r.id == old.id && r.config.auto && r.config.same_source(&old.config))
        {
            if result.as_ref().is_err_and(|err| err == &row.error) {
                continue;
            }
            // Accept a rename, but never replace a newer import with a late poll.
            if old.rev != row.rev
                && (old.error != row.error
                    || old.cloud.as_ref().map(|c| c.synced) != row.cloud.as_ref().map(|c| c.synced))
            {
                continue;
            }
            row.apply(result);
            dirty = true;
        }
    }
    if dirty {
        s.disk_error = save(&s.list).is_err();
    }
    s.busy = false;
    s.changed();
}
async fn sync_cloud(app: Arc<App>) {
    loop {
        let todo = {
            let mut s = app.state.lock().await;
            let rows = s
                .list
                .iter()
                .filter(|r| r.config.auto)
                .cloned()
                .collect::<Vec<_>>();
            s.busy = !rows.is_empty();
            s.changed();
            rows
        };
        let mut pending = tokio::task::JoinSet::new();
        let mut results = Vec::with_capacity(todo.len());
        for row in todo {
            if pending.len() == 3 {
                if let Some(Ok(item)) = pending.join_next().await {
                    results.push(item);
                }
            }
            let selected =
                cloud::Account::select(&app.state.lock().await.vault.accounts, &row.config);
            let client = app.client.clone();
            pending.spawn(async move {
                let result = match selected {
                    Ok(a) => cloud::lookup(&client, &row.config, &a).await,
                    Err(e) => Err(e),
                };
                (row, result)
            });
        }
        while let Some(result) = pending.join_next().await {
            if let Ok(item) = result {
                results.push(item);
            }
        }
        let interval = {
            let mut s = app.state.lock().await;
            apply_round(&mut s, results, |rows| persist(&app.path, rows));
            if s.disk_error || s.list.iter().any(|r| !r.error.is_empty()) {
                900
            } else {
                21600
            }
        };
        tokio::select! {_=sleep(Duration::from_secs(interval))=>{},_=app.wake.notified()=>{}}
    }
}
fn merge(list: &mut Vec<Entry>, found: Vec<Entry>) -> (usize, usize, usize) {
    let (mut new, mut updated, mut kept) = (0, 0, 0);
    for item in found {
        if let Some(prev) = list.iter_mut().find(|r| {
            r.config.identity() == item.config.identity()
                && (r.config.account == item.config.account || r.config.account.is_empty())
        }) {
            if !prev.config.auto {
                kept += 1;
                continue;
            }
            if prev.config.account.is_empty() {
                prev.config.account = item.config.account;
            }
            if item.cloud.is_some() {
                prev.cloud = item.cloud
            }
            prev.error = item.error;
            prev.rev = unique();
            updated += 1;
        } else {
            list.push(item);
            new += 1
        }
    }
    (new, updated, kept)
}
async fn import(app: Arc<App>, a: cloud::Account) {
    let (found, errors) = cloud::discover(&app.client, &a).await;
    let mut s = app.state.lock().await;
    let mut list = s.list.clone();
    let (added, updated, kept) = merge(&mut list, found);
    let mut msg = format!("新增 {added} 台，更新 {updated} 台，保留手动 {kept} 台");
    if !errors.is_empty() {
        msg.push_str(&format!(
            "。{} 处异常，{}",
            errors.len(),
            errors
                .iter()
                .take(4)
                .cloned()
                .collect::<Vec<_>>()
                .join(" / ")
        ))
    }
    let mut failed = !errors.is_empty();
    if added + updated > 0 {
        if persist(&app.path, &list).is_err() {
            failed = true;
            msg = "导入未保存，请检查目录权限".into()
        } else {
            s.list = list;
            s.disk_error = false;
            app.measure.notify_one();
            if s.list.iter().any(|r| {
                r.config.account == a.id
                    && r.config.auto
                    && (r.cloud.is_none() || !r.error.is_empty())
            }) {
                app.wake.notify_one()
            }
        }
    }
    s.jobs[&a.id] = json!({"busy":false,"text":msg,"failed":failed});
    s.changed();
}
async fn operate(app: Arc<App>, path: &str, body: Value) -> Result<Vec<u8>, String> {
    let mut s = app.state.lock().await;
    let id = body["id"].as_str().unwrap_or("").to_owned();
    let mut refresh = false;
    match path {
        "/account" | "/forget" | "/import" => {
            if s.jobs[&id]["busy"] == true {
                return Err("正在导入，请稍后再试".into());
            }
            let mut vault = s.vault.clone();
            let prev = vault.accounts.iter().position(|a| a.id == id);
            if !id.is_empty() && prev.is_none() {
                return Err("账号不存在".into());
            }
            if path == "/import" {
                let a = vault
                    .accounts
                    .get(prev.ok_or("请选择账号")?)
                    .unwrap()
                    .clone();
                s.jobs[&id] = json!({"busy":true,"text":"正在查询云端实例，请稍候…"});
                s.changed();
                tokio::spawn(import(app.clone(), a));
                return Ok(vec![]);
            }
            if path == "/forget" {
                if s.list.iter().any(|r| r.config.account == id) {
                    return Err("请先在关联的服务器中切换或解除云账号".into());
                }
                vault.accounts.remove(prev.ok_or("请选择账号")?);
            } else {
                let mut a: cloud::Account =
                    serde_json::from_value(body).map_err(|_| "账号格式错误")?;
                a.validate(prev.map(|i| &vault.accounts[i]))?;
                if vault
                    .accounts
                    .iter()
                    .any(|x| x.id != id && x.name == a.name)
                {
                    return Err("账号名称已存在".into());
                }
                if let Some(i) = prev {
                    vault.accounts[i] = a
                } else {
                    vault.accounts.push(a)
                }
            }
            vault.save(&app.vault_path)?;
            s.vault = vault;
            let affected = s
                .list
                .iter()
                .filter(|r| !id.is_empty() && r.config.account == id)
                .map(|r| r.id.clone())
                .collect::<Vec<_>>();
            if !affected.is_empty() {
                for item in affected {
                    s.readings.remove(&item);
                }
                s.generation += 1;
                app.wake.notify_one();
                refresh = true;
            }
            s.jobs[&id] = Value::Null;
        }
        "/receiver" => {
            let mut vault = s.vault.clone();
            if s.listener.is_some() {
                return Err("请先停用上报服务".into());
            }
            let host = body["host"].as_str().unwrap_or("");
            let port = body["port"]
                .as_u64()
                .and_then(|p| u16::try_from(p).ok())
                .ok_or("端口无效")?;
            let mut receiver = probe::Receiver::create(host, port, body["remote"] == true)?;
            if let Some(old) = &vault.receiver {
                if old.host == host && old.port == port {
                    receiver = old.clone();
                    receiver.enabled = true
                } else if s.list.iter().any(|r| !r.config.node.is_empty()) {
                    return Err("更换地址前请先解除已绑定的探针，原地址可直接重新启用".into());
                }
            }
            let handle = receiver.listen(app.clone()).await?;
            vault.receiver = Some(receiver);
            if let Err(e) = vault.save(&app.vault_path) {
                handle.abort();
                return Err(e);
            }
            s.listener = Some(handle);
            s.vault = vault;
            s.monitor_error.clear();
        }
        "/stop" => {
            let mut vault = s.vault.clone();
            if let Some(r) = &mut vault.receiver {
                r.enabled = false
            }
            vault.save(&app.vault_path)?;
            if let Some(task) = s.listener.take() {
                task.abort()
            }
            s.vault = vault;
            s.monitor_error.clear();
            s.metrics = json!({});
            s.tickets.clear();
        }
        "/bundle" => return probe::bundle(&mut s, &body),
        "/save" | "/remove" | "/unbind" => {
            let mut list = s.list.clone();
            if path == "/unbind" {
                let r = list
                    .iter_mut()
                    .find(|r| r.id == id && body["rev"] == r.rev)
                    .ok_or("记录已变化，请刷新")?;
                r.config.node.clear();
                r.rev = unique();
            } else {
                change(&mut list, path, body)?;
                if let Some(r) = list
                    .iter()
                    .find(|r| r.id == id)
                    .or_else(|| if id.is_empty() { list.last() } else { None })
                {
                    if !r.config.account.is_empty() {
                        cloud::Account::select(&s.vault.accounts, &r.config)?;
                    }
                }
            }
            persist(&app.path, &list).map_err(|_| "文件写入失败，检查目录权限")?;
            if path != "/save" {
                s.tickets.retain(|_, (target, _)| target != &id);
                if let Some(metrics) = s.metrics.as_object_mut() {
                    metrics.retain(|k, _| list.iter().any(|r| r.config.node == *k))
                }
            }
            if path == "/remove" {
                s.readings.remove(&id);
            }
            if path == "/save" {
                let before = s.list.iter().find(|r| r.id == id).cloned();
                let after = if id.is_empty() {
                    list.last()
                } else {
                    list.iter().find(|r| r.id == id)
                };
                if let Some(row) = after {
                    let different = before
                        .as_ref()
                        .is_none_or(|old| !row.config.same_source(&old.config));
                    if different {
                        s.readings.remove(&id);
                        refresh = row.config.product != "other" && !row.config.instance.is_empty();
                    }
                    if row.config.auto && (different || before.is_some_and(|old| !old.config.auto))
                    {
                        app.wake.notify_one();
                    }
                }
            }
            s.list = list;
            s.disk_error = false;
        }
        "/sync" => app.wake.notify_one(),
        "/pause" => {
            s.paused = body["paused"] == true;
            s.readings.clear();
            s.generation += 1;
        }
        _ => return Err("未知操作".into()),
    }
    if refresh || matches!(path, "/sync" | "/pause") {
        app.measure.notify_one();
    }
    s.changed();
    Ok(vec![])
}

type Reply = Response<Full<Bytes>>;
fn response(status: u16, mime: &str, body: impl Into<Bytes>) -> Reply {
    Response::builder()
        .status(status)
        .header("Content-Type", mime)
        .header("Cache-Control", "no-store")
        .header("X-Content-Type-Options", "nosniff")
        .body(Full::new(body.into()))
        .unwrap()
}
fn api(status: u16, data: Value) -> Reply {
    response(status, "application/json; charset=utf-8", data.to_string())
}
async fn init() -> Result<(Arc<App>, std::fs::File), Box<dyn std::error::Error>> {
    let path = match setting("SKYDECK_FILE") {
        Some(p) => std::env::current_dir()?.join(p),
        None => std::env::current_exe()?.with_file_name("servers.json"),
    };
    let vault_path = path.with_extension("vault");
    let lock = std::fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path.with_extension("lock"))?;
    lock.try_lock().map_err(
        |_| "数据目录已在使用中。请在旧版页面底部点“退出面板服务”，或关闭另一个桌面窗口后重试。",
    )?;
    let vault = vault::Vault::load(&vault_path)?;
    let mut list: Vec<Entry> = match std::fs::read(&path) {
        Ok(data) => serde_json::from_slice(&data)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e.into()),
    };
    for row in &mut list {
        if row.config.node.len() != 64 || !row.config.node.bytes().all(|b| b.is_ascii_hexdigit()) {
            row.config.node.clear()
        }
        row.config.validate()?
    }
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(12))
        .build()?;
    let app = Arc::new(App {
        path,
        state: Mutex::new(State {
            list,
            vault,
            metrics: json!({}),
            jobs: json!({}),
            ..Default::default()
        }),
        wake: Notify::new(),
        measure: Notify::new(),
        vault_path,
        client,
    });
    tokio::spawn(monitor::run(app.clone()));
    tokio::spawn(sync_cloud(app.clone()));
    {
        let mut s = app.state.lock().await;
        if let Some(r) = s.vault.receiver.clone().filter(|r| r.enabled) {
            match r.listen(app.clone()).await {
                Ok(task) => s.listener = Some(task),
                Err(e) => s.monitor_error = e,
            }
        }
    }
    Ok((app, lock))
}
fn run() -> Result<(), Box<dyn std::error::Error>> {
    let rt = tokio::runtime::Runtime::new()?;
    let (app, _lock) = rt.block_on(init())?;
    desktop::open(app, rt.handle().clone())?;
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        #[cfg(windows)]
        {
            use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW};
            let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
            unsafe {
                MessageBoxW(
                    std::ptr::null_mut(),
                    wide(&format!("无法启动 Skydeck\n{e}")).as_ptr(),
                    wide("Skydeck").as_ptr(),
                    MB_ICONERROR,
                );
            }
        }
    }
}
#[cfg(test)]
mod tests;
