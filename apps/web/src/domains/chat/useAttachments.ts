import { useState } from 'react'
import type { Uploaded } from './attachmentLinks'

/** A file of the next message: one to upload, or one that a message taken back from the queue had. */
export type ComposerFile = File | Uploaded

/** Files not sent yet by thread, kept while its chat is not on screen. */
const waiting = new Map<string, ComposerFile[]>()

/** The files that go with the next message. */
export function useAttachments(threadId: string) {
  const [files, show] = useState(() => waiting.get(threadId) ?? [])
  const change = (next: ComposerFile[]) => {
    waiting.set(threadId, next)
    show(next)
  }
  // Reads the map, not `files`: an upload may have ended since this was rendered.
  const now = () => waiting.get(threadId) ?? []
  return {
    files,
    add: (added: Iterable<ComposerFile>) => change([...now(), ...added]),
    remove: (gone: ComposerFile[]) => change(now().filter((file) => !gone.includes(file))),
  }
}
