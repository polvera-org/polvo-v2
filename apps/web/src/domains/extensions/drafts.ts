import type { ExtensionConnection, ExtensionInfo } from '../../api'

/**
 * What the owner typed for an extension and did not save: only the fields that they changed. A secret is
 * here as typed, so it stays in the memory of the page and is gone with a reload.
 */
export type Draft = { credentials: Record<string, string>; settings: Record<string, string> }

const drafts = new Map<string, Draft>()
const key = (spaceId: string, id: string) => `${spaceId}/${id}`

export const draftOf = (spaceId: string, id: string): Draft =>
  drafts.get(key(spaceId, id)) ?? { credentials: {}, settings: {} }

/** Keeps the draft while the page of the extension is away. One that changes nothing is forgotten. */
export function keepDraft(spaceId: string, extension: ExtensionInfo, draft: Draft) {
  const { credentials = {}, settings = {} } = changeOf(extension, draft)
  if (Object.keys(credentials).length + Object.keys(settings).length) drafts.set(key(spaceId, extension.id), draft)
  else dropDraft(spaceId, extension.id)
}

export const dropDraft = (spaceId: string, id: string) => void drafts.delete(key(spaceId, id))

/**
 * What a save sends: the secrets that were typed, and the settings that differ from what is saved. Nothing
 * else is sent, so everything else stays as it was. An emptied setting is sent empty, which removes it; an
 * empty secret is never sent, because a connection has every one of them.
 */
export function changeOf(extension: ExtensionInfo, draft: Draft): ExtensionConnection {
  const credentials: Record<string, string> = {}
  const settings: Record<string, string> = {}
  for (const field of extension.credentials) {
    const typed = draft.credentials[field.key]?.trim()
    if (typed) credentials[field.key] = typed
  }
  for (const field of extension.settings) {
    const typed = draft.settings[field.key]?.trim()
    if (typed !== undefined && typed !== field.value) settings[field.key] = typed
  }
  return {
    ...(Object.keys(credentials).length && { credentials }),
    ...(Object.keys(settings).length && { settings }),
  }
}

/** Whether a save can work: every secret is saved or typed, and a connection has something new. */
export function canSave(extension: ExtensionInfo, draft: Draft): boolean {
  const change = changeOf(extension, draft)
  const complete = extension.credentials.every((field) => field.set || change.credentials?.[field.key])
  return complete && (extension.state === 'not_connected' || Object.keys(change).length > 0)
}
