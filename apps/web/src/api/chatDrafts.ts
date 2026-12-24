/**
 * What is written in a chat and not sent yet lives in the local storage, as the drafts of files do
 * (`domains/files/drafts.ts`): a phone can drop a tab in the background, and a queued message that
 * was taken back to edit is nowhere else. Text and file names only, never a secret.
 */
import type { Attachment } from './types'

const textKey = 'polvo:chat-draft:'
const filesKey = 'polvo:chat-draft-files:'

function keep(key: string, value: string) {
  if (value) localStorage.setItem(key, value)
  else localStorage.removeItem(key)
}

export const readChatDraft = (threadId: string) => localStorage.getItem(textKey + threadId) ?? ''

/** Keeps the unsent text of a chat, or forgets it when it is empty. */
export const keepChatDraft = (threadId: string, text: string) => keep(textKey + threadId, text)

/** The names of the files of the unsent message that are already uploaded to the chat. */
export const readChatDraftFiles = (threadId: string) =>
  (localStorage.getItem(filesKey + threadId) ?? '').split('\n').filter(Boolean)

export const keepChatDraftFiles = (threadId: string, names: string[]) =>
  keep(filesKey + threadId, names.join('\n'))

/** A file of an unsent message: one to upload, or one that is already uploaded to the chat. */
export type DraftFile = File | Pick<Attachment, 'name' | 'path'>

/**
 * The files of the unsent messages by chat, while the page lives (`useAttachments`). They are
 * here so that what forgets the drafts forgets them too.
 */
export const waitingFiles = new Map<string, DraftFile[]>()

/**
 * Forgets what this browser kept for every chat, in the storage and in the page. Whoever signs in
 * next starts with nothing, however the session ended: the page calls this on its one way to the
 * sign-in screen (`useBackendState`).
 */
export function forgetChatDrafts() {
  waitingFiles.clear()
  for (const key of Object.keys(localStorage)) {
    if (key.startsWith(textKey) || key.startsWith(filesKey)) localStorage.removeItem(key)
  }
}
