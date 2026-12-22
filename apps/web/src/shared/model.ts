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
  id: string
  name: string
  role: string
  color: string
  status: 'working' | 'ready' | 'attention' | 'idle'
  model: string
  soul: string
}
export type Doc = {
  path: string
  text: string
  revision?: string
  loaded?: boolean
  /** Not text, or too large to send: `text` is empty. */
  binary?: boolean
}
export type FileSaveUiResult =
  | { ok: true; revision: string }
  | { ok: false; conflict?: { current_revision: string; current_text?: string }; error?: string }
/** Saves over `revision`, which is empty for a new file. The server refuses any other revision. */
export type SaveFile = (path: string, text: string, revision: string) => Promise<FileSaveUiResult>
export type Space = { id: string; name: string }
export type Membership = Space & { assigned: boolean; main: boolean }
export type Chat = { agent: string; thread: string; title: string; updated: number }
/** A `pick` pane asks who or what to open in it; it holds nothing yet. */
export type Item = { kind: 'chat' | 'file' | 'pick'; id: string; thread?: string }
export type Open = (item: Item, split?: boolean) => void
export const colors = ['#48cae4', '#ad9df8', '#ffc247', '#ff8fb0', '#6fcf7f', '#ff8a5c']
export const team: Agent[] = [
  {
    id: 'polvo',
    name: 'Polvo',
    role: 'Orchestrator',
    color: colors[0],
    status: 'idle',
    model: '',
    soul: 'Coordinate the team, clarify the goal and confirm the plan before dispatching work. Keep me updated on important decisions.',
  },
]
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
