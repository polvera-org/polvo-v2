import { createContext, useCallback, useContext, useState, useSyncExternalStore } from 'react'

import type { SilhouetteShapeId } from '../character/silhouette'
export type Agent = {
  shape?: SilhouetteShapeId
  avatar?: string
  profileId?: string
  skills?: string[]
  /** By alias, as `agent.yaml` names them. Absent while only the names of the agents are known. */
  projects?: string[]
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
  /** In bytes, where the server says it. */
  size?: number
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
/** `delegated`: a teammate started it with a task, so the sidebar does not list it. */
export type Chat = { agent: string; thread: string; title: string; updated: number; delegated?: boolean }
/** A `pick` pane asks who or what to open in it; it holds nothing yet. */
export type Item = {
  kind: 'chat' | 'file' | 'pick'
  id: string
  thread?: string
  /** The text that a new chat starts with. It is not sent. */
  draft?: string
  /** The title of a new chat. */
  title?: string
}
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
    soul: 'Coordinate the team. Keep me updated on important decisions.',
  },
]
export const SpacePrefix = createContext('')
const stored = new Map<string, unknown>()
const watchers = new Set<() => void>()
const watch = (watcher: () => void) => {
  watchers.add(watcher)
  return () => void watchers.delete(watcher)
}
function load(key: string, initial: unknown) {
  try {
    return JSON.parse(localStorage.getItem(key) ?? 'null') ?? initial
  } catch {
    return initial
  }
}
function readStored(key: string, initial: unknown) {
  if (!stored.has(key)) stored.set(key, load(key, initial))
  return stored.get(key)
}

/**
 * State that survives a reload, when the browser can keep it. It can also be set after the component is gone,
 * as when a request ends late.
 */
export function useStored<T>(name: string, initial: T) {
  const key = 'pv2.' + useContext(SpacePrefix) + name
  const [first] = useState(() => initial)
  const value = useSyncExternalStore(watch, () => readStored(key, first)) as T
  const set = useCallback(
    (next: T | ((value: T) => T)) => {
      // Another tab can have added to it.
      const value = next instanceof Function ? next(load(key, first)) : next
      stored.set(key, value)
      try {
        localStorage.setItem(key, JSON.stringify(value))
      } catch {
        // The storage is full or refused: the value lasts until the page is closed.
      }
      watchers.forEach((watcher) => watcher())
    },
    [key, first],
  )
  return [value, set] as const
}
