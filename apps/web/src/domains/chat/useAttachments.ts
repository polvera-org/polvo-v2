import { useState } from 'react'

/** Files not sent yet by thread, kept while its chat is not on screen. */
const waiting = new Map<string, File[]>()

/** The files that go with the next message. */
export function useAttachments(threadId: string) {
  const [files, show] = useState(() => waiting.get(threadId) ?? [])
  const change = (next: File[]) => {
    waiting.set(threadId, next)
    show(next)
  }
  // Reads the map, not `files`: an upload may have ended since this was rendered.
  const now = () => waiting.get(threadId) ?? []
  return {
    files,
    add: (added: Iterable<File>) => change([...now(), ...added]),
    remove: (gone: File[]) => change(now().filter((file) => !gone.includes(file))),
  }
}
