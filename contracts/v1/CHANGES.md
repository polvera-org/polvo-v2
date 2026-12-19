# Polvo HTTP / SSE Contract v1 Changes

- Initial frozen v1 contract fixtures established in Wave 1.
- Pairing endpoint: `POST /api/v1/auth/pair` with `{"code": "..."}` sets `HttpOnly; SameSite=Strict; Path=/` cookie `polvo_session`.
- Health endpoint: `GET /api/v1/health` (authenticated) returns prerequisite statuses with safe hints only (no filesystem paths or secrets).
- Commands endpoint: `POST /api/v1/spaces/{space_id}/commands` supports `send` and `cancel`.
- Events stream: `GET /api/v1/spaces/{space_id}/events?after=<cursor>` honours `Last-Event-ID` and emits `stream.reset` on expired or ahead cursors, or broadcast lag.
- Error envelope: `{v: 1, error: {code, message, retry, repair?, run_id?}}`.
- Note: `send` ack omits `status` field and matches `{v:1, space_id, request_id, message_id, run_id}`. `cancel` ack matches `{v:1, space_id, request_id, run_id, status:"cancelling"}`.
