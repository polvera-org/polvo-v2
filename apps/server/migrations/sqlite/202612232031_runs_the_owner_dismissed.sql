-- When the owner dismissed a turn that stopped, so that it no longer waits for him. Empty until then.
ALTER TABLE runs ADD COLUMN dismissed_at TEXT;
