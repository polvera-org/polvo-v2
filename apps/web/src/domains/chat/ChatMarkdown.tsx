import { memo, type ReactNode } from 'react'
import ReactMarkdown from 'react-markdown'
import remarkGfm from 'remark-gfm'
import type { MessageRecord } from '../../api/types'
import { WebLink } from '../../shared/markdown/WebLink'
import { CodeBlock } from './CodeBlock'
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
const withoutImages = [imagesAsLinks]

const components = { a: WebLink, table: ChatTable, pre: CodeBlock }

/**
 * Kept until its text changes: a long chat is costly to parse again each time a pane or a sidebar moves.
 * `outside`: the chat holds text from outside, which can make an agent repeat an image of a stranger. Loading
 * it would tell the stranger that the chat was opened, so it is shown as a link.
 */
const ChatMarkdown = memo(function ChatMarkdown({ id, text, outside }: { id: string; text: string; outside: boolean }) {
  if (!text) return null
  return (
    <div className="pv-content-chat-markdown" data-message={id}>
      <ReactMarkdown remarkPlugins={remarkPlugins} rehypePlugins={outside ? withoutImages : undefined} components={components}>
        {text}
      </ReactMarkdown>
    </div>
  )
})

/** Whether a chat holds text from outside Polvo. `loaded`: the server says so of all of it, also of what is
 *  not here. One from outside can also come after. */
export const holdsOutsideText = (loaded: boolean, messages: MessageRecord[]) =>
  loaded || messages.some((m) => m.role === 'outside' || m.source)

/** What a message says. One with a `source` holds a stranger's text, whatever its role: it is shown
 *  as it was written, as Markdown would load the stranger's images and dress up their links.
 *  `outside`: its chat holds such a message, this one or another. */
export function MessageText({ message, outside }: { message: MessageRecord; outside: boolean }) {
  if (message.source) return <p className="pv-content-plain" data-message={message.id}>{message.text}</p>
  return <ChatMarkdown id={message.id} text={message.text} outside={outside} />
}
