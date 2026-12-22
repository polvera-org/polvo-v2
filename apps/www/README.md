# polvo.work

The public site: the landing page, the waitlist, and the Terms and Privacy pages. A static build;
nothing here runs on a server.

```bash
npm run dev:www     # http://localhost:4400
npm run build:www   # type-check, then build to apps/www/dist
```

## How it is built

`build.mjs` runs the Vite build, then renders the landing and the waitlist page in each language
into the HTML (`src/prerender.tsx`), each with its own title, description, canonical address,
`hreflang` links and share card. The browser takes over that markup, so the page reads without
JavaScript; only joining the waitlist needs it, and the page says so.

| Address        | File               | Language |
| -------------- | ------------------ | -------- |
| `/`            | `index.html`       | en-US    |
| `/pt`          | `pt.html`          | pt-BR    |
| `/waitlist`    | `waitlist.html`    | en-US    |
| `/pt/waitlist` | `pt/waitlist.html` | pt-BR    |

## What the host must do

Serve `dist` with `try_files {path} {path}.html /index.html`, so `/pt`, `/waitlist`,
`/pt/waitlist`, `/terms` and `/privacy` reach their own pages.

## The waitlist

The form posts to the forms server (`https://api.polvo.work`, or `VITE_FORMS_API` at build time).
`src/waitlist/form.json` is that server's form: its field names and option values are what gets
stored, so change them there first. The words people read are in `src/content/`, one file per
language, and a test fails when a question or option has no label in either.

On the landing the optional questions open in a dialog; on `/waitlist` they sit in the page.
Every step can be skipped. The last one holds the Terms tick the server requires, so skipping it
sends nothing and leaves the saved answers as they are.

Never test against the real server. Build with `VITE_FORMS_API` pointing at a local stand-in.

## Languages

`en-US` and `pt-BR`, and the address says which: nothing about the language is stored. A
Portuguese browser that opens `/` is sent to `/pt` before the page paints (the inline script
`vite.config.ts` writes from `addressFor` in `src/locale.ts`). Switching to English adds
`?lang=en-US`, which is what keeps that choice in a Portuguese browser; old `?lang=pt-BR` links
open the Portuguese page. The legal pages are English only: `legal/*.md` is the approved text and
the build sets it into the pages unchanged.

The version in the early-access note is read from the workspace `Cargo.toml` at build time.
