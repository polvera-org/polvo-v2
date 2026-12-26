-- A space can set an extension up in steps: a service wants the webhook address, and checks it,
-- before it gives the last secret. Such a row has `connected` 0 and counts nowhere as a
-- connection. Every row from before is one.
ALTER TABLE extension_connections ADD COLUMN connected INTEGER NOT NULL DEFAULT 1;
-- When the service last checked the address, with the signing secret that is saved now.
ALTER TABLE extension_connections ADD COLUMN webhook_checked_at TEXT;
-- When a request with a wrong signature came first, with that secret and before any check passed.
ALTER TABLE extension_connections ADD COLUMN webhook_refused_at TEXT;
