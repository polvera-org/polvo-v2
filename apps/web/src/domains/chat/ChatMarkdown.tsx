import type { ReactNode } from 'react'
import ReactMarkdown from 'react-markdown'
import remarkGfm from 'remark-gfm'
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

export function ChatMarkdown({ text }: { text: string }) {
  if (!text) return null
  return (
    <div className="pv-content-chat-markdown">
      <ReactMarkdown remarkPlugins={remarkPlugins} components={components}>
        {text}
      </ReactMarkdown>
    </div>
  )
}
