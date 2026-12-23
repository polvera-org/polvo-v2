-- A chat is delegated when its first message is a teammate's. Until v0.1.7 a plan sent the task of
-- a step as a message of the owner. `commands` still has the answer to each of those sends: the
-- caller is `plan:<plan run>` and the request `plan:<attempt>` (a result is `plan-resume:<attempt>`).
UPDATE messages SET role = 'teammate'
WHERE role = 'user'
  AND id IN (
      SELECT json_extract(response_json, '$.message_id') FROM commands
      WHERE caller_id LIKE 'plan:%' AND request_id LIKE 'plan:%'
  );
