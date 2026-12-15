//! Connection-local consent and durable generation allocation under the database guard.

use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};

use super::{Database, processing::owned_reply};
use crate::error::AppError;

pub(crate) struct DelegationScope {
    pub chat_id: i64,
    pub sender_user_id: u64,
    pub workspace_id: String,
    pub edit_files: bool,
    pub local_commit: bool,
}

pub(crate) struct DelegatedReply {
    pub text: String,
    pub telegram_message_id: i64,
    pub telegram_chat_id: i64,
    pub sender_user_id: u64,
    pub generation: i64,
    pub expires_at: i64,
    pub edit_files: bool,
    pub local_commit: bool,
}

pub(super) fn active_generation(
    connection: &Connection,
    session_key: &str,
    chat_id: i64,
    now: i64,
) -> Result<Option<i64>, AppError> {
    Ok(connection
        .query_row(
            "SELECT generation FROM temp.delegation_grants
             WHERE session_key = ?1 AND chat_id = ?2 AND expires_at > ?3",
            (session_key, chat_id, now),
            |row| row.get(0),
        )
        .optional()?)
}

pub(super) fn initialize_active_grants(connection: &Connection) -> Result<(), AppError> {
    connection.execute_batch(
        "CREATE TEMP TABLE delegation_grants (
            session_key TEXT PRIMARY KEY NOT NULL,
            generation INTEGER NOT NULL,
            chat_id INTEGER NOT NULL,
            sender_user_id INTEGER NOT NULL,
            workspace_id TEXT NOT NULL,
            edit_files INTEGER NOT NULL,
            local_commit INTEGER NOT NULL,
            expires_at INTEGER NOT NULL
         ) STRICT, WITHOUT ROWID;
         CREATE INDEX temp.delegation_grants_expiry ON delegation_grants(expires_at);",
    )?;
    Ok(())
}

impl Database {
    pub(crate) fn grant_delegation(
        &mut self,
        session_key: &str,
        scope: &DelegationScope,
        requested_expiry: i64,
        now: i64,
    ) -> Result<(i64, i64), AppError> {
        let session = self.session(session_key)?;
        let expires_at = requested_expiry.min(session.expires_at);
        if expires_at <= now {
            return Err(AppError::InvalidRequest(
                "delegation expiry or expired session",
            ));
        }
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        transaction.execute(
            "DELETE FROM temp.delegation_grants WHERE session_key IN (
                SELECT session_key FROM temp.delegation_grants WHERE expires_at <= ?1
                ORDER BY expires_at LIMIT 100)",
            [now],
        )?;
        let capacity: bool = transaction.query_row(
            "SELECT EXISTS(SELECT 1 FROM temp.delegation_grants WHERE session_key = ?1)
                 OR (SELECT count(*) FROM temp.delegation_grants) < ?2",
            (session_key, self.registry.sessions),
            |row| row.get(0),
        )?;
        if !capacity {
            return Err(AppError::StorageCapacity);
        }
        // Stay within both SQLite's integer range and interoperable JSON integer precision.
        let generation: Option<i64> = transaction
            .query_row(
                "UPDATE telegram_cursor SET delegation_generation = delegation_generation + 1
                 WHERE singleton_id = 1 AND delegation_generation < 9007199254740991
                 RETURNING delegation_generation",
                [],
                |row| row.get(0),
            )
            .optional()?;
        let generation = generation.ok_or(AppError::StorageCapacity)?;
        transaction.execute(
            "INSERT INTO temp.delegation_grants VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(session_key) DO UPDATE SET generation = excluded.generation,
                 chat_id = excluded.chat_id, sender_user_id = excluded.sender_user_id,
                 workspace_id = excluded.workspace_id, edit_files = excluded.edit_files,
                 local_commit = excluded.local_commit, expires_at = excluded.expires_at",
            params![
                session_key,
                generation,
                scope.chat_id,
                scope.sender_user_id,
                scope.workspace_id,
                scope.edit_files,
                scope.local_commit,
                expires_at
            ],
        )?;
        transaction.commit()?;
        Ok((generation, expires_at))
    }

    pub(crate) fn revoke_delegation(&self, session_key: &str) -> Result<bool, AppError> {
        self.session(session_key)?;
        let changed = self.connection.execute(
            "DELETE FROM temp.delegation_grants WHERE session_key = ?1",
            [session_key],
        )?;
        Ok(changed != 0)
    }

    /// The caller holds the shared guard through the claim, grant and policy checks.
    pub(crate) fn delegated_reply(
        &self,
        session_key: &str,
        reply_id: &str,
        claim_token: &str,
        workspace_id: &str,
        now: i64,
    ) -> Result<DelegatedReply, AppError> {
        owned_reply(&self.connection, session_key, reply_id, claim_token, now)?;
        self.connection
            .query_row(
                "SELECT reply.text_or_caption, reply.telegram_message_id, reply.telegram_chat_id,
                        reply.delegation_sender_user_id, grant.generation, grant.expires_at,
                        grant.edit_files, grant.local_commit
                 FROM replies AS reply
                 JOIN sessions AS session ON session.session_key = reply.session_key
                 JOIN temp.delegation_grants AS grant ON grant.session_key = reply.session_key
                     AND grant.generation = reply.delegation_generation
                     AND grant.chat_id = reply.telegram_chat_id
                     AND grant.sender_user_id = reply.delegation_sender_user_id
                 WHERE reply.reply_id = ?1 AND reply.session_key = ?2 AND grant.workspace_id = ?3
                     AND session.expires_at > ?4 AND grant.expires_at > ?4
                     AND reply.text_or_caption IS NOT NULL AND reply.attachment_metadata_json IS NULL",
                (reply_id, session_key, workspace_id, now),
                |row| {
                    Ok(DelegatedReply {
                        text: row.get(0)?,
                        telegram_message_id: row.get(1)?,
                        telegram_chat_id: row.get(2)?,
                        sender_user_id: row.get(3)?,
                        generation: row.get(4)?,
                        expires_at: row.get(5)?,
                        edit_files: row.get(6)?,
                        local_commit: row.get(7)?,
                    })
                },
            )
            .optional()?
            .ok_or(AppError::DelegationForbidden)
    }
}
