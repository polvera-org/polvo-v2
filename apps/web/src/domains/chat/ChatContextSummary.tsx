import { useContext } from 'react'
import type { ContextSummary } from '../../api'
import { ModelContext } from '../credentials/Models'

export function ChatContextSummary({ summary }: { summary?: ContextSummary }) {
  const { noModel } = useContext(ModelContext)
  if (!summary) return null
  const skills = summary.skills.length ? summary.skills.join(', ') : 'none'
  const projects = summary.projects.length ? summary.projects.join(', ') : 'none'
  return (
    <p className="pv-context" data-testid="context-summary">
      Context for {summary.agent_name}: {noModel ? 'no model' : `${summary.harness} · ${summary.model}`}
      {summary.soul_loaded ? ' · SOUL loaded' : ''}
      {` · ${summary.memory_notes} memory notes · skills ${skills} · projects ${projects} · ${summary.wiki_notes} wiki notes`}
    </p>
  )
}
