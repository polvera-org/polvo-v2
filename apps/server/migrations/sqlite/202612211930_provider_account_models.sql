-- The model ids an API account offers, as a JSON array. NULL: its provider's default list.
ALTER TABLE provider_accounts ADD COLUMN models TEXT;
