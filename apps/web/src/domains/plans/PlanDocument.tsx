import { useEffect, useMemo, useState } from 'react'
import { ArrowUpRightIcon, GraphIcon } from '@phosphor-icons/react'
import ReactMarkdown from 'react-markdown'
import remarkGfm from 'remark-gfm'
import type { PlanRunSnapshot } from '../../api/planTypes'
import { readPlan, type Flow } from './flow'
import { Code } from '../../shared/Code'
import { splitFrontmatter } from '../../shared/markdown/frontmatter'
import '../../shared/markdown/markdown.css'
import type { Agent, Doc, Open } from '../../shared/model'
import {
  flowFromSnapshot,
  flowPercent,
  latestRunForPath,
  snapshotAgentCount,
  snapshotPercent,
} from './planProgress'
import { usePlanRunsContext } from './PlanRunsProvider'
import { PlanViewContext, planMarkdownComponents, Progress } from './planMarkdown'
import { remarkWikiLinks, type NoteLinks } from '../wiki/noteLinks'
import { Button } from '../../ui/Button'

function usePlanFlow(doc: Doc): Flow | { error: string } | null {
  const { live, runs } = usePlanRunsContext()
  return useMemo(() => {
    // A `.plan` file must be a plan and says why it is not. Any other document is one when it reads
    // as one: a title and one flow block. If not, each of its flow blocks draws on its own.
    const planFile = /\.plan$/i.test(doc.path)
    if (!planFile && !doc.text.includes('polvo:flow')) return null
    const parsed = readPlan(doc)
    if (!planFile && 'error' in parsed) return null
    if (!live) return parsed
    const snapshot = latestRunForPath(runs, doc.path)
    if (!snapshot) return parsed
    const title = 'error' in parsed ? (snapshot.title ?? doc.path) : parsed.title
    return flowFromSnapshot(snapshot, title)
  }, [doc, live, runs])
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
      <Button onClick={() => preview(path)}>
        View plan <ArrowUpRightIcon size={14} />
      </Button>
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
    <img className="plan-diagram" src={url} alt={`Mermaid diagram: ${source}`} onError={() => setUrl('')} />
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
  links,
}: {
  doc: Doc
  docs: Doc[]
  agents: Agent[]
  open: Open
  /** For a note of the wiki: where its links lead. */
  links?: NoteLinks
}) {
  const plan = usePlanFlow(doc)
  const { yaml, body } = splitFrontmatter(doc.text)
  const view = useMemo(() => ({ plan, docs, agents, open, links }), [plan, docs, agents, open, links])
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
      {yaml && (
        <pre data-source="Properties">
          <Code text={yaml} language="yaml" />
        </pre>
      )}
      <ReactMarkdown
        remarkPlugins={links ? [remarkGfm, remarkWikiLinks] : [remarkGfm]}
        components={components}
      >
        {body}
      </ReactMarkdown>
    </PlanViewContext.Provider>
  )
}
