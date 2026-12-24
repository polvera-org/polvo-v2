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

const components = { a: ChatLink, table: ChatTable, pre: CodeBlock }

/** Kept until its text changes: a long chat is costly to parse again each time a pane or a sidebar moves. */
export const ChatMarkdown = memo(function ChatMarkdown({ text }: { text: string }) {
  if (!text) return null
  return (
    <div className="pv-content-chat-markdown">
      <ReactMarkdown remarkPlugins={remarkPlugins} components={components}>
        {text}
      </ReactMarkdown>
    </div>
  )
})

/** What a message says. One with a `source` holds a stranger's text, whatever its role: it is shown
 *  as it was written, as Markdown would load the stranger's images and dress up their links. */
export function MessageText({ message }: { message: MessageRecord }) {
  return message.source ? <p className="pv-content-plain">{message.text}</p> : <ChatMarkdown text={message.text} />
}
