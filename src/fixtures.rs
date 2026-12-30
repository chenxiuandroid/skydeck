// Offline substitutes for provider responses in the test binary only.
use super::*;
pub(super) async fn fetch(builder: RequestBuilder) -> Result<Value> {
    let req = builder.build().unwrap();
    let host = req.url().host_str().unwrap();
    let h = req.headers();
    if host.ends_with("aliyuncs.com") {
        assert!(
            h["authorization"]
                .to_str()
                .unwrap()
                .starts_with("ACS3-HMAC-SHA256 ")
        );
        match h["x-acs-action"].to_str().unwrap() {
            action @ ("DescribeMetricLast" | "DescribeMonitorData") => {
                let params = req.url().query_pairs().collect::<BTreeMap<_, _>>();
                if action == "DescribeMetricLast" {
                    assert!(host.starts_with("metrics."));
                    assert_eq!(params["Namespace"], "acs_ecs_dashboard");
                    assert_eq!(params["Dimensions"], r#"{"instanceId":"i-x"}"#);
                } else {
                    assert!(host.starts_with("swas."));
                    assert_eq!(params["InstanceId"], "i-x");
                }
                assert_eq!(params["Period"], "60");
                return Ok(
                    json!({"Success":true,"Datapoints":json!([{"timestamp":Utc::now().timestamp_millis(),"instanceId":"i-x","Average":40}]).to_string()}),
                );
            }
            "DescribeRegions" => {
                return Ok(json!({"Regions":{"Region":[{"RegionId":"cn-hangzhou"}]}}));
            }
            "ListRegions" => return Ok(json!({"Regions":[{"RegionId":"cn-hangzhou"}]})),
            _ => (),
        }
        if host.contains("cn-fail") {
            return Err("该地域无权限".into());
        }
        let second = req.url().query().unwrap().contains("PageNumber=2");
        let row = json!({"InstanceId":if second{"i-2"}else{"i-1"},"InstanceName":"server","OSType":"windows","Status":"Running","ExpiredTime":"2031-01-01T00:00Z"});
        if host.starts_with("ecs.") {
            return Ok(json!({"Instances":{"Instance":[row]},"TotalCount":2}));
        }
        return Ok(json!({"Instances":[row],"TotalCount":1}));
    }
    if host.ends_with("tencentcloudapi.com") {
        assert!(
            h["authorization"]
                .to_str()
                .unwrap()
                .starts_with("TC3-HMAC-SHA256 ")
        );
        if h["x-tc-action"] == "DescribeRegions" {
            return Ok(json!({"Response":{"RegionSet":[{"Region":"ap-shanghai"}]}}));
        }
        let body: Value = serde_json::from_slice(req.body().unwrap().as_bytes().unwrap()).unwrap();
        if h["x-tc-action"] == "GetMonitorData" {
            assert_eq!(host, "monitor.tencentcloudapi.com");
            assert_eq!(h["x-tc-version"], "2018-07-24");
            assert_eq!(body["Instances"][0]["Dimensions"][0]["Value"], "i-x");
            if body["MetricName"] == "MemUsage" {
                return Ok(json!({"Response":{"Error":{"Code":"Denied"}}}));
            }
            return Ok(
                json!({"Response":{"DataPoints":[{"Timestamps":[Utc::now().timestamp()],"Values":[2]}]}}),
            );
        }
        let row = json!({"InstanceId":if body["Offset"]==20{"ins-b"}else{"ins-a"},"OsName":"Debian","InstanceState":"RUNNING","InstanceChargeType":"POSTPAID_BY_HOUR"});
        return Ok(json!({"Response":{"InstanceSet":[row],"TotalCount":2}}));
    }
    assert_eq!(host, "api.v2.rainyun.com");
    if h.contains_key("authorization") {
        assert_eq!(h["authorization"], "Bearer test-only");
        assert!(!h.contains_key("x-api-key"));
    } else {
        assert_eq!(h["x-api-key"], "test-only");
    }
    assert!(!req.url().as_str().contains("test-only"));
    if req.url().path() == "/product/rcs/usage" {
        return Ok(
            json!({"code":200,"data":{"Records":[{"ID":7,"Usage":{"CPU":12,"MaxMem":80,"FreeMem":20,"Disks":{"root":{"Used":2,"Total":5}}}}]}}),
        );
    }
    if req.url().path() == "/product/rcs/7/" {
        return Ok(
            json!({"code":200,"data":{"Data":{"ID":7,"ExpDate":1893456000,"Status":"Running"}}}),
        );
    }
    assert_eq!(req.url().path(), "/product/rcs/");
    let query = req.url().query_pairs().next().unwrap();
    let opts: Value = serde_json::from_str(&query.1).unwrap();
    assert_eq!(opts["perPage"], 20);
    Ok(
        json!({"code":200,"data":{"TotalRecords":2,"Records":[{"ID":opts["page"],"Tag":"RCS","ExpDate":1893456000,"OsName":"Linux"}]}}),
    )
}

#[tokio::test]
async fn rain_modes_cover_pages_and_status() {
    let client = Client::new();
    for mode in [RainAuth::Bearer, RainAuth::Legacy] {
        let a = Account {
            provider: "rain".into(),
            products: vec!["rcs".into()],
            secret: "test-only".into(),
            rain_auth: Some(mode),
            ..Default::default()
        };
        let entry = Config {
            instance: "7".into(),
            product: "rcs".into(),
            ..Default::default()
        };
        let (pages, errors) = discover(&client, &a).await;
        assert!(errors.is_empty());
        assert_eq!(pages.len(), 2);
        let result = lookup(&client, &entry, &a).await.unwrap();
        assert_eq!(result.expiry.as_deref(), Some("2030-01-01T08:00:00+08:00"));
        assert_eq!(result.power, "Running");
        let request = page_request(&client, &a, "rcs", "", 1)
            .unwrap()
            .build()
            .unwrap();
        assert_eq!(
            request.headers().contains_key("authorization"),
            mode == RainAuth::Bearer
        );
        assert_eq!(
            request.headers().contains_key("x-api-key"),
            mode == RainAuth::Legacy
        );
    }
}

#[test]
fn rain_upgrade_preserves_keys_and_uses_explicit_mode() {
    let old: Account = serde_json::from_value(
        json!({"name":"old","provider":"rain","products":["rcs"],"secret":"test-only","id":"a"}),
    )
    .unwrap();
    assert_eq!(old.public()["rain_auth"], "legacy");
    let mut edit: Account = serde_json::from_value(old.public()).unwrap();
    edit.validate(Some(&old)).unwrap();
    assert_eq!(edit.public()["rain_auth"], "legacy");
    edit.rain_auth = Some(RainAuth::Bearer);
    edit.secret.clear();
    edit.validate(Some(&old)).unwrap();
    let restored: Account = serde_json::from_slice(&serde_json::to_vec(&edit).unwrap()).unwrap();
    assert_eq!(restored.public()["rain_auth"], "bearer");
    assert_eq!(restored.secret, "test-only");
    assert!(!restored.public().to_string().contains("test-only"));
    let mut added = Account {
        name: "new".into(),
        provider: "rain".into(),
        products: vec!["rcs".into()],
        secret: "Bearer test-only".into(),
        ..Default::default()
    };
    added.validate(None).unwrap();
    assert_eq!(added.public()["rain_auth"], "bearer");
    assert_eq!(added.secret, "test-only");
    assert!(rain_error(403).contains("rcs:read"));
}

#[tokio::test]
async fn regions_pagination_and_all_products() {
    for (p, count) in [
        ("ecs", 2),
        ("swas", 1),
        ("cvm", 2),
        ("lighthouse", 2),
        ("rcs", 2),
    ] {
        let a = Account {
            id: "acct".into(),
            name: "example".into(),
            provider: vendor(p).into(),
            products: vec![p.into()],
            key_id: "example".into(),
            secret: "test-only".into(),
            ..Default::default()
        };
        let (rows, fail) = discover(&Client::new(), &a).await;
        assert!(fail.is_empty(), "{fail:?}");
        assert_eq!(rows.len(), count);
        assert!(
            rows.iter()
                .all(|r| r.config.account == "acct" && r.cloud.is_some() && r.config.os != "其他")
        );
        assert_eq!(
            rows[0].cloud.as_ref().unwrap().metered,
            vendor(p) == "tencent"
        );
    }
}
#[tokio::test]
async fn partial_results_and_private_fields() {
    let a = Account {
        id: "a".into(),
        regions: vec!["cn-fail".into(), "cn-shanghai".into()],
        products: vec!["ecs".into()],
        key_id: "test-id".into(),
        secret: "test-secret".into(),
        ..Default::default()
    };
    assert!(!a.public().to_string().contains("test-"));
    let (rows, errors) = discover(&Client::new(), &a).await;
    assert_eq!(rows.len(), 2);
    assert_eq!(errors.len(), 1);
    assert_eq!(rows[0].config.region, "cn-shanghai");
}
