import { askFirst } from './OpenAddress'
import { webAddress } from './webAddress'

/**
 * The page's own rules stand before it, so they hold before any of it is read. It loads nothing: no request, and
 * no picture but one in the page itself. The base makes `#part` a place in the page, not in the app.
 */
const rules = (scripts: string) =>
  `<meta http-equiv="Content-Security-Policy" content="default-src 'none'; form-action 'none'; ${scripts}style-src 'unsafe-inline'; img-src data:"><base href="about:srcdoc">`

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

/** The page for a frame without scripts: its links to the web go to a tab of Polvo that asks first. */
export function stillPage(html: string): string {
  const page = new DOMParser().parseFromString(html, 'text/html')
  // `preconnect` and `dns-prefetch` reach a server and no policy stops them. The other links could load nothing.
  // Pages in frames and templates would hide a link from here, and a drawing can change where its link goes.
  for (const node of page.querySelectorAll('link, base, iframe, template, [attributeName$="href" i]')) node.remove()
  for (const node of page.querySelectorAll('*')) {
    node.removeAttribute('target')
    // The pictures of a drawing stay. The policy decides what they load.
    if (/^(fe)?image$/i.test(node.localName)) continue
    for (const name of ['href', 'xlink:href']) {
      const href = node.getAttribute(name)?.trim()
      if (href === undefined || href.startsWith('#')) continue
      const address = webAddress(href)
      node.removeAttribute(name)
      if (!address) continue
      node.setAttribute(name, askFirst(address))
      node.setAttribute('target', '_blank')
      node.setAttribute('rel', 'noopener')
    }
  }
  return rules('') + page.documentElement.outerHTML
}
