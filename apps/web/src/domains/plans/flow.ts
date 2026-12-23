import { parse } from 'yaml'
import { fromMarkdown } from 'mdast-util-from-markdown'
import { toString } from 'mdast-util-to-string'
import type { Doc } from '../../shared/model'

export const phases = ['plan', 'build', 'review', 'document'] as const
type Phase = (typeof phases)[number]
type Step = {
  id: string
  title: string
  /** Empty for a step of a workflow, which has no phases. */
  phase: Phase | ''
  agent: string
  depends_on: string[]
  detail?: string
  artifact?: string
}
export type State = 'Done' | 'Running' | 'Waiting'
export type Task = Step & { rank: number; state: State }
export type Flow = { title: string; tasks: Task[] }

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

// Nothing runs a plan: this is the only reader of the format.
export function readFlow(source: string, title: string): Flow | { error: string } {
  try {
    return flowOf(parse(source, { maxAliasCount: 0 })?.steps, title, 'build')
  } catch {
    return { error: 'Invalid flow YAML. Check indentation and field names.' }
  }
}

/** A saved workflow as a plan to draw. Nothing has run in a file, so every step waits. */
export function readWorkflow(source: string, title: string): Flow | { error: string } {
  try {
    const steps = parse(source, { maxAliasCount: 0 })?.steps
    if (!Array.isArray(steps)) return { error: 'Provide 1–100 steps.' }
    return flowOf(
      steps.map((step) => {
        const settings = step?.with ?? {}
        const task = nonempty(settings.task) ? settings.task.trim() : undefined
        // A condition says what it tests; any other step without a task shows its type.
        const test = settings.equals != null ? `is "${settings.equals}"` : `contains "${settings.contains}"`
        const condition = `${settings.not ? 'Unless' : 'If'} ${settings.step} ${test}`
        return {
          id: step?.id,
          title: task?.split('\n')[0] ?? (step?.type === 'condition' ? condition : step?.type),
          agent: settings.agent,
          depends_on: step?.depends_on,
          detail: task,
          artifact: settings.artifact,
        }
      }),
      title,
      '',
    )
  } catch {
    return { error: 'Invalid workflow YAML. A text with ": " in it must be in quotes or in a block (>-).' }
  }
}

/** `phase` is the phase of a step that names none. */
function flowOf(steps: unknown, title: string, phase: Phase | ''): Flow | { error: string } {
  if (!Array.isArray(steps) || !steps.length || steps.length > 100) return { error: 'Provide 1–100 steps.' }
  const pending = new Map<string, Step>()
  const states = new Map<string, State>()
  for (const raw of steps) {
    const step = raw && typeof raw === 'object' ? raw : {}
    const depends_on = step.depends_on ?? []
    if (
      !raw ||
      ![step.id, step.title].every(nonempty) ||
      (step.agent != null && !nonempty(step.agent)) ||
      (step.phase != null && !phases.includes(step.phase)) ||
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
      phase: step.phase ?? phase,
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
}
