import { find } from 'linkifyjs'

/** A web page, a mail address, or a path or part (`#part`) without a scheme. Browsers skip spaces and signs that nobody sees. */
export function allowedLink(href: string): boolean {
  const scheme = /^([a-z][a-z\d+.-]*):/i.exec(href.replace(/[\s\p{C}]/gu, ''))?.[1]
  return !scheme || /^(?:https?|mailto)$/i.test(scheme)
}

export const isWebAddress = (href: string) => /^(?:https?|mailto):/i.test(href)

/** Names of files whose ending is also that of a country or of a kind of website. */
const fileName = /^[^/]+\.(?:md|sh|py|rs|pl|zip|mov)$/i

/**
 * The address for a link from what the owner typed: `example.com` becomes `https://example.com`. `null` when such a
 * link is not allowed. A file keeps its name, and `isFile` knows the files that are there.
 */
export function linkAddress(typed: string, isFile?: (href: string) => boolean): string | null {
  const text = typed.trim()
  if (/^(?:localhost|[\w-]+(?:\.[\w-]+)+):\d+(?:[/?#]|$)/i.test(text)) return `http://${text}`
  if (!allowedLink(text)) return null
  if (isWebAddress(text) || isFile?.(text)) return text
  if (/^www\./i.test(text)) return `https://${text}`
  const [link] = find(text)
  if (link?.value !== text || fileName.test(text)) return text
  return link.type === 'email' ? `mailto:${text}` : `https://${text}`
}
