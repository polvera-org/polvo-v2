import { useContext, useMemo, useSyncExternalStore } from 'react'
import { SpacePrefix } from '../../shared/model'

/** Unsaved text of a file, and the revision it started from. The revision is empty for a new file. */
export type Draft = { text: string; revision: string }

const textKey = 'polvo:file-draft:'
const baseKey = 'polvo:file-draft-base:'
const watchers = new Set<() => void>()

function subscribe(watcher: () => void) {
  watchers.add(watcher)
  // Another tab of the same browser changed a draft.
  window.addEventListener('storage', watcher)
  return () => {
    watchers.delete(watcher)
    window.removeEventListener('storage', watcher)
  }
}

const read = (key: string) => localStorage.getItem(key)

/** Drafts live in the local storage, so they survive a closed tab and every pane shows the same one. */
export function readDraft(space: string, path: string): Draft | null {
  const text = read(space + textKey + path)
  return text === null ? null : { text, revision: read(space + baseKey + path) ?? '' }
}

/** Keeps a draft, or forgets it with `null`. */
export function setDraft(space: string, path: string, draft: Draft | null) {
  if (draft) {
    localStorage.setItem(space + baseKey + path, draft.revision)
    localStorage.setItem(space + textKey + path, draft.text)
  } else {
    localStorage.removeItem(space + textKey + path)
    localStorage.removeItem(space + baseKey + path)
  }
  watchers.forEach((watcher) => watcher())
}

/** Moves the drafts of the files in a folder that has another path now. */
export function moveDrafts(space: string, from: string, to: string) {
  const prefix = space + textKey
  for (const key of Object.keys(localStorage)) {
    if (!key.startsWith(prefix + from)) continue
    const path = key.slice(prefix.length)
    setDraft(space, to + path.slice(from.length), readDraft(space, path))
    setDraft(space, path, null)
  }
}

export function useDraft(path: string): Draft | null {
  const space = useContext(SpacePrefix)
  const text = useSyncExternalStore(subscribe, () => read(space + textKey + path))
  const revision = useSyncExternalStore(subscribe, () => read(space + baseKey + path)) ?? ''
  return text === null ? null : { text, revision }
}

/** The files that have a draft. It changes only when a draft appears or goes. */
export function useDraftPaths(): string[] {
  const prefix = useContext(SpacePrefix) + textKey
  const paths = useSyncExternalStore(subscribe, () =>
    Object.keys(localStorage)
      .filter((key) => key.startsWith(prefix))
      .map((key) => key.slice(prefix.length))
      .sort()
      .join('\n'),
  )
  return useMemo(() => paths.split('\n').filter(Boolean), [paths])
}
