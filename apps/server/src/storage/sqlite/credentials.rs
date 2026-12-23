use anyhow::Result;
use chrono::{DateTime, SecondsFormat, Utc};
use rusqlite::{OptionalExtension, Row, params};
use uuid::Uuid;

use super::{Storage, now_rfc3339};
use crate::types::{
    ProviderAccountInfo, ProviderAccountSecret, ServiceCredentialInfo, ServiceCredentialSecret,
    SpaceGitAuthInfo, SpaceGitAuthSecret, SpaceId, default_models, variable_name,
};

impl Storage {
    /// Saves a session that ends at `expires_at`, and deletes the ones that have ended.
    pub fn create_auth_session(
        &self,
        token_hash: &str,
        principal: &str,
        expires_at: DateTime<Utc>,
    ) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let now = now_rfc3339();
        conn.execute(
            "DELETE FROM auth_sessions WHERE expires_at <= ?1",
            params![now],
        )?;
        conn.execute(
            "INSERT INTO auth_sessions (token_hash, principal, created_at, expires_at) VALUES (?1, ?2, ?3, ?4)",
            params![
                token_hash,
                principal,
                now,
                expires_at.to_rfc3339_opts(SecondsFormat::Millis, true)
            ],
        )?;
        Ok(())
    }

    /// The principal of a session that has not ended.
    pub fn lookup_auth_session(&self, token_hash: &str) -> Result<Option<String>> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        conn.query_row(
            "SELECT principal FROM auth_sessions WHERE token_hash = ?1 AND expires_at > ?2",
            params![token_hash, now_rfc3339()],
            |row| row.get(0),
        )
        .optional()
        .map_err(Into::into)
    }

    /// Ends every session but `keep`.
    pub fn end_auth_sessions(&self, keep: Option<&str>) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "DELETE FROM auth_sessions WHERE token_hash IS NOT ?1",
            params![keep],
        )?;
        Ok(())
    }

    pub fn end_auth_session(&self, token_hash: &str) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "DELETE FROM auth_sessions WHERE token_hash = ?1",
            params![token_hash],
        )?;
        Ok(())
    }

    /// The limits that were read for the provider go: the new sign-in can be of another person or
    /// plan, and the accounts of a coding agent share one login.
    #[allow(clippy::too_many_arguments)]
    pub fn upsert_provider_account(
        &self,
        provider: &str,
        alias: &str,
        encrypted_secret: &str,
        billing_space_id: Option<&SpaceId>,
        monthly_fee_cents: i64,
        currency: &str,
        billing_month: Option<&str>,
    ) -> Result<ProviderAccountInfo> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let now = now_rfc3339();
        let id = format!("acct_{}", &Uuid::new_v4().simple().to_string()[..12]);
        conn.execute(
            "UPDATE provider_accounts SET metadata_json = json_remove(metadata_json, '$.limits')
             WHERE provider = ?1",
            params![provider],
        )?;
        conn.execute(
            "INSERT INTO provider_accounts
                (id, provider, alias, encrypted_secret, billing_space_id, monthly_fee_cents, currency, billing_month, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9)
             ON CONFLICT(provider, alias) DO UPDATE SET
                encrypted_secret = excluded.encrypted_secret,
                billing_space_id = excluded.billing_space_id,
                monthly_fee_cents = excluded.monthly_fee_cents,
                currency = excluded.currency,
                billing_month = excluded.billing_month,
                updated_at = excluded.updated_at",
            params![
                id,
                provider,
                alias,
                encrypted_secret,
                billing_space_id,
                monthly_fee_cents,
                currency,
                billing_month,
                now
            ],
        )?;
        // A provider gives a renewed sign-in once, so this write goes to disk now and does not
        // wait for the next checkpoint as the others do.
        conn.execute_batch("PRAGMA wal_checkpoint(FULL)")?;
        conn.query_row(
            "SELECT id, provider, alias, billing_space_id, monthly_fee_cents, currency, billing_month, created_at, updated_at, models
             FROM provider_accounts WHERE provider = ?1 AND alias = ?2",
            params![provider, alias],
            provider_account_info,
        )
        .map_err(Into::into)
    }

    pub fn list_provider_accounts(&self) -> Result<Vec<ProviderAccountInfo>> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT id, provider, alias, billing_space_id, monthly_fee_cents, currency, billing_month, created_at, updated_at, models
             FROM provider_accounts ORDER BY provider ASC, alias ASC",
        )?;
        let rows = stmt.query_map([], provider_account_info)?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    /// Changes the fee and the models of an account; `None` keeps what it has.
    pub fn update_provider_account(
        &self,
        id: &str,
        monthly_fee_cents: Option<i64>,
        models: Option<&[String]>,
    ) -> Result<bool> {
        let models = models.map(serde_json::to_string).transpose()?;
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let n = conn.execute(
            "UPDATE provider_accounts
             SET monthly_fee_cents = COALESCE(?2, monthly_fee_cents),
                 models = COALESCE(?3, models),
                 updated_at = ?4
             WHERE id = ?1",
            params![id, monthly_fee_cents, models, now_rfc3339()],
        )?;
        Ok(n > 0)
    }

    pub fn delete_provider_account(&self, id: &str) -> Result<bool> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let n = conn.execute("DELETE FROM provider_accounts WHERE id = ?1", params![id])?;
        Ok(n > 0)
    }

    /// The account with this alias, or the last updated account that a chat can use directly.
    pub fn get_provider_account_secret(
        &self,
        alias: Option<&str>,
    ) -> Result<Option<ProviderAccountSecret>> {
        let from_row = |r: &rusqlite::Row| {
            Ok(ProviderAccountSecret {
                provider: r.get(0)?,
                alias: r.get(1)?,
                encrypted_secret: r.get(2)?,
            })
        };
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        let row = if let Some(a) = alias.filter(|s| !s.trim().is_empty()) {
            conn.query_row(
                "SELECT provider, alias, encrypted_secret FROM provider_accounts WHERE alias = ?1 LIMIT 1",
                params![a],
                from_row,
            )
            .optional()?
        } else {
            conn.query_row(
                "SELECT provider, alias, encrypted_secret FROM provider_accounts WHERE provider NOT IN ('claude', 'antigravity') ORDER BY updated_at DESC LIMIT 1",
                [],
                from_row,
            )
            .optional()?
        };
        Ok(row)
    }

    pub fn upsert_service_credential(
        &self,
        space_id: &SpaceId,
        alias: &str,
        upstream_origin: &str,
        scheme: &str,
        header_name: &str,
        encrypted_secret: &str,
    ) -> Result<ServiceCredentialInfo> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let now = now_rfc3339();
        let id = format!("svc_{}", &Uuid::new_v4().simple().to_string()[..12]);
        conn.execute(
            "INSERT INTO service_credentials
                (id, space_id, alias, upstream_origin, scheme, header_name, encrypted_secret, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)
             ON CONFLICT(space_id, alias) DO UPDATE SET
                upstream_origin = excluded.upstream_origin,
                scheme = excluded.scheme,
                header_name = excluded.header_name,
                encrypted_secret = excluded.encrypted_secret,
                updated_at = excluded.updated_at",
            params![id, space_id, alias, upstream_origin, scheme, header_name, encrypted_secret, now],
        )?;
        conn.query_row(
            "SELECT id, space_id, alias, upstream_origin, scheme, header_name, created_at, updated_at
             FROM service_credentials WHERE space_id = ?1 AND alias = ?2",
            params![space_id, alias],
            service_credential_info,
        )
        .map_err(Into::into)
    }

    pub fn list_service_credentials(
        &self,
        space_id: &SpaceId,
    ) -> Result<Vec<ServiceCredentialInfo>> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT id, space_id, alias, upstream_origin, scheme, header_name, created_at, updated_at
             FROM service_credentials WHERE space_id = ?1 ORDER BY alias ASC",
        )?;
        let rows = stmt.query_map(params![space_id], service_credential_info)?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn delete_service_credential(&self, space_id: &SpaceId, id: &str) -> Result<bool> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let n = conn.execute(
            "DELETE FROM service_credentials WHERE space_id = ?1 AND id = ?2",
            params![space_id, id],
        )?;
        Ok(n > 0)
    }

    pub fn list_service_credential_secrets(
        &self,
        space_id: &SpaceId,
    ) -> Result<Vec<ServiceCredentialSecret>> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT alias, upstream_origin, scheme, header_name, encrypted_secret
             FROM service_credentials WHERE space_id = ?1 ORDER BY alias ASC",
        )?;
        let rows = stmt.query_map(params![space_id], |r| {
            Ok(ServiceCredentialSecret {
                alias: r.get(0)?,
                upstream_origin: r.get(1)?,
                scheme: r.get(2)?,
                header_name: r.get(3)?,
                encrypted_secret: r.get(4)?,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    pub fn upsert_space_git_auth(
        &self,
        space_id: &SpaceId,
        provider_host: &str,
        username: &str,
        encrypted_token: &str,
    ) -> Result<SpaceGitAuthInfo> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let now = now_rfc3339();
        conn.execute(
            "INSERT INTO space_git_auth (space_id, provider_host, username, encrypted_token, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?5)
             ON CONFLICT(space_id) DO UPDATE SET
                provider_host = excluded.provider_host,
                username = excluded.username,
                encrypted_token = excluded.encrypted_token,
                updated_at = excluded.updated_at",
            params![space_id, provider_host, username, encrypted_token, now],
        )?;
        Ok(SpaceGitAuthInfo {
            space_id: space_id.clone(),
            connected: true,
            provider_host: Some(provider_host.to_string()),
            username: Some(username.to_string()),
            updated_at: Some(now),
        })
    }

    pub fn get_space_git_auth(&self, space_id: &SpaceId) -> Result<SpaceGitAuthInfo> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        let row: Option<(String, String, String)> = conn
            .query_row(
                "SELECT provider_host, username, updated_at FROM space_git_auth WHERE space_id = ?1",
                params![space_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        match row {
            Some((host, user, updated)) => Ok(SpaceGitAuthInfo {
                space_id: space_id.clone(),
                connected: true,
                provider_host: Some(host),
                username: Some(user),
                updated_at: Some(updated),
            }),
            None => Ok(SpaceGitAuthInfo {
                space_id: space_id.clone(),
                connected: false,
                provider_host: None,
                username: None,
                updated_at: None,
            }),
        }
    }

    pub fn delete_space_git_auth(&self, space_id: &SpaceId) -> Result<bool> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let n = conn.execute(
            "DELETE FROM space_git_auth WHERE space_id = ?1",
            params![space_id],
        )?;
        Ok(n > 0)
    }

    pub fn get_space_git_auth_secret(
        &self,
        space_id: &SpaceId,
    ) -> Result<Option<SpaceGitAuthSecret>> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        conn.query_row(
            "SELECT provider_host, username, encrypted_token FROM space_git_auth WHERE space_id = ?1",
            params![space_id],
            |r| {
                Ok(SpaceGitAuthSecret {
                    provider_host: r.get(0)?,
                    username: r.get(1)?,
                    encrypted_token: r.get(2)?,
                })
            },
        )
        .optional()
        .map_err(Into::into)
    }
}

fn provider_account_info(row: &Row<'_>) -> rusqlite::Result<ProviderAccountInfo> {
    let provider: String = row.get(1)?;
    let stored: Option<String> = row.get(9)?;
    let models = stored
        .and_then(|json| serde_json::from_str::<Vec<String>>(&json).ok())
        .filter(|models| !models.is_empty())
        .unwrap_or_else(|| {
            default_models(&provider)
                .iter()
                .map(|id| id.to_string())
                .collect()
        });
    Ok(ProviderAccountInfo {
        id: row.get(0)?,
        provider,
        alias: row.get(2)?,
        billing_space_id: row.get(3)?,
        monthly_fee_cents: row.get(4)?,
        currency: row.get(5)?,
        billing_month: row.get(6)?,
        models,
        created_at: row.get(7)?,
        updated_at: row.get(8)?,
    })
}

fn service_credential_info(row: &Row<'_>) -> rusqlite::Result<ServiceCredentialInfo> {
    let alias: String = row.get(2)?;
    Ok(ServiceCredentialInfo {
        id: row.get(0)?,
        space_id: row.get(1)?,
        variable: variable_name(&alias),
        alias,
        upstream_origin: row.get(3)?,
        scheme: row.get(4)?,
        header_name: row.get(5)?,
        created_at: row.get(6)?,
        updated_at: row.get(7)?,
    })
}
