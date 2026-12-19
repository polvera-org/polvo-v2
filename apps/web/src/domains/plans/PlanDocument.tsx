import { useEffect, useMemo, useState } from 'react'
import { ArrowUpRightIcon, GraphIcon } from '@phosphor-icons/react'
import ReactMarkdown, { type Components } from 'react-markdown'
import { readFlow, readPlan, type Flow } from './flow'
import type { Agent, Doc, Open } from '../../shared/model'
import { WorkPlan } from '../plans/WorkPlan'

function percent(flow: Flow) {
  return Math.round((100 * flow.tasks.filter((t) => t.state === 'Done').length) / flow.tasks.length)
}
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
export function PlanAttachment({ doc, preview }: { doc: Doc; preview: (path: string) => void }) {
  const plan = useMemo(() => readPlan(doc), [doc])
  const flow = 'tasks' in plan ? plan : null
  return (
    <div className="plan-attachment" title={doc.path}>
      <GraphIcon className="plan-symbol" size={34} />
      <div className="plan-caption">
        <strong>{flow?.title ?? doc.path.split('/').at(-1)}</strong>
        <small>
          {flow
            ? `${flow.tasks.length} tasks · ${new Set(flow.tasks.map((t) => t.agent)).size} agents · ${percent(flow)}%`
            : 'Check plan format'}
        </small>
      </div>
      <button onClick={() => preview(doc.path)}>
        View plan <ArrowUpRightIcon size={14} />
      </button>
      {flow && <Progress value={percent(flow)} />}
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
  const plan = useMemo(() => (/\.plan$/i.test(doc.path) ? readPlan(doc) : null), [doc])
  const components = useMemo<Components>(
    () => ({
      h1: ({ children }) => {
        if (!plan || 'error' in plan) return <h1>{children}</h1>
        const value = percent(plan)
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
