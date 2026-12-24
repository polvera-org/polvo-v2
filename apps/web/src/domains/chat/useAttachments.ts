import { useState } from 'react'
import { keepChatDraftFiles, readChatDraftFiles, waitingFiles as waiting } from '../../api/chatDrafts'
import { uploaded, type Uploaded } from './attachmentLinks'

/** A file of the next message: one to upload, or one that a message taken back from the queue had. */
export type ComposerFile = File | Uploaded

/**
 * The files not sent yet are kept by thread while its chat is not on screen (`waitingFiles`).
 * Those already uploaded are also named in the local storage, with the draft: a page that is
 * loaded again still has them. A file that is not uploaded yet cannot be kept.
 */
function kept(threadId: string) {
  // Read once: `remove` finds a file by what it is, not by its name.
  if (!waiting.has(threadId)) waiting.set(threadId, readChatDraftFiles(threadId).map(uploaded))
  return waiting.get(threadId)!
}

/** The files that go with the next message. */
export function useAttachments(threadId: string) {
  const [files, show] = useState(() => kept(threadId))
  const change = (next: ComposerFile[]) => {
    waiting.set(threadId, next)
    keepChatDraftFiles(
      threadId,
      next.flatMap((file) => (file instanceof File ? [] : [file.name])),
    )
    show(next)
  }
  // Reads the map, not `files`: an upload may have ended since this was rendered.
  const now = () => kept(threadId)
  return {
    files,
    add: (added: Iterable<ComposerFile>) => change([...now(), ...added]),
    remove: (gone: ComposerFile[]) => change(now().filter((file) => !gone.includes(file))),
  }
}
