import { createContext, useContext, type ReactNode } from 'react'
import { leavesPolvo, WebLink } from '../../shared/markdown/WebLink'
import type { Open } from '../../shared/model'
import { Button } from '../../ui/Button'
import { BackendContext } from '../backend/BackendProvider'
import { agentPathToUi, type ProjectFolder } from '../files/spaceFilePaths'
import { targetPath } from '../wiki/noteGraph'
import { decodeHref } from '../wiki/noteLinks'

/** Who wrote the text that is shown, and how its links open a file. */
export type Links = { author?: string; open: Open }
export const LinksContext = createContext<Links | null>(null)

/** The path in the space of what a link of `author` leads to, whether it is there or not. `null` for any other link. */
export function chatFile(href: string, author: string | undefined, projects: ProjectFolder[]): string | null {
  if (!href || href.startsWith('#') || leavesPolvo(href)) return null
  // Agents also name a line, as in `main.rs:12`.
  let target = decodeHref(href).replace(/(?::\d+){1,2}$/, '')
  if (!target.startsWith('/')) {
    // From the root of the space, and `deliverables/` from the folder of the one who wrote it.
    const path = targetPath(target, '')
    target = `/workspace/${path.startsWith('deliverables/') ? 'self/' : ''}${path}`
  }
  return agentPathToUi(target, projects, author)
}

/** A link in a chat. One that leads to a file of the space opens it beside the chat, which says so when it is not there. */
export function ChatLink({ href = '', children }: { href?: string; children?: ReactNode }) {
  const links = useContext(LinksContext)
  const { projects } = useContext(BackendContext)
  const file = links && chatFile(href, links.author, projects)
  if (!file) return <WebLink href={href}>{children}</WebLink>
  return (
    <Button variant="link" className="note-link" title={file} onClick={() => links.open({ kind: 'file', id: file }, true)}>
      {children}
    </Button>
  )
}
