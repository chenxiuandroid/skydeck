#[path = "monitor.rs"]
pub mod monitor;
use crate::Config;
use chrono::{DateTime, FixedOffset, Utc};
use reqwest::{Client, RequestBuilder};
use ring::{
    digest, hmac,
    rand::{SecureRandom, SystemRandom},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, env};

type Result<T> = std::result::Result<T, String>;
pub fn setting(key: &str) -> Option<String> {
    env::var(key).ok().filter(|s| !s.trim().is_empty())
}
fn sha(body: &str) -> String {
    hex::encode(digest::digest(&digest::SHA256, body.as_bytes()))
}
fn sign(key: &[u8], msg: &str) -> Vec<u8> {
    hmac::sign(&hmac::Key::new(hmac::HMAC_SHA256, key), msg.as_bytes())
        .as_ref()
        .to_vec()
}
pub fn unique() -> String {
    let mut bytes = [0u8; 16];
    SystemRandom::new()
        .fill(&mut bytes)
        .expect("系统随机源不可用");
    hex::encode(bytes)
}

// All user-supplied region/instance fields are restricted to ASCII letters, digits and hyphens.
fn aliyun(
    client: &Client,
    a: &Account,
    product: &str,
    region: &str,
    action: &str,
    query: &str,
) -> Result<RequestBuilder> {
    let (id, key) = (&a.key_id, &a.secret);
    let (service, version) = if product == "cms" {
        ("metrics", "2019-01-01")
    } else if product == "ecs" {
        ("ecs", "2014-05-26")
    } else {
        ("swas", "2020-06-01")
    };
    let host = format!("{service}.{region}.aliyuncs.com");
    let mut headers = BTreeMap::from([
        ("host", host.clone()),
        ("x-acs-action", action.to_owned()),
        ("x-acs-version", version.to_owned()),
        ("x-acs-signature-nonce", unique()),
        ("x-acs-content-sha256", sha("")),
        (
            "x-acs-date",
            Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        ),
    ]);
    if let Some(t) = a.token() {
        headers.insert("x-acs-security-token", t);
    }
    let names = headers.keys().copied().collect::<Vec<_>>().join(";");
    let lines: String = headers.iter().map(|(k, v)| format!("{k}:{v}\n")).collect();
    let canonical = format!("POST\n/\n{query}\n{lines}\n{names}\n{}", sha(""));
    let sig = hex::encode(sign(
        key.as_bytes(),
        &format!("ACS3-HMAC-SHA256\n{}", sha(&canonical)),
    ));
    let mut req = client.post(format!("https://{host}/?{query}"));
    for (k, v) in headers {
        req = req.header(k, v);
    }
    Ok(req.header(
        "authorization",
        format!("ACS3-HMAC-SHA256 Credential={id},SignedHeaders={names},Signature={sig}"),
    ))
}

fn tencent(
    client: &Client,
    a: &Account,
    svc: &str,
    region: &str,
    action: &str,
    params: Value,
) -> Result<RequestBuilder> {
    let (id, key) = (&a.key_id, &a.secret);
    let version = if svc == "monitor" {
        "2018-07-24"
    } else if svc == "cvm" {
        "2017-03-12"
    } else {
        "2020-03-24"
    };
    let host = format!("{svc}.tencentcloudapi.com");
    let body = params.to_string();
    let now = Utc::now();
    let day = now.format("%Y-%m-%d").to_string();
    let ts = now.timestamp();
    let scope = format!("{day}/{svc}/tc3_request");
    let ct = "application/json; charset=utf-8";
    let canonical = format!(
        "POST\n/\n\ncontent-type:{ct}\nhost:{host}\n\ncontent-type;host\n{}",
        sha(&body)
    );
    let to_sign = format!("TC3-HMAC-SHA256\n{ts}\n{scope}\n{}", sha(&canonical));
    let date_key = sign(format!("TC3{key}").as_bytes(), &day);
    let signing_key = sign(&sign(&date_key, svc), "tc3_request");
    let sig = hex::encode(sign(&signing_key, &to_sign));
    let mut req=client.post(format!("https://{host}/")).body(body)
        .header("content-type",ct).header("x-tc-action",action)
        .header("x-tc-version",version).header("x-tc-timestamp",ts.to_string())

        .header("authorization",format!("TC3-HMAC-SHA256 Credential={id}/{scope}, SignedHeaders=content-type;host, Signature={sig}"));
    if !region.is_empty() {
        req = req.header("x-tc-region", region)
    }
    if let Some(t) = a.token() {
        req = req.header("x-tc-token", t);
    }
    Ok(req)
}
#[cfg(test)]
#[path = "fixtures.rs"]
mod fixtures;
#[cfg(test)]
use fixtures::fetch;
fn rain_error(status: u16) -> String {
    match status {
        401 => "雨云 401 · 请核对密钥版本、内容和有效期".into(),
        403 => "雨云 403 · 检查 rcs:read 权限和管理机出口 IP 限制".into(),
        429 => "雨云 429 · 查询过于频繁，请稍后再试".into(),
        _ => format!("雨云查询失败（{status}），请核对授权和实例信息"),
    }
}
#[cfg(not(test))]
async fn fetch(req: RequestBuilder) -> Result<Value> {
    let mut res = req
        .send()
        .await
        .map_err(|_| "无法连接，检查地址、网络和系统时间")?;
    let status = res.status();
    if !status.is_success() {
        if res.url().host_str() == Some("api.v2.rainyun.com") {
            return Err(rain_error(status.as_u16()));
        }
        return Err(format!("HTTP {}，检查权限或实例信息", status.as_u16()));
    }
    let mut data = Vec::new();
    while let Some(chunk) = res.chunk().await.map_err(|_| "响应读取失败")? {
        if data.len() + chunk.len() > 4 * 1024 * 1024 {
            return Err("响应过大".into());
        }
        data.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&data).map_err(|_| "响应格式异常".into())
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Snapshot {
    pub expiry: Option<String>,
    pub metered: bool,
    pub power: String,
    pub synced: i64,
}
fn parse_time(v: &Value) -> Option<DateTime<Utc>> {
    if let Some(s) = v.as_str() {
        if let Ok(t) = DateTime::parse_from_rfc3339(s) {
            return Some(t.to_utc());
        }
        if let Ok(t) = chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%MZ") {
            return Some(t.and_utc());
        }
    }
    let n = v.as_i64().or_else(|| v.as_str()?.parse().ok())?;
    if n < 946684800 {
        return None;
    }
    if n > 100000000000 {
        DateTime::from_timestamp_millis(n)
    } else {
        DateTime::from_timestamp(n, 0)
    }
}
fn decode(c: &Config, v: &Value) -> Result<Snapshot> {
    let row = match c.product.as_str() {
        "rcs" => {
            if v["code"] != 200 && v["code"] != 0 {
                return Err(rain_error(
                    v["code"]
                        .as_u64()
                        .and_then(|n| u16::try_from(n).ok())
                        .unwrap_or(0),
                ));
            }
            let d = if v["data"]["Data"].is_object() {
                &v["data"]["Data"]
            } else if v["data"]["data"].is_object() {
                &v["data"]["data"]
            } else {
                &v["data"]
            };
            if d["ID"]
                .as_u64()
                .map(|v| v.to_string())
                .or_else(|| d["ID"].as_str().map(str::to_owned))
                .as_ref()
                != Some(&c.instance)
            {
                return Err("雨云实例 ID 不匹配".into());
            }
            d
        }
        product => {
            let rows = match product {
                "ecs" => &v["Instances"]["Instance"],
                "swas" => &v["Instances"],
                _ => &v["Response"]["InstanceSet"],
            };
            rows.as_array()
                .and_then(|rs| rs.iter().find(|r| r["InstanceId"] == c.instance))
                .ok_or("未匹配实例，检查地域、ID 和权限")?
        }
    };
    let charge = row["InstanceChargeType"]
        .as_str()
        .unwrap_or("")
        .to_ascii_lowercase();
    let metered = charge.starts_with("postpaid") || charge == "spotpaid";
    let expiry = if metered {
        None
    } else {
        let date = parse_time(if c.product == "rcs" {
            &row["ExpDate"]
        } else {
            &row["ExpiredTime"]
        })
        .ok_or("未返回有效到期时间，可切换为手动")?;
        Some(
            date.with_timezone(&FixedOffset::east_opt(28800).unwrap())
                .to_rfc3339(),
        )
    };
    let power = row["InstanceState"]
        .as_str()
        .or(row["Status"].as_str())
        .unwrap_or("")
        .chars()
        .take(32)
        .collect();
    Ok(Snapshot {
        expiry,
        metered,
        power,
        synced: Utc::now().timestamp(),
    })
}
pub async fn lookup(client: &Client, c: &Config, a: &Account) -> Result<Snapshot> {
    let req = match c.product.as_str() {
        "ecs" | "swas" => aliyun(
            client,
            a,
            &c.product,
            &c.region,
            action(&c.product),
            &format!(
                "InstanceIds=%5B%22{}%22%5D&RegionId={}",
                c.instance, c.region
            ),
        )?,
        "cvm" | "lighthouse" => tencent(
            client,
            a,
            &c.product,
            &c.region,
            "DescribeInstances",
            json!({"InstanceIds":[c.instance]}),
        )?,
        "rcs" => rain_request(client, a, Some(&c.instance))?,
        _ => return Err("此产品仅支持手动维护".into()),
    };
    decode(c, &fetch(req).await?)
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum RainAuth {
    Bearer,
    Legacy,
}

// Both RCS calls use the same scope. Never retry a failed request with another scheme.
fn rain_request(client: &Client, a: &Account, instance: Option<&str>) -> Result<RequestBuilder> {
    let base = "https://api.v2.rainyun.com/product/rcs/";
    let req = match instance {
        Some(s) if !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) => {
            client.get(format!("{base}{s}/"))
        }
        Some(_) => return Err("雨云实例 ID 必须为数字".into()),
        None => client.get(base),
    };
    rain_auth(req, a)
}
fn rain_auth(req: RequestBuilder, a: &Account) -> Result<RequestBuilder> {
    Ok(match a.rain_mode() {
        RainAuth::Bearer => req.bearer_auth(&a.secret),
        RainAuth::Legacy => {
            let mut value = reqwest::header::HeaderValue::from_str(&a.secret)
                .map_err(|_| "雨云密钥格式错误")?;
            value.set_sensitive(true);
            req.header("x-api-key", value)
        }
    })
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Account {
    pub id: String,
    pub name: String,
    pub provider: String,
    pub regions: Vec<String>,
    pub products: Vec<String>,
    key_id: String,
    secret: String,
    session: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    rain_auth: Option<RainAuth>,
}
pub fn vendor(p: &str) -> &'static str {
    match p {
        "ecs" | "swas" => "ali",
        "cvm" | "lighthouse" => "tencent",
        "rcs" => "rain",
        _ => "other",
    }
}
fn action(p: &str) -> &'static str {
    if p == "swas" {
        "ListInstances"
    } else {
        "DescribeInstances"
    }
}
fn valid_region(s: &str) -> bool {
    !s.is_empty()
        && s.len() < 50
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}
impl Account {
    fn rain_mode(&self) -> RainAuth {
        // 0.2 vaults and their legacy environment fallback predate the mode field.
        self.rain_auth.unwrap_or(RainAuth::Legacy)
    }
    fn token(&self) -> Option<String> {
        (!self.session.is_empty()).then(|| self.session.clone())
    }
    pub fn public(&self) -> Value {
        let mut result = json!({"id":self.id,"name":self.name,"provider":self.provider,"regions":self.regions,"products":self.products,"temporary":!self.session.is_empty()});
        if self.provider == "rain" {
            result["rain_auth"] = json!(self.rain_mode())
        }
        result
    }
    pub fn validate(&mut self, old: Option<&Self>) -> Result<()> {
        if !matches!(self.provider.as_str(), "ali" | "tencent" | "rain")
            || self.name.trim().is_empty()
            || self.name.len() > 96
        {
            return Err("请填写账号名和厂商".into());
        }
        if self.products.is_empty()
            || self.products.len() > 2
            || self.products.iter().any(|p| vendor(p) != self.provider)
        {
            return Err("请勾选该厂商的云产品".into());
        }
        if self.regions.len() > 80 || !self.regions.iter().all(|s| valid_region(s)) {
            return Err("请填写有效地域代码，多个用逗号分隔".into());
        }
        self.regions.sort();
        self.regions.dedup();
        self.products.sort();
        self.products.dedup();
        if self.provider == "rain" {
            let mode = self
                .rain_auth
                .or_else(|| old.map(Self::rain_mode))
                .unwrap_or(RainAuth::Bearer);
            self.rain_auth = Some(mode);
            self.key_id.clear();
            self.session.clear();
            self.regions.clear();
            if let Some((prefix, key)) = self.secret.split_once(' ') {
                if prefix.eq_ignore_ascii_case("bearer") {
                    if mode != RainAuth::Bearer || key.trim().is_empty() {
                        return Err("请选新版密钥并填写完整 API Key".into());
                    }
                    self.secret = key.trim().to_owned();
                }
            }
        } else {
            self.rain_auth = None
        }
        if let Some(prev) = old {
            if self.provider != prev.provider {
                return Err("已保存账号不可更换厂商".into());
            }
            if self.secret.is_empty() && self.key_id.is_empty() && self.session.is_empty() {
                self.secret = prev.secret.clone();
                self.key_id = prev.key_id.clone();
                self.session = prev.session.clone();
            }
        } else {
            self.id = unique()
        }
        if self.secret.is_empty()
            || (self.provider != "rain" && self.key_id.is_empty())
            || [&self.key_id, &self.secret, &self.session]
                .iter()
                .any(|s| s.len() > 4096 || !s.bytes().all(|b| b.is_ascii_graphic()))
        {
            return Err("请完整填写密钥，避免空格和换行".into());
        }
        Ok(())
    }
    pub fn select(accounts: &[Self], c: &Config) -> Result<Self> {
        let kind = vendor(&c.product);
        if !c.account.is_empty() {
            return accounts
                .iter()
                .find(|a| a.id == c.account && a.provider == kind)
                .cloned()
                .ok_or("请选择对应厂商的账号".into());
        }
        // Legacy records may still use their original environment variables.
        let (key, secret, session) = match kind {
            "ali" => (
                "ALIBABA_CLOUD_ACCESS_KEY_ID",
                "ALIBABA_CLOUD_ACCESS_KEY_SECRET",
                "ALIBABA_CLOUD_SECURITY_TOKEN",
            ),
            "tencent" => (
                "TENCENTCLOUD_SECRET_ID",
                "TENCENTCLOUD_SECRET_KEY",
                "TENCENTCLOUD_TOKEN",
            ),
            _ => ("", "RAINYUN_API_KEY", ""),
        };
        let get = |k: &str| {
            if k.is_empty() {
                String::new()
            } else {
                setting(k).unwrap_or_default()
            }
        };
        let a = Self {
            provider: kind.into(),
            key_id: get(key),
            secret: get(secret),
            session: get(session),
            ..Self::default()
        };
        if a.secret.is_empty() || (kind != "rain" && a.key_id.is_empty()) {
            return Err("请在云账号中新增账号并绑定到此记录".into());
        }
        Ok(a)
    }
}
async fn regions(client: &Client, a: &Account, p: &str) -> Result<Vec<String>> {
    if p == "rcs" {
        return Ok(vec![String::new()]);
    }
    if !a.regions.is_empty() {
        return Ok(a.regions.clone());
    }
    let req = match p {
        "ecs" => aliyun(client, a, p, "cn-hangzhou", "DescribeRegions", "")?,
        "swas" => aliyun(client, a, p, "cn-hangzhou", "ListRegions", "")?,
        _ => tencent(client, a, p, "", "DescribeRegions", json!({}))?,
    };
    let res = fetch(req).await?;
    let rows = match p {
        "ecs" => &res["Regions"]["Region"],
        "swas" => &res["Regions"],
        _ => &res["Response"]["RegionSet"],
    };
    let mut ids = rows
        .as_array()
        .ok_or("获取地域失败，可手填地域或检查地域查询权限")?
        .iter()
        .filter_map(|row| row["RegionId"].as_str().or(row["Region"].as_str()))
        .filter(|s| valid_region(s))
        .take(128)
        .map(str::to_owned)
        .collect::<Vec<_>>();
    ids.sort();
    ids.dedup();
    if ids.is_empty() {
        return Err("未获取地域，请手动填写地域代码".into());
    }
    Ok(ids)
}
fn page_request(
    client: &Client,
    a: &Account,
    p: &str,
    region: &str,
    page: usize,
) -> Result<RequestBuilder> {
    match p {
        "ecs" | "swas" => aliyun(
            client,
            a,
            p,
            region,
            action(p),
            &format!("PageNumber={page}&PageSize=20&RegionId={region}"),
        ),
        "cvm" | "lighthouse" => tencent(
            client,
            a,
            p,
            region,
            "DescribeInstances",
            json!({"Limit":20,"Offset":(page-1)*20}),
        ),
        "rcs" => Ok(rain_request(client, a, None)?.query(&[(
            "options",
            json!({"columnFilters":{},"sort":[],"page":page,"perPage":20}).to_string(),
        )])),
        _ => Err("未知产品".into()),
    }
}
fn page_rows<'a>(v: &'a Value, p: &str) -> Result<(&'a [Value], Option<usize>)> {
    let (rows, n) = match p {
        "ecs" => (&v["Instances"]["Instance"], &v["TotalCount"]),
        "swas" => (&v["Instances"], &v["TotalCount"]),
        "rcs" if v["code"] == 200 || v["code"] == 0 => {
            (&v["data"]["Records"], &v["data"]["TotalRecords"])
        }
        "rcs" => {
            return Err(rain_error(
                v["code"]
                    .as_u64()
                    .and_then(|n| u16::try_from(n).ok())
                    .unwrap_or(0),
            ));
        }
        _ => (&v["Response"]["InstanceSet"], &v["Response"]["TotalCount"]),
    };
    let total = n.as_u64().map(|n| n as usize);
    if rows.is_null() && total == Some(0) {
        return Ok((&[], total));
    }
    Ok((
        rows.as_array().ok_or("查询失败，请核对产品与只读权限")?,
        total,
    ))
}

fn candidate(account: &str, p: &str, region: &str, row: &Value) -> Result<crate::Entry> {
    let id = if p == "rcs" {
        &row["ID"]
    } else {
        &row["InstanceId"]
    };
    let instance = id
        .as_str()
        .map(str::to_string)
        .or_else(|| id.as_u64().map(|n| n.to_string()))
        .ok_or("实例 ID 缺失")?;
    let name = ["InstanceName", "Tag", "HostName"]
        .iter()
        .filter_map(|k| row[*k].as_str())
        .map(str::trim)
        .find(|s| !s.is_empty())
        .unwrap_or(&instance)
        .chars()
        .take(40)
        .collect();
    let info = [
        "OsType",
        "OSType",
        "OSName",
        "OsName",
        "PlatformType",
        "ImageName",
        "Platform",
    ]
    .iter()
    .filter_map(|k| row[*k].as_str())
    .collect::<Vec<_>>()
    .join(" ")
    .to_lowercase();
    let os = if info.contains("windows") {
        "Windows"
    } else if [
        "linux", "debian", "ubuntu", "centos", "rocky", "fedora", "alma", "arch", "suse",
    ]
    .iter()
    .any(|x| info.contains(x))
    {
        "Linux"
    } else {
        "其他"
    }
    .into();
    let c = Config {
        name,
        instance,
        os,
        product: p.into(),
        region: region.into(),
        account: account.into(),
        auto: true,
        ..Default::default()
    };
    c.validate()?;
    let wrapped = match p {
        "ecs" => json!({"Instances":{"Instance":[row]}}),
        "swas" => json!({"Instances":[row]}),
        "rcs" => json!({"code":200,"data":row}),
        _ => json!({"Response":{"InstanceSet":[row]}}),
    };
    let mut entry = crate::Entry {
        id: unique(),
        rev: unique(),
        config: c,
        cloud: None,
        error: String::new(),
    };
    entry.apply(decode(&entry.config, &wrapped));
    Ok(entry)
}
async fn list(client: &Client, a: &Account, p: &str, region: &str) -> Result<Vec<crate::Entry>> {
    let mut out = vec![];
    let mut seen = std::collections::HashSet::new();
    for page in 1..=100 {
        let v = fetch(page_request(client, a, p, region, page)?).await?;
        let (rows, total) = page_rows(&v, p)?;
        for r in rows {
            let item = candidate(&a.id, p, region, r)?;
            if !seen.insert(item.config.instance.clone()) {
                return Err("分页返回重复实例，已停止本地域导入".into());
            }
            out.push(item);
        }
        if total.is_some_and(|t| out.len() >= t) || (total.is_none() && rows.len() < 20) {
            return Ok(out);
        }
        if rows.is_empty() {
            return Err("厂商分页数据不完整".into());
        }
    }
    Err("单个地域超过 100 页，请缩小范围".into())
}
pub async fn discover(client: &Client, a: &Account) -> (Vec<crate::Entry>, Vec<String>) {
    let mut out = vec![];
    let mut errors = vec![];
    for p in &a.products {
        let regions = match regions(client, a, p).await {
            Ok(r) => r,
            Err(e) => {
                errors.push(format!("{p} · {e}"));
                continue;
            }
        };
        for group in regions.chunks(4) {
            let mut tasks = tokio::task::JoinSet::new();
            for region in group {
                let (client, a, p, r) = (client.clone(), a.clone(), p.clone(), region.clone());
                tasks.spawn(async move {
                    list(&client, &a, &p, &r)
                        .await
                        .map_err(|e| format!("{p} {r} · {e}"))
                });
            }
            while let Some(result) = tasks.join_next().await {
                match result {
                    Ok(Ok(items)) => out.extend(items),
                    Ok(Err(e)) => errors.push(e),
                    Err(_) => errors.push("查询任务中断".into()),
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(350)).await;
        }
    }
    (out, errors)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn config(product: &str) -> Config {
        Config {
            instance: "123".into(),
            product: product.into(),
            ..Default::default()
        }
    }
    #[test]
    fn alibaba_utc_to_beijing() {
        let row = json!({"InstanceId":"123","Status":"Running","ExpiredTime":"2030-12-31T16:00Z"});
        let ecs = decode(&config("ecs"), &json!({"Instances":{"Instance":[row]}})).unwrap();
        let swas = decode(&config("swas"), &json!({"Instances":[row]})).unwrap();
        assert_eq!(ecs.expiry, swas.expiry);
        assert_eq!(ecs.expiry.as_deref(), Some("2031-01-01T00:00:00+08:00"));
    }
    #[test]
    fn tencent_charge_and_identity() {
        let mut v = json!({"Response":{"InstanceSet":[{"InstanceId":"123","InstanceChargeType":"POSTPAID_BY_HOUR","ExpiredTime":null}]}});
        assert!(decode(&config("cvm"), &v).unwrap().metered);
        let row = &mut v["Response"]["InstanceSet"][0];
        row["InstanceChargeType"] = json!("PREPAID");
        assert!(decode(&config("cvm"), &v).is_err());
        v["Response"]["InstanceSet"][0]["ExpiredTime"] = json!("2031-01-01T01:01:01Z");
        assert_eq!(
            decode(&config("lighthouse"), &v).unwrap().expiry.as_deref(),
            Some("2031-01-01T09:01:01+08:00")
        );
        v["Response"]["InstanceSet"][0]["InstanceId"] = json!("999");
        assert!(decode(&config("cvm"), &v).is_err());
    }
    #[test]
    fn rainyun_nested_and_epoch_units() {
        let v =
            json!({"code":200,"data":{"Data":{"ID":123,"ExpDate":1893456000,"Status":"Running"}}});
        let a = decode(&config("rcs"), &v).unwrap();
        let b = decode(
            &config("rcs"),
            &json!({"code":200,"data":{"ID":"123","ExpDate":1893456000000_i64}}),
        )
        .unwrap();
        assert_eq!(a.expiry, b.expiry);
        assert_eq!(a.expiry.as_deref(), Some("2030-01-01T08:00:00+08:00"));
        assert!(decode(&config("rcs"), &json!({"code":403})).is_err());
    }
}
