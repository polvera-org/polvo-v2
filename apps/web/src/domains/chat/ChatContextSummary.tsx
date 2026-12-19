import type { ContextSummary } from '../../api'

export function ChatContextSummary({ summary }: { summary?: ContextSummary }) {
  if (!summary) return null
  const skills = summary.skills.length ? summary.skills.join(', ') : 'none'
  const projects = summary.projects.length ? summary.projects.join(', ') : 'none'
  return (
    <p className="pv-live-context" data-testid="live-context-summary">
      Context for {summary.agent_name}: {summary.harness} · {summary.model}
      {summary.soul_loaded ? ' · SOUL loaded' : ''}
      {` · ${summary.memory_notes} memory notes · skills ${skills} · projects ${projects} · ${summary.wiki_notes} wiki notes`}
    </p>
  )
}
