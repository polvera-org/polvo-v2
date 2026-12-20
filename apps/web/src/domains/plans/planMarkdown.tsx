import { createContext, useContext, type ReactNode } from 'react'
import type { Components } from 'react-markdown'
import type { Agent, Doc, Open } from '../../shared/model'
import { readFlow, type Flow } from './flow'
import { flowPercent } from './planProgress'
import { WorkPlan } from './WorkPlan'

export type PlanViewValue = {
  plan: Flow | { error: string } | null
  docs: Doc[]
  agents: Agent[]
  open: Open
}

export const PlanViewContext = createContext<PlanViewValue>({
  plan: null,
  docs: [],
  agents: [],
  open: () => {},
})

export function Progress({ value }: { value: number }) {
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
  node?: { children: Array<{ type: string; tagName?: string; children?: Array<{ type: string; value?: string }>; properties?: { className?: unknown } }> }
  children?: ReactNode
  renderMermaid: (source: string) => ReactNode
}) {
  const view = useContext(PlanViewContext)
  const code = node?.children[0]
  if (code?.type === 'element' && code.tagName === 'code' && code.children?.[0]?.type === 'text') {
    const source = code.children[0].value ?? ''
    const classes = code.properties?.className
    if (Array.isArray(classes)) {
      if (classes.includes('language-mermaid')) return renderMermaid(source)
      if (classes.includes('language-polvo:flow')) {
        const flow = view.plan ?? readFlow(source, 'Execution flow')
        if ('error' in flow) return view.plan ? null : <p className="flow-error">{flow.error}</p>
        return <WorkPlan {...flow} docs={view.docs} agents={view.agents} open={view.open} />
      }
    }
  }
  return <pre>{children}</pre>
}

export function planMarkdownComponents(
  renderMermaid: (source: string) => ReactNode,
): Components {
  return {
    h1: ({ children }) => <PlanHeading>{children}</PlanHeading>,
    pre: ({ node, children }) => (
      <PlanPre node={node as never} renderMermaid={renderMermaid}>
        {children}
      </PlanPre>
    ),
  }
}
