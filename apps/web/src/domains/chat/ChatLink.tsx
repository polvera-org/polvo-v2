import { createContext, useContext, type ReactNode } from 'react'
import { leavesPolvo, WebLink } from '../../shared/markdown/WebLink'
import type { Open } from '../../shared/model'
import { Button } from '../../ui/Button'
import { BackendContext } from '../backend/BackendProvider'
import { agentPathToUi, type ProjectFolder } from '../files/spaceFilePaths'
import { targetPath } from '../wiki/noteGraph'
import { decodeHref } from '../wiki/noteLinks'
import { FileCard } from './FileCard'
import { isDeliverable, shortName } from './fileCards'

/** Who wrote the text that is shown, how its links open a file, and whether the turn that wrote it still runs. */
export type Links = { author?: string; open: Open; live?: boolean }
export const LinksContext = createContext<Links | null>(null)

/** The path in the space of what a link of `author` leads to, whether it is there or not. `null` for any other link. */
export function chatFile(
  href: string,
  author: string | undefined,
  projects: ProjectFolder[],
  agents: { id: string }[],
): string | null {
  if (!href || href.startsWith('#') || leavesPolvo(href)) return null
  // Agents also name a line, as in `main.rs:12`.
  let target = decodeHref(href).replace(/(?::\d+){1,2}$/, '')
  if (!target.startsWith('/')) {
    // From the root of the space, and `deliverables/` from the folder of the one who wrote it.
    const path = targetPath(target, '')
    target = `/workspace/${path.startsWith('deliverables/') ? 'self/' : ''}${path}`
  }
  const path = agentPathToUi(target, projects, author)
  const named = path?.match(/^agents\/([^/]+)\/deliverables\//)?.[1]
  const isAgent = (id?: string) => agents.some((agent) => agent.id === id)
  // An agent's id follows its name, and an old message still names the old one: its folder is the writer's.
  if (named && !isAgent(named) && isAgent(author)) return path!.replace(`agents/${named}/`, `agents/${author}/`)
  return path
}

/** The file that a link which stands alone shows as a card. `null` when it stays a link. */
export function cardFile(...link: Parameters<typeof chatFile>): string | null {
  const file = chatFile(...link)
  return file && isDeliverable(file) ? file : null
}

/** The projects and agents that links are read against. */
export function useLinkFolders() {
  const { projects, detail, space } = useContext(BackendContext)
  // Just after a change of space the details are still those of the one before.
  return { projects, agents: detail && detail.id === space?.id ? detail.agents : [] }
}

/**
 * A link in a chat. One that leads to a file of the space opens it beside the chat, which says so when it is
 * not there. One to a file that an agent made is a card when it stands alone (`data-alone`).
 */
export function ChatLink({
  href = '',
  children,
  'data-alone': alone,
}: {
  href?: string
  children?: ReactNode
  'data-alone'?: string
}) {
  const links = useContext(LinksContext)
  const { projects, agents } = useLinkFolders()
  const file = links && chatFile(href, links.author, projects, agents)
  if (!file) return <WebLink href={href}>{children}</WebLink>
  const open = () => links.open({ kind: 'file', id: file }, true)
  if (alone !== undefined && cardFile(href, links.author, projects, agents)) {
    const words = alone.trim()
    // Words that only name the file again say nothing more than the card does.
    const named =
      !words ||
      [file.slice(file.lastIndexOf('/') + 1), shortName(file)].includes(words) ||
      chatFile(words, links.author, projects, agents) === file
    return <FileCard path={file} label={named ? undefined : words} live={links.live} open={open} />
  }
  return (
    <Button variant="link" className="note-link" title={file} onClick={open}>
      {children}
    </Button>
  )
}
