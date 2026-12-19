import { useEffect, useMemo, useState } from 'react'
import { ArrowUpRightIcon, GraphIcon } from '@phosphor-icons/react'
import ReactMarkdown from 'react-markdown'
import remarkGfm from 'remark-gfm'
import type { PlanRunSnapshot } from '../../api/planTypes'
import { planPath, readPlan, type Flow } from './flow'
import type { Agent, Doc, Open } from '../../shared/model'
import { flowFromSnapshot, flowPercent, latestRunForPath, snapshotAgentCount, snapshotPercent } from './planProgress'
import { usePlanRunsContext } from './PlanRunsProvider'
import { PlanViewContext, planMarkdownComponents } from './planMarkdown'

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
    if (!live) return parsed
    const snapshot = latestRunForPath(runs, doc.path)
    if (!snapshot) return parsed
    const title = 'error' in parsed ? (snapshot.title ?? doc.path) : parsed.title
    return flowFromSnapshot(snapshot, title)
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
  const view = useMemo(() => ({ plan, docs, agents, open }), [plan, docs, agents, open])
  const components = useMemo(
    () => planMarkdownComponents((source) => <Mermaid key={source} source={source} />),
    [],
  )
  return (
    <PlanViewContext.Provider value={view}>
      {plan && 'error' in plan && (
        <p className="flow-error" role="alert">
          {plan.error} Choose Edit to correct the plan.
        </p>
      )}
      <ReactMarkdown remarkPlugins={[remarkGfm]} components={components}>
        {doc.text}
      </ReactMarkdown>
    </PlanViewContext.Provider>
  )
}
