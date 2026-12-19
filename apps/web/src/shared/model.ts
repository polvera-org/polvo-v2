import { createContext, useContext, useEffect, useState } from 'react'

import type { SilhouetteShapeId } from '../character/silhouette'
export type Agent = {
  shape?: SilhouetteShapeId
  avatar?: string
  profileId?: string
  skills?: string[]
  credentials?: string[]
  account?: string
  harness?: string
  fallbacks?: { model: string; account?: string; harness?: string }[]
  useDefault?: boolean
  handoff?: number
  id: string
  name: string
  role: string
  color: string
  status: 'working' | 'ready' | 'attention' | 'idle'
  model: string
  soul: string
}
export type Doc = { path: string; text: string; revision?: string; loaded?: boolean }
export type FileSaveUiResult =
  | { ok: true; revision?: string; text?: string }
  | {
      ok: false
      conflict?: { current_revision: string; current_text?: string; message: string }
      error?: string
    }
export type SaveFile = (path: string, text: string) => void | Promise<void | FileSaveUiResult>
export type Item = { kind: 'chat' | 'file'; id: string; thread?: string }
export type Open = (item: Item, split?: boolean, keep?: boolean) => void
export const models = ['GPT-5.4', 'Claude Sonnet 4.6', 'Gemini 3 Pro']
export const colors = ['#48cae4', '#ad9df8', '#ffc247', '#ff8fb0', '#6fcf7f', '#ff8a5c']
export const team: Agent[] = [
  {
    id: 'polvo',
    name: 'Polvo',
    role: 'Orchestrator',
    color: colors[0],
    status: 'working',
    model: models[0],
    soul: 'Coordinate the team, clarify the goal and confirm the plan before dispatching work. Keep me updated on important decisions.',
  },
  {
    id: 'ada',
    name: 'Ada',
    role: 'Engineer',
    color: colors[1],
    status: 'attention',
    model: models[1],
    soul: 'Build small, tested changes. Document decisions and leave the project in working order.',
  },
  {
    id: 'nova',
    name: 'Nova',
    role: 'Strategist',
    color: colors[2],
    status: 'ready',
    model: models[0],
    soul: 'Research positioning and turn product insights into an actionable launch strategy.',
  },
  {
    id: 'milo',
    name: 'Milo',
    role: 'Designer',
    color: colors[3],
    status: 'working',
    model: models[2],
    soul: 'Develop a consistent visual language and design accessible interfaces.',
  },
]
export const fileSeed: Doc[] = [
  {
    path: 'projects/Atlas/Launch brief.md',
    text: `# Atlas launch brief

A shared place for small teams to plan their week, capture decisions and ship together.

## The goal

Welcome our first **500 early-access teams** with a focused launch. Make it possible to get from an empty space to a useful plan in five minutes.

## Deliverables

- Positioning and audience research — Nova
- Landing page and signup flow — Ada
- Launch visuals and product tour — Milo

## Launch day

Publish the announcement, invite the waitlist and collect the first round of feedback.`,
  },
  {
    path: 'projects/Atlas/Roadmap.md',
    text: '# Roadmap\n\n## Now\n- Invite-only beta\n- First-run tour\n\n## Next\n- Shared templates\n- Team insights',
  },
  {
    path: 'projects/Atlas/design/Brand.md',
    text: '# Brand\n\nKeep Atlas calm, human and practical. Use a cool blue accent on neutral paper.',
  },
  {
    path: 'projects/Atlas/src/index.ts',
    text: `export const product = 'Atlas'\nexport const launchGoal = 500\n`,
  },
  {
    path: 'projects/Studio/Notes.md',
    text: '# Studio notes\n\nCollect the next round of customer interviews.',
  },
  {
    path: 'wiki/Index.md',
    text: '# Studio wiki\n\nStart here for decisions and shared knowledge.\n\n- Launch decisions\n- Research notes',
  },
  {
    path: 'wiki/Launch decisions.md',
    text: '# Launch decisions\n\nRun an invitation-only launch and gather feedback before opening registration.',
  },
  {
    path: 'wiki/Research notes.md',
    text: '# Research notes\n\nSmall teams want a single place to see the next action and the person responsible.',
  },
  {
    path: 'skills/Research/SKILL.md',
    text: '# Research\n\nClarify the question, compare primary sources, then capture evidence and open questions.',
  },
  {
    path: 'skills/Copywriting/SKILL.md',
    text: '# Copywriting\n\nUse plain language. Start with the reader’s goal and end with one action.',
  },
]
// Empty prefix keeps the original demo and its saved layouts intact.
export const SpacePrefix = createContext('')
export function useStored<T>(name: string, initial: T) {
  const key = useContext(SpacePrefix) + name
  const [value, set] = useState<T>(() => {
    try {
      return JSON.parse(localStorage.getItem('pv2.' + key) ?? 'null') ?? initial
    } catch {
      return initial
    }
  })
  useEffect(() => {
    localStorage.setItem('pv2.' + key, JSON.stringify(value))
  }, [key, value])
  return [value, set] as const
}
