-- Polvo's own events hang on a connection, as those of any extension do. So every space has one
-- for `polvo`, which has nothing to give: no secret (the text is empty, not encrypted) and no
-- webhook address. It is open to everyone, because only the server raises its events.
-- A folder with this name that someone made before is replaced at the start, so what a space
-- saved for it goes too.
DELETE FROM extension_connections WHERE extension_id = 'polvo';
INSERT INTO extension_connections
    (space_id, extension_id, settings_json, encrypted_credentials, created_at, updated_at,
     open_to_everyone)
SELECT id, 'polvo', '{}', '', created_at, created_at, 1 FROM spaces;

CREATE TRIGGER connect_polvo_in_a_new_space AFTER INSERT ON spaces
BEGIN
    INSERT INTO extension_connections
        (space_id, extension_id, settings_json, encrypted_credentials, created_at, updated_at,
         open_to_everyone)
    VALUES (NEW.id, 'polvo', '{}', '', NEW.created_at, NEW.created_at, 1);
END;
