# polvo.work

The public site: the landing page, the waitlist, and the Terms and Privacy pages. A static build;
nothing here runs on a server.

```bash
npm run dev:www     # http://localhost:4400
npm run build:www   # type-check, then build to apps/www/dist
```

## What the host must do

Serve `dist` with `try_files {path} {path}.html /index.html`, so `/waitlist`, `/terms` and
`/privacy` reach their own pages.

## The waitlist

The form posts to the forms server (`https://api.polvo.work`, or `VITE_FORMS_API` at build time).
`src/waitlist/form.json` is that server's form: its field names and option values are what gets
stored, so change them there first. The words people read are in `src/content/`, one file per
language, and a test fails when a question or option has no label in either.

Never test against the real server. Build with `VITE_FORMS_API` pointing at a local stand-in.

## Languages

`en-US` and `pt-BR`. The first visit follows the browser, the switch in the nav is remembered,
and `?lang=pt-BR` or `?lang=en-US` opens the page in that language. The legal pages are English
only: `legal/*.md` is the approved text and the build sets it into the pages unchanged.
