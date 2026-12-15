//! Validate host consent and check current authority for a delegated effect.

use crate::{
    config::Telegram,
    dto::{
        DelegatedEffectRequest, DelegatedEffectResult, DelegationAction, DelegationOperation,
        GrantDelegationRequest, GrantDelegationResult,
    },
    error::AppError,
    repositories::{Database, DelegationScope},
};

pub(crate) struct DelegationService {
    allowed_chats: Vec<i64>,
    allowed_senders: Vec<u64>,
}

impl DelegationService {
    pub(crate) fn new(telegram: &Telegram) -> Self {
        Self {
            allowed_chats: telegram.allowed_chat_ids.clone(),
            allowed_senders: telegram.allowed_user_ids.clone(),
        }
    }

    pub(crate) fn grant(
        &self,
        database: &mut Database,
        request: GrantDelegationRequest,
        now: i64,
    ) -> Result<GrantDelegationResult, AppError> {
        if !self.allowed_sender(request.chat_id, request.sender_user_id) {
            return Err(AppError::DelegationForbidden);
        }
        let workspace = request.workspace_id.as_bytes();
        if workspace.len() > 64
            || !workspace.first().is_some_and(u8::is_ascii_alphanumeric)
            || !workspace
                .iter()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(b))
        {
            return Err(AppError::InvalidRequest("delegation workspace_id"));
        }
        if !request.edit_files && !request.local_commit {
            return Err(AppError::InvalidRequest("delegation actions"));
        }
        let scope = DelegationScope {
            chat_id: request.chat_id,
            sender_user_id: request.sender_user_id,
            workspace_id: request.workspace_id,
            edit_files: request.edit_files,
            local_commit: request.local_commit,
        };
        let (generation, expires_at) =
            database.grant_delegation(&request.session_key, &scope, request.expires_at, now)?;
        Ok(GrantDelegationResult {
            generation,
            expires_at,
        })
    }

    /// Preview and admission check the same live state. Admission binds the response to the
    /// host's approved effect. The host owns the effect, its dispatch and its recovery.
    pub(crate) fn check_effect(
        &self,
        database: &Database,
        request: DelegatedEffectRequest,
        now: i64,
    ) -> Result<DelegatedEffectResult, AppError> {
        match (request.operation, request.effect_fingerprint.as_deref()) {
            (DelegationOperation::Preview, None) => {}
            (DelegationOperation::Admit, Some(fingerprint))
                if fingerprint.len() == 64
                    && fingerprint
                        .bytes()
                        .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) => {}
            _ => return Err(AppError::InvalidRequest("delegation effect_fingerprint")),
        }
        let reply = database.delegated_reply(
            &request.session_key,
            &request.reply_id,
            &request.claim_token,
            &request.workspace_id,
            now,
        )?;
        let action_allowed = match request.action {
            DelegationAction::EditFiles => reply.edit_files,
            DelegationAction::LocalCommit => reply.local_commit,
        };
        if !action_allowed || !self.allowed_sender(reply.telegram_chat_id, reply.sender_user_id) {
            return Err(AppError::DelegationForbidden);
        }
        Ok(DelegatedEffectResult {
            operation: request.operation,
            action: request.action,
            reply_id: request.reply_id,
            telegram_message_id: reply.telegram_message_id,
            telegram_chat_id: reply.telegram_chat_id,
            sender_user_id: reply.sender_user_id,
            workspace_id: request.workspace_id,
            text: reply.text,
            generation: reply.generation,
            expires_at: reply.expires_at,
            effect_fingerprint: request.effect_fingerprint,
        })
    }

    fn allowed_sender(&self, chat_id: i64, sender_user_id: u64) -> bool {
        self.allowed_chats.contains(&chat_id) && self.allowed_senders.contains(&sender_user_id)
    }
}
