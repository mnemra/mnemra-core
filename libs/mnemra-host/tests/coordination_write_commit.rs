//! The clean coordination write against a real database: it commits its state
//! and flushes exactly one audit row (R-0075-c, the audited-and-succeeded
//! half), and the op-log entry carries the acting actor the body recorded
//! (R-0075-a).
//!
//! The direct test of `run_write`'s clean path: exactly one audit row, and the
//! acting actor on the op-log. It is here, not in `write_path.rs`, so that
//! `cargo test --lib` needs no database.

#[path = "common/shared_engine.rs"]
mod shared_engine;

use mnemra_host::auth::role::Role;
use mnemra_host::auth::workspace_ctx::WorkspaceCtx;
use mnemra_host::coordination::CoordinationOp;
use mnemra_host::coordination::audit::AuditRecord;
use mnemra_host::coordination::write_path::{
    CoordinationTxn, PgCoordinationStore, StorageFailure, WriteResult,
};
use shared_engine::FixtureHandle;
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

#[tracing_test::traced_test]
#[tokio::test]
async fn clean_write_commits_state_and_flushes_exactly_one_audit_row() {
    let engine: &'static FixtureHandle = shared_engine::shared_engine().await;
    let db = engine
        .provision_test_database()
        .await
        .expect("provision_test_database should succeed");

    let workspace_id = Uuid::new_v4();
    let actor_name = format!("coord-green-happy-{}", Uuid::new_v4());
    let body_name = actor_name.clone();
    let ctx = WorkspaceCtx::new(workspace_id, Role::Admin, Uuid::new_v4());

    let store = PgCoordinationStore::new(Arc::new(db.pool.clone()), Duration::from_secs(10));

    let result = store
        .run_write(
            &ctx,
            CoordinationOp::AttachBind,
            move |tx: &mut CoordinationTxn| {
                Box::pin(async move {
                    let ws = tx.workspace_id();
                    let row: (Uuid,) = sqlx::query_as(
                        "INSERT INTO actors (workspace_id, actor_type, name) \
                         VALUES ($1, 'agent', $2) RETURNING id",
                    )
                    .bind(ws)
                    .bind(&body_name)
                    .fetch_one(tx.conn())
                    .await
                    .map_err(|e| StorageFailure(Box::new(e)))?;
                    tx.stage_audit(AuditRecord::registration(ws, row.0, &body_name));
                    // R-0075-a: record the freshly-minted actor as the
                    // acting actor for this write — this is the real
                    // `run_write` wiring under test below (not just
                    // `log_outcome`'s own field-emission behavior, which
                    // the decoupled unit tests in `write_path.rs` already cover).
                    tx.record_acting_actor(row.0);
                    Ok(WriteResult::Commit(row.0))
                })
            },
        )
        .await;

    assert!(
        matches!(result, Ok(WriteResult::Commit(_))),
        "a clean write with no fault injected must commit: {result:?}"
    );
    let minted_actor_id = match &result {
        Ok(WriteResult::Commit(id)) => *id,
        _ => unreachable!("checked above"),
    };

    assert!(
        logs_contain(&format!("actor_id=Some({minted_actor_id})")),
        "R-0075-a end-to-end: `run_write` must read back the actor the body \
         recorded via `record_acting_actor` and surface it on the op-log \
         entry as actor_id — not just when `log_outcome` is called directly, \
         but through the machinery's own tx-read-after-body wiring"
    );

    let present: Option<(Uuid,)> =
        sqlx::query_as("SELECT id FROM actors WHERE workspace_id = $1 AND name = $2")
            .bind(workspace_id)
            .bind(&actor_name)
            .fetch_optional(&*db.pool)
            .await
            .expect("actor read-back query must execute");
    assert!(
        present.is_some(),
        "the committed actor must be present on read-back"
    );

    let audit_rows: (i64,) =
        sqlx::query_as("SELECT count(*) FROM coordination_audit WHERE workspace_id = $1")
            .bind(workspace_id)
            .fetch_one(&*db.pool)
            .await
            .expect("coordination_audit count query must execute");
    assert_eq!(
        audit_rows.0, 1,
        "a clean privileged write must flush exactly the one staged audit row \
         (R-0075-c: audited-or-failed — this is the audited-and-succeeded half)"
    );
}
