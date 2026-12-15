use super::*;
use crate::{
    clients::telegram::Update,
    repositories::{DelegationScope, IngestOutcome},
    services::{ask::AskService, inbox::InboxService, ingress::IngressService},
};

const NOW: i64 = 200_000;

fn delegation_fixture() -> Fixture {
    let mut fixture = Fixture::new();
    fixture.config.telegram.allowed_user_ids = vec![7, 8];
    fixture.config.limits.routes = 8;
    fixture.config.delivery.wait_fallback_enabled = false;
    fixture
}

fn grant(db: &mut Database, key: &str, expiry: i64) -> i64 {
    db.grant_delegation(
        key,
        &DelegationScope {
            chat_id: -101,
            sender_user_id: 7,
            workspace_id: "synthetic".into(),
            edit_files: true,
            local_commit: false,
        },
        expiry,
        NOW,
    )
    .unwrap()
    .0
}

fn reply(id: i64, target: i64) -> Value {
    json!({
        "update_id": id,
        "message": {
            "message_id": id, "date": 200, "chat": {"id": -101},
            "from": {"id": 7, "is_bot": false},
            "reply_to_message": {"message_id": target, "text": "Parent only"},
            "text": "Synthetic original"
        }
    })
}

fn ingest(
    db: &mut Database,
    service: &IngressService,
    value: Value,
) -> Result<IngestOutcome, AppError> {
    service.ingest(db, &serde_json::from_value(value).unwrap(), NOW)
}

fn stored(result: IngestOutcome, owner: &str) -> String {
    let IngestOutcome::ReplyStored {
        reply_id,
        session_key,
    } = result
    else {
        panic!("expected a routed reply");
    };
    assert_eq!(session_key, owner);
    reply_id
}

fn provenance(fixture: &Fixture, message_id: i64) -> (Option<u64>, Option<i64>) {
    fixture
        .sql()
        .query_row(
            "SELECT delegation_sender_user_id, delegation_generation
             FROM replies WHERE telegram_message_id = ?1",
            [message_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap()
}

#[tokio::test]
async fn queued_and_in_flight_pre_grant_replies_still_route_but_only_new_ask_is_eligible() {
    let fixture = delegation_fixture();
    let db = fixture.open();
    let key = fixture.register(&db).session_key;
    let ingress = IngressService::new(&fixture.config).unwrap();
    let (release, held) = oneshot::channel();
    let mut mock = Mock::new(
        &fixture.config,
        vec![
            Response::Json(200, sent(7)),
            Response::Held(held, sent(8)),
            Response::Json(200, sent(9)),
        ],
    )
    .await;
    let outbound = mock.service(&fixture, &db);
    outbound.send_text(&key, "Before consent").await.unwrap();
    mock.seen.recv().await.unwrap();
    let sending = tokio::spawn({
        let outbound = outbound.clone();
        let key = key.clone();
        async move { outbound.send_text(&key, "In flight").await }
    });
    mock.seen.recv().await.unwrap();
    let generation = {
        let mut db = db.lock().unwrap();
        let generation = grant(&mut db, &key, NOW + 100);
        // Model an update already queued upstream, first seen after the grant. All
        // replies have the same Telegram date, so comparing seconds cannot prove freshness.
        stored(ingest(&mut db, &ingress, reply(20, 7)).unwrap(), &key);
        assert_eq!(
            ingest(&mut db, &ingress, reply(21, 8)),
            Err(AppError::RoutePending)
        );
        assert_eq!(db.update_cursor().unwrap(), Some(20));
        generation
    };
    release.send(()).unwrap();
    sending.await.unwrap().unwrap();
    stored(
        ingest(&mut db.lock().unwrap(), &ingress, reply(21, 8)).unwrap(),
        &key,
    );
    let asks = AskService::new(db.clone(), outbound, &fixture.config.delivery).unwrap();
    assert_eq!(
        asks.ask(&key, "New question")
            .await
            .unwrap()
            .sent
            .message_id,
        9
    );
    stored(
        ingest(&mut db.lock().unwrap(), &ingress, reply(22, 9)).unwrap(),
        &key,
    );
    assert_eq!(provenance(&fixture, 20), (None, None));
    assert_eq!(provenance(&fixture, 21), (None, None));
    assert_eq!(provenance(&fixture, 22), (Some(7), Some(generation)));
}

#[tokio::test]
async fn document_confirmation_and_deferred_ingestion_recheck_the_active_grant() {
    let fixture = delegation_fixture();
    let db = fixture.open();
    let key = fixture.register(&db).session_key;
    let ingress = IngressService::new(&fixture.config).unwrap();
    let (release_old, held_old) = oneshot::channel();
    let (release_new, held_new) = oneshot::channel();
    let mut mock = Mock::new(
        &fixture.config,
        vec![
            Response::Held(held_old, sent(7)),
            Response::Held(held_new, sent(8)),
        ],
    )
    .await;
    let outbound = mock.service(&fixture, &db);
    let send_file = || {
        let outbound = outbound.clone();
        let key = key.clone();
        let file = fixture.file(b"synthetic report");
        tokio::spawn(async move { outbound.send_file(&key, file, "Report").await })
    };
    let first = grant(&mut db.lock().unwrap(), &key, NOW + 100);
    let old = send_file();
    mock.seen.recv().await.unwrap();
    let second = grant(&mut db.lock().unwrap(), &key, NOW + 50);
    assert!(second > first);
    release_old.send(()).unwrap();
    old.await.unwrap().unwrap();
    stored(
        ingest(&mut db.lock().unwrap(), &ingress, reply(20, 7)).unwrap(),
        &key,
    );
    assert_eq!(provenance(&fixture, 20), (None, None));
    let unstamped: Option<i64> = fixture
        .sql()
        .query_row(
            "SELECT delegation_generation FROM message_routes WHERE telegram_message_id = 7",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(unstamped, None);

    let new = send_file();
    mock.seen.recv().await.unwrap();
    let update: Update = serde_json::from_value(reply(21, 8)).unwrap();
    let pending = {
        let mut db = db.lock().unwrap();
        let pending = db.pending_routes();
        assert_eq!(
            ingress.ingest_observed(&mut db, &update, NOW, NOW, &pending),
            Err(AppError::RoutePending)
        );
        pending
    };
    release_new.send(()).unwrap();
    new.await.unwrap().unwrap();
    let sql = fixture.sql();
    sql.execute_batch(
        "CREATE TRIGGER fail_cursor BEFORE UPDATE OF last_durably_processed_update_id
         ON telegram_cursor BEGIN SELECT RAISE(ABORT, 'synthetic rollback'); END",
    )
    .unwrap();
    let mut db = db.lock().unwrap();
    assert_eq!(
        ingress.ingest_observed(&mut db, &update, NOW, NOW + 1, &pending),
        Err(AppError::StorageFailure)
    );
    assert_eq!(db.update_cursor().unwrap(), Some(20));
    assert!(
        !sql.prepare("SELECT 1 FROM replies WHERE telegram_message_id = 21")
            .unwrap()
            .exists([])
            .unwrap()
    );
    sql.execute_batch("DROP TRIGGER fail_cursor").unwrap();
    stored(
        ingress
            .ingest_observed(&mut db, &update, NOW, NOW + 1, &pending)
            .unwrap(),
        &key,
    );
    assert_eq!(db.update_cursor().unwrap(), Some(21));
    assert_eq!(provenance(&fixture, 21), (Some(7), Some(second)));

    // Keep the original receipt time for routing, but enforce expiry at retry time.
    let late: Update = serde_json::from_value(reply(22, 8)).unwrap();
    stored(
        ingress
            .ingest_observed(&mut db, &late, NOW, NOW + 50, &pending)
            .unwrap(),
        &key,
    );
    assert_eq!(provenance(&fixture, 22), (None, None));
    assert!(grant(&mut db, &key, NOW + 100) > second);
    assert_eq!(
        ingress
            .ingest_observed(&mut db, &update, NOW, NOW + 51, &pending)
            .unwrap(),
        IngestOutcome::Duplicate
    );
    assert_eq!(db.update_cursor().unwrap(), Some(22));
    assert_eq!(provenance(&fixture, 21), (Some(7), Some(second)));
}

#[test]
fn original_text_provenance_matches_chat_sender_and_session_without_changing_routing() {
    let mut fixture = delegation_fixture();
    fixture.config.telegram.allowed_chat_ids.push(-102);
    let db = fixture.open();
    let key = fixture.register(&db).session_key;
    let other = fixture.register(&db).session_key;
    let ingress = IngressService::new(&fixture.config).unwrap();
    let mut db = db.lock().unwrap();
    let generation = grant(&mut db, &key, NOW + 10);
    for (chat, target, session) in [(-101, 7, &key), (-101, 8, &other), (-102, 7, &key)] {
        let route = db.reserve_outbound_route(session, chat, NOW).unwrap();
        db.persist_route(route, chat, target, RouteKind::Text, NOW, NOW)
            .unwrap();
    }

    for (index, (field, value)) in [
        ("forward_origin", json!({"type": "hidden_user"})),
        ("forward_date", json!(199)),
        ("forward_from", json!({"id": 7, "is_bot": false})),
        ("forward_from_chat", json!({"id": -102})),
        ("forward_from_message_id", json!(1)),
        ("forward_signature", json!("Synthetic signature")),
        ("forward_sender_name", json!("Synthetic sender")),
        ("is_automatic_forward", json!(true)),
        ("quote", json!({"text": "Reference"})),
        ("external_reply", json!({"origin": {"type": "hidden_user"}})),
        (
            "entities",
            json!([{"type": "blockquote", "offset": 0, "length": 5}]),
        ),
        (
            "entities",
            json!([{"type": "expandable_blockquote", "offset": 0, "length": 5}]),
        ),
        (
            "entities",
            json!([{"type": "code", "offset": 0, "length": 18}]),
        ),
        (
            "entities",
            json!([{"type": "pre", "offset": 0, "length": 18}]),
        ),
        ("entities", json!([{"offset": 0, "length": 5}])),
        ("sender_chat", json!({"id": -101})),
        ("via_bot", json!({"id": 9, "is_bot": true})),
        ("sender_business_bot", json!({"id": 9, "is_bot": true})),
        ("business_connection_id", json!("synthetic")),
        ("is_from_offline", json!(true)),
        ("caption", json!("Synthetic caption")),
        (
            "document",
            json!({"file_id": "synthetic", "file_unique_id": "unique"}),
        ),
        ("audio", json!({"file_id": "synthetic"})),
        ("unknown_origin", json!({})),
        ("from", json!({"id": 8, "is_bot": false})),
        ("chat", json!({"id": -102})),
        ("reply_to_message", json!({"message_id": 8})),
    ]
    .into_iter()
    .enumerate()
    {
        let id = 20 + i64::try_from(index).unwrap();
        let session = if field == "reply_to_message" {
            &other
        } else {
            &key
        };
        let mut input = reply(id, 7);
        input["message"][field] = value.clone();
        stored(ingest(&mut db, &ingress, input).unwrap(), session);
        assert_eq!(provenance(&fixture, id), (None, None), "{field}: {value}");
    }
    let mut input = reply(100, 7);
    input["message"]["entities"] = json!([{"type": "bold", "offset": 0, "length": 5}]);
    input["message"]["reply_to_message"]["forward_origin"] = json!({"type": "hidden_user"});
    stored(ingest(&mut db, &ingress, input).unwrap(), &key);
    assert_eq!(provenance(&fixture, 100), (Some(7), Some(generation)));
}

#[test]
fn v13_migration_and_restart_leave_old_routes_and_claimed_replies_unbound_to_new_grants() {
    let fixture = delegation_fixture();
    let db = fixture.open();
    let key = fixture.register(&db).session_key;
    let ingress = IngressService::new(&fixture.config).unwrap();
    {
        let mut db = db.lock().unwrap();
        let route = db.reserve_route(&key).unwrap();
        db.persist_route(route, -101, 7, RouteKind::Text, NOW, NOW)
            .unwrap();
        stored(ingest(&mut db, &ingress, reply(20, 7)).unwrap(), &key);
    }
    drop(db);
    fixture
        .sql()
        .execute_batch(
            "BEGIN; ALTER TABLE message_routes DROP COLUMN delegation_generation;
             ALTER TABLE replies DROP COLUMN delegation_generation;
             ALTER TABLE replies DROP COLUMN delegation_sender_user_id;
             PRAGMA user_version = 13; COMMIT;",
        )
        .unwrap();
    let db = fixture.open();
    let inbox = InboxService::new(&fixture.config.delivery).unwrap();
    let (generation, claim) = {
        let mut db = db.lock().unwrap();
        assert_eq!(db.schema_version().unwrap(), 14);
        assert_eq!(db.update_cursor().unwrap(), Some(20));
        let generation = grant(&mut db, &key, NOW + 100);
        assert_eq!(provenance(&fixture, 20), (None, None));
        stored(ingest(&mut db, &ingress, reply(21, 7)).unwrap(), &key);
        assert_eq!(provenance(&fixture, 21), (None, None));
        let route = db.reserve_outbound_route(&key, -101, NOW).unwrap();
        db.persist_route(route, -101, 8, RouteKind::Text, NOW, NOW)
            .unwrap();
        let id = stored(ingest(&mut db, &ingress, reply(22, 8)).unwrap(), &key);
        let claims = inbox
            .claim(
                &mut db,
                &key,
                Some(ReplyTarget {
                    chat_id: -101,
                    message_id: 8,
                }),
                1,
                NOW,
            )
            .unwrap();
        assert_eq!(claims[0].reply.reply_id, id);
        inbox
            .processing(&mut db, &key, &id, &claims[0].claim_token, true, NOW)
            .unwrap();
        (generation, id)
    };
    drop(db);
    let db = fixture.open();
    let mut db = db.lock().unwrap();
    let newer = grant(&mut db, &key, NOW + 100);
    assert!(newer > generation);
    stored(ingest(&mut db, &ingress, reply(23, 8)).unwrap(), &key);
    assert_eq!(provenance(&fixture, 22), (Some(7), Some(generation)));
    assert_eq!(provenance(&fixture, 23), (None, None));
    let page = db.inbox_snapshot(&key, None, 10, NOW).unwrap();
    assert!(
        page.replies
            .iter()
            .any(|reply| { reply.reply_id == claim && reply.processing_started_at == Some(NOW) })
    );
    assert_eq!(
        ingest(&mut db, &ingress, reply(22, 8)).unwrap(),
        IngestOutcome::Duplicate
    );
}
