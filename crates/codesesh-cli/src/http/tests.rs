use super::*;
use axum::{
    body::{Body, to_bytes},
    http::{Method, Request},
};
use tower::ServiceExt;

async fn app() -> (Router, codesesh_core::runtime::Runtime, tempfile::TempDir) {
    app_mode(false).await
}
async fn app_mode(hub: bool) -> (Router, codesesh_core::runtime::Runtime, tempfile::TempDir) {
    app_options(hub, Some("secret".into())).await
}
async fn app_options(
    hub: bool,
    token: Option<String>,
) -> (Router, codesesh_core::runtime::Runtime, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let runtime = codesesh_core::runtime::Runtime::start(dir.path().join("cache.db"), vec![], 1)
        .await
        .unwrap();
    let options = Options {
        token,
        hosts: vec!["127.0.0.1".into()],
        port: 4521,
        tls: false,
        trust_proxy: false,
        public_origin: None,
        loopback_authority: true,
        default_from: None,
        default_to: None,
        default_days: Some(0),
        enabled_agents: vec!["codex".into()],
        cwd: None,
    };
    let state = State::new(
        runtime.clone(),
        codesesh_core::pricing::PricingController::load(dir.path()),
        Some(StateStore::memory().unwrap()),
        options,
    );
    let state = if hub {
        runtime
            .hub_control(|cache| cache.initialize_hub("fixture-hub"))
            .await
            .unwrap();
        state.with_hub()
    } else {
        state
    };
    (router(Arc::new(state)), runtime, dir)
}
async fn request(
    app: &Router,
    method: Method,
    path: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> (StatusCode, Value) {
    let mut request = Request::builder()
        .method(method)
        .uri(path)
        .header("host", "localhost:4521");
    for (k, v) in headers {
        request = request.header(*k, *v);
    }
    let response = app
        .clone()
        .oneshot(request.body(Body::from(body.to_owned())).unwrap())
        .await
        .unwrap();
    assert_eq!(response.headers()["x-content-type-options"], "nosniff");
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 2 * 1024 * 1024)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[tokio::test]
async fn local_access_without_auth_preserves_request_boundaries() {
    let (app, runtime, _dir) = app_options(false, None).await;
    for (headers, expected) in [
        (vec![], StatusCode::OK),
        (vec![("authorization", "Bearer stale")], StatusCode::OK),
        (vec![("origin", "http://evil.test")], StatusCode::FORBIDDEN),
        (
            vec![("sec-fetch-site", "cross-site")],
            StatusCode::FORBIDDEN,
        ),
        (vec![("host", "evil.test:4521")], StatusCode::FORBIDDEN),
    ] {
        assert_eq!(
            request(&app, Method::GET, "/api/config", &headers, "")
                .await
                .0,
            expected
        );
    }
    assert_eq!(
        request(&app, Method::PUT, "/api/bookmarks", &[], "{}")
            .await
            .0,
        StatusCode::UNSUPPORTED_MEDIA_TYPE
    );
    assert_eq!(
        request(
            &app,
            Method::PUT,
            "/api/bookmarks",
            &[("content-type", "application/json")],
            r#"{"reference":{"agentName":"codex","sessionId":"local"}}"#
        )
        .await
        .0,
        StatusCode::OK
    );
    runtime.shutdown().await.unwrap();
}

#[tokio::test]
async fn source_qualified_alias_routes_preserve_identity() {
    let (app, runtime, _dir) = app().await;
    let headers = [
        ("authorization", "Bearer secret"),
        ("origin", "http://localhost:4521"),
        ("content-type", "application/json"),
    ];
    let (status, remote) = request(
        &app,
        Method::PUT,
        "/api/session-aliases/nodes/worker-a/codex/shared",
        &headers,
        r#"{"alias":"Remote"}"#,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(remote["alias"]["reference"]["sourceNodeId"], "worker-a");
    let (status, local) = request(
        &app,
        Method::PUT,
        "/api/session-aliases/codex/shared",
        &headers,
        r#"{"alias":"Local"}"#,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(local["alias"]["reference"].get("sourceNodeId").is_none());
    runtime.shutdown().await.unwrap();
}
#[tokio::test]
async fn api_auth_transport_and_write_boundaries() {
    let (app, runtime, _dir) = app().await;
    assert_eq!(
        request(&app, Method::GET, "/api/config", &[], "").await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        request(
            &app,
            Method::GET,
            "/api/config?access_token=secret",
            &[],
            ""
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        request(
            &app,
            Method::GET,
            "/api/config?access_token=secret",
            &[("authorization", "Bearer wrong")],
            ""
        )
        .await
        .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        request(
            &app,
            Method::GET,
            "/api/config",
            &[("cookie", "codesesh_access_token=secret")],
            ""
        )
        .await
        .0,
        StatusCode::UNAUTHORIZED
    );
    let auth = [("authorization", "Bearer secret")];
    assert_eq!(
        request(
            &app,
            Method::GET,
            "/api/config",
            &[
                ("authorization", "Bearer secret"),
                ("origin", "http://evil.test")
            ],
            ""
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        request(
            &app,
            Method::GET,
            "/api/config",
            &[
                ("authorization", "Bearer secret"),
                ("sec-fetch-site", "cross-site")
            ],
            ""
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        request(&app, Method::PUT, "/api/bookmarks", &auth, "{}")
            .await
            .0,
        StatusCode::UNSUPPORTED_MEDIA_TYPE
    );
    assert_eq!(
        request(
            &app,
            Method::PUT,
            "/api/bookmarks?access_token=secret",
            &[("content-type", "application/json")],
            "{}"
        )
        .await
        .0,
        StatusCode::UNAUTHORIZED
    );
    let write = [
        ("authorization", "Bearer secret"),
        ("content-type", "application/json"),
    ];
    assert_eq!(
        request(
            &app,
            Method::PUT,
            "/api/bookmarks",
            &write,
            &" ".repeat(1024 * 1024 + 1)
        )
        .await
        .0,
        StatusCode::PAYLOAD_TOO_LARGE
    );
    runtime.shutdown().await.unwrap();
}
#[tokio::test]
async fn bookmarks_resolve_only_requested_source_qualified_sessions() {
    let (app, runtime, _dir) = app().await;
    runtime.hub_control(|cache| {
        for (node, id, title, publication) in [
            ("local", "shared", "Local title", None),
            ("worker-a", "shared", "Remote title", None),
            ("local", "pending", "Pending title", Some("staging")),
            ("local", "unrelated", "Unrelated title", None),
        ] {
            cache.connection().execute("INSERT INTO sessions(source_node_id,agent_name,session_id,title,directory,project_identity_kind,project_identity_key,project_display_name,time_created,time_updated,activity_time,message_count,total_input_tokens,total_output_tokens,total_cost,publication_id,head_meta_json)
                VALUES(?,'codex',?,?,'/fixture','path','/fixture','fixture',1,1,1,0,0,0,0,?,?)", (node,id,title,publication,if id == "unrelated" { "invalid-json" } else { "{}" }))?;
        }
        Ok(())
    }).await.unwrap();
    let write = [
        ("authorization", "Bearer secret"),
        ("content-type", "application/json"),
    ];
    for reference in [
        json!({"agentName":"codex","sessionId":"shared"}),
        json!({"sourceNodeId":"worker-a","agentName":"codex","sessionId":"shared"}),
        json!({"agentName":"codex","sessionId":"pending"}),
        json!({"agentName":"codex","sessionId":"missing"}),
    ] {
        assert_eq!(
            request(
                &app,
                Method::PUT,
                "/api/bookmarks",
                &write,
                &json!({"reference":reference}).to_string()
            )
            .await
            .0,
            StatusCode::OK
        );
    }
    let (status, body) = request(&app, Method::GET, "/api/bookmarks", &write, "").await;
    assert_eq!(status, StatusCode::OK);
    let views = body["bookmarks"].as_array().unwrap();
    assert_eq!(views.len(), 4);
    for (node, title) in [("local", "Local title"), ("worker-a", "Remote title")] {
        let view = views
            .iter()
            .find(|view| {
                view["reference"]["sessionId"] == "shared"
                    && view["reference"]["sourceNodeId"]
                        .as_str()
                        .unwrap_or("local")
                        == node
            })
            .unwrap();
        assert_eq!(view["availability"], "available");
        assert_eq!(view["session"]["title"], title);
    }
    for id in ["pending", "missing"] {
        let view = views
            .iter()
            .find(|view| view["reference"]["sessionId"] == id)
            .unwrap();
        assert_eq!(view["availability"], "session-unavailable");
    }
    runtime.shutdown().await.unwrap();
}

#[tokio::test]
async fn worker_credentials_are_separate_and_compatibility_blocks_upload() {
    let (app, runtime, _dir) = app_mode(true).await;
    let admin = [
        ("authorization", "Bearer secret"),
        ("content-type", "application/json"),
    ];
    let (status, token) =
        request(&app, Method::POST, "/api/nodes/pairing-token", &admin, "{}").await;
    assert_eq!(status, StatusCode::OK);
    let hello = json!({"version":env!("CARGO_PKG_VERSION"),"protocolVersion":1,"payloadVersion":1,"streamId":uuid::Uuid::new_v4().to_string(),"queue":{"batches":0,"bytes":0,"oldestAt":null}});
    let pair = json!({"token":token["token"],"name":"Test worker","hello":hello});
    let (status, grant) = request(
        &app,
        Method::POST,
        "/api/worker/pair",
        &[("content-type", "application/json")],
        &pair.to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{grant}");
    let credential = format!("Bearer {}", grant["credential"].as_str().unwrap());
    let headers = [
        ("authorization", credential.as_str()),
        (
            "x-codesesh-worker-instance",
            "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa",
        ),
        ("content-type", "application/json"),
    ];
    assert_eq!(
        request(&app, Method::GET, "/api/sessions", &headers, "")
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        request(
            &app,
            Method::POST,
            "/api/worker/hello",
            &admin,
            &hello.to_string()
        )
        .await
        .0,
        StatusCode::UNAUTHORIZED
    );
    let (status, result) = request(
        &app,
        Method::POST,
        "/api/worker/hello",
        &headers,
        &hello.to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(result["error"].is_null());
    let mut newer = hello.clone();
    newer["version"] = json!("999.0.0");
    let (_, result) = request(
        &app,
        Method::POST,
        "/api/worker/hello",
        &headers,
        &newer.to_string(),
    )
    .await;
    assert_eq!(result["error"], "WORKER_TOO_NEW");
    let upload = json!({"epoch":grant["epoch"],"streamId":hello["streamId"],"sequence":1,"payloadVersion":1,"digest":"invalid","operation":{"type":"snapshot-chunk","transfer_id":uuid::Uuid::new_v4().to_string(),"index":0,"data":"eA=="}});
    let (status, result) = request(
        &app,
        Method::POST,
        "/api/worker/upload",
        &[
            ("authorization", credential.as_str()),
            (
                "x-codesesh-worker-instance",
                "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa",
            ),
            ("content-type", "application/json"),
            ("x-codesesh-worker-version", "999.0.0"),
            ("x-codesesh-protocol-version", "1"),
        ],
        &upload.to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(result["error"], "WORKER_TOO_NEW");
    assert_eq!(
        request(&app, Method::POST, "/api/worker/goodbye", &admin, "")
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    let mut replacement = headers;
    replacement[1].1 = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
    assert_eq!(
        request(&app, Method::POST, "/api/worker/goodbye", &replacement, "")
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    let mut conflict = Request::builder()
        .method(Method::POST)
        .uri("/api/worker/hello")
        .header("host", "localhost:4521");
    for (key, value) in replacement {
        conflict = conflict.header(key, value);
    }
    let conflict = app
        .clone()
        .oneshot(conflict.body(Body::from(hello.to_string())).unwrap())
        .await
        .unwrap();
    assert_eq!(conflict.status(), StatusCode::CONFLICT);
    assert_eq!(conflict.headers()["retry-after"], "2");
    assert_eq!(
        request(&app, Method::POST, "/api/worker/goodbye", &headers, "")
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        request(
            &app,
            Method::POST,
            "/api/worker/hello",
            &replacement,
            &hello.to_string()
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        request(&app, Method::POST, "/api/worker/goodbye", &headers, "")
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        request(
            &app,
            Method::POST,
            "/api/worker/hello",
            &headers,
            &hello.to_string()
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    let path = format!("/api/nodes/{}/revoke", grant["nodeId"].as_str().unwrap());
    assert_eq!(
        request(&app, Method::POST, &path, &admin, "{}").await.0,
        StatusCode::OK
    );
    assert_eq!(
        request(
            &app,
            Method::POST,
            "/api/worker/hello",
            &headers,
            &hello.to_string()
        )
        .await
        .0,
        StatusCode::UNAUTHORIZED
    );
    runtime.shutdown().await.unwrap();
}

#[tokio::test]
async fn worker_authentication_interrupted_by_hub_shutdown_can_retry() {
    let (app, runtime, _dir) = app_mode(true).await;
    let stream = uuid::Uuid::new_v4();
    let credential = runtime
        .hub_control(move |cache| {
            let token = cache.create_pairing_token()?;
            Ok(cache
                .pair_worker(&token, "worker", "1.1.1", &stream.to_string())?
                .credential)
        })
        .await
        .unwrap();
    let bearer = format!("Bearer {credential}");
    let headers = [
        ("authorization", bearer.as_str()),
        (
            "x-codesesh-worker-instance",
            "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa",
        ),
        ("content-type", "application/json"),
    ];
    let hello = json!({
        "version": env!("CARGO_PKG_VERSION"), "protocolVersion": 1, "payloadVersion": 1,
        "streamId": stream.to_string(), "queue": {"batches": 0, "bytes": 0, "oldestAt": null}
    })
    .to_string();
    let (release, held) = std::sync::mpsc::channel();
    // Hold the writer so the hello is accepted but loses its reply when shutdown runs.
    let (write, shutdown, (status, _), ()) = tokio::join!(
        biased;
        runtime.hub_control(move |_| Ok(held.recv()?)),
        runtime.shutdown(),
        request(&app, Method::POST, "/api/worker/hello", &headers, &hello),
        async { release.send(()).unwrap() },
    );
    write.unwrap();
    shutdown.unwrap();
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn fingerprinted_assets_are_cached_and_compressed() {
    let Some((_, index)) = crate::assets::lookup("index.html") else {
        return;
    };
    let index = String::from_utf8_lossy(index);
    let script = index
        .split("src=\"")
        .filter_map(|part| part.split('"').next())
        .find(|path| path.starts_with("/assets/") && path.ends_with(".js"))
        .unwrap()
        .to_owned();
    let (app, runtime, _dir) = app_options(false, None).await;
    for (path, cache_control) in [
        (script.as_str(), Some("public, max-age=31536000, immutable")),
        ("/assets/missing.js", None),
        ("/", None),
    ] {
        let response = app
            .clone()
            .oneshot(
                Request::get(path)
                    .header("host", "localhost:4521")
                    .header("accept-encoding", "gzip")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK, "{path}");
        assert_eq!(
            response
                .headers()
                .get("cache-control")
                .map(|value| value.to_str().unwrap()),
            cache_control,
            "{path}"
        );
        assert_eq!(response.headers()["content-encoding"], "gzip", "{path}");
    }
    runtime.shutdown().await.unwrap();
}

fn codex_fixture_session(
    dir: &std::path::Path,
    id_suffix: &str,
    model: &str,
    input_tokens: u64,
    output_tokens: u64,
    base: i64,
    pricing: &codesesh_core::pricing::Pricing,
) -> codesesh_core::agents::ParsedSession {
    let source = dir.join(format!(
        "rollout-2026-01-01T00-00-00-00000000-0000-0000-0000-{id_suffix}.jsonl"
    ));
    let lines = [
        serde_json::json!({
            "type": "session_meta",
            "timestamp": base,
            "payload": { "cwd": "/work", "model": model }
        }),
        serde_json::json!({
            "type": "response_item",
            "timestamp": base + 1000,
            "payload": {
                "type": "message",
                "role": "user",
                "content": [{ "type": "input_text", "text": "Compute pricing" }]
            }
        }),
        serde_json::json!({
            "type": "event_msg",
            "timestamp": base + 2000,
            "payload": {
                "type": "token_count",
                "info": {
                    "last_token_usage": {
                        "input_tokens": input_tokens,
                        "output_tokens": output_tokens
                    },
                    "total_token_usage": {
                        "total_tokens": input_tokens + output_tokens,
                        "input_tokens": input_tokens,
                        "output_tokens": output_tokens
                    }
                }
            }
        }),
        serde_json::json!({
            "type": "response_item",
            "timestamp": base + 3000,
            "payload": {
                "type": "message",
                "role": "assistant",
                "content": [{ "type": "output_text", "text": "Done" }]
            }
        }),
    ];
    let content = lines
        .iter()
        .map(|line| format!("{line}\n"))
        .collect::<String>();
    std::fs::write(&source, content).unwrap();
    let detail = codesesh_core::agents::parse_codex(&source, &Default::default(), pricing)
        .unwrap()
        .expect("fixture session should parse");
    codesesh_core::agents::ParsedSession {
        head: detail.head.clone(),
        source,
        detail,
    }
}

async fn pair_test_worker(
    app: &Router,
    worker_dir: &std::path::Path,
    name: &str,
) -> (
    codesesh_core::sync::WorkerStore,
    codesesh_core::sync::PairingGrant,
) {
    let admin = [
        ("authorization", "Bearer secret"),
        ("content-type", "application/json"),
    ];
    let worker = codesesh_core::sync::WorkerStore::open(&worker_dir.join("worker.db")).unwrap();
    let (status, token) =
        request(app, Method::POST, "/api/nodes/pairing-token", &admin, "{}").await;
    assert_eq!(status, StatusCode::OK);
    let hello = json!({
        "version": env!("CARGO_PKG_VERSION"),
        "protocolVersion": 1,
        "payloadVersion": 1,
        "streamId": worker.stream_id().unwrap(),
        "queue": { "batches": 0, "bytes": 0, "oldestAt": null }
    });
    let pair = json!({ "token": token["token"], "name": name, "hello": hello });
    let (status, grant_json) = request(
        app,
        Method::POST,
        "/api/worker/pair",
        &[("content-type", "application/json")],
        &pair.to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{grant_json}");
    let grant: codesesh_core::sync::PairingGrant = serde_json::from_value(grant_json).unwrap();
    (worker, grant)
}

async fn pricing_app(
    sessions: &[(&str, &str, u64, u64)],
    saved: Option<StateStore>,
    hub: bool,
) -> (
    Router,
    codesesh_core::runtime::Runtime,
    codesesh_core::pricing::PricingController,
    tempfile::TempDir,
) {
    let dir = tempfile::tempdir().unwrap();
    let pricing = codesesh_core::pricing::PricingController::load(dir.path());
    let cache_path = dir.path().join("cache.db");
    if !sessions.is_empty() {
        let current_pricing = pricing.snapshot().unwrap().pricing;
        let now = chrono::Utc::now().timestamp_millis();
        let mut parsed = Vec::with_capacity(sessions.len());
        for (index, (id_suffix, model, input_tokens, output_tokens)) in sessions.iter().enumerate()
        {
            let base = now - ((index as i64) + 1) * 10_000;
            parsed.push(codex_fixture_session(
                dir.path(),
                id_suffix,
                model,
                *input_tokens,
                *output_tokens,
                base,
                &current_pricing,
            ));
        }
        let mut cache = codesesh_core::storage::Cache::open(Some(&cache_path)).unwrap();
        cache.publish(&mut parsed).unwrap();
    }
    let runtime = if hub {
        let runtime = codesesh_core::runtime::Runtime::start_hub(cache_path, vec![], 1)
            .await
            .unwrap();
        runtime
            .hub_control(|cache| cache.initialize_hub("fixture-hub"))
            .await
            .unwrap();
        runtime
    } else {
        codesesh_core::runtime::Runtime::start(cache_path, vec![], 1)
            .await
            .unwrap()
    };
    let options = Options {
        token: Some("secret".into()),
        hosts: vec!["127.0.0.1".into()],
        port: 4521,
        tls: false,
        trust_proxy: false,
        public_origin: None,
        loopback_authority: true,
        default_from: None,
        default_to: None,
        default_days: Some(0),
        enabled_agents: vec!["codex".into()],
        cwd: None,
    };
    let mut state = State::new(runtime.clone(), pricing.clone(), saved, options);
    if hub {
        state = state.with_hub();
    }
    (router(Arc::new(state)), runtime, pricing, dir)
}

async fn wait_for_repricing(runtime: &codesesh_core::runtime::Runtime, generation: u64) {
    let mut statuses = runtime.statuses();
    tokio::time::timeout(
        std::time::Duration::from_secs(5),
        statuses.wait_for(|status| {
            status.pricing_history.as_ref().is_some_and(|history| {
                history.generation == generation
                    && history.phase == codesesh_core::wire::PricingHistoryPhase::Current
            })
        }),
    )
    .await
    .expect("background pricing history reprice should complete")
    .unwrap();
}

#[tokio::test]
async fn pricing_routes_enforce_mode_storage_and_validation() {
    let auth = [("authorization", "Bearer secret")];
    let json_auth = [
        ("authorization", "Bearer secret"),
        ("content-type", "application/json"),
    ];

    let (hub_app, hub_runtime, hub_pricing, _hub_dir) =
        pricing_app(&[], Some(StateStore::memory().unwrap()), true).await;
    for (method, path, body) in [
        (Method::GET, "/api/pricing/overrides", ""),
        (Method::GET, "/api/pricing/unmatched", ""),
        (Method::GET, "/api/pricing/models", ""),
        (
            Method::PUT,
            "/api/pricing/overrides",
            r#"{"model":"acme/test","kind":"manual","rates":{"input":1.0,"output":2.0,"cacheRead":0.0,"cacheWrite":0.0}}"#,
        ),
        (
            Method::POST,
            "/api/pricing/overrides/acknowledge",
            r#"{"model":"gpt-5"}"#,
        ),
        (
            Method::POST,
            "/api/pricing/overrides/delete",
            r#"{"model":"acme/test"}"#,
        ),
    ] {
        let headers: &[(&str, &str)] = if method == Method::GET {
            &[]
        } else {
            &[("content-type", "application/json")]
        };
        let (status, _) = request(&hub_app, method, path, headers, body).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{path}");
    }

    for path in ["/api/pricing/overrides", "/api/pricing/unmatched"] {
        let (status, _) = request(&hub_app, Method::GET, path, &auth, "").await;
        assert_eq!(status, StatusCode::OK, "{path}");
    }
    let (status, hub_models) = request(
        &hub_app,
        Method::GET,
        "/api/pricing/models?q=gpt-5",
        &auth,
        "",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(!hub_models["models"].as_array().unwrap().is_empty());

    let worker_a_dir = tempfile::tempdir().unwrap();
    let (mut worker_a, grant_a) = pair_test_worker(&hub_app, worker_a_dir.path(), "Worker A").await;
    let now = chrono::Utc::now().timestamp_millis();
    let mut batch_a = codesesh_core::runtime::ScanBatch {
        source_presence: None,
        sessions: vec![codex_fixture_session(
            worker_a_dir.path(),
            "000000000011",
            "acme/hub-worker-v1",
            1_000_000,
            500_000,
            now - 20_000,
            &codesesh_core::pricing::Pricing::bundled(),
        )],
        removed: Vec::new(),
        checkpoint: None,
        complete: true,
        completion: None,
        on_reject: None,
        pricing: None,
    };
    worker_a.save_batch("codex", &mut batch_a).unwrap();
    while let Some(pending) = worker_a.next_upload().unwrap() {
        let upload = codesesh_core::sync::Upload {
            epoch: grant_a.epoch.clone(),
            stream_id: worker_a.stream_id().unwrap(),
            sequence: pending.sequence,
            payload_version: pending.payload_version,
            digest: pending.digest,
            operation: pending.operation,
        };
        let worker_auth = format!("Bearer {}", grant_a.credential);
        let (status, receipt_json) = request(
            &hub_app,
            Method::POST,
            "/api/worker/upload",
            &[
                ("authorization", worker_auth.as_str()),
                (
                    "x-codesesh-worker-instance",
                    "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa",
                ),
                ("content-type", "application/json"),
                ("x-codesesh-worker-version", env!("CARGO_PKG_VERSION")),
                ("x-codesesh-protocol-version", "1"),
            ],
            &serde_json::to_string(&upload).unwrap(),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{receipt_json}");
        let receipt: codesesh_core::sync::Receipt = serde_json::from_value(receipt_json).unwrap();
        worker_a
            .acknowledge(&receipt.stream_id, receipt.sequence, &receipt.digest)
            .unwrap();
    }

    let (status, hub_unmatched) = request(
        &hub_app,
        Method::GET,
        "/api/pricing/unmatched?days=0",
        &auth,
        "",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        hub_unmatched["unmatchedModels"][0]["modelKey"],
        "acme/hub-worker-v1"
    );

    let stale_pricing = hub_pricing.snapshot().unwrap();
    let (status, put_resp) = request(
        &hub_app,
        Method::PUT,
        "/api/pricing/overrides",
        &json_auth,
        r#"{"model":"acme/hub-worker-v1","kind":"manual","rates":{"input":2.0,"output":10.0,"cacheRead":0.0,"cacheWrite":0.0}}"#,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(put_resp["overrides"][0]["modelKey"], "acme/hub-worker-v1");
    assert_ne!(stale_pricing.generation(), hub_pricing.generation());
    let (status, hub_unmatched) = request(
        &hub_app,
        Method::GET,
        "/api/pricing/unmatched?days=0",
        &auth,
        "",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        hub_unmatched["unmatchedModels"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    wait_for_repricing(&hub_runtime, hub_pricing.generation()).await;

    let (status, sessions_json) =
        request(&hub_app, Method::GET, "/api/sessions?days=0", &auth, "").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        sessions_json["sessions"][0]["reference"]["sourceNodeId"],
        grant_a.node_id
    );
    assert!(
        (sessions_json["sessions"][0]["stats"]["total_cost"]
            .as_f64()
            .unwrap()
            - 7.0)
            .abs()
            < 1e-6
    );
    assert_eq!(
        sessions_json["sessions"][0]["stats"]["cost_source"],
        "estimated"
    );

    let worker_b_dir = tempfile::tempdir().unwrap();
    let (mut worker_b, grant_b) = pair_test_worker(&hub_app, worker_b_dir.path(), "Worker B").await;
    let mut batch_b = codesesh_core::runtime::ScanBatch {
        source_presence: None,
        sessions: vec![codex_fixture_session(
            worker_b_dir.path(),
            "000000000012",
            "acme/hub-worker-v1",
            2_000_000,
            0,
            now - 10_000,
            &codesesh_core::pricing::Pricing::bundled(),
        )],
        removed: Vec::new(),
        checkpoint: None,
        complete: true,
        completion: None,
        on_reject: None,
        pricing: None,
    };
    worker_b.save_batch("codex", &mut batch_b).unwrap();
    while let Some(pending) = worker_b.next_upload().unwrap() {
        let upload = codesesh_core::sync::Upload {
            epoch: grant_b.epoch.clone(),
            stream_id: worker_b.stream_id().unwrap(),
            sequence: pending.sequence,
            payload_version: pending.payload_version,
            digest: pending.digest,
            operation: pending.operation,
        };
        let receipt = hub_runtime
            .receive_upload(grant_b.credential.clone(), upload, stale_pricing.clone())
            .await
            .expect("stale pricing snapshot upload must not fail with generation conflict");
        worker_b
            .acknowledge(&receipt.stream_id, receipt.sequence, &receipt.digest)
            .unwrap();
    }

    let (status, dashboard) =
        request(&hub_app, Method::GET, "/api/dashboard?days=0", &auth, "").await;
    assert_eq!(status, StatusCode::OK);
    assert!((dashboard["totals"]["cost"].as_f64().unwrap() - 11.0).abs() < 1e-6);

    let (status, _) = request(
        &hub_app,
        Method::PUT,
        "/api/pricing/overrides",
        &json_auth,
        r#"{"model":"acme/hub-worker-v1","kind":"manual","rates":{"input":3.0,"output":10.0,"cacheRead":0.0,"cacheWrite":0.0}}"#,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    wait_for_repricing(&hub_runtime, hub_pricing.generation()).await;
    let (status, sessions_json) =
        request(&hub_app, Method::GET, "/api/sessions?days=0", &auth, "").await;
    assert_eq!(status, StatusCode::OK);
    let sessions = sessions_json["sessions"].as_array().unwrap();
    assert_eq!(sessions.len(), 2);
    for (node_id, expected_cost) in [
        (grant_a.node_id.as_str(), 8.0),
        (grant_b.node_id.as_str(), 6.0),
    ] {
        let session = sessions
            .iter()
            .find(|entry| entry["reference"]["sourceNodeId"] == node_id)
            .expect("uploaded worker session present");
        assert!((session["stats"]["total_cost"].as_f64().unwrap() - expected_cost).abs() < 1e-6);
    }

    hub_runtime.shutdown().await.unwrap();

    let (no_saved_app, no_saved_runtime, _, _no_saved_dir) = pricing_app(&[], None, false).await;
    let (status, _) = request(
        &no_saved_app,
        Method::GET,
        "/api/pricing/overrides",
        &auth,
        "",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    for (method, path, body) in [
        (
            Method::PUT,
            "/api/pricing/overrides",
            r#"{"model":"acme/test","kind":"manual","rates":{"input":1.0,"output":2.0,"cacheRead":0.0,"cacheWrite":0.0}}"#,
        ),
        (
            Method::POST,
            "/api/pricing/overrides/acknowledge",
            r#"{"model":"gpt-5"}"#,
        ),
        (
            Method::POST,
            "/api/pricing/overrides/delete",
            r#"{"model":"acme/test"}"#,
        ),
    ] {
        let (status, _) = request(&no_saved_app, method, path, &json_auth, body).await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{path}");
    }
    no_saved_runtime.shutdown().await.unwrap();

    let (app, runtime, _, _dir) =
        pricing_app(&[], Some(StateStore::memory().unwrap()), false).await;
    let (status, _) = request(&app, Method::GET, "/api/pricing/models?limit=0", &auth, "").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, models) = request(
        &app,
        Method::GET,
        "/api/pricing/models?q=gpt-5&limit=500",
        &auth,
        "",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let model_entries = models["models"].as_array().unwrap();
    assert!(!model_entries.is_empty() && model_entries.len() <= 200);

    for invalid_payload in [
        r#"{"model":"   ","kind":"manual","rates":{"input":1.0,"output":2.0,"cacheRead":0.0,"cacheWrite":0.0}}"#,
        r#"{"model":"acme/test","kind":"remap","targetModel":"no-such-official-model"}"#,
        r#"{"model":"acme/test","kind":"remap","targetModel":"acme/test"}"#,
        r#"{"model":"acme/test","kind":"manual"}"#,
        r#"{"model":"acme/test","kind":"manual","rates":{"input":-0.1,"output":2.0,"cacheRead":0.0,"cacheWrite":0.0}}"#,
        r#"{"model":"acme/test","kind":"manual","rates":{"input":1000000.1,"output":2.0,"cacheRead":0.0,"cacheWrite":0.0}}"#,
    ] {
        let (status, _) = request(
            &app,
            Method::PUT,
            "/api/pricing/overrides",
            &json_auth,
            invalid_payload,
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{invalid_payload}");
    }

    let (status, _) = request(
        &app,
        Method::POST,
        "/api/pricing/overrides/acknowledge",
        &json_auth,
        r#"{"model":"acme/no-official"}"#,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, _) = request(
        &app,
        Method::POST,
        "/api/pricing/overrides/acknowledge",
        &json_auth,
        r#"{"model":"gpt-5"}"#,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _) = request(
        &app,
        Method::POST,
        "/api/pricing/overrides/delete",
        &json_auth,
        r#"{"model":"acme/missing"}"#,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    runtime.shutdown().await.unwrap();
}

#[tokio::test]
async fn pricing_override_lifecycle_reprices_dashboard_and_handles_official_release() {
    let auth = [("authorization", "Bearer secret")];
    let json_auth = [
        ("authorization", "Bearer secret"),
        ("content-type", "application/json"),
    ];
    let (app, runtime, pricing, _dir) = pricing_app(
        &[("000000000001", "acme/unmatched-v1", 1_000_000, 500_000)],
        Some(StateStore::memory().unwrap()),
        false,
    )
    .await;

    let (status, overrides) = request(&app, Method::GET, "/api/pricing/overrides", &auth, "").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(overrides["overrides"].as_array().unwrap().len(), 0);
    let (status, unmatched) = request(
        &app,
        Method::GET,
        "/api/pricing/unmatched?days=0",
        &auth,
        "",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let unmatched = unmatched["unmatchedModels"].as_array().unwrap();
    assert_eq!(unmatched.len(), 1);
    assert_eq!(unmatched[0]["modelKey"], "acme/unmatched-v1");
    assert_eq!(unmatched[0]["displayModel"], "acme/unmatched-v1");
    assert_eq!(unmatched[0]["sessionCount"], 1);
    assert_eq!(unmatched[0]["inputTokens"], 1_000_000.0);
    assert_eq!(unmatched[0]["outputTokens"], 500_000.0);

    let (status, dashboard) = request(&app, Method::GET, "/api/dashboard?days=0", &auth, "").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(dashboard["totals"]["cost"], 0.0);

    let (status, zero_resp) = request(
        &app,
        Method::PUT,
        "/api/pricing/overrides",
        &json_auth,
        r#"{"model":"acme/unmatched-v1","kind":"manual","rates":{"input":0.0,"output":0.0,"cacheRead":0.0,"cacheWrite":0.0}}"#,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(zero_resp["overrides"].as_array().unwrap().len(), 1);
    let (status, unmatched) = request(
        &app,
        Method::GET,
        "/api/pricing/unmatched?days=0",
        &auth,
        "",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(unmatched["unmatchedModels"].as_array().unwrap().len(), 0);
    wait_for_repricing(&runtime, pricing.generation()).await;
    let (status, sessions_json) =
        request(&app, Method::GET, "/api/sessions?days=0", &auth, "").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(sessions_json["sessions"][0]["stats"]["total_cost"], 0.0);
    assert_eq!(
        sessions_json["sessions"][0]["stats"]["cost_source"],
        "estimated"
    );

    let (status, _) = request(
        &app,
        Method::PUT,
        "/api/pricing/overrides",
        &json_auth,
        r#"{"model":"acme/unmatched-v1","kind":"manual","rates":{"input":2.0,"output":10.0,"cacheRead":0.0,"cacheWrite":0.0}}"#,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    wait_for_repricing(&runtime, pricing.generation()).await;
    let (status, dashboard) = request(&app, Method::GET, "/api/dashboard?days=0", &auth, "").await;
    assert_eq!(status, StatusCode::OK);
    assert!((dashboard["totals"]["cost"].as_f64().unwrap() - 7.0).abs() < 1e-6);

    let (status, models) = request(
        &app,
        Method::GET,
        "/api/pricing/models?q=gpt-5&limit=50",
        &auth,
        "",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let gpt5 = models["models"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["model"] == "gpt-5")
        .expect("gpt-5 bundled official rate")
        .clone();
    let expected_gpt5_cost = gpt5["rates"]["input"].as_f64().unwrap() * 1.0
        + gpt5["rates"]["output"].as_f64().unwrap() * 0.5;
    let (status, _) = request(
        &app,
        Method::PUT,
        "/api/pricing/overrides",
        &json_auth,
        r#"{"model":"acme/unmatched-v1","kind":"remap","targetModel":"gpt-5"}"#,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    wait_for_repricing(&runtime, pricing.generation()).await;
    let (status, dashboard) = request(&app, Method::GET, "/api/dashboard?days=0", &auth, "").await;
    assert_eq!(status, StatusCode::OK);
    assert!((dashboard["totals"]["cost"].as_f64().unwrap() - expected_gpt5_cost).abs() < 1e-6);

    let (status, official_override) = request(
        &app,
        Method::PUT,
        "/api/pricing/overrides",
        &json_auth,
        r#"{"model":"gpt-5","kind":"manual","rates":{"input":3.0,"output":6.0,"cacheRead":0.0,"cacheWrite":0.0}}"#,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let gpt5_entry = official_override["overrides"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["modelKey"] == "gpt-5")
        .unwrap();
    assert_eq!(gpt5_entry["officialPriceAvailable"], false);

    let (status, official_edit) = request(
        &app,
        Method::PUT,
        "/api/pricing/overrides",
        &json_auth,
        r#"{"model":"gpt-5","kind":"manual","rates":{"input":4.0,"output":8.0,"cacheRead":0.0,"cacheWrite":0.0}}"#,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let gpt5_edited = official_edit["overrides"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["modelKey"] == "gpt-5")
        .unwrap();
    assert_eq!(gpt5_edited["officialPriceAvailable"], false);

    let (status, _) = request(
        &app,
        Method::POST,
        "/api/pricing/overrides/delete",
        &json_auth,
        r#"{"model":"gpt-5"}"#,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, _) = request(
        &app,
        Method::PUT,
        "/api/pricing/overrides",
        &json_auth,
        r#"{"model":"acme/unmatched-v1","kind":"manual","rates":{"input":2.0,"output":10.0,"cacheRead":0.0,"cacheWrite":0.0}}"#,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    wait_for_repricing(&runtime, pricing.generation()).await;

    assert!(
        pricing
            .stage_remote(&serde_json::json!({
                "openai": {
                    "models": {
                        "gpt-5": { "cost": { "input": 1.25, "output": 10.0 } },
                        "acme/unmatched-v1": { "cost": { "input": 5.0, "output": 20.0 } }
                    }
                }
            }))
            .unwrap()
    );
    pricing.publish_pending().unwrap();

    let (status, listed) = request(&app, Method::GET, "/api/pricing/overrides", &auth, "").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed["overrides"][0]["officialPriceAvailable"], true);
    assert_eq!(listed["overrides"][0]["effectiveRates"]["input"], 2.0);
    assert_eq!(listed["overrides"][0]["effectiveRates"]["output"], 10.0);

    let (status, acked) = request(
        &app,
        Method::POST,
        "/api/pricing/overrides/acknowledge",
        &json_auth,
        r#"{"model":"acme/unmatched-v1"}"#,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(acked["overrides"][0]["officialPriceAvailable"], false);
    assert_eq!(acked["overrides"][0]["effectiveRates"]["input"], 2.0);
    let (status, dashboard) = request(&app, Method::GET, "/api/dashboard?days=0", &auth, "").await;
    assert_eq!(status, StatusCode::OK);
    assert!((dashboard["totals"]["cost"].as_f64().unwrap() - 7.0).abs() < 1e-6);

    assert!(
        pricing
            .stage_remote(&serde_json::json!({
                "openai": {
                    "models": {
                        "gpt-5": { "cost": { "input": 1.25, "output": 10.0 } },
                        "acme/unmatched-v1": { "cost": { "input": 6.0, "output": 24.0 } }
                    }
                }
            }))
            .unwrap()
    );
    pricing.publish_pending().unwrap();

    let (status, deleted) = request(
        &app,
        Method::POST,
        "/api/pricing/overrides/delete",
        &json_auth,
        r#"{"model":"acme/unmatched-v1"}"#,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(deleted["overrides"].as_array().unwrap().len(), 0);
    let (status, unmatched) = request(
        &app,
        Method::GET,
        "/api/pricing/unmatched?days=0",
        &auth,
        "",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(unmatched["unmatchedModels"].as_array().unwrap().len(), 0);
    wait_for_repricing(&runtime, pricing.generation()).await;

    let (status, dashboard) = request(&app, Method::GET, "/api/dashboard?days=0", &auth, "").await;
    assert_eq!(status, StatusCode::OK);
    assert!((dashboard["totals"]["cost"].as_f64().unwrap() - 18.0).abs() < 1e-6);

    runtime.shutdown().await.unwrap();
}

#[tokio::test]
async fn pricing_override_save_and_delete_reprice_in_background_without_blocking_http() {
    let auth = [("authorization", "Bearer secret")];
    let json_auth = [
        ("authorization", "Bearer secret"),
        ("content-type", "application/json"),
    ];
    let (app, runtime, pricing, _dir) = pricing_app(
        &[("000000000021", "acme/bg-reprice-v1", 1_000_000, 500_000)],
        Some(StateStore::memory().unwrap()),
        false,
    )
    .await;

    let before_generation = pricing.generation();
    let (entered_tx, entered_rx) = tokio::sync::oneshot::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    let hold_runtime = runtime.clone();
    let hold_task = tokio::spawn(async move {
        hold_runtime
            .hub_control(move |_| {
                let _ = entered_tx.send(());
                release_rx.recv().map_err(Into::into)
            })
            .await
    });
    entered_rx.await.unwrap();

    let (status, saved) = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        request(
            &app,
            Method::PUT,
            "/api/pricing/overrides",
            &json_auth,
            r#"{"model":"acme/bg-reprice-v1","kind":"manual","rates":{"input":2.0,"output":10.0,"cacheRead":0.0,"cacheWrite":0.0}}"#,
        ),
    )
    .await
    .expect("PUT /api/pricing/overrides must not block on runtime writer");
    assert_eq!(status, StatusCode::OK);
    assert_eq!(saved["overrides"][0]["modelKey"], "acme/bg-reprice-v1");
    let saved_generation = pricing.generation();
    assert_ne!(saved_generation, before_generation);

    release_tx.send(()).unwrap();
    hold_task.await.unwrap().unwrap();
    wait_for_repricing(&runtime, saved_generation).await;
    let (status, dashboard) = request(&app, Method::GET, "/api/dashboard?days=0", &auth, "").await;
    assert_eq!(status, StatusCode::OK);
    assert!((dashboard["totals"]["cost"].as_f64().unwrap() - 7.0).abs() < 1e-6);

    let (entered_tx, entered_rx) = tokio::sync::oneshot::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    let hold_runtime = runtime.clone();
    let hold_task = tokio::spawn(async move {
        hold_runtime
            .hub_control(move |_| {
                let _ = entered_tx.send(());
                release_rx.recv().map_err(Into::into)
            })
            .await
    });
    entered_rx.await.unwrap();

    let (status, deleted) = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        request(
            &app,
            Method::POST,
            "/api/pricing/overrides/delete",
            &json_auth,
            r#"{"model":"acme/bg-reprice-v1"}"#,
        ),
    )
    .await
    .expect("POST /api/pricing/overrides/delete must not block on runtime writer");
    assert_eq!(status, StatusCode::OK);
    assert!(deleted["overrides"].as_array().unwrap().is_empty());
    let deleted_generation = pricing.generation();
    assert_ne!(deleted_generation, saved_generation);

    release_tx.send(()).unwrap();
    hold_task.await.unwrap().unwrap();
    wait_for_repricing(&runtime, deleted_generation).await;
    let (status, dashboard) = request(&app, Method::GET, "/api/dashboard?days=0", &auth, "").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(dashboard["totals"]["cost"], 0.0);

    runtime.shutdown().await.unwrap();
}

#[tokio::test]
async fn search_reuses_published_in_memory_snapshot() {
    use codesesh_core::{
        agents::{ParsedSession, parse_codex},
        pricing::Pricing,
        storage::Cache,
    };
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("rollout-search.jsonl");
    std::fs::write(
        &source,
        concat!(
            "{\"timestamp\":\"2026-09-01T10:00:00Z\",\"type\":\"session_meta\",\"payload\":{\"cwd\":\"/fixture\"}}\n",
            "{\"timestamp\":\"2026-09-01T10:00:01Z\",\"type\":\"response_item\",\"payload\":{\"type\":\"message\",\"role\":\"user\",\"content\":[{\"text\":\"Needle in transcript\"}]}}\n"
        ),
    )
    .unwrap();
    let data = parse_codex(&source, &Default::default(), &Pricing::bundled())
        .unwrap()
        .unwrap();
    let reference = data.head.reference.clone();
    let mut sessions = [ParsedSession {
        head: data.head.clone(),
        detail: data,
        source,
    }];
    let db_path = dir.path().join("cache.db");
    let mut external = Cache::open(Some(&db_path)).unwrap();
    external.publish(&mut sessions).unwrap();

    let runtime = Runtime::start(db_path.clone(), vec![], 1).await.unwrap();
    let published = runtime.snapshot();
    assert_eq!(published.len(), 1);

    // Mutate the SQLite title directly outside the runtime writer: read_snapshot must
    // still hand back the exact published in-memory Arc<SessionHead> without re-querying SQLite.
    external
        .connection()
        .execute("UPDATE sessions SET title='Mutated outside runtime'", [])
        .unwrap();
    let ptr_matches = runtime
        .read_snapshot({
            let expected = published[0].clone();
            move |_conn, heads| {
                Ok(heads.len() == 1
                    && Arc::ptr_eq(&heads[0], &expected)
                    && heads[0].title == expected.title)
            }
        })
        .await
        .unwrap();
    assert!(ptr_matches);

    let saved = StateStore::memory().unwrap();
    saved
        .upsert_alias(&reference, "Custom Alias Match")
        .unwrap();
    let state = Arc::new(State::new(
        runtime.clone(),
        codesesh_core::pricing::PricingController::load(dir.path()),
        Some(saved),
        Options {
            token: Some("secret".into()),
            hosts: vec!["127.0.0.1".into()],
            port: 4521,
            tls: false,
            trust_proxy: false,
            public_origin: None,
            loopback_authority: true,
            default_from: None,
            default_to: None,
            default_days: Some(0),
            enabled_agents: vec!["codex".into()],
            cwd: None,
        },
    ));
    let app = router(state);
    let auth = [("authorization", "Bearer secret")];

    // Empty-query browse uses the in-memory snapshot title (not the out-of-band SQLite mutation).
    let (status, recent) = request(&app, Method::GET, "/api/search?q=", &auth, "").await;
    assert_eq!(status, StatusCode::OK);
    let results = recent["results"].as_array().unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0]["session"]["title"], published[0].title);
    assert_eq!(results[0]["session"]["display_title"], "Custom Alias Match");

    // Text FTS search still queries SQLite FTS and resolves alias matches in the same transaction.
    let (status, fts) = request(&app, Method::GET, "/api/search?q=Needle", &auth, "").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(fts["results"].as_array().unwrap().len(), 1);

    let (status, alias_hit) =
        request(&app, Method::GET, "/api/search?q=Custom%20Alias", &auth, "").await;
    assert_eq!(status, StatusCode::OK);
    let alias_results = alias_hit["results"].as_array().unwrap();
    assert_eq!(alias_results.len(), 1);
    assert_eq!(
        alias_results[0]["session"]["title"],
        "Mutated outside runtime"
    );

    runtime.shutdown().await.unwrap();
}

#[tokio::test]
async fn read_only_endpoints_support_weak_etag_304_and_invalidate_on_updates() {
    use axum::http::header;
    use codesesh_core::{
        agents::{ParsedSession, parse_codex},
        pricing::Pricing,
        runtime::{AgentSource, ScanBatch},
    };
    use std::sync::atomic::{AtomicUsize, Ordering};

    async fn raw_request(
        app: &Router,
        method: Method,
        path: &str,
        headers: &[(&str, &str)],
        body: &str,
    ) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
        let mut req = Request::builder()
            .method(method)
            .uri(path)
            .header("host", "localhost:4521");
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        let response = app
            .clone()
            .oneshot(req.body(Body::from(body.to_owned())).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = to_bytes(response.into_body(), 2 * 1024 * 1024)
            .await
            .unwrap()
            .to_vec();
        (status, headers, bytes)
    }

    let dir = tempfile::tempdir().unwrap();
    let first_path = dir.path().join("rollout-etag-1.jsonl");
    let second_path = dir.path().join("rollout-etag-2.jsonl");
    std::fs::write(
        &first_path,
        concat!(
            "{\"timestamp\":\"2026-09-01T10:00:00Z\",\"type\":\"session_meta\",\"payload\":{\"cwd\":\"/fixture\"}}\n",
            "{\"timestamp\":\"2026-09-01T10:00:01Z\",\"type\":\"response_item\",\"payload\":{\"type\":\"message\",\"role\":\"user\",\"content\":[{\"text\":\"First session\"}]}}\n"
        ),
    )
    .unwrap();
    std::fs::write(
        &second_path,
        concat!(
            "{\"timestamp\":\"2026-09-01T11:00:00Z\",\"type\":\"session_meta\",\"payload\":{\"cwd\":\"/fixture-two\"}}\n",
            "{\"timestamp\":\"2026-09-01T11:00:01Z\",\"type\":\"response_item\",\"payload\":{\"type\":\"message\",\"role\":\"user\",\"content\":[{\"text\":\"Second session\"}]}}\n"
        ),
    )
    .unwrap();

    let scan_stage = Arc::new(AtomicUsize::new(1));
    let stage = scan_stage.clone();
    let p1 = first_path.clone();
    let p2 = second_path.clone();
    let source = AgentSource {
        name: "codex".into(),
        roots: Default::default(),
        release_idle: None,
        scan: Arc::new(move |_| {
            let mut sessions = Vec::new();
            let parsed1 = parse_codex(&p1, &Default::default(), &Pricing::bundled())?.unwrap();
            sessions.push(ParsedSession {
                head: parsed1.head.clone(),
                detail: parsed1,
                source: p1.clone(),
            });
            if stage.load(Ordering::Acquire) >= 2 {
                let parsed2 = parse_codex(&p2, &Default::default(), &Pricing::bundled())?.unwrap();
                sessions.push(ParsedSession {
                    head: parsed2.head.clone(),
                    detail: parsed2,
                    source: p2.clone(),
                });
            }
            Ok(ScanBatch {
                source_presence: None,
                sessions,
                removed: vec![],
                checkpoint: None,
                complete: true,
                completion: None,
                on_reject: None,
                pricing: None,
            })
        }),
    };
    let runtime = Runtime::start(dir.path().join("cache.db"), vec![source], 2)
        .await
        .unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while runtime.snapshot().len() != 1 {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();

    let state = Arc::new(State::new(
        runtime.clone(),
        codesesh_core::pricing::PricingController::load(dir.path()),
        Some(StateStore::memory().unwrap()),
        Options {
            token: Some("secret".into()),
            hosts: vec!["127.0.0.1".into()],
            port: 4521,
            tls: false,
            trust_proxy: false,
            public_origin: None,
            loopback_authority: true,
            default_from: None,
            default_to: None,
            default_days: Some(0),
            enabled_agents: vec!["codex".into()],
            cwd: None,
        },
    ));
    let app = router(state);
    let auth = [("authorization", "Bearer secret")];

    let routes = [
        "/api/dashboard?from=2026-09-01&to=2026-09-02&timeZone=UTC",
        "/api/projects?from=2026-09-01&to=2026-09-02",
        "/api/sessions?from=2026-09-01&to=2026-09-02",
        "/api/agents?from=2026-09-01&to=2026-09-02",
    ];
    let mut initial_etags = Vec::new();
    for path in routes {
        let (status, headers, bytes) = raw_request(&app, Method::GET, path, &auth, "").await;
        assert_eq!(status, StatusCode::OK, "{path}");
        assert!(!bytes.is_empty(), "{path}");
        assert_eq!(
            headers
                .get(header::CACHE_CONTROL)
                .and_then(|v| v.to_str().ok()),
            Some("no-cache"),
            "{path}"
        );
        let etag = headers
            .get(header::ETAG)
            .and_then(|v| v.to_str().ok())
            .expect("weak ETag header")
            .to_owned();
        assert!(etag.starts_with("W/\""), "{path}: {etag}");

        let (status_304, headers_304, body_304) = raw_request(
            &app,
            Method::GET,
            path,
            &[("authorization", "Bearer secret"), ("if-none-match", &etag)],
            "",
        )
        .await;
        assert_eq!(status_304, StatusCode::NOT_MODIFIED, "{path}");
        assert!(body_304.is_empty(), "{path}");
        assert_eq!(
            headers_304.get(header::ETAG).and_then(|v| v.to_str().ok()),
            Some(etag.as_str()),
            "{path}"
        );
        assert_eq!(
            headers_304
                .get(header::CACHE_CONTROL)
                .and_then(|v| v.to_str().ok()),
            Some("no-cache"),
            "{path}"
        );
        initial_etags.push(etag);
    }

    // Alias update must invalidate /api/dashboard and /api/sessions ETags.
    let session_id = runtime.snapshot()[0].reference.session_id.clone();
    let (status, _, _) = raw_request(
        &app,
        Method::PUT,
        &format!("/api/session-aliases/codex/{session_id}"),
        &[
            ("authorization", "Bearer secret"),
            ("content-type", "application/json"),
        ],
        r#"{"alias":"Renamed via API"}"#,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    for idx in [0usize, 2usize] {
        let path = routes[idx];
        let (status, headers, body) = raw_request(
            &app,
            Method::GET,
            path,
            &[
                ("authorization", "Bearer secret"),
                ("if-none-match", &initial_etags[idx]),
            ],
            "",
        )
        .await;
        assert_eq!(
            status,
            StatusCode::OK,
            "alias update should invalidate {path}"
        );
        let next_etag = headers
            .get(header::ETAG)
            .and_then(|v| v.to_str().ok())
            .unwrap()
            .to_owned();
        assert_ne!(next_etag, initial_etags[idx], "{path}");
        assert!(String::from_utf8_lossy(&body).contains("Renamed via API"));
        initial_etags[idx] = next_etag;
    }

    // Publishing a second session bumps snapshot & analytics revisions, invalidating all 4 routes.
    scan_stage.store(2, Ordering::Release);
    runtime.refresh_all();
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while runtime.snapshot().len() != 2 {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();

    for (path, old_etag) in routes.iter().zip(&initial_etags) {
        let (status, headers, _) = raw_request(
            &app,
            Method::GET,
            path,
            &[
                ("authorization", "Bearer secret"),
                ("if-none-match", old_etag),
            ],
            "",
        )
        .await;
        assert_eq!(
            status,
            StatusCode::OK,
            "revision bump should invalidate {path}"
        );
        let new_etag = headers
            .get(header::ETAG)
            .and_then(|v| v.to_str().ok())
            .unwrap();
        assert_ne!(new_etag, old_etag.as_str(), "{path}");
    }

    // Revision-pinned paginated responses emit weak ETags on every page and return 304 while unchanged.
    let (status, headers, body) =
        raw_request(&app, Method::GET, "/api/sessions?limit=1", &auth, "").await;
    assert_eq!(status, StatusCode::OK);
    let page: Value = serde_json::from_slice(&body).unwrap();
    let next_cursor = page["nextCursor"].as_str().expect("nextCursor").to_owned();
    let page1_etag = headers
        .get(header::ETAG)
        .and_then(|v| v.to_str().ok())
        .expect("page 1 ETag")
        .to_owned();
    let (status_304, _, body_304) = raw_request(
        &app,
        Method::GET,
        "/api/sessions?limit=1",
        &[
            ("authorization", "Bearer secret"),
            ("if-none-match", &page1_etag),
        ],
        "",
    )
    .await;
    assert_eq!(status_304, StatusCode::NOT_MODIFIED);
    assert!(body_304.is_empty());

    let page2_path = format!("/api/sessions?limit=1&cursor={next_cursor}");
    let (status2, headers2, body2) = raw_request(&app, Method::GET, &page2_path, &auth, "").await;
    assert_eq!(status2, StatusCode::OK);
    let page2: Value = serde_json::from_slice(&body2).unwrap();
    assert_eq!(page2["sessions"].as_array().unwrap().len(), 1);
    let page2_etag = headers2
        .get(header::ETAG)
        .and_then(|v| v.to_str().ok())
        .expect("page 2 ETag")
        .to_owned();
    let (status2_304, _, _) = raw_request(
        &app,
        Method::GET,
        &page2_path,
        &[
            ("authorization", "Bearer secret"),
            ("if-none-match", &page2_etag),
        ],
        "",
    )
    .await;
    assert_eq!(status2_304, StatusCode::NOT_MODIFIED);

    // Mismatched query rejects cursor with 400.
    let (bad_status, _, _) = raw_request(
        &app,
        Method::GET,
        &format!("/api/sessions?limit=1&agent=codex&cursor={next_cursor}"),
        &auth,
        "",
    )
    .await;
    assert_eq!(bad_status, StatusCode::BAD_REQUEST);

    runtime.shutdown().await.unwrap();
}

#[tokio::test]
async fn session_matches_endpoint_returns_ordered_indices_and_isolates_nodes() {
    let (app, runtime, _dir) = app().await;
    let auth = [("authorization", "Bearer secret")];
    runtime
        .hub_control(|cache| {
            let connection = cache.connection();
            for (node, id) in [("local", "s1"), ("worker-a", "s1")] {
                connection.execute(
                    "INSERT INTO sessions(source_node_id,agent_name,session_id,title,directory,project_identity_kind,project_identity_key,project_display_name,time_created,time_updated,activity_time,message_count,total_input_tokens,total_output_tokens,total_cost) VALUES(?,'codex',?,'title','/repo','path','/repo','repo',1,2,2,3,0,0,0)",
                    (node, id),
                )?;
            }
            for (index, body) in [
                (0_i64, "first message"),
                (1_i64, "second with needleToken"),
                (2_i64, "third with 数据库 needleToken"),
            ] {
                connection.execute(
                    "INSERT INTO messages(source_node_id,agent_name,session_id,message_index,message_id,role,time_created,parts_json,content_text) VALUES('local','codex','s1',?,?,'assistant',1,json_array(json_object('type','text','text',?3)),?3)",
                    (index, format!("m{index}"), body),
                )?;
            }
            connection.execute(
                "INSERT INTO messages(source_node_id,agent_name,session_id,message_index,message_id,role,time_created,parts_json,content_text) VALUES('worker-a','codex','s1',0,'r0','assistant',1,json_array(json_object('type','text','text','needleToken remote')),'needleToken remote')",
                [],
            )?;
            Ok(())
        })
        .await
        .unwrap();

    let (status, body) = request(
        &app,
        Method::GET,
        "/api/sessions/codex/s1/matches?q=needletoken",
        &auth,
        "",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, serde_json::json!({ "messageIndices": [1, 2] }));

    let (status, body) = request(
        &app,
        Method::GET,
        "/api/sessions/codex/s1/matches?q=%E6%95%B0%E6%8D%AE%E5%BA%93",
        &auth,
        "",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, serde_json::json!({ "messageIndices": [2] }));

    let (status, body) = request(
        &app,
        Method::GET,
        "/api/sessions/nodes/worker-a/codex/s1/matches?q=needletoken",
        &auth,
        "",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, serde_json::json!({ "messageIndices": [0] }));

    let (status, _) = request(
        &app,
        Method::GET,
        "/api/sessions/codex/missing/matches?q=needletoken",
        &auth,
        "",
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    runtime.shutdown().await.unwrap();
}

#[tokio::test]
async fn pricing_unmatched_supports_weak_etag_304_and_invalidates_on_override_and_revision() {
    use axum::http::header;

    async fn raw_get(
        app: &Router,
        path: &str,
        headers: &[(&str, &str)],
    ) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
        let mut req = Request::builder()
            .method(Method::GET)
            .uri(path)
            .header("host", "localhost:4521");
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        let response = app
            .clone()
            .oneshot(req.body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = to_bytes(response.into_body(), 2 * 1024 * 1024)
            .await
            .unwrap()
            .to_vec();
        (status, headers, bytes)
    }

    let auth = [("authorization", "Bearer secret")];
    let json_auth = [
        ("authorization", "Bearer secret"),
        ("content-type", "application/json"),
    ];
    let (app, runtime, pricing, _dir) = pricing_app(
        &[("000000000031", "acme/etag-unmatched-v1", 1_000_000, 500_000)],
        Some(StateStore::memory().unwrap()),
        true,
    )
    .await;

    let path = "/api/pricing/unmatched?days=0";
    let (status, headers, body) = raw_get(&app, path, &auth).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers
            .get(header::CACHE_CONTROL)
            .and_then(|v| v.to_str().ok()),
        Some("no-cache")
    );
    let initial_etag = headers
        .get(header::ETAG)
        .and_then(|v| v.to_str().ok())
        .expect("weak ETag header")
        .to_owned();
    assert!(initial_etag.starts_with("W/\""));
    let parsed: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        parsed["unmatchedModels"][0]["modelKey"],
        "acme/etag-unmatched-v1"
    );

    // Matching If-None-Match returns 304 Not Modified with empty body.
    let (status_304, headers_304, body_304) = raw_get(
        &app,
        path,
        &[
            ("authorization", "Bearer secret"),
            ("if-none-match", &initial_etag),
        ],
    )
    .await;
    assert_eq!(status_304, StatusCode::NOT_MODIFIED);
    assert!(body_304.is_empty());
    assert_eq!(
        headers_304.get(header::ETAG).and_then(|v| v.to_str().ok()),
        Some(initial_etag.as_str())
    );
    assert_eq!(
        headers_304
            .get(header::CACHE_CONTROL)
            .and_then(|v| v.to_str().ok()),
        Some("no-cache")
    );

    // Saving a pricing override bumps pricing generation and invalidates the ETag immediately.
    let (status, _) = request(
        &app,
        Method::PUT,
        "/api/pricing/overrides",
        &json_auth,
        r#"{"model":"acme/etag-unmatched-v1","kind":"manual","rates":{"input":1.0,"output":2.0,"cacheRead":0.0,"cacheWrite":0.0}}"#,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status_after_override, headers_after_override, body_after_override) = raw_get(
        &app,
        path,
        &[
            ("authorization", "Bearer secret"),
            ("if-none-match", &initial_etag),
        ],
    )
    .await;
    assert_eq!(status_after_override, StatusCode::OK);
    let override_etag = headers_after_override
        .get(header::ETAG)
        .and_then(|v| v.to_str().ok())
        .unwrap()
        .to_owned();
    assert_ne!(override_etag, initial_etag);
    let parsed: Value = serde_json::from_slice(&body_after_override).unwrap();
    assert!(parsed["unmatchedModels"].as_array().unwrap().is_empty());

    wait_for_repricing(&runtime, pricing.generation()).await;
    // After repricing bumps analytics_revision, obtain the settled ETag and verify 304.
    let (status, headers, _) = raw_get(&app, path, &auth).await;
    assert_eq!(status, StatusCode::OK);
    let settled_etag = headers
        .get(header::ETAG)
        .and_then(|v| v.to_str().ok())
        .unwrap()
        .to_owned();
    let (status_304, _, _) = raw_get(
        &app,
        path,
        &[
            ("authorization", "Bearer secret"),
            ("if-none-match", &settled_etag),
        ],
    )
    .await;
    assert_eq!(status_304, StatusCode::NOT_MODIFIED);

    // Uploading a new session with another unmatched model bumps analytics_revision and invalidates ETag.
    let worker_dir = tempfile::tempdir().unwrap();
    let (mut worker, grant) = pair_test_worker(&app, worker_dir.path(), "Worker ETag").await;
    let now = chrono::Utc::now().timestamp_millis();
    let mut batch = codesesh_core::runtime::ScanBatch {
        source_presence: None,
        sessions: vec![codex_fixture_session(
            worker_dir.path(),
            "000000000032",
            "acme/etag-unmatched-v2",
            500_000,
            250_000,
            now - 5_000,
            &codesesh_core::pricing::Pricing::bundled(),
        )],
        removed: Vec::new(),
        checkpoint: None,
        complete: true,
        completion: None,
        on_reject: None,
        pricing: None,
    };
    worker.save_batch("codex", &mut batch).unwrap();
    while let Some(pending) = worker.next_upload().unwrap() {
        let upload = codesesh_core::sync::Upload {
            epoch: grant.epoch.clone(),
            stream_id: worker.stream_id().unwrap(),
            sequence: pending.sequence,
            payload_version: pending.payload_version,
            digest: pending.digest,
            operation: pending.operation,
        };
        let receipt = runtime
            .receive_upload(
                grant.credential.clone(),
                upload,
                pricing.snapshot().unwrap(),
            )
            .await
            .unwrap();
        worker
            .acknowledge(&receipt.stream_id, receipt.sequence, &receipt.digest)
            .unwrap();
    }

    let (status_after_upload, headers_after_upload, body_after_upload) = raw_get(
        &app,
        path,
        &[
            ("authorization", "Bearer secret"),
            ("if-none-match", &settled_etag),
        ],
    )
    .await;
    assert_eq!(status_after_upload, StatusCode::OK);
    let upload_etag = headers_after_upload
        .get(header::ETAG)
        .and_then(|v| v.to_str().ok())
        .unwrap();
    assert_ne!(upload_etag, settled_etag.as_str());
    let parsed: Value = serde_json::from_slice(&body_after_upload).unwrap();
    assert_eq!(
        parsed["unmatchedModels"][0]["modelKey"],
        "acme/etag-unmatched-v2"
    );

    runtime.shutdown().await.unwrap();
}

async fn raw_http(
    app: &Router,
    method: Method,
    path: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    let mut req = Request::builder()
        .method(method)
        .uri(path)
        .header("host", "localhost:4521");
    for (k, v) in headers {
        req = req.header(*k, *v);
    }
    let response = app
        .clone()
        .oneshot(req.body(Body::from(body.to_owned())).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = to_bytes(response.into_body(), 2 * 1024 * 1024)
        .await
        .unwrap()
        .to_vec();
    (status, headers, bytes)
}

#[tokio::test]
async fn session_cursor_rejects_foreign_process_and_survives_mid_pagination_scan() {
    use codesesh_core::{
        agents::{ParsedSession, parse_codex},
        pricing::Pricing,
        runtime::{AgentSource, ScanBatch},
    };
    use std::sync::atomic::{AtomicUsize, Ordering};

    let dir = tempfile::tempdir().unwrap();
    let mut paths = Vec::new();
    for (idx, ts) in [(1, "10:00"), (2, "11:00"), (3, "12:00")] {
        let path = dir.path().join(format!("rollout-cursor-{idx}.jsonl"));
        std::fs::write(
            &path,
            format!(
                "{{\"timestamp\":\"2026-09-01T{ts}:00Z\",\"type\":\"session_meta\",\"payload\":{{\"cwd\":\"/fixture-{idx}\"}}}}\n\
                 {{\"timestamp\":\"2026-09-01T{ts}:01Z\",\"type\":\"response_item\",\"payload\":{{\"type\":\"message\",\"role\":\"user\",\"content\":[{{\"text\":\"Session {idx}\"}}]}}}}\n"
            ),
        )
        .unwrap();
        paths.push(path);
    }

    let scan_stage = Arc::new(AtomicUsize::new(2));
    let stage = scan_stage.clone();
    let scan_paths = paths.clone();
    let source = AgentSource {
        name: "codex".into(),
        roots: Default::default(),
        release_idle: None,
        scan: Arc::new(move |_| {
            let count = stage.load(Ordering::Acquire);
            let mut sessions = Vec::new();
            for path in scan_paths.iter().take(count) {
                let parsed = parse_codex(path, &Default::default(), &Pricing::bundled())?.unwrap();
                sessions.push(ParsedSession {
                    head: parsed.head.clone(),
                    detail: parsed,
                    source: path.clone(),
                });
            }
            Ok(ScanBatch {
                source_presence: None,
                sessions,
                removed: vec![],
                checkpoint: None,
                complete: true,
                completion: None,
                on_reject: None,
                pricing: None,
            })
        }),
    };

    let db_path = dir.path().join("cache.db");
    let runtime1 = Runtime::start(db_path.clone(), vec![source], 2)
        .await
        .unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while runtime1.snapshot().len() != 2 {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();

    let options = Options {
        token: Some("secret".into()),
        hosts: vec!["127.0.0.1".into()],
        port: 4521,
        tls: false,
        trust_proxy: false,
        public_origin: None,
        loopback_authority: true,
        default_from: None,
        default_to: None,
        default_days: Some(0),
        enabled_agents: vec!["codex".into()],
        cwd: None,
    };
    let app1 = router(Arc::new(State::new(
        runtime1.clone(),
        codesesh_core::pricing::PricingController::load(dir.path()),
        Some(StateStore::memory().unwrap()),
        options.clone(),
    )));
    let auth = [("authorization", "Bearer secret")];

    let (status1, _, body1) =
        raw_http(&app1, Method::GET, "/api/sessions?limit=1", &auth, "").await;
    assert_eq!(status1, StatusCode::OK);
    let page1: Value = serde_json::from_slice(&body1).unwrap();
    let page1_id = page1["sessions"][0]["reference"]["sessionId"]
        .as_str()
        .unwrap()
        .to_owned();
    let next_cursor = page1["nextCursor"].as_str().expect("nextCursor").to_owned();

    // Background scan publishes a 3rd newer session mid-pagination; existing cursor must finish cleanly.
    scan_stage.store(3, Ordering::Release);
    runtime1.refresh_all();
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while runtime1.snapshot().len() != 3 {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();

    let page2_path = format!("/api/sessions?limit=1&cursor={next_cursor}");
    let (status2, _, body2) = raw_http(&app1, Method::GET, &page2_path, &auth, "").await;
    assert_eq!(status2, StatusCode::OK);
    let page2: Value = serde_json::from_slice(&body2).unwrap();
    let page2_id = page2["sessions"][0]["reference"]["sessionId"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_ne!(page2_id, page1_id);
    assert!(page2["nextCursor"].is_null());

    runtime1.shutdown().await.unwrap();

    // A restarted process (new etag_namespace) whose revision counter resets must reject the old cursor.
    let runtime2 = Runtime::start(db_path, vec![], 2).await.unwrap();
    let app2 = router(Arc::new(State::new(
        runtime2.clone(),
        codesesh_core::pricing::PricingController::load(dir.path()),
        Some(StateStore::memory().unwrap()),
        options,
    )));
    let (status_foreign, _, _) = raw_http(&app2, Method::GET, &page2_path, &auth, "").await;
    assert_eq!(status_foreign, StatusCode::CONFLICT);

    runtime2.shutdown().await.unwrap();
}

#[tokio::test]
async fn html_and_static_assets_emit_per_encoding_strong_etags_vary_and_head_length() {
    use axum::http::header;

    // Unauthenticated server uses PrebuiltHtml for `/` and EmbeddedAsset for `/assets/*`.
    let (app, runtime, _dir) = app_options(false, None).await;

    let (status_raw, headers_raw, body_raw) = raw_http(&app, Method::GET, "/", &[], "").await;
    if status_raw == StatusCode::NOT_FOUND {
        runtime.shutdown().await.unwrap();
        return;
    }
    assert_eq!(status_raw, StatusCode::OK);
    let etag_raw = headers_raw
        .get(header::ETAG)
        .and_then(|v| v.to_str().ok())
        .expect("raw html etag")
        .to_owned();
    assert!(etag_raw.starts_with('"'));

    let (status_gz, headers_gz, body_gz) =
        raw_http(&app, Method::GET, "/", &[("accept-encoding", "gzip")], "").await;
    assert_eq!(status_gz, StatusCode::OK);
    assert_eq!(
        headers_gz
            .get(header::CONTENT_ENCODING)
            .and_then(|v| v.to_str().ok()),
        Some("gzip")
    );
    let etag_gz = headers_gz
        .get(header::ETAG)
        .and_then(|v| v.to_str().ok())
        .expect("gzip html etag")
        .to_owned();
    assert!(etag_gz.starts_with('"'));
    assert_ne!(etag_raw, etag_gz);
    assert_eq!(
        headers_gz.get(header::VARY).and_then(|v| v.to_str().ok()),
        Some("Accept-Encoding")
    );

    // 304 must include Vary: Accept-Encoding and match only the negotiated encoding's ETag.
    let (status_304, headers_304, body_304) = raw_http(
        &app,
        Method::GET,
        "/",
        &[("accept-encoding", "gzip"), ("if-none-match", &etag_gz)],
        "",
    )
    .await;
    assert_eq!(status_304, StatusCode::NOT_MODIFIED);
    assert!(body_304.is_empty());
    assert_eq!(
        headers_304.get(header::VARY).and_then(|v| v.to_str().ok()),
        Some("Accept-Encoding")
    );
    let (status_mismatch, _, _) = raw_http(
        &app,
        Method::GET,
        "/",
        &[("accept-encoding", "gzip"), ("if-none-match", &etag_raw)],
        "",
    )
    .await;
    assert_eq!(status_mismatch, StatusCode::OK);

    // HEAD with Accept-Encoding: gzip must report the compressed byte length and gzip ETag.
    let (status_head, headers_head, body_head) =
        raw_http(&app, Method::HEAD, "/", &[("accept-encoding", "gzip")], "").await;
    assert_eq!(status_head, StatusCode::OK);
    assert!(body_head.is_empty());
    assert_eq!(
        headers_head.get(header::ETAG).and_then(|v| v.to_str().ok()),
        Some(etag_gz.as_str())
    );
    assert_eq!(
        headers_head
            .get(header::CONTENT_ENCODING)
            .and_then(|v| v.to_str().ok()),
        Some("gzip")
    );
    assert_eq!(
        headers_head
            .get(header::CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok()),
        Some(body_gz.len().to_string().as_str())
    );

    // Wildcard Accept-Encoding (*;q=1, identity;q=0) must negotiate a precompressed variant across GET, HEAD, and 304.
    let (status_wild, headers_wild, body_wild) = raw_http(
        &app,
        Method::GET,
        "/",
        &[("accept-encoding", "*;q=1, identity;q=0")],
        "",
    )
    .await;
    assert_eq!(status_wild, StatusCode::OK);
    assert!(
        matches!(
            headers_wild
                .get(header::CONTENT_ENCODING)
                .and_then(|v| v.to_str().ok()),
            Some("zstd" | "gzip")
        ),
        "wildcard Accept-Encoding should select precompressed HTML"
    );
    let etag_wild = headers_wild
        .get(header::ETAG)
        .and_then(|v| v.to_str().ok())
        .expect("wildcard html etag")
        .to_owned();
    assert_ne!(etag_wild, etag_raw);
    let (status_wild_head, headers_wild_head, _) = raw_http(
        &app,
        Method::HEAD,
        "/",
        &[("accept-encoding", "*;q=1, identity;q=0")],
        "",
    )
    .await;
    assert_eq!(status_wild_head, StatusCode::OK);
    assert_eq!(
        headers_wild_head
            .get(header::CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok()),
        Some(body_wild.len().to_string().as_str())
    );
    assert_eq!(
        headers_wild_head
            .get(header::ETAG)
            .and_then(|v| v.to_str().ok()),
        Some(etag_wild.as_str())
    );

    // Non-precompressed Accept-Encoding (e.g. deflate on HTML) must stay identity across GET, HEAD, and 304.
    let (status_deflate, headers_deflate, body_deflate) = raw_http(
        &app,
        Method::GET,
        "/",
        &[("accept-encoding", "deflate")],
        "",
    )
    .await;
    assert_eq!(status_deflate, StatusCode::OK);
    assert!(headers_deflate.get(header::CONTENT_ENCODING).is_none());
    assert_eq!(
        headers_deflate
            .get(header::ETAG)
            .and_then(|v| v.to_str().ok()),
        Some(etag_raw.as_str())
    );
    let (status_deflate_head, headers_deflate_head, body_deflate_head) = raw_http(
        &app,
        Method::HEAD,
        "/",
        &[("accept-encoding", "deflate")],
        "",
    )
    .await;
    assert_eq!(status_deflate_head, StatusCode::OK);
    assert!(body_deflate_head.is_empty());
    assert!(headers_deflate_head.get(header::CONTENT_ENCODING).is_none());
    assert_eq!(
        headers_deflate_head
            .get(header::CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok()),
        Some(body_deflate.len().to_string().as_str())
    );

    // Also verify a real static JS asset from the built bundle.
    let html_str = String::from_utf8_lossy(&body_raw);
    if let Some(start) = html_str.find("/assets/") {
        let rest = &html_str[start..];
        let end = rest.find('"').unwrap_or(rest.len());
        let asset_path = &rest[..end];
        let (a_raw_status, a_raw_headers, a_raw_body) =
            raw_http(&app, Method::GET, asset_path, &[], "").await;
        assert_eq!(a_raw_status, StatusCode::OK);
        let a_etag_raw = a_raw_headers
            .get(header::ETAG)
            .and_then(|v| v.to_str().ok())
            .expect("asset raw etag")
            .to_owned();

        // zstd-only on static JS (no precompressed zstd variant) stays identity across GET and HEAD.
        let (a_zstd_status, a_zstd_headers, a_zstd_body) = raw_http(
            &app,
            Method::GET,
            asset_path,
            &[("accept-encoding", "zstd")],
            "",
        )
        .await;
        assert_eq!(a_zstd_status, StatusCode::OK);
        assert!(a_zstd_headers.get(header::CONTENT_ENCODING).is_none());
        assert_eq!(a_zstd_body.len(), a_raw_body.len());
        let (a_zstd_head_status, a_zstd_head_headers, _) = raw_http(
            &app,
            Method::HEAD,
            asset_path,
            &[("accept-encoding", "zstd")],
            "",
        )
        .await;
        assert_eq!(a_zstd_head_status, StatusCode::OK);
        assert!(a_zstd_head_headers.get(header::CONTENT_ENCODING).is_none());
        assert_eq!(
            a_zstd_head_headers
                .get(header::CONTENT_LENGTH)
                .and_then(|v| v.to_str().ok()),
            Some(a_zstd_body.len().to_string().as_str())
        );

        let (a_gz_status, a_gz_headers, a_gz_body) = raw_http(
            &app,
            Method::GET,
            asset_path,
            &[("accept-encoding", "gzip")],
            "",
        )
        .await;
        assert_eq!(a_gz_status, StatusCode::OK);
        let a_etag_gz = a_gz_headers
            .get(header::ETAG)
            .and_then(|v| v.to_str().ok())
            .expect("asset gzip etag")
            .to_owned();
        if a_gz_headers.get(header::CONTENT_ENCODING).is_some() {
            assert_ne!(a_etag_raw, a_etag_gz);
            let (a_304_status, a_304_headers, _) = raw_http(
                &app,
                Method::GET,
                asset_path,
                &[("accept-encoding", "gzip"), ("if-none-match", &a_etag_gz)],
                "",
            )
            .await;
            assert_eq!(a_304_status, StatusCode::NOT_MODIFIED);
            assert_eq!(
                a_304_headers
                    .get(header::VARY)
                    .and_then(|v| v.to_str().ok()),
                Some("Accept-Encoding")
            );
            let (a_head_status, a_head_headers, a_head_body) = raw_http(
                &app,
                Method::HEAD,
                asset_path,
                &[("accept-encoding", "gzip")],
                "",
            )
            .await;
            assert_eq!(a_head_status, StatusCode::OK);
            assert!(a_head_body.is_empty());
            assert_eq!(
                a_head_headers
                    .get(header::CONTENT_LENGTH)
                    .and_then(|v| v.to_str().ok()),
                Some(a_gz_body.len().to_string().as_str())
            );
            assert_eq!(
                a_head_headers
                    .get(header::ETAG)
                    .and_then(|v| v.to_str().ok()),
                Some(a_etag_gz.as_str())
            );
        }
    }

    runtime.shutdown().await.unwrap();
}

#[tokio::test]
async fn not_modified_snapshot_endpoints_include_revision_header() {
    let (app, runtime, _dir) = app().await;
    let auth = [("authorization", "Bearer secret")];
    let expected_revision = runtime.snapshot_view().revision.to_string();

    for path in [
        "/api/agents",
        "/api/projects?days=0",
        "/api/dashboard?days=0",
        "/api/sessions?limit=50",
    ] {
        let (status, headers, _) = raw_http(&app, Method::GET, path, &auth, "").await;
        assert_eq!(status, StatusCode::OK, "GET {path} should return 200");
        assert_eq!(
            headers
                .get("x-codesesh-revision")
                .and_then(|v| v.to_str().ok()),
            Some(expected_revision.as_str()),
            "GET {path} 200 missing x-codesesh-revision"
        );
        let etag = headers
            .get(axum::http::header::ETAG)
            .and_then(|v| v.to_str().ok())
            .expect("etag header")
            .to_owned();

        let (status_304, headers_304, body_304) = raw_http(
            &app,
            Method::GET,
            path,
            &[("authorization", "Bearer secret"), ("if-none-match", &etag)],
            "",
        )
        .await;
        assert_eq!(
            status_304,
            StatusCode::NOT_MODIFIED,
            "GET {path} with matching ETag should return 304"
        );
        assert!(body_304.is_empty());
        assert_eq!(
            headers_304
                .get("x-codesesh-revision")
                .and_then(|v| v.to_str().ok()),
            Some(expected_revision.as_str()),
            "GET {path} 304 missing x-codesesh-revision"
        );
    }

    runtime.shutdown().await.unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn state_store_reads_do_not_stall_tokio_worker_while_saved_mutex_is_held() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = codesesh_core::runtime::Runtime::start(dir.path().join("cache.db"), vec![], 1)
        .await
        .unwrap();
    let options = Options {
        token: Some("secret".into()),
        hosts: vec!["127.0.0.1".into()],
        port: 4521,
        tls: false,
        trust_proxy: false,
        public_origin: None,
        loopback_authority: true,
        default_from: None,
        default_to: None,
        default_days: Some(0),
        enabled_agents: vec!["codex".into()],
        cwd: None,
    };
    let state = Arc::new(State::new(
        runtime.clone(),
        codesesh_core::pricing::PricingController::load(dir.path()),
        Some(StateStore::memory().unwrap()),
        options,
    ));
    let app = router(Arc::clone(&state));
    let reference = SessionReference {
        source_node_id: codesesh_core::model::LOCAL_SOURCE_NODE_ID.into(),
        agent_name: "codex".into(),
        session_id: "concurrency-test".into(),
    };

    let (locked_tx, locked_rx) = tokio::sync::oneshot::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    let holder_saved = Arc::clone(&state.saved);
    let holder_ref = reference.clone();
    let holder = std::thread::spawn(move || {
        let guard = holder_saved.lock().unwrap();
        let _ = locked_tx.send(());
        release_rx.recv().unwrap();
        guard
            .as_ref()
            .unwrap()
            .upsert_alias(&holder_ref, "After unlock")
            .unwrap();
    });

    locked_rx.await.unwrap();

    let aliases_task = {
        let state = Arc::clone(&state);
        tokio::spawn(async move { state.aliases_with_fingerprint().await })
    };
    let stamp_task = {
        let state = Arc::clone(&state);
        tokio::spawn(async move { state.state_change_stamp().await })
    };
    let combined_task = {
        let state = Arc::clone(&state);
        tokio::spawn(async move { state.state_stamp_and_aliases().await })
    };

    // Yield so the spawned tasks enter spawn_blocking and contend on `state.saved`.
    for _ in 0..4 {
        tokio::task::yield_now().await;
    }

    // While `state.saved` is still held on the background OS thread, unrelated async work
    // on this single-threaded runtime must continue making progress.
    let (unrelated_status, _) = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        request(
            &app,
            Method::GET,
            "/api/config",
            &[("authorization", "Bearer secret")],
            "",
        ),
    )
    .await
    .expect("unrelated async task stalled while state.saved was held");
    assert_eq!(unrelated_status, StatusCode::OK);
    assert!(!aliases_task.is_finished());
    assert!(!stamp_task.is_finished());
    assert!(!combined_task.is_finished());

    release_tx.send(()).unwrap();
    holder.join().unwrap();

    let (aliases, fp) = tokio::time::timeout(std::time::Duration::from_secs(2), aliases_task)
        .await
        .expect("aliases_with_fingerprint timed out after unlock")
        .unwrap();
    let stamp = tokio::time::timeout(std::time::Duration::from_secs(2), stamp_task)
        .await
        .expect("state_change_stamp timed out after unlock")
        .unwrap();
    let (combined_stamp, (combined_aliases, combined_fp)) =
        tokio::time::timeout(std::time::Duration::from_secs(2), combined_task)
            .await
            .expect("state_stamp_and_aliases timed out after unlock")
            .unwrap();

    assert_eq!(
        aliases.get(&reference).map(String::as_str),
        Some("After unlock")
    );
    assert!(!fp.is_empty());
    assert!(stamp.is_some());
    assert_eq!(combined_stamp, stamp);
    assert_eq!(combined_aliases.get(&reference), aliases.get(&reference));
    assert_eq!(combined_fp, fp);

    runtime.shutdown().await.unwrap();
}

#[tokio::test]
async fn state_store_read_fallbacks_when_unavailable_or_poisoned() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = codesesh_core::runtime::Runtime::start(dir.path().join("cache.db"), vec![], 1)
        .await
        .unwrap();
    let options = Options {
        token: Some("secret".into()),
        hosts: vec!["127.0.0.1".into()],
        port: 4521,
        tls: false,
        trust_proxy: false,
        public_origin: None,
        loopback_authority: true,
        default_from: None,
        default_to: None,
        default_days: Some(0),
        enabled_agents: vec!["codex".into()],
        cwd: None,
    };

    // Case 1: saved is None
    let state_none = Arc::new(State::new(
        runtime.clone(),
        codesesh_core::pricing::PricingController::load(dir.path()),
        None,
        options.clone(),
    ));
    let (aliases, fp) = state_none.aliases_with_fingerprint().await;
    assert!(aliases.is_empty());
    assert!(fp.is_empty());
    assert_eq!(state_none.state_change_stamp().await, None);
    let (stamp, (combined_aliases, combined_fp)) = state_none.state_stamp_and_aliases().await;
    assert_eq!(stamp, None);
    assert!(combined_aliases.is_empty());
    assert!(combined_fp.is_empty());

    // Case 2: saved mutex is poisoned
    let state_poisoned = Arc::new(State::new(
        runtime.clone(),
        codesesh_core::pricing::PricingController::load(dir.path()),
        Some(StateStore::memory().unwrap()),
        options,
    ));
    let poison_saved = Arc::clone(&state_poisoned.saved);
    let _ = std::thread::spawn(move || {
        let _guard = poison_saved.lock().unwrap();
        panic!("intentional poison for fallback test");
    })
    .join();
    let (aliases, fp) = state_poisoned.aliases_with_fingerprint().await;
    assert!(aliases.is_empty());
    assert!(fp.is_empty());
    assert_eq!(state_poisoned.state_change_stamp().await, None);
    let (stamp, (combined_aliases, combined_fp)) = state_poisoned.state_stamp_and_aliases().await;
    assert_eq!(stamp, None);
    assert!(combined_aliases.is_empty());
    assert!(combined_fp.is_empty());

    runtime.shutdown().await.unwrap();
}

async fn request_raw(
    app: &Router,
    method: Method,
    path: &str,
    headers: &[(&str, &str)],
) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    let mut req = Request::builder()
        .method(method)
        .uri(path)
        .header("host", "localhost:4521");
    for (k, v) in headers {
        req = req.header(*k, *v);
    }
    let response = app
        .clone()
        .oneshot(req.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let resp_headers = response.headers().clone();
    let bytes = to_bytes(response.into_body(), 8 * 1024 * 1024)
        .await
        .unwrap();
    (status, resp_headers, bytes.to_vec())
}

#[tokio::test]
async fn export_enforces_auth_and_validates_query_params() {
    let (app, runtime, _dir) = app().await;
    let auth = [("authorization", "Bearer secret")];

    // Missing token -> 401
    let (status, _, _) = request_raw(
        &app,
        Method::GET,
        "/api/export?dataset=sessions&format=csv",
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Invalid format -> 400
    let (status, _, _) = request_raw(
        &app,
        Method::GET,
        "/api/export?dataset=sessions&format=xml",
        &auth,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Invalid dataset -> 400
    let (status, _, _) = request_raw(
        &app,
        Method::GET,
        "/api/export?dataset=unknown&format=csv",
        &auth,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    runtime.shutdown().await.unwrap();
}

#[tokio::test]
async fn export_sessions_and_dashboard_match_filters_and_neutralize_csv_formulas() {
    use codesesh_core::{
        agents::{ParsedSession, parse_codex},
        pricing::Pricing,
        storage::Cache,
    };
    let dir = tempfile::tempdir().unwrap();
    let mut sessions = Vec::new();
    for (idx, (node, title, cost)) in [
        ("local", "=SUM(A1:A2), \"quoted\"", 2.5),
        ("worker-a", "Remote session +1", 4.0),
    ]
    .into_iter()
    .enumerate()
    {
        let source = dir.path().join(format!("rollout-{idx}.jsonl"));
        std::fs::write(
            &source,
            format!(
                concat!(
                    "{{\"timestamp\":\"2026-09-01T10:00:00Z\",\"type\":\"session_meta\",\"payload\":{{\"cwd\":\"/fixture/app\"}}}}\n",
                    "{{\"timestamp\":\"2026-09-01T10:00:01Z\",\"type\":\"response_item\",\"payload\":{{\"type\":\"message\",\"role\":\"user\",\"content\":[{{\"text\":\"{title}\"}}]}}}}\n"
                ),
                title = title.replace('"', "\\\"")
            ),
        )
        .unwrap();
        let mut data = parse_codex(&source, &Default::default(), &Pricing::bundled())
            .unwrap()
            .unwrap();
        data.head.reference.source_node_id = node.into();
        data.head.reference.session_id = format!("sess-{idx}");
        data.head.title = title.into();
        data.head.stats.total_cost = cost;
        data.head.stats.total_input_tokens = 100.0;
        data.head.stats.total_output_tokens = 50.0;
        data.head.stats.total_tokens = Some(150.0);
        sessions.push(ParsedSession {
            head: data.head.clone(),
            detail: data,
            source,
        });
    }

    let db_path = dir.path().join("cache.db");
    let mut external = Cache::open(Some(&db_path)).unwrap();
    external.publish(&mut sessions).unwrap();
    let runtime = Runtime::start(db_path, vec![], 1).await.unwrap();
    runtime
        .hub_control(|cache| cache.initialize_hub("fixture-hub"))
        .await
        .unwrap();

    let state = Arc::new(
        State::new(
            runtime.clone(),
            codesesh_core::pricing::PricingController::load(dir.path()),
            Some(StateStore::memory().unwrap()),
            Options {
                token: Some("secret".into()),
                hosts: vec!["127.0.0.1".into()],
                port: 4521,
                tls: false,
                trust_proxy: false,
                public_origin: None,
                loopback_authority: true,
                default_from: None,
                default_to: None,
                default_days: Some(0),
                enabled_agents: vec!["codex".into()],
                cwd: None,
            },
        )
        .with_hub(),
    );
    let app = router(state);
    let auth = [("authorization", "Bearer secret")];

    // 1. Sessions CSV export (all nodes) verifies headers and RFC 4180 + formula neutralization
    let (status, headers, bytes) = request_raw(
        &app,
        Method::GET,
        "/api/export?dataset=sessions&format=csv",
        &auth,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["content-type"], "text/csv; charset=utf-8");
    let disposition = headers["content-disposition"].to_str().unwrap();
    assert!(disposition.starts_with("attachment; filename=\"codesesh-sessions-"));
    assert!(disposition.ends_with(".csv\""));
    let csv = String::from_utf8(bytes).unwrap();
    assert!(csv.contains("\"'=SUM(A1:A2), \"\"quoted\"\"\""));
    assert_eq!(csv.lines().count(), 3); // header + 2 rows

    // 2. Sessions JSON export scoped to Hub worker-a
    let (status, headers, bytes) = request_raw(
        &app,
        Method::GET,
        "/api/export?dataset=sessions&format=json&sourceNodeId=worker-a",
        &auth,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["content-type"], "application/json; charset=utf-8");
    let json_body: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json_body["dataset"], "sessions");
    assert_eq!(json_body["count"], 1);
    assert_eq!(json_body["sessions"][0]["sourceNodeId"], "worker-a");
    assert_eq!(json_body["sessions"][0]["sessionId"], "sess-1");

    // 3. Dashboard JSON export matches /api/dashboard for the same scope
    let (dash_status, dash_body) = request(
        &app,
        Method::GET,
        "/api/dashboard?days=0&sourceNodeId=worker-a&timeZone=UTC",
        &auth,
        "",
    )
    .await;
    assert_eq!(dash_status, StatusCode::OK);
    let (exp_status, exp_headers, exp_bytes) = request_raw(
        &app,
        Method::GET,
        "/api/export?dataset=dashboard&format=json&days=0&sourceNodeId=worker-a&tz=UTC",
        &auth,
    )
    .await;
    assert_eq!(exp_status, StatusCode::OK);
    assert!(
        exp_headers["content-disposition"]
            .to_str()
            .unwrap()
            .contains("codesesh-dashboard-")
    );
    let exp_dash: Value = serde_json::from_slice(&exp_bytes).unwrap();
    assert_eq!(
        exp_dash["totals"]["sessions"],
        dash_body["totals"]["sessions"]
    );
    assert_eq!(exp_dash["totals"]["tokens"], dash_body["totals"]["tokens"]);
    assert_eq!(exp_dash["totals"]["cost"], dash_body["totals"]["cost"]);

    // 4. Dashboard CSV export contains summary, daily_activity, and per_agent rows
    let (csv_status, _, csv_bytes) = request_raw(
        &app,
        Method::GET,
        "/api/export?dataset=dashboard&format=csv&days=0&tz=UTC",
        &auth,
    )
    .await;
    assert_eq!(csv_status, StatusCode::OK);
    let dash_csv = String::from_utf8(csv_bytes).unwrap();
    assert!(dash_csv.starts_with("section,key,label,date,sessions,messages,tokens"));
    assert!(dash_csv.contains("summary,totals,Totals,"));
    assert!(dash_csv.contains("daily_activity,"));
    assert!(dash_csv.contains("per_agent,codex,"));

    runtime.shutdown().await.unwrap();
}

#[tokio::test]
async fn export_search_bypasses_100_row_cap_with_query_and_cost_filter() {
    use codesesh_core::{
        agents::{ParsedSession, parse_codex},
        pricing::Pricing,
        storage::Cache,
    };
    let dir = tempfile::tempdir().unwrap();
    let mut sessions = Vec::with_capacity(125);
    for idx in 0..125usize {
        let source = dir.path().join(format!("rollout-bulk-{idx}.jsonl"));
        std::fs::write(
            &source,
            format!(
                concat!(
                    "{{\"timestamp\":\"2026-09-01T10:00:00Z\",\"type\":\"session_meta\",\"payload\":{{\"cwd\":\"/fixture/bulk\"}}}}\n",
                    "{{\"timestamp\":\"2026-09-01T10:00:01Z\",\"type\":\"response_item\",\"payload\":{{\"type\":\"message\",\"role\":\"user\",\"content\":[{{\"text\":\"Needle export batch item {idx}\"}}]}}}}\n"
                ),
                idx = idx,
            ),
        )
        .unwrap();
        let mut data = parse_codex(&source, &Default::default(), &Pricing::bundled())
            .unwrap()
            .unwrap();
        data.head.reference.session_id = format!("bulk-{idx:03}");
        data.head.title = format!("Needle export batch item {idx}");
        // 115 sessions have cost >= 2.0; 10 sessions have cost 0.5
        data.head.stats.total_cost = if idx < 115 { 2.5 } else { 0.5 };
        sessions.push(ParsedSession {
            head: data.head.clone(),
            detail: data,
            source,
        });
    }

    let db_path = dir.path().join("cache.db");
    let mut external = Cache::open(Some(&db_path)).unwrap();
    external.publish(&mut sessions).unwrap();
    let runtime = Runtime::start(db_path, vec![], 1).await.unwrap();
    let state = Arc::new(State::new(
        runtime.clone(),
        codesesh_core::pricing::PricingController::load(dir.path()),
        Some(StateStore::memory().unwrap()),
        Options {
            token: Some("secret".into()),
            hosts: vec!["127.0.0.1".into()],
            port: 4521,
            tls: false,
            trust_proxy: false,
            public_origin: None,
            loopback_authority: true,
            default_from: None,
            default_to: None,
            default_days: Some(0),
            enabled_agents: vec!["codex".into()],
            cwd: None,
        },
    ));
    let app = router(state);
    let auth = [("authorization", "Bearer secret")];

    // Regular /api/search caps at 100
    let (search_status, search_body) = request(
        &app,
        Method::GET,
        "/api/search?q=Needle&costMin=2&limit=100",
        &auth,
        "",
    )
    .await;
    assert_eq!(search_status, StatusCode::OK);
    assert_eq!(search_body["results"].as_array().unwrap().len(), 100);

    // /api/export?dataset=search returns all 115 matching sessions
    let (exp_status, _, csv_bytes) = request_raw(
        &app,
        Method::GET,
        "/api/export?dataset=search&format=csv&q=Needle&costMin=2",
        &auth,
    )
    .await;
    assert_eq!(exp_status, StatusCode::OK);
    let csv = String::from_utf8(csv_bytes).unwrap();
    assert_eq!(csv.lines().count(), 116); // 1 header + 115 rows

    runtime.shutdown().await.unwrap();
}

#[tokio::test]
async fn export_handles_days_zero_unknown_costs_and_all_dashboard_models() {
    use codesesh_core::{
        agents::{ParsedSession, parse_codex},
        model::CostSource,
        pricing::Pricing,
        storage::Cache,
    };
    let dir = tempfile::tempdir().unwrap();
    let mut sessions = Vec::new();

    // 1. Old session (outside default 7-day window) with unknown cost & missing cache counts
    let old_source = dir.path().join("rollout-old.jsonl");
    std::fs::write(
        &old_source,
        concat!(
            "{\"timestamp\":\"2026-01-10T10:00:00Z\",\"type\":\"session_meta\",\"payload\":{\"cwd\":\"/fixture/old\"}}\n",
            "{\"timestamp\":\"2026-01-10T10:00:01Z\",\"type\":\"response_item\",\"payload\":{\"type\":\"message\",\"role\":\"user\",\"content\":[{\"text\":\"HistoricNeedle session\"}]}}\n"
        ),
    )
    .unwrap();
    let mut old_data = parse_codex(&old_source, &Default::default(), &Pricing::bundled())
        .unwrap()
        .unwrap();
    old_data.head.reference.session_id = "old-unpriced".into();
    old_data.head.title = "HistoricNeedle session".into();
    old_data.head.stats.total_input_tokens = 1_000.0;
    old_data.head.stats.total_output_tokens = 250.0;
    old_data.head.stats.total_tokens = None;
    old_data.head.stats.total_cache_read_tokens = None;
    old_data.head.stats.total_cache_create_tokens = None;
    old_data.head.stats.total_cost = 0.0;
    old_data.head.stats.cost_source = None;
    old_data.head.model_usage = Some(std::collections::BTreeMap::from([(
        "custom/unpriced-model".into(),
        1_250.0,
    )]));
    sessions.push(ParsedSession {
        head: old_data.head.clone(),
        detail: old_data,
        source: old_source,
    });

    // 2. 22 recent priced sessions on distinct models (to exceed the top-20 dashboard modelCost cap)
    for idx in 0..22usize {
        let model_name = format!("test-model-{idx:02}");
        let source = dir.path().join(format!("rollout-m{idx:02}.jsonl"));
        std::fs::write(
            &source,
            format!(
                concat!(
                    "{{\"timestamp\":\"2026-09-10T10:00:00Z\",\"type\":\"session_meta\",\"payload\":{{\"cwd\":\"/fixture/recent\"}}}}\n",
                    "{{\"timestamp\":\"2026-09-10T10:00:01Z\",\"type\":\"response_item\",\"payload\":{{\"type\":\"message\",\"role\":\"user\",\"content\":[{{\"text\":\"HistoricNeedle model {idx}\"}}]}}}}\n"
                ),
                idx = idx,
            ),
        )
        .unwrap();
        let mut data = parse_codex(&source, &Default::default(), &Pricing::bundled())
            .unwrap()
            .unwrap();
        data.head.reference.session_id = format!("recent-{idx:02}");
        data.head.title = format!("HistoricNeedle model {idx}");
        data.head.stats.total_input_tokens = 500.0;
        data.head.stats.total_output_tokens = 100.0;
        data.head.stats.total_tokens = None;
        data.head.stats.total_cache_read_tokens = Some(200.0);
        data.head.stats.total_cache_create_tokens = Some(50.0);
        data.head.stats.total_cost = (25 - idx) as f64;
        data.head.stats.cost_source = Some(CostSource::Recorded);
        data.head.model_usage = Some(std::collections::BTreeMap::from([(
            model_name.clone(),
            600.0,
        )]));
        for message in &mut data.messages {
            message.model = Some(model_name.clone());
            message.cost = Some((25 - idx) as f64);
            message.cost_source = Some(CostSource::Recorded);
        }
        sessions.push(ParsedSession {
            head: data.head.clone(),
            detail: data,
            source,
        });
    }

    let db_path = dir.path().join("cache.db");
    let mut external = Cache::open(Some(&db_path)).unwrap();
    external.publish(&mut sessions).unwrap();
    let runtime = Runtime::start(db_path, vec![], 1).await.unwrap();

    // Configure a default 7-day window starting 2026-09-05 (excluding the 2026-01-10 session)
    let default_from = chrono::DateTime::parse_from_rfc3339("2026-09-05T00:00:00Z")
        .unwrap()
        .timestamp_millis() as f64;
    let state = Arc::new(State::new(
        runtime.clone(),
        codesesh_core::pricing::PricingController::load(dir.path()),
        Some(StateStore::memory().unwrap()),
        Options {
            token: Some("secret".into()),
            hosts: vec!["127.0.0.1".into()],
            port: 4521,
            tls: false,
            trust_proxy: false,
            public_origin: None,
            loopback_authority: true,
            default_from: Some(default_from),
            default_to: None,
            default_days: Some(7),
            enabled_agents: vec!["codex".into()],
            cwd: None,
        },
    ));
    let app = router(state);
    let auth = [("authorization", "Bearer secret")];

    // Without days=0, sessions & search export respect default_from (22 recent sessions only)
    let (status, _, bytes) = request_raw(
        &app,
        Method::GET,
        "/api/export?dataset=sessions&format=json",
        &auth,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let default_sessions: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(default_sessions["count"], 22);

    // With days=0, sessions export includes all history (23 sessions including 2026-01-10)
    let (status, _, bytes) = request_raw(
        &app,
        Method::GET,
        "/api/export?dataset=sessions&format=json&days=0",
        &auth,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let all_sessions: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(all_sessions["count"], 23);
    let old_row = all_sessions["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["sessionId"] == "old-unpriced")
        .expect("old-unpriced session must be present with days=0");
    assert_eq!(old_row["totalTokens"], 1250.0);
    assert!(old_row.get("cacheReadTokens").is_none());
    assert!(old_row.get("cacheCreateTokens").is_none());
    assert!(old_row.get("totalCost").is_none());

    // Cache-bearing session does not double-count cache tokens in fallback totalTokens
    let recent_row = all_sessions["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["sessionId"] == "recent-00")
        .unwrap();
    assert_eq!(recent_row["totalTokens"], 600.0);
    assert_eq!(recent_row["cacheReadTokens"], 200.0);
    assert_eq!(recent_row["cacheCreateTokens"], 50.0);

    // With days=0, search export also includes all history (23 sessions)
    let (status, _, bytes) = request_raw(
        &app,
        Method::GET,
        "/api/export?dataset=search&format=json&q=HistoricNeedle&days=0",
        &auth,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let all_search: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(all_search["count"], 23);

    // Sessions CSV leaves unknown cost and missing cache cells blank (not 0)
    let (status, _, csv_bytes) = request_raw(
        &app,
        Method::GET,
        "/api/export?dataset=sessions&format=csv&days=0",
        &auth,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let csv = String::from_utf8(csv_bytes).unwrap();
    let old_csv_line = csv
        .lines()
        .find(|line| line.starts_with("old-unpriced,"))
        .expect("old-unpriced row in CSV");
    let cols: Vec<&str> = old_csv_line.split(',').collect();
    assert_eq!(cols[12], "1250"); // total_tokens
    assert_eq!(cols[15], ""); // cache_read_tokens
    assert_eq!(cols[16], ""); // cache_create_tokens
    assert_eq!(cols[17], ""); // total_cost

    // /api/dashboard still caps modelCost at 20, while Dashboard CSV includes all 22 priced + 1 unpriced model
    let (dash_status, dash_body) = request(
        &app,
        Method::GET,
        "/api/dashboard?days=0&timeZone=UTC",
        &auth,
        "",
    )
    .await;
    assert_eq!(dash_status, StatusCode::OK);
    assert_eq!(dash_body["modelCost"].as_array().unwrap().len(), 20);

    let (csv_status, _, dash_csv_bytes) = request_raw(
        &app,
        Method::GET,
        "/api/export?dataset=dashboard&format=csv&days=0&tz=UTC",
        &auth,
    )
    .await;
    assert_eq!(csv_status, StatusCode::OK);
    let dash_csv = String::from_utf8(dash_csv_bytes).unwrap();
    let model_rows: Vec<&str> = dash_csv
        .lines()
        .filter(|line| line.starts_with("model_cost,"))
        .collect();
    assert_eq!(model_rows.len(), 23);
    assert!(
        model_rows
            .iter()
            .any(|line| line.starts_with("model_cost,test-model-21,"))
    );
    let unpriced_row = model_rows
        .iter()
        .find(|line| line.starts_with("model_cost,custom/unpriced-model,"))
        .expect("unpriced model must be present in dashboard CSV");
    let unpriced_cols: Vec<&str> = unpriced_row.split(',').collect();
    assert_eq!(unpriced_cols[11], ""); // cost is empty, not 0

    runtime.shutdown().await.unwrap();
}
