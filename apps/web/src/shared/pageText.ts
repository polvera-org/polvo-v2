/**
 * The rules of a frame stand before anything of the page, so they hold before any of it is read. It loads nothing: no
 * request, and no picture but one in the page itself. The base makes `#part` a place in the page, not in the app.
 */
const rules = (scripts: string) =>
  `<!doctype html><meta http-equiv="Content-Security-Policy" content="default-src 'none'; form-action 'none'; ${scripts}style-src 'unsafe-inline'; img-src data:"><base href="about:srcdoc">`

/** All the text that a frame without scripts ever reads. The elements of the page are moved into it. */
export const EMPTY_PAGE = `${rules('')}<meta name="referrer" content="same-origin">`

/**
 * A link that is followed would leave the browser's error in place of the page, so none is. One to the web is
 * told to Polvo, which asks. The page can send the same message by itself, or change this script.
 */
const tellLinks = `<script>
for (const click of ['click', 'auxclick']) addEventListener(click, (event) => {
  const link = event.target.closest?.('a, area')
  const href = link?.getAttribute('href') ?? link?.getAttribute('xlink:href')
  if (href == null) return
  const to = URL.canParse(href, document.baseURI) ? new URL(href, document.baseURI).href : ''
  if (/^(about:srcdoc|javascript:)/.test(to)) return
  event.preventDefault()
  if (/^https?:/.test(to) && event.button < 2) parent.postMessage(to, '*')
}, true)
</script>`

/** The page as it is, for a frame that may run scripts. */
export const runningPage = (html: string) => rules("script-src 'unsafe-inline'; ") + tellLinks + html
