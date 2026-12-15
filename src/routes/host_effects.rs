//! Exercise Relay admission with a synthetic host and no real Git operations.

use super::*;
use crate::{
    repositories::IngestOutcome,
    services::{ingress::IngressService, unix_millis},
};
use delegation::{EFFECT, GRANT, HOST_TOKEN, REVOKE, WORKSPACE, credentials, grant_arguments};
use std::sync::{
    Mutex,
    atomic::{AtomicI64, AtomicUsize, Ordering},
};
use tokio::sync::oneshot;
use tools::{Telegram, failure, reacted, sent};

#[path = "host_effects/journal.rs"]
mod journal;
use journal::{COMMIT_TEXT, EDIT_TEXT, Intent, LockedAction, Observed, TARGET, Workspace};

struct Admission {
    journal_path: PathBuf,
    fingerprint: String,
}

#[derive(Debug, PartialEq, Eq)]
enum Recovery {
    Busy,
    Completed,
    Retried,
    Uncertain,
    Denied(String),
}

struct Host {
    http: Http,
    session: Value,
    admissions: AtomicUsize,
}

impl Host {
    async fn privileged(&self, tool: &str, arguments: Value) -> Value {
        let mut call = message("tools/call");
        call["params"]["name"] = json!(tool);
        call["params"]["arguments"] = arguments;
        let response = self
            .http
            .post(call)
            .header(HOST_AUTHORIZATION, HOST_TOKEN)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let response: Value = response.json().await.unwrap();
        assert_eq!(response["id"], 7);
        response["result"].clone()
    }

    async fn revoke(&self) {
        let result = self
            .privileged(REVOKE, json!({"session_key":self.session["session_key"]}))
            .await;
        assert_eq!(result["isError"], false);
        assert_eq!(result["structuredContent"]["revoked"], true);
    }

    fn effect_args(&self, claim: &Value, action: &str) -> Value {
        let mut args = claim.clone();
        args["workspace_id"] = json!(WORKSPACE);
        args["action"] = json!(action);
        args
    }

    async fn preview(&self, claim: &Value, action: &str) -> Value {
        let mut args = self.effect_args(claim, action);
        args["operation"] = json!("preview");
        self.privileged(EFFECT, args).await
    }

    async fn admit(&self, claim: &Value, lock: &LockedAction) -> Result<Admission, String> {
        let intent = lock.load().unwrap();
        assert!(!intent.completed);
        let mut args = self.effect_args(claim, intent.effect.action());
        args["operation"] = json!("admit");
        args["effect_fingerprint"] = json!(intent.fingerprint);
        self.admissions.fetch_add(1, Ordering::Relaxed);
        let result = self.privileged(EFFECT, args).await;
        let data = &result["structuredContent"];
        if result["isError"] == true {
            return Err(data["code"].as_str().unwrap().into());
        }
        assert_eq!(result["isError"], false);
        assert_eq!(data["operation"], "admit");
        assert_eq!(data["effect_fingerprint"], intent.fingerprint);
        assert_eq!(data["reply_id"], claim["reply_id"]);
        assert_eq!(data["action"], intent.effect.action());
        assert_eq!(data["workspace_id"], WORKSPACE);
        Ok(lock.ticket(claim, &intent))
    }

    fn save_reconciliation(workspace: &Workspace, claim: &Value) -> PathBuf {
        let mut recovery = claim.clone();
        // One rotation per fixture reply. Persist the original pair before asking Relay.
        recovery["reconcile_request_id"] = json!("synthetic-reconciliation");
        workspace.save_claim(&recovery)
    }

    async fn reconcile(&self, workspace: &Workspace, path: &Path) -> Value {
        let mut saved = Workspace::load_claim(path);
        let result = self
            .http
            .success("telegram_processing", saved.clone())
            .await;
        assert_eq!(result["start_acknowledgment"], "already_started");
        assert_ne!(result["claim_token"], saved["claim_token"]);
        // Simulate losing the response and repeat the identical persisted request.
        assert_eq!(
            self.http
                .success("telegram_processing", Workspace::load_claim(path))
                .await,
            result
        );
        saved
            .as_object_mut()
            .unwrap()
            .remove("reconcile_request_id");
        saved["claim_token"] = result["claim_token"].clone();
        workspace.save_claim(&saved);
        saved
    }

    async fn resume(&self, workspace: &Workspace, path: &Path, action: &str) -> Recovery {
        let Some(lock) = workspace.try_lock(&Workspace::load_claim(path), action) else {
            return Recovery::Busy;
        };
        let mut claim = Workspace::load_claim(path);
        if claim.get("reconcile_request_id").is_some() {
            claim = self.reconcile(workspace, path).await;
        }
        let outcome = match workspace.recover(&lock) {
            Observed::After => Recovery::Completed,
            Observed::Before => match self.admit(&claim, &lock).await {
                Ok(admission) => {
                    workspace.dispatch(&lock, admission);
                    assert_eq!(workspace.recover(&lock), Observed::After);
                    Recovery::Retried
                }
                Err(code) => return Recovery::Denied(code),
            },
            Observed::Uncertain => return Recovery::Uncertain,
        };
        self.complete(claim).await;
        outcome
    }

    async fn complete(&self, claim: Value) {
        let mut stop = claim.clone();
        stop["active"] = json!(false);
        self.http.success("telegram_processing", stop).await;
        let ack = self.http.success("telegram_ack", claim.clone()).await;
        assert_eq!(
            ack,
            json!({"reply_id":claim["reply_id"],"acknowledged":true})
        );
        assert_eq!(
            self.http
                .snapshot(self.session["inbox_uri"].as_str().unwrap())
                .await["replies"],
            json!([])
        );
    }
}

struct Scenario {
    host: Host,
    telegram: Telegram,
    database: Arc<Mutex<Database>>,
    fixture: Fixture,
    workspace: Workspace,
    effect_clock: Arc<AtomicI64>,
}

impl Scenario {
    async fn new(commit: bool, responses: Vec<(u16, Value)>) -> Self {
        let mut fixture = Fixture::new();
        fixture.config.activity.typing_enabled = false;
        let workspace = Workspace::new(&fixture.directory);
        let (auth, host_auth) = credentials(&mut fixture, true);
        let telegram = Telegram::new(&fixture.config, responses).await;
        let (database, mut handler) = telegram.shared(&fixture);
        let effect_clock = Arc::new(AtomicI64::new(unix_millis().unwrap()));
        Arc::get_mut(&mut handler).unwrap().delegation_effect_clock = Some(effect_clock.clone());
        let (mut http, _) = fixture
            .serve_endpoint_with_delegation(handler, Some(&auth), host_auth.as_ref())
            .await;
        http.authorize();
        let session = http
            .register(json!({"title":"Synthetic workspace","directory_label":"test"}))
            .await;
        let host = Host {
            http,
            session,
            admissions: AtomicUsize::new(0),
        };
        let scenario = Self {
            host,
            telegram,
            database,
            fixture,
            workspace,
            effect_clock,
        };
        scenario.grant(commit).await;
        scenario
    }

    async fn grant(&self, commit: bool) {
        let key = self.host.session["session_key"].as_str().unwrap();
        let expiry = self
            .database
            .lock()
            .unwrap()
            .session(key)
            .unwrap()
            .expires_at;
        self.grant_until(commit, expiry).await;
    }

    async fn grant_until(&self, commit: bool, expiry: i64) {
        let key = self.host.session["session_key"].as_str().unwrap();
        let mut grant = grant_arguments(key, expiry);
        grant["local_commit"] = json!(commit);
        let granted = self.host.privileged(GRANT, grant).await;
        assert_eq!(granted["isError"], false);
        assert_eq!(granted["structuredContent"]["expires_at"], expiry);
    }

    async fn claim(&self, id: i64, text: &str) -> Value {
        let http = &self.host.http;
        let key = &self.host.session["session_key"];
        let sent = http
            .success(
                "telegram_send",
                json!({"session_key":key,"text":"Review the approved answer."}),
            )
            .await;
        let update = serde_json::from_value(json!({
            "update_id":id,"message":{
                "message_id":id,"date":1,"chat":{"id":-101},"from":{"id":7,"is_bot":false},
                "reply_to_message":{"message_id":sent["outbound_message_id"]},"text":text
            }
        }))
        .unwrap();
        let ingress = IngressService::new(&self.fixture.config).unwrap();
        assert!(matches!(
            ingress
                .ingest(
                    &mut self.database.lock().unwrap(),
                    &update,
                    unix_millis().unwrap()
                )
                .unwrap(),
            IngestOutcome::ReplyStored { .. }
        ));
        let inbox = http
            .success("telegram_inbox", json!({"session_key":key}))
            .await;
        let reply = &inbox["replies"][0];
        assert_eq!(reply["telegram_message_id"], id);
        let claim = json!({"session_key":key,"reply_id":reply["reply_id"],"claim_token":reply["claim_token"]});
        self.workspace.save_claim(&claim);
        let mut start = claim.clone();
        start["active"] = json!(true);
        let started = http.success("telegram_processing", start).await;
        assert_eq!(started["start_acknowledgment"], "sent");
        assert_eq!(started["start_acknowledgment_kind"], "reaction");
        claim
    }

    async fn prepare(&self, claim: &Value, action: &str) -> LockedAction {
        let lock = self.workspace.try_lock(claim, action).unwrap();
        let preview = self.host.preview(claim, action).await;
        assert_eq!(preview["isError"], false);
        let effect = self
            .workspace
            .approve(&preview["structuredContent"], TARGET)
            .unwrap();
        lock.save(&Intent::new(effect));
        lock
    }
}

#[tokio::test]
async fn host_requires_confined_approval_and_a_separately_granted_explicit_commit() {
    let mut allowed = Scenario::new(true, vec![sent(7), reacted()]).await;
    let claim = allowed.claim(10, EDIT_TEXT).await;
    let edit = allowed.host.preview(&claim, "edit_files").await;
    assert_eq!(edit["isError"], false);
    assert!(
        allowed
            .workspace
            .approve(&edit["structuredContent"], "../outside.txt")
            .is_none()
    );
    let implicit = allowed.host.preview(&claim, "local_commit").await;
    assert_eq!(implicit["isError"], false);
    assert!(
        allowed
            .workspace
            .approve(&implicit["structuredContent"], TARGET)
            .is_none()
    );
    assert_eq!(allowed.host.admissions.load(Ordering::Relaxed), 0);
    assert_eq!(allowed.workspace.dispatches(), 0);
    allowed.host.complete(claim).await;
    allowed.host.http.finish().await;

    let mut edit_only = Scenario::new(false, vec![sent(7), reacted()]).await;
    let claim = edit_only.claim(10, COMMIT_TEXT).await;
    failure(
        &edit_only.host.preview(&claim, "local_commit").await,
        "DELEGATION_FORBIDDEN",
    );
    assert_eq!(edit_only.host.admissions.load(Ordering::Relaxed), 0);
    assert_eq!(edit_only.workspace.dispatches(), 0);
    edit_only.host.complete(claim).await;
    edit_only.host.http.finish().await;
}

#[tokio::test]
async fn admission_denies_prior_revocation_or_rotation() {
    for revoke in [true, false] {
        let mut scenario = Scenario::new(false, vec![sent(7), reacted()]).await;
        let claim = scenario.claim(10, EDIT_TEXT).await;
        let lock = scenario.prepare(&claim, "edit_files").await;
        let host = &scenario.host;
        let workspace = &scenario.workspace;
        // The impact was approved and journaled. Another MCP request wins before admission.
        let denial = if revoke {
            host.revoke().await;
            "DELEGATION_FORBIDDEN"
        } else {
            let path = Host::save_reconciliation(workspace, &claim);
            host.reconcile(workspace, &path).await;
            "CLAIM_INVALID"
        };
        assert_eq!(
            host.admit(&claim, &lock).await.err().as_deref(),
            Some(denial)
        );
        assert_eq!(workspace.recover(&lock), Observed::Before);
        assert_eq!(workspace.dispatches(), 0);
        assert_eq!(scenario.telegram.request_count(), 2);
        scenario.host.http.finish().await;
    }
}

#[tokio::test]
async fn expired_grant_denies_admission_after_approval() {
    let mut scenario = Scenario::new(false, vec![sent(7), reacted()]).await;
    let expiry = unix_millis().unwrap() + 3_600_000;
    scenario.grant_until(false, expiry).await;
    let claim = scenario.claim(10, EDIT_TEXT).await;
    scenario.effect_clock.store(expiry - 1, Ordering::Relaxed);
    let lock = scenario.prepare(&claim, "edit_files").await;
    scenario.effect_clock.store(expiry, Ordering::Relaxed);
    assert_eq!(
        scenario.host.admit(&claim, &lock).await.err().as_deref(),
        Some("DELEGATION_FORBIDDEN")
    );
    assert_eq!(scenario.workspace.recover(&lock), Observed::Before);
    assert_eq!(scenario.workspace.dispatches(), 0);
    assert_eq!(scenario.host.admissions.load(Ordering::Relaxed), 1);
    scenario.host.http.finish().await;
}

#[tokio::test]
async fn interrupted_admission_retries_only_a_proven_unexecuted_effect() {
    for external_change in [false, true] {
        let mut scenario = Scenario::new(false, vec![sent(7), reacted()]).await;
        let claim = scenario.claim(10, EDIT_TEXT).await;
        let lock = scenario.prepare(&claim, "edit_files").await;
        let host = &scenario.host;
        let workspace = &scenario.workspace;
        let admission = host.admit(&claim, &lock).await.unwrap();
        let (dispatch, ready) = oneshot::channel::<()>();
        let executor = tokio::spawn({
            let workspace = workspace.clone();
            async move {
                if ready.await.is_ok() {
                    workspace.dispatch(&lock, admission);
                }
            }
        });
        // The coordinator stopped before dispatch. The executor retires with its ticket.
        drop(dispatch);
        executor.await.unwrap();
        assert_eq!(host.admissions.load(Ordering::Relaxed), 1);
        assert_eq!(workspace.dispatches(), 0);

        let saved = Host::save_reconciliation(workspace, &claim);
        if external_change {
            workspace.change_file(b"Unrecognized external change\n");
            assert_eq!(
                host.resume(workspace, &saved, "edit_files").await,
                Recovery::Uncertain
            );
            assert_eq!(host.admissions.load(Ordering::Relaxed), 1);
            assert_eq!(workspace.dispatches(), 0);
            let inbox = host
                .http
                .snapshot(host.session["inbox_uri"].as_str().unwrap())
                .await;
            assert_eq!(inbox["replies"][0]["state"], "processing");
        } else {
            assert_eq!(
                host.resume(workspace, &saved, "edit_files").await,
                Recovery::Retried
            );
            assert_eq!(host.admissions.load(Ordering::Relaxed), 2);
            assert_eq!(workspace.dispatches(), 1);
        }
        assert_eq!(scenario.telegram.request_count(), 2);
        scenario.host.http.finish().await;
    }
}

#[tokio::test]
async fn admitted_edit_and_separate_commit_recover_once_across_rotation_and_revocation() {
    let mut scenario = Scenario::new(false, vec![sent(7), reacted(), sent(8), reacted()]).await;
    for (id, action, text) in [
        (10, "edit_files", EDIT_TEXT),
        (11, "local_commit", COMMIT_TEXT),
    ] {
        if action == "local_commit" {
            scenario.grant(true).await;
        }
        let claim = scenario.claim(id, text).await;
        let workspace = &scenario.workspace;
        let host = &scenario.host;
        let lock = scenario.prepare(&claim, action).await;
        let admission = host.admit(&claim, &lock).await.unwrap();
        let (go, dispatch) = oneshot::channel();
        let (effect_done, done) = oneshot::channel();
        let (retire, exit) = oneshot::channel();
        let (finished, record_outcome) = oneshot::channel();
        let executor = tokio::spawn({
            let workspace = workspace.clone();
            async move {
                dispatch.await.unwrap();
                workspace.dispatch(&lock, admission);
                effect_done.send(()).unwrap();
                exit.await.unwrap();
                // Hand ownership back only after the executor can no longer dispatch.
                // If the coordinator stopped, the failed handoff drops the lock.
                let _ = finished.send(lock);
            }
        });
        let coordinator = tokio::spawn({
            let workspace = workspace.clone();
            async move {
                let lock = record_outcome.await.unwrap();
                assert_eq!(workspace.recover(&lock), Observed::After);
            }
        });

        let inbox = host
            .http
            .snapshot(host.session["inbox_uri"].as_str().unwrap())
            .await;
        assert_eq!(inbox["replies"][0]["reply_id"], claim["reply_id"]);
        assert_eq!(inbox["replies"][0]["state"], "processing");
        let saved = Host::save_reconciliation(workspace, &claim);
        let current = host.reconcile(workspace, &saved).await;
        let admissions = host.admissions.load(Ordering::Relaxed);
        let effects = workspace.dispatches();
        // Recovery uses the rotated token but cannot get the action lock or request admission.
        let second_worker = workspace.clone();
        assert_eq!(
            host.resume(&second_worker, &saved, action).await,
            Recovery::Busy
        );
        assert_eq!(host.admissions.load(Ordering::Relaxed), admissions);
        assert_eq!(workspace.dispatches(), effects);
        if action == "local_commit" {
            host.revoke().await;
            failure(
                &host.preview(&current, action).await,
                "DELEGATION_FORBIDDEN",
            );
        }

        go.send(()).unwrap();
        done.await.unwrap();
        coordinator.abort();
        assert!(coordinator.await.unwrap_err().is_cancelled());
        assert_eq!(
            host.resume(&second_worker, &saved, action).await,
            Recovery::Busy
        );
        assert_eq!(host.admissions.load(Ordering::Relaxed), admissions);
        assert_eq!(second_worker.dispatches(), effects + 1);
        retire.send(()).unwrap();
        executor.await.unwrap();

        assert_eq!(
            host.resume(&second_worker, &saved, action).await,
            Recovery::Completed
        );
        let recovery = second_worker
            .try_lock(&Workspace::load_claim(&saved), action)
            .unwrap();
        assert!(recovery.load().unwrap().completed);
        assert_eq!(host.admissions.load(Ordering::Relaxed), admissions);
        assert_eq!(second_worker.dispatches(), effects + 1);
    }
    assert_eq!(scenario.workspace.dispatches(), 2);
    assert_eq!(scenario.telegram.request_count(), 4);
    scenario.host.http.finish().await;
}
