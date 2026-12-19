import { useEffect, useMemo, useState } from 'react'
import { ArrowUpRightIcon, GraphIcon } from '@phosphor-icons/react'
import ReactMarkdown, { type Components } from 'react-markdown'
import type { PlanRunSnapshot } from '../../api/planTypes'
import { planPath, readFlow, readPlan, type Flow } from './flow'
import type { Agent, Doc, Open } from '../../shared/model'
import { WorkPlan } from '../plans/WorkPlan'
import { applySnapshotToFlow, flowPercent, latestRunForPath, snapshotAgentCount, snapshotPercent } from './planProgress'
import { usePlanRunsContext } from './PlanRunsProvider'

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

function usePlanFlow(doc: Doc): Flow | { error: string } | null {
  const { live, runs } = usePlanRunsContext()
  return useMemo(() => {
    if (!/\.plan$/i.test(doc.path)) return null
    const parsed = readPlan(doc, !live && doc.path === planPath)
    if ('error' in parsed || !live) return parsed
    const snapshot = latestRunForPath(runs, doc.path)
    if (!snapshot) return parsed
    return applySnapshotToFlow(parsed, snapshot, doc.path, doc.revision)
  }, [doc, live, runs])
}

export function PlanAttachment({ doc, preview }: { doc: Doc; preview: (path: string) => void }) {
  const plan = usePlanFlow(doc)
  const flow = plan && 'tasks' in plan ? plan : null
  const value = flow ? flowPercent(flow) : 0
  return (
    <div className="plan-attachment" title={doc.path}>
      <GraphIcon className="plan-symbol" size={34} />
      <div className="plan-caption">
        <strong>{flow?.title ?? doc.path.split('/').at(-1)}</strong>
        <small>
          {flow
            ? `${flow.tasks.length} tasks · ${new Set(flow.tasks.map((t) => t.agent)).size} agents · ${value}%`
            : 'Check plan format'}
        </small>
      </div>
      <button onClick={() => preview(doc.path)}>
        View plan <ArrowUpRightIcon size={14} />
      </button>
      {flow && <Progress value={value} />}
    </div>
  )
}

export function PlanRunAttachment({
  snapshot,
  preview,
}: {
  snapshot: PlanRunSnapshot
  preview: (path: string) => void
}) {
  const path = snapshot.source_path
  if (!path) return null
  const value = snapshotPercent(snapshot)
  return (
    <div className="plan-attachment" title={path}>
      <GraphIcon className="plan-symbol" size={34} />
      <div className="plan-caption">
        <strong>{snapshot.title ?? path.split('/').at(-1)}</strong>
        <small>
          {snapshot.nodes.length} tasks · {snapshotAgentCount(snapshot)} agents · {value}%
        </small>
      </div>
      <button onClick={() => preview(path)}>
        View plan <ArrowUpRightIcon size={14} />
      </button>
      <Progress value={value} />
    </div>
  )
}

// Render locally in an image, not as markup inserted into the workspace DOM.
function Mermaid({ source }: { source: string }) {
  const [url, setUrl] = useState<string>()
  useEffect(() => {
    let current = true
    import('beautiful-mermaid')
      .then(({ renderMermaidSVG }) => {
        if (!current) return
        const svg = renderMermaidSVG(source, {
          transparent: true,
          padding: 10,
          font: 'sans-serif',
          accent: '#0089a3',
        })
        setUrl('data:image/svg+xml;charset=utf-8,' + encodeURIComponent(svg))
      })
      .catch(() => {
        if (current) setUrl('')
      })
    return () => {
      current = false
    }
  }, [source])
  if (url === undefined) return <p>Rendering diagram…</p>
  return url ? (
    <img
      className="plan-diagram"
      src={url}
      alt={`Mermaid diagram: ${source}`}
      onError={() => setUrl('')}
    />
  ) : (
    <pre>
      <code>{source}</code>
    </pre>
  )
}

export function MarkdownDocument({
  doc,
  docs,
  agents,
  open,
}: {
  doc: Doc
  docs: Doc[]
  agents: Agent[]
  open: Open
}) {
  const plan = usePlanFlow(doc)
  const components = useMemo<Components>(
    () => ({
      h1: ({ children }) => {
        if (!plan || 'error' in plan) return <h1>{children}</h1>
        const value = flowPercent(plan)
        return (
          <header className="plan-heading">
            <h1>{children}</h1>
            <strong>{value}%</strong>
            <Progress value={value} />
          </header>
        )
      },
      pre: ({ node, children }) => {
        const code = node?.children[0]
        if (code?.type === 'element' && code.tagName === 'code' && code.children[0]?.type === 'text') {
          const source = code.children[0].value
          const classes = code.properties.className
          if (Array.isArray(classes)) {
            if (classes.includes('language-mermaid')) return <Mermaid key={source} source={source} />
            if (classes.includes('language-polvo:flow')) {
              const flow = plan ?? readFlow(source, 'Execution flow')
              if ('error' in flow) return plan ? null : <p className="flow-error">{flow.error}</p>
              return <WorkPlan key={source} {...flow} docs={docs} agents={agents} open={open} />
            }
          }
        }
        return <pre>{children}</pre>
      },
    }),
    [plan, docs, agents, open],
  )
  return (
    <>
      {plan && 'error' in plan && (
        <p className="flow-error" role="alert">
          {plan.error} Choose Edit to correct the plan.
        </p>
      )}
      <ReactMarkdown components={components}>{doc.text}</ReactMarkdown>
    </>
  )
}
