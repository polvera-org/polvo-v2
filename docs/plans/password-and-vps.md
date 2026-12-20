# Password and VPS

Issue #7. Run Polvo on a VPS, open it from any browser, and sign in with one password.

## What the code does today

- `AuthService` makes a pairing code at every start. It works once, for 10 minutes. A good code makes a row in `auth_sessions` and sets the cookie `polvo_session`, with no `Max-Age`, so the browser drops it when it closes.
- `auth_sessions` already has an `expires_at` column. Nothing writes or reads it.
- The health check needs a login, unlike the issue says. The web app uses its `401` to show the pairing screen. The pairing route and the page itself are the only things open without a login.
- `check_request_source` accepts only `Host: 127.0.0.1:<port>` or `localhost:<port>`, and the same two origins. Through a proxy on a domain, every request gets `403 forbidden_origin`.
- The installer copies the binary to `~/.local/bin` and can write a systemd user unit, `polvo --no-open`. A user unit starts at boot only if the user has lingering on.
- Sandcrab's own installer puts `crabd` in `~/.sandcrab/dist/current/crabd`, where Polvo looks by default. Its `templates/build.sh base ts-dev` builds and pins the `ts-dev` image. Both need glibc 2.39 or newer: Ubuntu 24.04, Debian 13.
- Caddy keeps the `Host` header of the request when it proxies, so Polvo sees the domain.

## Decisions

1. **One password, in a file.** `password-hash` in the data folder, next to `install.key`, holds the argon2 hash. It is written to a temporary file with mode 0600 and renamed. Every secret file is written that way. The server reads the file at each sign-in, so the file is the only truth. No new table.
2. **First run needs the pairing code and a new password.** `POST /api/v1/auth/setup` with both sets the password and signs the browser in. It refuses once a password exists. The code no longer expires: it works until a password exists. It has 48 random bits, so the setup does not wait after a wrong code: guessing it is useless anyway, and wrong passwords cannot block the way back in after a reset. The server prints it and writes `pairing-code` only while there is no password, and deletes that file when the password is set.
3. **No password, no sessions.** At start, if there is no password, the server ends every session. This covers an upgrade from pairing and a reset with one rule.
4. **Forgotten password:** `polvo reset-password` deletes the file. The next start ends every session and prints a new code. No email.
5. **Sessions.** `POST /api/v1/auth/sign-in` with the password makes a session that ends after 30 days, in the cookie (`Max-Age`) and in `expires_at`. `Secure` is added when the public address is https. `POST /api/v1/auth/sign-out` ends the session of the request. `POST /api/v1/auth/password` needs the current password, and ends every other session. An open event stream checks its login before each event and ends when the session has ended. The page then shows the sign-in screen.
6. **Wrong passwords wait.** One counter in memory, for every client. After `n` wrong passwords in a row, the next try is refused with `429 too_many_attempts` until 250 ms × 2ⁿ⁻¹ have passed, at most 60 s. A right one resets it. Tries are checked one at a time, so parallel requests cannot pass together. Nothing is kept on disk. Because the counter is shared, someone who sends one wrong password a minute keeps new browsers from signing in; signed-in browsers and the setup keep working. A counter per client needs the client address from the proxy, and many addresses get around it; not done until it is needed.
7. **`GET /api/v1/auth` is open** and says if a password exists, so the page knows which form to show. The health check keeps its login.
8. **Public address.** `--public-url` or `POLVO_PUBLIC_URL`, such as `https://polvo.example.com`. The Host and Origin checks then also accept that address. Polvo still listens on 127.0.0.1 only. Without it nothing changes.
9. **The bearer install key stays** for scripts.
10. **The VPS guide uses what exists:** the installer and its systemd user unit, with lingering on and the public address in the unit. The installer writes `POLVO_PUBLIC_URL` into the unit when it is set. No new unit file.

## Steps

- [x] Plan.
- [x] Server: password file, setup, sign-in, sign-out, password change, delay, session expiry, no sessions without a password.
- [x] `polvo reset-password`.
- [x] `--public-url`: Host, Origin and the `Secure` cookie.
- [x] Web: first-run and sign-in screen, Account settings with password change and sign-out. Light and dark.
- [x] Contract, `CHANGES.md`, server tests, e2e spec.
- [x] VPS guide in `docs/install.md`, installer keeps the public address.
- [x] Linux test: binary built in Docker, behind Caddy with its internal certificate, signed in with curl (`scripts/rehearse-vps.sh`).

## Not here

Several users, roles, email reset, HTTPS inside Polvo. A live agent turn on Linux is tested on the real VPS.
