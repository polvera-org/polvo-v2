import { memo, useMemo, type ReactNode } from 'react'
import ReactMarkdown from 'react-markdown'
import remarkGfm from 'remark-gfm'
import { pictureUrl } from '../../api/client'
import type { MessageRecord } from '../../api/types'
import { splitAttachments } from './attachmentLinks'
import { cardFile, ChatLink, LinksContext, type Links } from './ChatLink'
import { CodeBlock } from './CodeBlock'
import { markLoneLinks } from './fileCards'
import { FileChips, isPicture } from './FileChips'
import './chatMarkdown.css'

const remarkPlugins = [remarkGfm]

function ChatTable({ children }: { children?: ReactNode }) {
  return (
    <div className="pv-content-chat-table">
      <table>{children}</table>
    </div>
  )
}

type Hast = { type: string; tagName?: string; properties?: Record<string, unknown>; value?: string; children?: Hast[] }

/** One line in which nothing is hidden or turns the direction of the text, as `one_line` of the server makes it. */
const oneLine = (text: unknown) =>
  String(text ?? '')
    .replace(/[\s\p{Cc}\p{Cf}\p{Default_Ignorable_Code_Point}]+/gu, ' ')
    .trim()

/** Text that cannot change how the text around it reads. */
const apart = (value: string, dir = 'auto'): Hast => ({
  type: 'element',
  tagName: 'bdi',
  properties: { dir },
  children: [{ type: 'text', value }],
})

/**
 * Puts the words of an image where it is, so that nothing loads, and the address that a click opens beside them:
 * the image's own, or that of the link it is in. The words are a stranger's, so the address is never part of them.
 */
const imagesAsLinks = () => (tree: Hast) => {
  /** Whether there was an image in `node`. */
  const walk = (node: Hast, link?: Hast): boolean => {
    let found = false
    node.children = node.children?.flatMap((child) => {
      if (child.tagName !== 'img') {
        found = walk(child, child.tagName === 'a' ? child : link) || found
        return [child]
      }
      found = true
      const { src, alt } = child.properties ?? {}
      const words = oneLine(alt)
      if (link) return [apart(words || 'image')]
      const address: Hast = { type: 'element', tagName: 'a', properties: { href: src }, children: [apart(oneLine(src), 'ltr')] }
      return words ? [apart(words), { type: 'text', value: ' ' }, address] : [address]
    })
    if (found && node === link) {
      const address = apart(oneLine(node.properties?.href), 'ltr')
      node.children?.push({ type: 'text', value: ' (' }, address, { type: 'text', value: ')' })
    }
    return found
  }
  walk(tree)
}
const plugins = [markLoneLinks]
const withoutImages = [imagesAsLinks, markLoneLinks]

const components = { a: ChatLink, table: ChatTable, pre: CodeBlock }

/**
 * Kept until its text changes: a long chat is costly to parse again each time a pane or a sidebar moves.
 * `outside`: the chat holds text from outside, which can make an agent repeat an image of a stranger. Loading
 * it would tell the stranger that the chat was opened, so it is shown as a link.
 */
const ChatMarkdown = memo(function ChatMarkdown({ id, text, outside }: { id: string; text: string; outside: boolean }) {
  if (!text) return null
  return (
    <div className="pv-content-chat-markdown" data-message={id}>
      <ReactMarkdown remarkPlugins={remarkPlugins} rehypePlugins={outside ? withoutImages : plugins} components={components}>
        {text}
      </ReactMarkdown>
    </div>
  )
})

/**
 * The files that an answer shows as cards. It reads the messages as `ChatMarkdown` does, so that one rule
 * says what a card is.
 */
export function cardedFiles(
  messages: MessageRecord[],
  outside: boolean,
  ...folders: [author: string, projects: Parameters<typeof cardFile>[2], agents: Parameters<typeof cardFile>[3]]
): Set<string> {
  const files = new Set<string>()
  const collect = () => (tree: Hast) => {
    const walk = (node: Hast) => {
      if (node.properties?.dataAlone !== undefined) {
        const file = cardFile(String(node.properties.href ?? ''), ...folders)
        if (file) files.add(file)
      }
      node.children?.forEach(walk)
    }
    walk(tree)
  }
  const rehypePlugins = [...(outside ? withoutImages : plugins), collect]
  // A message with a `source` is shown as typed. `ReactMarkdown` holds no state, so it can be called to read.
  for (const { text, source } of messages) if (!source) ReactMarkdown({ children: text, remarkPlugins, rehypePlugins })
  return files
}

/** Whether a chat holds text from outside Polvo. `loaded`: the server says so of all of it, also of what is
 *  not here. One from outside can also come after. */
export const holdsOutsideText = (loaded: boolean, messages: MessageRecord[]) =>
  loaded || messages.some((m) => m.role === 'outside' || m.source)

/** The words of a message. The owner's message also names its files, which `MessageFiles` shows. */
export const messageText = ({ role, text }: MessageRecord) => (role === 'user' ? splitAttachments(text).text : text)

/**
 * What a message says, the same in a chat and in the log of a turn. The owner's is shown as typed. So is one
 * from outside, or with a `source`: it holds a stranger's text, and Markdown would load the stranger's images
 * and dress up their links. The rest is Markdown. `outside`: its chat holds text from outside.
 * `author` is the agent who wrote it, and `open` lets its links open a file.
 */
export function MessageText({
  message,
  outside,
  author,
  open,
  live,
}: { message: MessageRecord; outside: boolean } & Partial<Links>) {
  const links = useMemo(() => (open ? { author, open, live } : null), [author, open, live])
  const text = messageText(message)
  // A chat marks these on the element around the text.
  const wrapped = message.role === 'user' || message.role === 'outside'
  if (wrapped || message.source) {
    return text ? (
      <p className="pv-content-plain" data-message={wrapped ? undefined : message.id}>
        {text}
      </p>
    ) : null
  }
  return (
    <LinksContext value={links}>
      <ChatMarkdown id={message.id} text={text} outside={outside} />
    </LinksContext>
  )
}

/** The files that the owner attached to a message. */
export function MessageFiles({ message, spaceId, threadId }: { message: MessageRecord; spaceId: string; threadId: string }) {
  const names = message.role === 'user' ? splitAttachments(message.text).names : []
  if (!names.length) return null
  const files = names.map((name) => ({ name, src: isPicture(name) ? pictureUrl(spaceId, threadId, name) : undefined }))
  return <FileChips files={files} />
}
