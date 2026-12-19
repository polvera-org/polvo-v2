import { parse } from 'yaml'
import { fromMarkdown } from 'mdast-util-from-markdown'
import { toString } from 'mdast-util-to-string'
import type { Doc } from '../../shared/model'

export const previousPlanPath = 'plans/atlas-launch.plan'
export const planPath = `projects/Atlas/${previousPlanPath}`
export const launchPlan: Doc = {
  path: planPath,
  text: `# Atlas product launch

## Executive summary

Give small teams a clear reason to try Atlas and a quick way to sign up. Milo and Ada can build the visuals and signup flow in parallel. Polvo will review the combined page before handoff.

## Execution flow

\`\`\`polvo:flow
version: 1
steps:
  - id: scope
    phase: plan
    agent: polvo
    title: Launch scope
    detail: Agree on the audience, success criteria and handoffs for both workstreams.
    depends_on: []
  - id: story
    phase: build
    agent: nova
    title: Positioning
    detail: Choose the primary promise and proof points for small teams.
    artifact: projects/Atlas/Launch brief.md
    depends_on: [scope]
  - id: shell
    phase: build
    agent: ada
    title: Page shell
    detail: Set up a responsive shell with a single call to action.
    artifact: projects/Atlas/src/index.ts
    depends_on: [scope]
  - id: design
    phase: build
    agent: milo
    title: Visual design
    detail: Pair the headline with a product screenshot and check contrast against the brand palette.
    artifact: projects/Atlas/design/Brand.md
    depends_on: [story]
  - id: signup
    phase: build
    agent: ada
    title: Signup flow
    detail: Connect the form, handle duplicate signups and verify the confirmation state.
    artifact: projects/Atlas/src/index.ts
    depends_on: [shell]
  - id: review
    phase: review
    agent: polvo
    title: Launch review
    detail: Combine the visual design and signup flow. Check the full experience on desktop and mobile.
    depends_on: [design, signup]
  - id: checklist
    phase: document
    agent: polvo
    title: Launch checklist
    detail: Record publishing owners, rollout timing and rollback steps in the launch plan.
    depends_on: [review]
\`\`\`

## Implementation details

### Story and design

Nova defines the audience and promise. Milo pairs the headline with a product screenshot, keeping the primary action visible on a phone.

### Page and signup

Ada can build the page shell and form before the artwork lands. Review starts once **both** branches are ready.

## Technical specification

Submit the email address to \`POST /signup\`. Return the same confirmation for new and existing subscribers. On timeout, retain the address and offer a retry.

\`\`\`mermaid
flowchart LR
  Page[Launch page] --> Form[Signup form]
  Form --> API[Signup API]
  API --> Success[Confirmation]
\`\`\`

## Acceptance criteria

- Verify the primary action on desktop and mobile.
- Confirm that submitting twice creates only one signup.
- Record the publishing owner, launch time and rollback steps.
`,
}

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

// Execution belongs to the run, not the portable plan definition.
// Atlas fixture only. Join real progress by plan revision, step and attempt, not
// by matching step names across documents. Parsing or saving must never dispatch.
const launchRun = new Map<string, State>([
  ['scope', 'Done'],
  ['story', 'Done'],
  ['shell', 'Done'],
  ['design', 'Running'],
  ['signup', 'Running'],
])
const nonempty = (s: unknown): s is string => typeof s === 'string' && !!s.trim()
export function readPlan(doc: Doc, demo = doc.path === planPath): Flow | { error: string } {
  const blocks = fromMarkdown(doc.text).children
  const headings = blocks.filter((b) => b.type === 'heading' && b.depth === 1)
  if (headings.length !== 1 || !toString(headings[0]).trim())
    return { error: 'Give the plan one top-level Markdown title (# Title).' }
  const title = toString(headings[0])
  const fences = blocks.filter((b) => b.type === 'code' && b.lang === 'polvo:flow')
  const block = fences[0]
  if (fences.length !== 1 || block.type !== 'code')
    return { error: 'Include exactly one top-level polvo:flow code block.' }
  return readFlow(block.value, title, demo)
}
// Viewer diagnostics only. Rust must independently validate the graph, agent IDs
// and launch authority before execution, using shared valid/invalid fixtures.
export function readFlow(source: string, title: string, demo = false): Flow | { error: string } {
  try {
    const flow = parse(source, { maxAliasCount: 0 })
    if (flow?.version !== 1) return { error: 'Expected flow version: 1.' }
    if (!Array.isArray(flow.steps) || !flow.steps.length || flow.steps.length > 100)
      return { error: 'Provide 1–100 steps.' }
    const pending = new Map<string, Step>()
    for (const step of flow.steps) {
      if (
        !step ||
        ![step.id, step.title, step.agent].every(nonempty) ||
        !phases.includes(step.phase) ||
        !Array.isArray(step.depends_on) ||
        !step.depends_on.every(nonempty) ||
        new Set(step.depends_on).size !== step.depends_on.length ||
        [step.detail, step.artifact].some((v) => v != null && !nonempty(v))
      )
        return { error: 'Check each step’s id, title, agent, phase and depends_on list.' }
      if (pending.has(step.id)) return { error: `Duplicate step: ${step.id}` }
      pending.set(step.id, step)
    }
    const tasks = new Map<string, Task>()
    while (pending.size) {
      const before = pending.size
      for (const [id, step] of pending) {
        const parents = step.depends_on.map((key) => tasks.get(key))
        if (!parents.every((p): p is Task => !!p)) continue
        const rank = 1 + Math.max(-1, ...parents.map((p) => p.rank))
        const state = demo && parents.every((p) => p.state === 'Done') ? launchRun.get(id) : undefined
        tasks.set(id, { ...step, rank, state: state ?? 'Waiting' })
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

export function launchUpdate(docs: Doc[]) {
  const file = docs.find((d) => d.path === planPath)
  const flow = file && readPlan(file)
  if (!flow || 'error' in flow)
    return `I can’t read the launch flow. Check the polvo:flow block in ${planPath}.`
  const running = flow.tasks.filter((t) => t.state === 'Running').map((t) => t.title)
  return (
    `${flow.tasks.filter((t) => t.state === 'Done').length} of ${flow.tasks.length} steps complete.` +
    (running.length ? ` In progress: ${running.join(' and ')}.` : '')
  )
}
