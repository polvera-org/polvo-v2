import type { ReactNode } from 'react'
import type { WikiLinkItem } from '../../api'
import { isAddress, readNoteLink } from '../../shared/markdown/noteLink'
import { leavesPolvo, WebLink } from '../../shared/markdown/WebLink'
import type { Doc, Open } from '../../shared/model'
import { Button } from '../../ui/Button'
import { targetPath } from './noteGraph'

/** The links of the note that is shown. The list is `null` until the server has answered. */
export type NoteLinks = { path: string; list: WikiLinkItem[] | null }

type Node = { type: string; value?: string; url?: string; children?: Node[] }

/** Remark plugin: turns `[[Note]]`, `[[Note#Part]]` and `[[Note|words]]` into links. */
export function remarkWikiLinks() {
  return (tree: Node) => split(tree)
}

function split(node: Node) {
  node.children = node.children?.flatMap((child) => {
    if (child.type === 'text') return splitText(child.value ?? '')
    // A link cannot hold another link.
    if (child.type !== 'link' && child.type !== 'linkReference') split(child)
    return [child]
  })
}

function splitText(text: string): Node[] {
  // The odd parts are the insides of the double brackets.
  return text.split(/\[\[([^\]]+)\]\]/).flatMap((part, i): Node[] => {
    if (i % 2 === 0) return part ? [{ type: 'text', value: part }] : []
    const { name, href, words } = readNoteLink(part)
    if (!name || isAddress(name)) return [{ type: 'text', value: `[[${part}]]` }]
    return [{ type: 'link', url: href, children: [{ type: 'text', value: words }] }]
  })
}

/** What a link points to, without its part of the page. */
export function decodeHref(href: string): string {
  const target = href.split('#')[0]
  try {
    return decodeURIComponent(target)
  } catch {
    // A percent sign that is only a percent sign.
    return target
  }
}

/** The file that a link in a note leads to, or `null` when it leads to none. */
export function linkedFile(href: string, { path, list }: NoteLinks, docs: Doc[]): string | null {
  const raw = decodeHref(href)
  const link = list?.find((item) => item.raw_target === raw)
  if (link?.resolved_path) return link.resolved_path
  const file = targetPath(raw, path)
  return docs.some((doc) => doc.path === file) ? file : null
}

/** A link in a note. One that leads to another file opens it in Polvo. */
export function NoteLink({
  href = '',
  children,
  links,
  docs,
  open,
}: {
  href?: string
  children?: ReactNode
  links: NoteLinks
  docs: Doc[]
  open: Open
}) {
  if (!href || href.startsWith('#') || leavesPolvo(href)) return <WebLink href={href}>{children}</WebLink>
  const file = linkedFile(href, links, docs)
  if (!file)
    return (
      <span className="note-link-missing" title={links.list ? 'This note does not exist yet' : undefined}>
        {children}
      </span>
    )
  return (
    <Button
      variant="link"
      className="note-link"
      title={file}
      onClick={(e) => open({ kind: 'file', id: file }, e.shiftKey)}
    >
      {children}
    </Button>
  )
}
