import type { ExtensionConnection, ExtensionInfo } from '../../api'

/**
 * What the owner typed for an extension and did not save: only the fields that they changed. A secret is
 * here as typed, so it stays in the memory of the page and is gone with a reload or a sign-out.
 */
export type Draft = { credentials: Record<string, string>; settings: Record<string, string> }

const drafts = new Map<string, Draft>()
const key = (spaceId: string, id: string) => `${spaceId}/${id}`

export const draftOf = (spaceId: string, id: string): Draft =>
  drafts.get(key(spaceId, id)) ?? { credentials: {}, settings: {} }

/**
 * Keeps what a save would send while the page of the extension is away, and nothing else: a setting that was
 * changed back is not kept, so a later save does not write it over what another browser saved meanwhile.
 */
export function keepDraft(spaceId: string, extension: ExtensionInfo, draft: Draft) {
  const { credentials = {}, settings = {} } = changeOf(extension, draft)
  if (Object.keys(credentials).length + Object.keys(settings).length)
    drafts.set(key(spaceId, extension.id), { credentials, settings })
  else dropDraft(spaceId, extension.id)
}

export const dropDraft = (spaceId: string, id: string) => void drafts.delete(key(spaceId, id))

/** Forgets everything that was typed: the owner signed out. */
export const dropDrafts = () => drafts.clear()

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

// The requests that change a connection and did not end yet. They outlive the page that started them.
const running = new Map<string, Promise<void>>()

/**
 * Starts a request that changes the connection of an extension, unless one still runs for it: then it
 * starts nothing and returns nothing. So a second submit, or a remove during a save, never races the first.
 */
export function alone<T>(spaceId: string, id: string, request: () => Promise<T>): Promise<T> | undefined {
  const at = key(spaceId, id)
  if (running.has(at)) return undefined
  const answer = request()
  const ended = () => void running.delete(at)
  running.set(at, answer.then(ended, ended))
  return answer
}

/** Ends when no such request runs. The list is read after it, so it never shows what a save is about to change. */
export const settled = async () => void (await Promise.all(running.values()))

/** Saves the draft, when it can be saved and nothing else runs. What was sent is then no longer a draft. */
export function saveDraft(
  spaceId: string,
  extension: ExtensionInfo,
  draft: Draft,
  send: (change: ExtensionConnection) => Promise<ExtensionInfo>,
): Promise<ExtensionInfo> | undefined {
  if (!canSave(extension, draft)) return undefined
  return alone(spaceId, extension.id, async () => {
    const next = await send(changeOf(extension, draft))
    dropDraft(spaceId, extension.id)
    return next
  })
}
