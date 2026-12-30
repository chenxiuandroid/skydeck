use super::*;

fn auto_entry() -> Entry {
    Entry {
        id: "1".into(),
        rev: "v1".into(),
        config: Config {
            name: "test".into(),
            os: "Linux".into(),
            product: "ecs".into(),
            region: "cn-hangzhou".into(),
            instance: "i-1".into(),
            auto: true,
            manual: "2030-02-01".into(),
            ..Default::default()
        },
        cloud: Some(Snapshot {
            expiry: Some("2030-02-03T10:00:00+08:00".into()),
            synced: 100,
            ..Default::default()
        }),
        error: String::new(),
    }
}

#[test]
fn failed_request_keeps_last_success_and_backup() {
    let mut r = auto_entry();
    r.apply(Err("HTTP 403".into()));
    assert_eq!(r.cloud.as_ref().unwrap().synced, 100);
    assert_eq!(r.config.manual, "2030-02-01");
    assert_eq!(r.error, "HTTP 403");
    r.apply(Ok(Snapshot {
        synced: 200,
        metered: true,
        ..Default::default()
    }));
    assert_eq!(r.cloud.unwrap().synced, 200);
    assert!(r.error.is_empty());
}
#[test]
fn manual_and_new_bindings_ignore_late_results() {
    let mut list = vec![auto_entry()];
    let mut c = list[0].config.clone();
    c.auto = false;
    change(&mut list, "/save", json!({"id":"1","rev":"v1","config":c})).unwrap();
    let mut s = State {
        list,
        ..Default::default()
    };
    apply_round(
        &mut s,
        vec![(auto_entry(), Ok(Snapshot::default()))],
        |_| panic!(),
    );
    let mut list = s.list;
    assert!(list[0].cloud.is_none());
    assert_eq!(list[0].config.manual, "2030-02-01");
    assert!(change(&mut list, "/remove", json!({"id":"1","rev":"v1"})).is_err());
    let mut list = vec![auto_entry()];
    c.auto = true;
    c.instance = "i-2".into();
    change(&mut list, "/save", json!({"id":"1","rev":"v1","config":c})).unwrap();
    let mut s = State {
        list,
        ..Default::default()
    };
    apply_round(
        &mut s,
        vec![(auto_entry(), Err("late".into()))],
        |_| panic!(),
    );
    let list = s.list;
    assert!(list[0].cloud.is_none() && list[0].error.is_empty());
}
#[test]
fn validation_rules() {
    let mut list = vec![auto_entry()];
    let mut c = list[0].config.clone();
    assert!(change(&mut list, "/save", json!({"config":c})).is_err());
    c.region = "bad/region".into();
    assert!(c.validate().is_err());
    c.region = "cn-test".into();
    c.manual = "2030-02-29".into();
    assert!(c.validate().is_err());
    c.manual.clear();
    c.product = "rcs".into();
    assert!(c.validate().is_err());
    c.instance = "123".into();
    assert!(c.validate().is_ok());
}

#[test]
fn imports_preserve_local_state_and_separate_accounts() {
    let mut orig = auto_entry();
    orig.config.note = "do not overwrite".into();
    orig.config.node = "paired".into();
    let mut next = auto_entry();
    next.config.account = "prod".into();
    let mut list = vec![orig];
    assert_eq!(merge(&mut list, vec![next.clone()]), (0, 1, 0));
    assert_eq!(list[0].config.node, "paired");
    assert_eq!(list[0].config.note, "do not overwrite");
    list[0].config.auto = false;
    assert_eq!(merge(&mut list, vec![next.clone()]), (0, 0, 1));
    assert_eq!(list[0].config.manual, "2030-02-01");
    next.config.account = "test".into();
    assert_eq!(merge(&mut list, vec![next]), (1, 0, 0));
}
#[test]
fn timeout_does_not_expose_old_load() {
    let mut r = auto_entry();
    r.config.node = "n".into();
    let mut s = State {
        list: vec![r],
        metrics: json!({"n":{"seen":chrono::Utc::now().timestamp()-56,"cpu":99}}),
        ..Default::default()
    };
    assert_eq!(probe::live(&s)["n"]["online"], false);
    assert!(probe::live(&s)["n"]["cpu"].is_null());
    s.metrics["n"]["seen"] = json!(chrono::Utc::now().timestamp());
    assert_eq!(probe::live(&s)["n"]["online"], true);
}
#[test]
fn receiver_requires_opt_in() {
    assert!(probe::Receiver::create("1.2.3.4", 17864, false).is_err());
    assert!(probe::Receiver::create("https://test/", 17864, true).is_err());
    assert!(probe::Receiver::create("127.0.0.1", 17864, false).is_ok());
}

#[tokio::test]
async fn desktop_persistence_and_probe_pairing() {
    let tmp = tempfile::tempdir().unwrap();
    let app = Arc::new(App {
        path: tmp.path().join("servers.json"),
        vault_path: tmp.path().join("servers.vault"),
        state: Mutex::new(State {
            jobs: json!({}),
            metrics: json!({}),
            ..Default::default()
        }),
        wake: Notify::new(),
        measure: Notify::new(),
        client: reqwest::Client::new(),
    });
    operate(app.clone(),"/account",json!({"provider":"rain","name":"test","secret":"test-only","products":["rcs"],"rain_auth":"bearer"})).await.unwrap();
    let reopened = vault::Vault::load(&app.vault_path).unwrap();
    assert_eq!(reopened.accounts[0].public()["rain_auth"], "bearer");
    let cfg = Config {
        name: "测试".into(),
        os: "Linux".into(),
        manual: "2031-03-01".into(),
        product: "rcs".into(),
        account: reopened.accounts[0].id.clone(),
        instance: "7".into(),
        ..Default::default()
    };
    operate(app.clone(), "/save", json!({"config":cfg}))
        .await
        .unwrap();
    let id = app.state.lock().await.list[0].id.clone();
    let sync = tokio::spawn(monitor::run(app.clone()));
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if app.state.lock().await.readings.contains_key(&id) {
                break;
            }
            tokio::task::yield_now().await
        }
    })
    .await
    .unwrap();
    assert_eq!(
        app.state.lock().await.readings[&id].data[0].unwrap().value,
        12.
    );
    sync.abort();
    if option_env!("SKYDECK_BUNDLE").is_none() {
        return;
    }
    let port = TcpListener::bind("127.0.0.1:0")
        .await
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    operate(
        app.clone(),
        "/receiver",
        json!({"host":"127.0.0.1","port":port}),
    )
    .await
    .unwrap();
    let mut enrollment = None;
    for os in ["Windows", "Linux"] {
        let zip = operate(app.clone(), "/bundle", json!({"id":id,"os":os}))
            .await
            .unwrap();
        let mut ar = zip::ZipArchive::new(std::io::Cursor::new(zip)).unwrap();
        assert_eq!(ar.len(), 2);
        assert!(ar.by_index(0).unwrap().size() > 100000);
        enrollment = Some(
            serde_json::from_reader::<_, skydeck::Enrollment>(ar.by_name("agent.json").unwrap())
                .unwrap(),
        );
    }
    let cfg = enrollment.unwrap();
    let cli = reqwest::Client::builder()
        .no_proxy()
        .tls_built_in_root_certs(false)
        .add_root_certificate(reqwest::Certificate::from_der(&cfg.certificate).unwrap())
        .build()
        .unwrap();
    let sample = skydeck::Sample {
        host: "test".into(),
        os: "Linux".into(),
        cpu: 28.,
        net_in: 700,
        ..Default::default()
    };
    let res = cli
        .post(format!("{}/report", cfg.endpoint))
        .bearer_auth(skydeck::secret())
        .json(&json!({"pair":cfg.pairing,"sample":sample}))
        .send()
        .await
        .unwrap();
    assert!(res.status().is_success());
    {
        let s = app.state.lock().await;
        let row = &s.list[0];
        let v = monitor::resolve(
            &s.readings[&id],
            &probe::live(&s)[&row.config.node],
            chrono::Utc::now().timestamp(),
        );
        assert_eq!(v[0].unwrap().value, 12.);
        assert_eq!(v[3].unwrap().value, 700.);
        assert_eq!(row.config.manual, "2031-03-01");
    }
    operate(app.clone(), "/stop", json!({})).await.unwrap();
    assert!(
        app.state
            .lock()
            .await
            .metrics
            .as_object()
            .unwrap()
            .is_empty()
    );
    let saved: Vec<Entry> = serde_json::from_slice(&std::fs::read(&app.path).unwrap()).unwrap();
    assert_eq!(saved[0].config.node.len(), 64);
    assert_eq!(saved[0].config.account, reopened.accounts[0].id);
}

#[test]
fn sync_commits_once_and_skips_changed_targets() {
    let mut s = State::default();
    let mut results = Vec::new();
    for i in 0..10 {
        let mut e = auto_entry();
        e.id = i.to_string();
        e.config.instance = format!("i-{i}");
        s.list.push(e.clone());
        results.push((
            e,
            Ok(Snapshot {
                power: "Running".into(),
                synced: 300,
                ..Default::default()
            }),
        ));
    }
    let mut writes = 0;
    apply_round(&mut s, results.clone(), |rows| {
        writes += 1;
        assert_eq!(
            rows.iter()
                .filter(|r| r.cloud.as_ref().unwrap().synced == 300)
                .count(),
            10
        );
        Ok(())
    });
    assert_eq!(writes, 1);
    for (old, current) in results.iter_mut().zip(s.list.iter()) {
        old.0 = current.clone();
    }
    s.list[4].cloud.as_mut().unwrap().synced = 400;
    s.list[4].rev = "reimport".into();
    s.list[0].config.account = "changed".into();
    s.list[1].config.auto = false;
    s.list[2].config.instance = "new".into();
    s.list[3].config.note = "⭐".into();
    s.list[3].rev = "local".into();
    for (_, res) in &mut results {
        *res = Err("no data".into());
    }
    apply_round(&mut s, results.clone(), |_| Ok(()));
    assert!(s.list[..3].iter().all(|r| r.error.is_empty()));
    assert_eq!(s.list[3].config.note, "⭐");
    assert_eq!(s.list[3].error, "no data");
    assert!(s.list[4].error.is_empty());
    apply_round(&mut s, results, |_| {
        panic!("identical failures should not write again")
    });
    s.disk_error = true;
    apply_round(&mut s, Vec::new(), |_| Ok(()));
    assert!(!s.disk_error);
}
#[tokio::test]
async fn local_edits_keep_metrics_and_do_not_start_polls() {
    let temp = tempfile::tempdir().unwrap();
    let row = auto_entry();
    let mut s = State {
        list: vec![row.clone()],
        ..Default::default()
    };
    s.readings
        .insert(row.id.clone(), monitor::Reading::default());
    let app = Arc::new(App {
        path: temp.path().join("servers.json"),
        vault_path: temp.path().join("servers.vault"),
        state: Mutex::new(s),
        wake: Notify::new(),
        measure: Notify::new(),
        client: reqwest::Client::new(),
    });
    let mut c = row.config.clone();
    c.note = "edited".into();
    c.name = "new name".into();
    operate(
        app.clone(),
        "/save",
        json!({"id":row.id,"rev":row.rev,"config":c}),
    )
    .await
    .unwrap();
    let latest = app.state.lock().await.list[0].clone();
    assert!(app.state.lock().await.readings.contains_key(&row.id));
    assert!(
        tokio::time::timeout(Duration::from_millis(15), app.wake.notified())
            .await
            .is_err()
    );
    assert!(
        tokio::time::timeout(Duration::from_millis(15), app.measure.notified())
            .await
            .is_err()
    );
    c.instance = "i-new".into();
    operate(
        app.clone(),
        "/save",
        json!({"id":row.id,"rev":latest.rev,"config":c}),
    )
    .await
    .unwrap();
    assert!(app.state.lock().await.readings.is_empty());
    tokio::time::timeout(Duration::from_millis(100), app.measure.notified())
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_millis(100), app.wake.notified())
        .await
        .unwrap();
}
