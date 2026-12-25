import type { ReactNode } from 'react'

/** `https:`, `mailto:`, `//host` and the like: it leads out of Polvo. */
export const leavesPolvo = (href: string) => /^(?:\/\/|[a-z][a-z\d+.-]+:)/i.test(href)

/**
 * A link in Markdown that is only read. An address opens beside Polvo, and `#part` moves in the page. Any other
 * would load Polvo anew, such as the empty one that is left of an address that is not allowed: only its words stay.
 */
export function WebLink({ href = '', children }: { href?: string; children?: ReactNode }) {
  if (href.startsWith('#')) return <a href={href}>{children}</a>
  if (!leavesPolvo(href)) return <span title="This link cannot be opened here">{children}</span>
  return (
    <a href={href} target="_blank" rel="noopener noreferrer">
      {children}
    </a>
  )
}
