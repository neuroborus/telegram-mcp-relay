//! Host consent and request-local authority across both MCP transport revisions.

use super::*;
use crate::services::{ingress::IngressService, unix_millis};

const HOST_TOKEN: &str = "synthetic-host-token-0123456789012345";
const GRANT: &str = "telegram_grant_delegation";
const REVOKE: &str = "telegram_revoke_delegation";

pub(super) fn credentials(fixture: &mut Fixture, enabled: bool) -> (Secret, Option<Secret>) {
    let auth = fixture.auth();
    let exports = fixture.directory.join("exports");
    fs::create_dir(&exports).unwrap();
    fixture.config.files.allowed_roots = vec![exports];
    let token_path = fixture.directory.join("host");
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&token_path)
        .unwrap();
    std::io::Write::write_all(&mut file, HOST_TOKEN.as_bytes()).unwrap();
    fixture.config.server.delegation_token_file = enabled.then_some(token_path);
    let host = fixture.config.load_secrets().unwrap().delegation_token;
    (auth, host)
}

fn request(
    http: &Http,
    transport: Option<&str>,
    method: &str,
    params: Value,
) -> reqwest::RequestBuilder {
    let mut call = message(method);
    let args = call["params"].as_object_mut().unwrap();
    args.extend(params.as_object().unwrap().clone());
    if let Some(transport) = transport {
        args.remove("_meta");
        call["id"] = http
            .next_legacy_id
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            .into();
        http.legacy_post(call, Some(transport))
    } else {
        http.post(call)
    }
}

async fn reply(request: reqwest::RequestBuilder, legacy: bool) -> Value {
    response_data(request.send().await.unwrap(), legacy).await
}

async fn response_data(response: reqwest::Response, legacy: bool) -> Value {
    if legacy {
        legacy::sse_message(response).await
    } else {
        assert_eq!(response.status(), StatusCode::OK);
        response.json().await.unwrap()
    }
}

fn data(response: &Value, legacy: bool, error: bool) -> &Value {
    let result = &response["result"];
    assert_eq!(result["isError"], error, "{response}");
    if legacy {
        assert!(result.get("resultType").is_none());
    } else {
        assert_eq!(result["resultType"], "complete");
    }
    &result["structuredContent"]
}

fn grant_arguments(key: &str, expires_at: i64) -> Value {
    json!({
        "session_key":key,"chat_id":-101,"sender_user_id":7,"workspace_id":"synthetic-workspace",
        "edit_files":true,"local_commit":false,"expires_at":expires_at
    })
}

#[tokio::test]
async fn delegation_requires_both_credentials_and_public_discovery_matches_each_revision() {
    for enabled in [false, true] {
        let mut fixture = Fixture::new();
        let (auth, host_auth) = credentials(&mut fixture, enabled);
        let telegram = tools::Telegram::new(&fixture.config, vec![]).await;
        let (database, handler) = telegram.shared(&fixture);
        let session = database
            .lock()
            .unwrap()
            .register_session(
                None,
                None,
                "Synthetic",
                Some("test"),
                unix_millis().unwrap(),
            )
            .unwrap();
        let (mut http, endpoint) = fixture
            .serve_endpoint_with_delegation(handler, Some(&auth), host_auth.as_ref())
            .await;
        let grant = grant_arguments(&session.session_key, session.expires_at + 1);
        let revoke = json!({"session_key":session.session_key});
        assert_eq!(
            status(
                request(
                    &http,
                    None,
                    "tools/call",
                    json!({"name":GRANT,"arguments":grant})
                )
                .header(HOST_AUTHORIZATION, HOST_TOKEN)
            )
            .await,
            StatusCode::UNAUTHORIZED
        );
        http.authorize();
        let transport = http.initialize(LEGACY_VERSION).await.0;
        for transport in [Some(transport.as_str()), None] {
            let legacy = transport.is_some();
            let rpc = async |method, params, host| {
                let mut request = request(&http, transport, method, params);
                if host {
                    request = request.header(HOST_AUTHORIZATION, HOST_TOKEN);
                }
                let result = reply(request, legacy).await;
                if legacy {
                    endpoint.inner.sessions.wait_work_released(2).await;
                }
                result
            };
            let tool = async |name, arguments, host| {
                rpc(
                    "tools/call",
                    json!({"name":name,"arguments":arguments}),
                    host,
                )
                .await
            };
            // Deliberately skip discovery and guidance. The next ordinary request
            // reuses the same legacy transport immediately after a privileged call.
            let issued = tool(GRANT, grant.clone(), true).await;
            let ordinary = tool(REVOKE, revoke.clone(), false).await;
            if enabled {
                assert_eq!(
                    data(&issued, legacy, false),
                    &json!({"generation":if legacy { 1 } else { 2 }, "expires_at":session.expires_at})
                );
                assert_eq!(
                    data(&ordinary, legacy, true)["code"],
                    "DELEGATION_FORBIDDEN"
                );
                let denied = tool(GRANT, grant.clone(), false).await;
                assert_eq!(data(&denied, legacy, true)["code"], "DELEGATION_FORBIDDEN");
                let duplicate = request(
                    &http,
                    transport,
                    "tools/call",
                    json!({"name":REVOKE,"arguments":revoke}),
                )
                .header(HOST_AUTHORIZATION, HOST_TOKEN)
                .header(HOST_AUTHORIZATION, HOST_TOKEN);
                let denied = reply(duplicate, legacy).await;
                assert_eq!(data(&denied, legacy, true)["code"], "DELEGATION_FORBIDDEN");
                if legacy {
                    endpoint.inner.sessions.wait_work_released(2).await;
                }
                for (field, value, code) in [
                    ("chat_id", json!(-102), "DELEGATION_FORBIDDEN"),
                    ("sender_user_id", json!(8), "DELEGATION_FORBIDDEN"),
                    (
                        "workspace_id",
                        json!("/private/workspace"),
                        "REQUEST_INVALID",
                    ),
                    ("expires_at", json!(0), "REQUEST_INVALID"),
                    ("edit_files", json!(false), "REQUEST_INVALID"),
                    ("session_key", json!("unknown"), "SESSION_NOT_FOUND"),
                ] {
                    let mut invalid = grant.clone();
                    invalid[field] = value;
                    let result = tool(GRANT, invalid, true).await;
                    assert_eq!(data(&result, legacy, true)["code"], code);
                }
                let result = tool(REVOKE, revoke.clone(), true).await;
                assert_eq!(data(&result, legacy, false), &json!({"revoked":true}));
            } else {
                for result in [
                    issued,
                    ordinary,
                    tool(GRANT, grant.clone(), false).await,
                    tool(REVOKE, revoke.clone(), true).await,
                ] {
                    assert_eq!(result["error"]["code"], -32602);
                    assert_eq!(result["error"]["message"], "Unknown tool");
                }
            }

            let catalog = rpc("tools/list", json!({}), false).await["result"]["tools"].clone();
            tools::assert_catalog_with_delegation(&catalog, enabled);
            assert_eq!(
                rpc("tools/list", json!({}), true).await["result"]["tools"],
                catalog
            );
            let guidance = tool("telegram_guidance", json!({}), false).await;
            let report = data(&guidance, legacy, false);
            assert_eq!(report["version"], 8);
            assert_eq!(report["capabilities"]["delegation_enabled"], enabled);
            let privileged = tool("telegram_guidance", json!({}), true).await;
            assert_eq!(report, data(&privileged, legacy, false));
            let inventory: Vec<_> = catalog
                .as_array()
                .unwrap()
                .iter()
                .map(|tool| json!({"name":tool["name"],"description":tool["description"]}))
                .collect();
            assert_eq!(report["tools"], json!(inventory));
            let discovery = format!("{catalog}{report}");
            for private in [
                TOKEN,
                HOST_TOKEN,
                "synthetic-workspace",
                &session.session_key,
                "-101",
            ] {
                assert!(!discovery.contains(private));
            }
        }
        assert_eq!(telegram.request_count(), 0);
        http.finish().await;
    }
}

#[tokio::test]
async fn verified_host_revocation_reaches_both_protocols_under_saturated_waits() {
    for legacy in [false, true] {
        let mut fixture = Fixture::new();
        fixture.config.limits.concurrent_requests = 1;
        fixture.config.limits.waiters = 1;
        let (auth, host_auth) = credentials(&mut fixture, true);
        let telegram = tools::Telegram::new(&fixture.config, vec![]).await;
        let (database, handler) = telegram.shared(&fixture);
        let (session, notifications) = {
            let mut db = database.lock().unwrap();
            let session = db
                .register_session(
                    None,
                    None,
                    "Synthetic",
                    Some("test"),
                    unix_millis().unwrap(),
                )
                .unwrap();
            (session, db.inbox_notifications.clone())
        };
        subscriptions::route(&database, &session.session_key, 6);
        let (mut http, endpoint) = fixture
            .serve_endpoint_with_delegation(handler, Some(&auth), host_auth.as_ref())
            .await;
        http.authorize();
        let waiter_transport = if legacy {
            Some(http.initialize(LEGACY_VERSION).await.0)
        } else {
            None
        };
        let operator_client = reqwest::Client::builder().no_proxy().build().unwrap();
        let operator = async |builder: reqwest::RequestBuilder| {
            let request = builder
                .bearer_auth(TOKEN)
                .header(HOST_AUTHORIZATION, HOST_TOKEN)
                .build()
                .unwrap();
            operator_client.execute(request).await.unwrap()
        };
        let tool = |transport: Option<&str>, name, arguments| {
            request(
                &http,
                transport,
                "tools/call",
                json!({"name":name,"arguments":arguments}),
            )
        };
        let grant = grant_arguments(&session.session_key, session.expires_at);
        let issued = response_data(operator(tool(None, GRANT, grant)).await, false).await;
        assert_eq!(data(&issued, false, false)["generation"], 1);
        let wait = tool(
            waiter_transport.as_deref(),
            "telegram_wait",
            json!({"session_key":session.session_key,"outbound_message_id":6}),
        );
        let pending = tokio::spawn(wait.send());
        tokio::time::timeout(
            Duration::from_secs(2),
            notifications.waiter_admitted.notified(),
        )
        .await
        .unwrap();
        assert_eq!(endpoint.inner.admission.available_permits(), 0);
        let revoke = |transport: Option<&str>| {
            tool(
                transport,
                REVOKE,
                json!({"session_key":session.session_key}),
            )
        };
        let rejected = revoke(waiter_transport.as_deref()).send().await.unwrap();
        assert_eq!(rejected.status(), StatusCode::SERVICE_UNAVAILABLE);
        rejected.bytes().await.unwrap();
        let revoked = tokio::time::timeout(Duration::from_secs(2), async {
            let operator_transport = if legacy {
                let initialize = || http.legacy_post(legacy::initialization(LEGACY_VERSION), None);
                let rejected = initialize().send().await.unwrap();
                assert_eq!(rejected.status(), StatusCode::SERVICE_UNAVAILABLE);
                rejected.bytes().await.unwrap();

                let initialized = operator(initialize()).await;
                let session_id = initialized.headers()["mcp-session-id"]
                    .to_str()
                    .unwrap()
                    .to_owned();
                assert_ne!(Some(session_id.as_str()), waiter_transport.as_deref());
                let handshake = legacy::sse_message(initialized).await;
                assert_eq!(handshake["result"]["protocolVersion"], LEGACY_VERSION);

                // The ordinary transport and sole additional host transport are now occupied.
                let excess = operator(initialize()).await;
                assert_eq!(excess.status(), StatusCode::INTERNAL_SERVER_ERROR);
                excess.bytes().await.unwrap();
                let ready = operator(http.legacy_post(
                    json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
                    Some(&session_id),
                ))
                .await;
                assert_eq!(ready.status(), StatusCode::ACCEPTED);
                ready.bytes().await.unwrap();
                Some(session_id)
            } else {
                None
            };
            response_data(
                operator(revoke(operator_transport.as_deref())).await,
                legacy,
            )
            .await
        })
        .await
        .unwrap();
        assert_eq!(data(&revoked, legacy, false), &json!({"revoked":true}));
        assert_eq!(endpoint.inner.admission.available_permits(), 0);

        let ingress = IngressService::new(&fixture.config).unwrap();
        subscriptions::ingest(&ingress, &database, 10, 6).unwrap();
        let response = pending.await.unwrap().unwrap();
        let waited = if legacy {
            legacy::sse_message(response).await
        } else {
            response.json::<Value>().await.unwrap()
        };
        assert_eq!(data(&waited, legacy, false)["status"], "reply_received");
        assert_eq!(telegram.request_count(), 0);
        http.finish().await;
    }
}
