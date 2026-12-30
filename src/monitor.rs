use super::*;
use crate::{App, Arc, Duration, sleep};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub value: f64,
    pub at: i64,
    pub cloud: bool,
    pub quantity: bool,
}
pub type Values = [Option<Point>; 5];
#[derive(Default, Clone)]
pub struct Reading {
    pub data: Values,
    pub issue: String,
}
fn num(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str()?.parse().ok())
        .filter(|n| n.is_finite() && *n >= 0.)
}
fn pct(u: f64, t: f64) -> Option<f64> {
    (t > 0. && u >= 0. && u <= t).then_some(u / t * 100.)
}
fn point(value: f64, at: i64, idx: usize, quantity: bool) -> Option<Point> {
    (value.is_finite() && value >= 0. && (idx >= 3 || quantity || value <= 100.)).then_some(Point {
        value,
        at,
        cloud: true,
        quantity,
    })
}
fn fresh(at: i64, now: i64) -> bool {
    (now - 600..=now + 30).contains(&at)
}
pub fn resolve(r: &Reading, p: &Value, now: i64) -> Values {
    let seen = p["seen"].as_i64().unwrap_or(0);
    std::array::from_fn(|i| {
        r.data[i].filter(|v| fresh(v.at, now)).or_else(|| {
            if p["online"] != true || seen.abs_diff(now) > 55 {
                return None;
            }
            let v = match i {
                0 => num(&p["cpu"])?,
                1 => pct(num(&p["ram"])?, num(&p["ram_total"])?)?,
                2 => pct(num(&p["disk"])?, num(&p["disk_total"])?)?,
                3 => num(&p["net_in"])?,
                _ => num(&p["net_out"])?,
            };
            let mut m = point(v, seen, i, false)?;
            m.cloud = false;
            Some(m)
        })
    })
}
fn ts(v: &Value) -> Option<i64> {
    Some(parse_time(v)?.timestamp())
}
fn ali_value(v: &Value, c: &Config, i: usize, now: i64) -> Option<Point> {
    let raw = &v["Datapoints"];
    let decoded: Value;
    let arr = if let Some(s) = raw.as_str() {
        decoded = serde_json::from_str(s).ok()?;
        &decoded
    } else {
        raw
    };
    let swas = c.product == "swas";
    let mut latest = 0;
    let mut result: f64 = 0.;
    for row in arr.as_array()? {
        if row
            .get("instanceId")
            .or_else(|| row.get("InstanceId"))
            .is_some_and(|a| a != &c.instance)
        {
            continue;
        }
        let Some(t) = ["timestamp", "Timestamp", "TimeStamp", "time"]
            .iter()
            .find_map(|k| ts(&row[*k]))
            .filter(|t| fresh(*t, now))
        else {
            continue;
        };
        let Some(n) = ["Average", "average", "Value", "value", "Maximum"]
            .iter()
            .find_map(|k| num(&row[*k]))
        else {
            continue;
        };
        if t > latest {
            latest = t;
            result = n
        } else if t == latest {
            if i >= 3 || (swas && i == 2) {
                result += n
            } else {
                result = result.max(n)
            }
        }
    }
    if latest == 0 {
        return None;
    }
    point(
        if i >= 3 { result / 8. } else { result },
        latest,
        i,
        swas && (1..=2).contains(&i),
    )
}
fn tc_value(v: &Value, c: &Config, i: usize, now: i64) -> Option<Point> {
    let scale = if i < 3 {
        1.
    } else if c.product == "cvm" {
        125000.
    } else {
        1_000_000.
    };
    let mut best: Option<Point> = None;
    for series in v["Response"]["DataPoints"].as_array()? {
        if series["Dimensions"].as_array().is_some_and(|a| {
            a.iter()
                .any(|d| d["Name"] == "InstanceId" && d["Value"] != c.instance)
        }) {
            continue;
        }
        let (Some(times), Some(values)) =
            (series["Timestamps"].as_array(), series["Values"].as_array())
        else {
            continue;
        };
        if times.len() != values.len() {
            continue;
        }
        for (t, n) in times.iter().zip(values) {
            let Some(at) = ts(t).filter(|t| fresh(*t, now)) else {
                continue;
            };
            if let Some(p) = num(n).and_then(|x| point(x * scale, at, i, false)) {
                if best.is_none_or(|v| p.at > v.at) {
                    best = Some(p)
                }
            }
        }
    }
    best
}
fn rain_value(v: &Value, c: &Config, now: i64) -> Result<Reading> {
    if v["code"] != 200 && v["code"] != 0 {
        return Err("雨云查询失败，请检查 rcs:monitor:read".into());
    }
    let row = v["data"]["Records"]
        .as_array()
        .and_then(|a| {
            a.iter().find(|r| {
                r["ID"] == c.instance
                    || r["ID"].as_u64().map(|n| n.to_string()).as_ref() == Some(&c.instance)
            })
        })
        .ok_or("雨云暂未返回此实例监控")?;
    let u = &row["Usage"];
    let mut r = Reading::default();
    r.data[0] = num(&u["CPU"]).and_then(|n| point(n, now, 0, false));
    if let (Some(t), Some(f)) = (num(&u["MaxMem"]), num(&u["FreeMem"])) {
        r.data[1] = pct(t - f, t).and_then(|n| point(n, now, 1, false))
    }
    if let Some(m) = u["Disks"].as_object() {
        r.data[2] = m
            .values()
            .filter_map(|d| pct(num(&d["Used"])?, num(&d["Total"])?))
            .reduce(f64::max)
            .and_then(|n| point(n, now, 2, false))
    }
    r.issue = "雨云未注明网络单位，网速由探针补充。时间为接收时间。".into();
    Ok(r)
}
async fn query(
    client: &Client,
    a: &Account,
    c: &Config,
    i: usize,
    name: &str,
    now: i64,
) -> Result<Option<Point>> {
    let id = &c.instance;
    let region = &c.region;
    let start = now - 600;
    let req = match c.product.as_str() {
        "ecs" => aliyun(
            client,
            a,
            "cms",
            region,
            "DescribeMetricLast",
            &format!(
                "Dimensions=%7B%22instanceId%22%3A%22{id}%22%7D&EndTime={now}000&MetricName={name}&Namespace=acs_ecs_dashboard&Period=60&StartTime={start}000"
            ),
        )?,
        "swas" => aliyun(
            client,
            a,
            "swas",
            region,
            "DescribeMonitorData",
            &format!(
                "EndTime={now}000&InstanceId={id}&MetricName={name}&Period=60&RegionId={region}&StartTime={start}000"
            ),
        )?,
        _ => {
            let fmt = |n| {
                DateTime::from_timestamp(n, 0)
                    .unwrap()
                    .format("%Y-%m-%dT%H:%M:%SZ")
                    .to_string()
            };
            let ns = if c.product == "cvm" {
                "QCE/CVM"
            } else {
                "QCE/LIGHTHOUSE"
            };
            tencent(
                client,
                a,
                "monitor",
                region,
                "GetMonitorData",
                json!({"Namespace":ns,"MetricName":name,"Period":60,"StartTime":fmt(start),"EndTime":fmt(now),"Instances":[{"Dimensions":[{"Name":"InstanceId","Value":id}]}]}),
            )?
        }
    };
    let v = fetch(req.timeout(Duration::from_secs(6))).await?;
    if vendor(&c.product) == "ali" {
        if v["Success"] == false
            || !v["Code"].is_null()
                && v["Code"] != "200"
                && v["Code"] != 200
                && v["Code"] != "Success"
        {
            return Err("阿里云监控请求失败".into());
        }
        Ok(ali_value(&v, c, i, now))
    } else {
        if !v["Response"]["Error"].is_null() {
            return Err("腾讯云监控请求失败".into());
        }
        Ok(tc_value(&v, c, i, now))
    }
}
pub fn permission(p: &str) -> &'static str {
    match p {
        "rcs" => "rcs:monitor:read",
        "ecs" => "cms:DescribeMetricLast",
        "swas" => "swas-open:DescribeMonitorData",
        "lighthouse" | "cvm" => "monitor:GetMonitorData",
        _ => "",
    }
}
async fn read(
    client: &Client,
    a: &Account,
    c: &Config,
    cache: &mut HashMap<String, Result<Value>>,
) -> Result<Reading> {
    let now = Utc::now().timestamp();
    let names = match c.product.as_str() {
        "rcs" => {
            if !cache.contains_key(&a.id) {
                let req = rain_auth(
                    client.get("https://api.v2.rainyun.com/product/rcs/usage"),
                    a,
                )?;
                cache.insert(a.id.clone(), fetch(req).await);
            }
            let v = cache[&a.id]
                .as_ref()
                .map_err(|_| "雨云查询失败，请检查网络及 rcs:monitor:read 权限")?;
            return rain_value(v, c, now);
        }
        "ecs" => [
            "CPUUtilization",
            "memory_usedutilization",
            "diskusage_utilization",
            "VPC_PublicIP_InternetInRate",
            "VPC_PublicIP_InternetOutRate",
        ],
        "swas" => [
            "CPU_UTILIZATION",
            "MEMORY_ACTUALUSEDSPACE",
            "DISKUSAGE_USED",
            "VPC_PUBLICIP_INTERNETIN_RATE",
            "VPC_PUBLICIP_INTERNETOUT_RATE",
        ],
        "lighthouse" => [
            "QemuVcpuUsage",
            "MemUsage",
            "DiskUsage",
            "LighthouseIntraffic",
            "LighthouseOuttraffic",
        ],
        "cvm" => [
            "BaseCpuUsage",
            "MemUsage",
            "CvmDiskUsage",
            "WanIntraffic",
            "WanOuttraffic",
        ],
        _ => return Ok(Reading::default()),
    };
    let mut r = Reading::default();
    for (i, name) in names.iter().enumerate() {
        let mut q = query(client, a, c, i, name, now).await;
        if matches!(q, Ok(None)) {
            let alt = match (c.product.as_str(), i) {
                ("ecs", 3) => Some("InternetInRate"),
                ("ecs", 4) => Some("InternetOutRate"),
                ("cvm" | "lighthouse", 0) => Some("CpuUsage"),
                _ => None,
            };
            if let Some(other) = alt {
                q = query(client, a, c, i, other, now).await
            }
        }
        match q {
            Ok(p) => r.data[i] = p,
            Err(e) => {
                r.issue = format!("{e}，请检查 {}", permission(&c.product));
            }
        }
        if !cfg!(test) {
            sleep(Duration::from_millis(100)).await
        }
    }
    if r.issue.is_empty() && r.data.iter().any(Option::is_none) {
        r.issue = "部分指标没有近期数据，可能需要厂商监控组件或接入探针。".into()
    }
    Ok(r)
}
pub async fn run(app: Arc<App>) {
    loop {
        let (todo, generation) = {
            let mut s = app.state.lock().await;
            s.measuring = !s.paused;
            s.changed();
            let todo = if s.paused {
                vec![]
            } else {
                s.list
                    .iter()
                    .filter(|r| {
                        let c = &r.config;
                        !c.instance.is_empty()
                            && c.product != "other"
                            && (if c.product == "rcs" {
                                c.instance.bytes().all(|b| b.is_ascii_digit())
                            } else {
                                !c.region.is_empty()
                            })
                    })
                    .cloned()
                    .collect()
            };
            (todo, s.generation)
        };
        // Two independent request streams, with only one usage query per rain account.
        let (mut left, mut right) = (Vec::new(), Vec::new());
        for row in todo {
            if row.config.product == "rcs" || left.len() <= right.len() {
                left.push(row)
            } else {
                right.push(row)
            }
        }
        let poll = async {
            tokio::join!(
                worker(&app, left, generation),
                worker(&app, right, generation)
            );
        };
        tokio::select! {_=poll=>{},_=app.measure.notified()=>continue}
        {
            let mut s = app.state.lock().await;
            s.measuring = false;
            if !s.paused {
                s.round = Utc::now().timestamp();
            }
            s.changed();
        }
        tokio::select! {_=sleep(Duration::from_secs(300))=>{},_=app.measure.notified()=>{}}
    }
}

async fn worker(app: &App, todo: Vec<crate::Entry>, generation: u64) {
    let mut cache = HashMap::new();
    for r in todo {
        let a = {
            let s = app.state.lock().await;
            if s.generation != generation {
                break;
            }
            Account::select(&s.vault.accounts, &r.config)
        };
        let result = match a {
            Ok(a) => read(&app.client, &a, &r.config, &mut cache).await,
            Err(e) => Err(e),
        }
        .unwrap_or_else(|issue| Reading {
            issue,
            ..Default::default()
        });
        let mut s = app.state.lock().await;
        if s.generation == generation
            && s.list
                .iter()
                .any(|x| x.id == r.id && x.config.same_source(&r.config))
        {
            s.readings.insert(r.id, result);
            s.changed();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    const NOW: i64 = 1800000000;
    #[test]
    fn prefer_cloud_then_fresh_agent() {
        let mut r = Reading::default();
        r.data[0] = point(0., NOW - 90, 0, false);
        r.data[2] = point(81., NOW - 601, 2, false);
        r.data[3] = point(0., NOW - 15, 3, false);
        let p = json!({"online":true,"seen":NOW,"ram":2,"ram_total":4,"disk":5,"disk_total":20,"net_in":3,"net_out":12,"cpu":91});
        let x = resolve(&r, &p, NOW);
        assert_eq!(x[0].unwrap().value, 0.);
        assert!(x[0].unwrap().cloud);
        assert_eq!(x[1].unwrap().value, 50.);
        assert_eq!(x[2].unwrap().value, 25.);
        assert_eq!(x[3].unwrap().value, 0.);
        assert_eq!(x[4].unwrap().value, 12.);
        assert_eq!(resolve(&r, &p, NOW + 56)[1], None);
        assert_eq!(resolve(&r, &p, NOW + 601), [None; 5]);
    }
    #[test]
    fn validate_identity_time_nulls_and_units() {
        let c = Config {
            product: "ecs".into(),
            instance: "i-x".into(),
            ..Default::default()
        };
        let a = json!({"Datapoints":[{"timestamp":NOW,"instanceId":"other","Average":33},{"timestamp":NOW-601,"Average":60},{"timestamp":NOW-12,"Average":80},{"timestamp":NOW-12,"Average":64}]});
        assert_eq!(ali_value(&a, &c, 3, NOW).unwrap().value, 18.);
        assert_eq!(ali_value(&a, &c, 2, NOW).unwrap().value, 80.);
        let t = json!({"Response":{"DataPoints":[{"Dimensions":[{"Name":"InstanceId","Value":"other"}],"Timestamps":[NOW],"Values":[9]},{"Timestamps":[NOW-60,NOW-120,NOW],"Values":[2,3,null]}]}});
        assert_eq!(tc_value(&t, &c, 0, NOW).unwrap().value, 2.);
        assert!(tc_value(&t, &c, 0, NOW + 601).is_none());
    }
    #[tokio::test]
    async fn all_products_and_partial_denial() {
        let client = Client::new();
        let mut cache = HashMap::new();
        for product in ["ecs", "swas", "lighthouse", "cvm", "rcs"] {
            let c = Config {
                product: product.into(),
                instance: if product == "rcs" { "7" } else { "i-x" }.into(),
                region: "cn-hangzhou".into(),
                ..Default::default()
            };
            let a = Account {
                secret: "test-only".into(),
                key_id: "test".into(),
                rain_auth: Some(RainAuth::Bearer),
                ..Default::default()
            };
            let r = read(&client, &a, &c, &mut cache).await.unwrap();
            let m = r.data;
            match product {
                "rcs" => {
                    assert_eq!(m[1].unwrap().value, 75.);
                    assert_eq!(m[2].unwrap().value, 40.);
                    assert!(m[3].is_none())
                }
                "ecs" | "swas" => {
                    assert_eq!(m[1].unwrap().quantity, product == "swas");
                    assert_eq!(m[3].unwrap().value, 5.)
                }
                _ => {
                    assert!(r.issue.contains("monitor:GetMonitorData"));
                    assert!(m[1].is_none());
                    assert_eq!(
                        m[3].unwrap().value,
                        if product == "cvm" { 250000. } else { 2000000. }
                    )
                }
            }
        }
    }
}
