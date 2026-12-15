//! Validate explicit host consent before storing a bounded session grant.

use crate::{
    config::Telegram,
    dto::{GrantDelegationRequest, GrantDelegationResult},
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
        if !self.allowed_chats.contains(&request.chat_id)
            || !self.allowed_senders.contains(&request.sender_user_id)
        {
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
}
