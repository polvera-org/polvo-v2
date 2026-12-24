import { memo, type ReactNode } from 'react'
import ReactMarkdown from 'react-markdown'
import remarkGfm from 'remark-gfm'
import type { MessageRecord } from '../../api/types'
import { CodeBlock } from './CodeBlock'
import './chatMarkdown.css'

const remarkPlugins = [remarkGfm]

function ChatLink({ href, children }: { href?: string; children?: ReactNode }) {
  return (
    <a href={href} target="_blank" rel="noopener noreferrer">
      {children}
    </a>
  )
}

function ChatTable({ children }: { children?: ReactNode }) {
  return (
    <div className="pv-content-chat-table">
      <table>{children}</table>
    </div>
  )
}

type Hast = { type: string; tagName?: string; properties?: Record<string, unknown>; value?: string; children?: Hast[] }

/** Puts a link with its whole address where an image is, so that nothing loads. In a link it is only text. */
const imagesAsLinks = () => (tree: Hast) => {
  const walk = (node: Hast, linked: boolean) => {
    for (const child of node.children ?? []) {
      if (child.tagName === 'img') {
        const { src, alt } = child.properties ?? {}
        child.tagName = linked ? 'span' : 'a'
        child.properties = linked ? {} : { href: src }
        child.children = [{ type: 'text', value: alt ? `${alt} (${src})` : `${src}` }]
      } else walk(child, linked || child.tagName === 'a')
    }
  }
  walk(tree, false)
}
const withoutImages = [imagesAsLinks]

const components = { a: ChatLink, table: ChatTable, pre: CodeBlock }

/**
 * Kept until its text changes: a long chat is costly to parse again each time a pane or a sidebar moves.
 * `outside`: the chat holds text from outside, which can make an agent repeat an image of a stranger. Loading
 * it would tell the stranger that the chat was opened, so it is shown as a link.
 */
export const ChatMarkdown = memo(function ChatMarkdown({ text, outside }: { text: string; outside: boolean }) {
  if (!text) return null
  return (
    <div className="pv-content-chat-markdown">
      <ReactMarkdown remarkPlugins={remarkPlugins} rehypePlugins={outside ? withoutImages : undefined} components={components}>
        {text}
      </ReactMarkdown>
    </div>
  )
})

/** What a message says. One with a `source` holds a stranger's text, whatever its role: it is shown
 *  as it was written, as Markdown would load the stranger's images and dress up their links.
 *  `outside`: its chat holds such a message, this one or another. */
export function MessageText({ message, outside }: { message: MessageRecord; outside: boolean }) {
  if (message.source) return <p className="pv-content-plain">{message.text}</p>
  return <ChatMarkdown text={message.text} outside={outside} />
}
