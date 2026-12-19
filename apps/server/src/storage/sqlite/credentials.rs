use anyhow::Result;
use rusqlite::{OptionalExtension, params};
use uuid::Uuid;

use super::{SqliteStore, now_rfc3339};
use crate::storage::traits::{AuthStore, CredentialStore};
use crate::types::{ProviderAccountInfo, ServiceCredentialInfo, SpaceGitAuthInfo};

impl SqliteStore {
    pub fn create_auth_session(&self, token_hash: &str, principal: &str) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "INSERT INTO auth_sessions (token_hash, principal, created_at) VALUES (?1, ?2, ?3)",
            params![token_hash, principal, now_rfc3339()],
        )?;
        Ok(())
    }

    pub fn lookup_auth_session(&self, token_hash: &str) -> Result<Option<String>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.query_row(
            "SELECT principal FROM auth_sessions WHERE token_hash = ?1",
            params![token_hash],
            |row| row.get(0),
        )
        .optional()
        .map_err(Into::into)
    }

    // -----------------------------------------------------------------------
    // Phase 2: Git space registry (move vs clone), local project bindings, threads
    // -----------------------------------------------------------------------

    /// Register or open a Git-backed space by canonical `root_path` and `portable_id`.
    /// - Same `root_path` -> reopen existing local registration.
    /// - Different `root_path` with matching `portable_id`:
    ///   - If previous `root_path` no longer exists on disk -> MOVE (preserves local ID & bindings).
    ///   - If previous `root_path` still exists on disk -> CLONE (new local `space_id`, zero inherited bindings/chats).

    #[allow(clippy::too_many_arguments)]
    pub fn upsert_provider_account(
        &self,
        provider: &str,
        alias: &str,
        encrypted_secret: &str,
        billing_space_id: Option<&str>,
        monthly_fee_cents: i64,
        currency: &str,
        billing_month: Option<&str>,
    ) -> Result<ProviderAccountInfo> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let now = now_rfc3339();
        let id = format!("acct_{}", &Uuid::new_v4().simple().to_string()[..12]);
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
        conn.query_row(
            "SELECT id, provider, alias, billing_space_id, monthly_fee_cents, currency, billing_month, created_at, updated_at
             FROM provider_accounts WHERE provider = ?1 AND alias = ?2",
            params![provider, alias],
            |row| {
                Ok(ProviderAccountInfo {
                    id: row.get(0)?,
                    provider: row.get(1)?,
                    alias: row.get(2)?,
                    billing_space_id: row.get(3)?,
                    monthly_fee_cents: row.get(4)?,
                    currency: row.get(5)?,
                    billing_month: row.get(6)?,
                    created_at: row.get(7)?,
                    updated_at: row.get(8)?,
                })
            },
        )
        .map_err(Into::into)
    }

    pub fn list_provider_accounts(&self) -> Result<Vec<ProviderAccountInfo>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT id, provider, alias, billing_space_id, monthly_fee_cents, currency, billing_month, created_at, updated_at
             FROM provider_accounts ORDER BY provider ASC, alias ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(ProviderAccountInfo {
                id: row.get(0)?,
                provider: row.get(1)?,
                alias: row.get(2)?,
                billing_space_id: row.get(3)?,
                monthly_fee_cents: row.get(4)?,
                currency: row.get(5)?,
                billing_month: row.get(6)?,
                created_at: row.get(7)?,
                updated_at: row.get(8)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn delete_provider_account(&self, id: &str) -> Result<bool> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let n = conn.execute("DELETE FROM provider_accounts WHERE id = ?1", params![id])?;
        Ok(n > 0)
    }

    pub fn get_provider_account_secret(
        &self,
        alias: Option<&str>,
    ) -> Result<Option<(String, String, String)>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let row = if let Some(a) = alias.filter(|s| !s.trim().is_empty()) {
            conn.query_row(
                "SELECT provider, alias, encrypted_secret FROM provider_accounts WHERE alias = ?1 LIMIT 1",
                params![a],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?
        } else {
            conn.query_row(
                "SELECT provider, alias, encrypted_secret FROM provider_accounts ORDER BY updated_at DESC LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?
        };
        Ok(row)
    }

    pub fn upsert_service_credential(
        &self,
        space_id: &str,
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
            |row| {
                Ok(ServiceCredentialInfo {
                    id: row.get(0)?,
                    space_id: row.get(1)?,
                    alias: row.get(2)?,
                    upstream_origin: row.get(3)?,
                    scheme: row.get(4)?,
                    header_name: row.get(5)?,
                    created_at: row.get(6)?,
                    updated_at: row.get(7)?,
                })
            },
        )
        .map_err(Into::into)
    }

    pub fn list_service_credentials(&self, space_id: &str) -> Result<Vec<ServiceCredentialInfo>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT id, space_id, alias, upstream_origin, scheme, header_name, created_at, updated_at
             FROM service_credentials WHERE space_id = ?1 ORDER BY alias ASC",
        )?;
        let rows = stmt.query_map(params![space_id], |row| {
            Ok(ServiceCredentialInfo {
                id: row.get(0)?,
                space_id: row.get(1)?,
                alias: row.get(2)?,
                upstream_origin: row.get(3)?,
                scheme: row.get(4)?,
                header_name: row.get(5)?,
                created_at: row.get(6)?,
                updated_at: row.get(7)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn delete_service_credential(&self, space_id: &str, id: &str) -> Result<Option<String>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let alias: Option<String> = conn
            .query_row(
                "SELECT alias FROM service_credentials WHERE space_id = ?1 AND id = ?2",
                params![space_id, id],
                |row| row.get(0),
            )
            .optional()?;
        if alias.is_some() {
            conn.execute(
                "DELETE FROM service_credentials WHERE space_id = ?1 AND id = ?2",
                params![space_id, id],
            )?;
        }
        Ok(alias)
    }

    pub fn list_service_credential_secrets(
        &self,
        space_id: &str,
    ) -> Result<Vec<(String, String, String, String, String)>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT alias, upstream_origin, scheme, header_name, encrypted_secret
             FROM service_credentials WHERE space_id = ?1 ORDER BY alias ASC",
        )?;
        let rows = stmt.query_map(params![space_id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    pub fn upsert_space_git_auth(
        &self,
        space_id: &str,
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
            space_id: space_id.to_string(),
            connected: true,
            provider_host: Some(provider_host.to_string()),
            username: Some(username.to_string()),
            updated_at: Some(now),
        })
    }

    pub fn get_space_git_auth(&self, space_id: &str) -> Result<SpaceGitAuthInfo> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let row: Option<(String, String, String)> = conn
            .query_row(
                "SELECT provider_host, username, updated_at FROM space_git_auth WHERE space_id = ?1",
                params![space_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        match row {
            Some((host, user, updated)) => Ok(SpaceGitAuthInfo {
                space_id: space_id.to_string(),
                connected: true,
                provider_host: Some(host),
                username: Some(user),
                updated_at: Some(updated),
            }),
            None => Ok(SpaceGitAuthInfo {
                space_id: space_id.to_string(),
                connected: false,
                provider_host: None,
                username: None,
                updated_at: None,
            }),
        }
    }

    pub fn delete_space_git_auth(&self, space_id: &str) -> Result<bool> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let n = conn.execute(
            "DELETE FROM space_git_auth WHERE space_id = ?1",
            params![space_id],
        )?;
        Ok(n > 0)
    }

    pub fn get_space_git_auth_secret(
        &self,
        space_id: &str,
    ) -> Result<Option<(String, String, String)>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.query_row(
            "SELECT provider_host, username, encrypted_token FROM space_git_auth WHERE space_id = ?1",
            params![space_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(Into::into)
    }

}

impl AuthStore for SqliteStore {
    fn create_auth_session(&self, token_hash: &str, principal: &str) -> Result<()> {
        SqliteStore::create_auth_session(self, token_hash, principal)
    }

    fn lookup_auth_session(&self, token_hash: &str) -> Result<Option<String>> {
        SqliteStore::lookup_auth_session(self, token_hash)
    }
}

impl CredentialStore for SqliteStore {
    fn upsert_provider_account(
        &self,
        provider: &str,
        alias: &str,
        encrypted_secret: &str,
        billing_space_id: Option<&str>,
        monthly_fee_cents: i64,
        currency: &str,
        billing_month: Option<&str>,
    ) -> Result<ProviderAccountInfo> {
        SqliteStore::upsert_provider_account(
            self,
            provider,
            alias,
            encrypted_secret,
            billing_space_id,
            monthly_fee_cents,
            currency,
            billing_month,
        )
    }

    fn list_provider_accounts(&self) -> Result<Vec<ProviderAccountInfo>> {
        SqliteStore::list_provider_accounts(self)
    }

    fn delete_provider_account(&self, id: &str) -> Result<bool> {
        SqliteStore::delete_provider_account(self, id)
    }

    fn get_provider_account_secret(
        &self,
        alias: Option<&str>,
    ) -> Result<Option<(String, String, String)>> {
        SqliteStore::get_provider_account_secret(self, alias)
    }

    fn upsert_service_credential(
        &self,
        space_id: &str,
        alias: &str,
        upstream_origin: &str,
        scheme: &str,
        header_name: &str,
        encrypted_secret: &str,
    ) -> Result<ServiceCredentialInfo> {
        SqliteStore::upsert_service_credential(
            self,
            space_id,
            alias,
            upstream_origin,
            scheme,
            header_name,
            encrypted_secret,
        )
    }

    fn list_service_credentials(&self, space_id: &str) -> Result<Vec<ServiceCredentialInfo>> {
        SqliteStore::list_service_credentials(self, space_id)
    }

    fn delete_service_credential(&self, space_id: &str, id: &str) -> Result<Option<String>> {
        SqliteStore::delete_service_credential(self, space_id, id)
    }

    fn list_service_credential_secrets(
        &self,
        space_id: &str,
    ) -> Result<Vec<(String, String, String, String, String)>> {
        SqliteStore::list_service_credential_secrets(self, space_id)
    }

    fn upsert_space_git_auth(
        &self,
        space_id: &str,
        provider_host: &str,
        username: &str,
        encrypted_token: &str,
    ) -> Result<SpaceGitAuthInfo> {
        SqliteStore::upsert_space_git_auth(
            self,
            space_id,
            provider_host,
            username,
            encrypted_token,
        )
    }

    fn get_space_git_auth(&self, space_id: &str) -> Result<SpaceGitAuthInfo> {
        SqliteStore::get_space_git_auth(self, space_id)
    }

    fn delete_space_git_auth(&self, space_id: &str) -> Result<bool> {
        SqliteStore::delete_space_git_auth(self, space_id)
    }

    fn get_space_git_auth_secret(
        &self,
        space_id: &str,
    ) -> Result<Option<(String, String, String)>> {
        SqliteStore::get_space_git_auth_secret(self, space_id)
    }
}

