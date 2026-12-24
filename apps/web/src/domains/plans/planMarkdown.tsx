import { createContext, useContext, type ReactNode } from 'react'
import type { Components } from 'react-markdown'
import { Code } from '../../shared/Code'
import { WebLink } from '../../shared/markdown/WebLink'
import type { Agent, Doc, Open } from '../../shared/model'
import { readFlow, type Flow } from './flow'
import { flowPercent } from './planProgress'
import { NoteLink, type NoteLinks } from '../wiki/noteLinks'
import { WorkPlan } from './WorkPlan'

export type PlanViewValue = {
  plan: Flow | { error: string } | null
  docs: Doc[]
  agents: Agent[]
  open: Open
  /** For a note of the wiki: where its links lead. */
  links?: NoteLinks
}

export const PlanViewContext = createContext<PlanViewValue>({
  plan: null,
  docs: [],
  agents: [],
  open: () => {},
})

function Progress({ value }: { value: number }) {
  return (
    <div
      className="pv-content-progress"
      role="progressbar"
      aria-label="Plan completion"
      aria-valuenow={value}
    >
      <span style={{ width: `${value}%` }} />
    </div>
  )
}

function PlanHeading({ children }: { children?: ReactNode }) {
  const { plan } = useContext(PlanViewContext)
  if (!plan || 'error' in plan) return <h1>{children}</h1>
  const value = flowPercent(plan)
  return (
    <header className="plan-heading">
      <h1>{children}</h1>
      <strong>{value}%</strong>
      <Progress value={value} />
    </header>
  )
}

function PlanPre({
  node,
  children,
  renderMermaid,
}: {
  node?: {
    children: Array<{
      type: string
      tagName?: string
      children?: Array<{ type: string; value?: string }>
      properties?: { className?: unknown }
    }>
  }
  children?: ReactNode
  renderMermaid: (source: string) => ReactNode
}) {
  const view = useContext(PlanViewContext)
  const code = node?.children[0]
  if (code?.type === 'element' && code.tagName === 'code' && code.children?.[0]?.type === 'text') {
    const source = code.children[0].value ?? ''
    const classes = code.properties?.className
    const language = Array.isArray(classes)
      ? classes.find((name) => name.startsWith('language-'))?.slice('language-'.length)
      : undefined
    if (language === 'mermaid') return renderMermaid(source)
    if (language === 'polvo:flow') {
      const flow = view.plan ?? readFlow(source, 'Execution flow')
      if ('error' in flow) return view.plan ? null : <p className="flow-error">{flow.error}</p>
      return <WorkPlan {...flow} docs={view.docs} agents={view.agents} open={view.open} />
    }
    return (
      <pre>
        <Code text={source} language={language} />
      </pre>
    )
  }
  return <pre>{children}</pre>
}

function MarkdownLink({ href, children }: { href?: string; children?: ReactNode }) {
  const { links, docs, open } = useContext(PlanViewContext)
  if (!links) return <WebLink href={href}>{children}</WebLink>
  return (
    <NoteLink href={href} links={links} docs={docs} open={open}>
      {children}
    </NoteLink>
  )
}

export function planMarkdownComponents(renderMermaid: (source: string) => ReactNode): Components {
  return {
    a: ({ href, children }) => <MarkdownLink href={href}>{children}</MarkdownLink>,
    // As in the editor: a wide table scrolls by itself.
    table: ({ children }) => (
      <div className="tableWrapper">
        <table>{children}</table>
      </div>
    ),
    h1: ({ children }) => <PlanHeading>{children}</PlanHeading>,
    pre: ({ node, children }) => (
      <PlanPre node={node as never} renderMermaid={renderMermaid}>
        {children}
      </PlanPre>
    ),
  }
}
