//! A host-owned monitoring deadline across independent legacy MCP waits.

use super::*;
use crate::{config::ProcessingStartAck, services::ingress::IngressService};
use serde::{Deserialize, Serialize};
use tokio::{sync::oneshot, time::Instant};
use tools::{Telegram, protocol_tool, reacted, sent};
use wait::tool_data;

// A shared synthetic wall clock that advances with Tokio, including while the host is stopped.
struct HostClock(Instant);

impl HostClock {
    const BASE_MS: u64 = 1_700_000_000_000;

    fn now_ms(&self) -> u64 {
        Self::BASE_MS + u64::try_from(self.0.elapsed().as_millis()).unwrap()
    }

    fn instant(&self, timestamp_ms: u64) -> Instant {
        self.0 + Duration::from_millis(timestamp_ms - Self::BASE_MS)
    }
}

#[derive(Serialize, Deserialize)]
struct Monitor {
    deadline_ms: u64,
    outbound_id: i64,
    transport: String,
    outstanding: Option<u64>,
}

impl Monitor {
    fn open(&self, clock: &HostClock) -> bool {
        clock.now_ms() < self.deadline_ms
    }

    fn receive(
        &self,
        clock: &HostClock,
        key: &Value,
        result: &Value,
        path: &Path,
    ) -> Option<Value> {
        assert_eq!(result["status"], "reply_received");
        assert_eq!(result["outbound_message_id"], self.outbound_id);
        let claim = claim_arguments(key, &result["reply"]);
        save_private(path, &claim);
        self.open(clock).then_some(claim)
    }

    async fn enforce_deadline(
        &self,
        clock: &HostClock,
        http: &Http,
        fenced: oneshot::Sender<()>,
        allow_cancel: Option<oneshot::Receiver<()>>,
    ) {
        tokio::time::sleep_until(clock.instant(self.deadline_ms)).await;
        fenced.send(()).unwrap();
        // This fixture gate controls delivery order for a reply racing the cutoff.
        if let Some(allow_cancel) = allow_cancel {
            allow_cancel.await.unwrap();
        }
        let cancelled = http
            .legacy_post(
                json!({"jsonrpc":"2.0","method":"notifications/cancelled",
                "params":{"requestId":self.outstanding.unwrap()}}),
                Some(&self.transport),
            )
            .send()
            .await
            .unwrap();
        assert_eq!(cancelled.status(), StatusCode::ACCEPTED);
        cancelled.bytes().await.unwrap();
    }
}

fn read_record<T: serde::de::DeserializeOwned>(path: &Path) -> T {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

async fn advance(seconds: u64) {
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(seconds)).await;
    tokio::time::resume();
}

fn claim_arguments(key: &Value, reply: &Value) -> Value {
    assert!(reply["claim_token"].is_string());
    json!({"session_key":key,"reply_id":reply["reply_id"],"claim_token":reply["claim_token"]})
}

#[tokio::test]
async fn legacy_host_monitors_one_hour_without_resending_and_recovers_at_cutoff() {
    for reply_wins_wire_race in [false, true] {
        let clock = HostClock(Instant::now());
        let mut fixture = Fixture::new();
        fixture.config.activity.typing_enabled = false;
        fixture.config.delivery.processing_start_ack = ProcessingStartAck::Reaction;
        assert_eq!(fixture.config.delivery.wait_timeout_seconds, 600);
        let telegram = Telegram::new(&fixture.config, vec![sent(7), reacted(), reacted()]).await;
        let (database, handler) = telegram.shared(&fixture);
        let hub = database.lock().unwrap().inbox_notifications.clone();
        let ingress = IngressService::new(&fixture.config).unwrap();
        let (mut http, endpoint) = fixture.serve_endpoint(handler, None).await;
        let (transport, _) = http.initialize(LEGACY_VERSION).await;
        let call = async |name, args| {
            tool_data(protocol_tool(&http, &endpoint, Some(&transport), name, args).await)
        };
        let session = call(
            "telegram_register",
            json!({"title":"Monitor the answer","directory_label":"test"}),
        )
        .await;
        let key = &session["session_key"];
        let sent = call(
            "telegram_send",
            json!({"session_key":key,"text":"Send feedback when ready."}),
        )
        .await;
        let outbound_id = sent["outbound_message_id"].as_i64().unwrap();
        let monitor_path = fixture.directory.join("monitor.json");
        let saved_claim = fixture.directory.join("claim.json");
        let deadline_ms = clock.now_ms() + 3_600_000;
        let mut monitor = Monitor {
            deadline_ms,
            outbound_id,
            transport: transport.clone(),
            outstanding: None,
        };
        save_private(&monitor_path, &monitor);

        let arm = async |monitor: &mut Monitor, id| {
            if !monitor.open(&clock) {
                return None;
            }
            monitor.outstanding = Some(id);
            save_private(&monitor_path, monitor);
            let request = http.legacy_post(
                json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{
                    "name":"telegram_wait","arguments":{"session_key":key,"outbound_message_id":monitor.outbound_id}
                }}),
                Some(&monitor.transport),
            );
            let response = tokio::time::timeout(Duration::from_secs(2), request.send())
                .await
                .unwrap()
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            tokio::time::timeout(Duration::from_secs(2), hub.waiter_admitted.notified())
                .await
                .unwrap();
            Some(response)
        };
        let read_wait = async |response, id| {
            let frame = legacy::sse_message(response).await;
            assert_eq!(frame["id"], id);
            endpoint.inner.sessions.wait_work_released(2).await;
            tool_data(frame)
        };

        let first = arm(&mut monitor, 100).await.unwrap();
        advance(600).await;
        assert_eq!(read_wait(first, 100).await["status"], "wait_timeout");
        monitor.outstanding = None;
        save_private(&monitor_path, &monitor);
        let next = arm(&mut monitor, 101).await.unwrap();
        advance(60).await;
        subscriptions::ingest(&ingress, &database, 10, outbound_id).unwrap();
        let late = read_wait(next, 101).await;
        let claim = monitor.receive(&clock, key, &late, &saved_claim).unwrap();
        let mut start = claim.clone();
        start["active"] = json!(true);
        let started = call("telegram_processing", start).await;
        assert_eq!(started["start_acknowledgment"], "sent");
        assert_eq!(started["start_acknowledgment_kind"], "reaction");
        let handled = fixture.directory.join("handled.json");
        save_private(&handled, &claim["reply_id"]);

        // Interrupt after handling and before completion. Read the durable inbox on resume.
        monitor.outstanding = None;
        save_private(&monitor_path, &monitor);
        drop(monitor);
        let remaining_at_interruption = deadline_ms - clock.now_ms();
        advance(120).await;
        let mut monitor: Monitor = read_record(&monitor_path);
        assert_eq!(monitor.deadline_ms, deadline_ms);
        let remaining_at_resume = monitor.deadline_ms - clock.now_ms();
        assert!(remaining_at_resume + 120_000 <= remaining_at_interruption);
        let snapshot = http
            .sequential_legacy_rpc(
                &endpoint,
                &monitor.transport,
                "resources/read",
                json!({"uri":session["inbox_uri"]}),
            )
            .await;
        let page = &snapshot["result"]["contents"][0]["text"];
        let page: Value = serde_json::from_str(page.as_str().unwrap()).unwrap();
        assert_eq!(page["replies"][0]["reply_id"], claim["reply_id"]);
        assert_eq!(page["replies"][0]["state"], "processing");

        let mut recovery: Value = read_record(&saved_claim);
        recovery["reconcile_request_id"] = json!("synthetic-monitor-resume");
        save_private(&saved_claim, &recovery);
        let rotated = call("telegram_processing", read_record::<Value>(&saved_claim)).await;
        assert_ne!(rotated["claim_token"], claim["claim_token"]);
        assert_eq!(rotated["start_acknowledgment"], "already_started");
        let mut current = claim;
        current["claim_token"] = rotated["claim_token"].clone();
        save_private(&saved_claim, &current);
        assert_eq!(read_record::<Value>(&handled), current["reply_id"]);
        let mut stop = current.clone();
        stop["active"] = json!(false);
        call("telegram_processing", stop).await;
        assert_eq!(call("telegram_ack", current).await["acknowledged"], true);

        for id in 102..106 {
            let wait = arm(&mut monitor, id).await.unwrap();
            advance(600).await;
            assert_eq!(read_wait(wait, id).await["status"], "wait_timeout");
        }
        let pending = arm(&mut monitor, 106).await.unwrap();
        let saved: Monitor = read_record(&monitor_path);
        let (fenced, mut cutoff) = oneshot::channel();
        let (release_cancel, allow_cancel) = oneshot::channel();
        tokio::join!(
            saved.enforce_deadline(
                &clock,
                &http,
                fenced,
                reply_wins_wire_race.then_some(allow_cancel),
            ),
            async {
                advance(360).await;
                assert!(monitor.open(&clock));
                assert_eq!(cutoff.try_recv(), Err(oneshot::error::TryRecvError::Empty));
                advance(60).await;
                tokio::time::timeout(Duration::from_secs(2), cutoff)
                    .await
                    .unwrap()
                    .unwrap();
                assert!(arm(&mut monitor, 107).await.is_none());

                if reply_wins_wire_race {
                    // This reply can reach the wire after the host stops accepting work.
                    subscriptions::ingest(&ingress, &database, 11, outbound_id).unwrap();
                    let cutoff_reply = read_wait(pending, 106).await;
                    assert!(
                        monitor
                            .receive(&clock, key, &cutoff_reply, &saved_claim)
                            .is_none()
                    );
                    release_cancel.send(()).unwrap();
                } else {
                    // Keep the response attached until cancellation retires the waiter.
                    endpoint.inner.sessions.wait_work_released(2).await;
                    tokio::time::timeout(Duration::from_secs(2), pending.bytes())
                        .await
                        .unwrap()
                        .unwrap();
                    subscriptions::ingest(&ingress, &database, 11, outbound_id).unwrap();
                }
            }
        );
        monitor.outstanding = None;
        save_private(&monitor_path, &monitor);
        let mut resumed: Monitor = read_record(&monitor_path);
        assert!(arm(&mut resumed, 108).await.is_none());
        assert_eq!(telegram.request_count(), 2);

        // A later host resume is a new handling opportunity, not a rearm past cutoff.
        let recovered = call("telegram_inbox", json!({"session_key":key})).await;
        let mut args = if reply_wins_wire_race {
            assert_eq!(recovered["replies"], json!([]));
            read_record::<Value>(&saved_claim)
        } else {
            let reply = &recovered["replies"][0];
            assert_eq!(reply["reply_to_bot_message_id"], outbound_id);
            assert_eq!(reply["telegram_message_id"], 111);
            claim_arguments(key, reply)
        };
        save_private(&saved_claim, &args);
        args["active"] = json!(true);
        assert_eq!(
            call("telegram_processing", args.clone()).await["start_acknowledgment"],
            "sent"
        );
        args["active"] = json!(false);
        call("telegram_processing", args.clone()).await;
        args.as_object_mut().unwrap().remove("active");
        assert_eq!(call("telegram_ack", args).await["acknowledged"], true);
        assert_eq!(telegram.request_count(), 3);
        http.finish().await;
    }
}
