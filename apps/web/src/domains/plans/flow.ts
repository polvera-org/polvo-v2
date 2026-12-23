import { parse } from 'yaml'
import { fromMarkdown } from 'mdast-util-from-markdown'
import { toString } from 'mdast-util-to-string'
import type { Doc } from '../../shared/model'

export const phases = ['plan', 'build', 'review', 'document'] as const
type Phase = (typeof phases)[number]
type Step = {
  id: string
  title: string
  phase: Phase
  agent: string
  depends_on: string[]
  detail?: string
  artifact?: string
}
export type State = 'Done' | 'Running' | 'Waiting' | 'Needs input' | 'Failed'
export type Task = Step & { rank: number; state: State; thread?: string }
export type PlanRevision = {
  graphRevision: number
  reason: string
}
export type Flow = {
  title: string
  tasks: Task[]
  runId?: string
  graphRevision?: number
  status?: string
  revisions?: PlanRevision[]
}

const nonempty = (s: unknown): s is string => typeof s === 'string' && !!s.trim()

const stateOf = (status: unknown): State =>
  status === 'done' ? 'Done' : status === 'doing' ? 'Running' : 'Waiting'

export function readPlan(doc: Doc): Flow | { error: string } {
  const blocks = fromMarkdown(doc.text).children
  const headings = blocks.filter((b) => b.type === 'heading' && b.depth === 1)
  if (headings.length !== 1 || !toString(headings[0]).trim())
    return { error: 'Give the plan one top-level Markdown title (# Title).' }
  const title = toString(headings[0])
  const fences = blocks.filter((b) => b.type === 'code' && b.lang === 'polvo:flow')
  const block = fences[0]
  if (fences.length !== 1 || block.type !== 'code')
    return { error: 'Include exactly one top-level polvo:flow code block.' }
  return readFlow(block.value, title)
}

// Viewer diagnostics only. Rust must independently validate the graph, agent IDs
// and launch authority before execution, using shared valid/invalid fixtures.
export function readFlow(source: string, title: string): Flow | { error: string } {
  try {
    const flow = parse(source, { maxAliasCount: 0 })
    if (!Array.isArray(flow?.steps) || !flow.steps.length || flow.steps.length > 100)
      return { error: 'Provide 1–100 steps.' }
    const pending = new Map<string, Step>()
    const states = new Map<string, State>()
    for (const raw of flow.steps) {
      const step = raw && typeof raw === 'object' ? raw : {}
      const phase = step.phase ?? 'build'
      const depends_on = step.depends_on ?? []
      if (
        !raw ||
        ![step.id, step.title].every(nonempty) ||
        (step.agent != null && !nonempty(step.agent)) ||
        !phases.includes(phase) ||
        !Array.isArray(depends_on) ||
        !depends_on.every(nonempty) ||
        new Set(depends_on).size !== depends_on.length ||
        [step.detail, step.artifact].some((v) => v != null && !nonempty(v))
      )
        return { error: 'Check each step’s id, title, agent, phase and depends_on list.' }
      if (pending.has(step.id)) return { error: `Duplicate step: ${step.id}` }
      pending.set(step.id, {
        id: step.id,
        title: step.title,
        phase,
        agent: step.agent ?? '',
        depends_on,
        detail: step.detail,
        artifact: step.artifact,
      })
      states.set(step.id, stateOf(step.status))
    }
    const tasks = new Map<string, Task>()
    while (pending.size) {
      const before = pending.size
      for (const [id, step] of pending) {
        const parents = step.depends_on.map((key) => tasks.get(key))
        if (!parents.every((p): p is Task => !!p)) continue
        const rank = 1 + Math.max(-1, ...parents.map((p) => p.rank))
        tasks.set(id, { ...step, rank, state: states.get(id) ?? 'Waiting' })
        pending.delete(id)
      }
      if (before === pending.size)
        return { error: `Missing or circular dependencies: ${[...pending.keys()].join(', ')}` }
    }
    return { title, tasks: [...tasks.values()] }
  } catch {
    return { error: 'Invalid flow YAML. Check indentation and field names.' }
  }
}
