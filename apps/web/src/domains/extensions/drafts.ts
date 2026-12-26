import type { ExtensionConnection, ExtensionInfo, ScheduleTime } from '../../api'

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
  failures.delete(key(spaceId, extension.id))
  if (Object.keys(credentials).length + Object.keys(settings).length)
    drafts.set(key(spaceId, extension.id), { credentials, settings })
  else drafts.delete(key(spaceId, extension.id))
}

/** What the owner began about its events and did not send: a sender to allow, a workflow to turn on, and schedules. */
export type EventDraft = {
  sender?: string
  turnOn?: { event: string; workflow: string; agent: string }
  /**
   * The open forms by the id of the schedule, and that of one to add under `new`: only what the owner changed.
   * `at` is as they typed it.
   */
  schedules?: Record<string, Partial<ScheduleTime>>
  /** The step of the setup that is open, and who had been refused when it opened. */
  opened?: { step?: string; refused: string[] }
}

const eventDrafts = new Map<string, EventDraft>()

export const eventDraftOf = (spaceId: string, id: string): EventDraft => eventDrafts.get(key(spaceId, id)) ?? {}

export const keepEventDraft = (spaceId: string, id: string, part: EventDraft) =>
  void eventDrafts.set(key(spaceId, id), { ...eventDraftOf(spaceId, id), ...part })

/**
 * Who had been refused when this step of the setup opened. The first call for a step says who that is (`now`), and
 * it stays so until another step opens, also while the page is away. After a reload everyone in the list was there.
 */
export function refusedBefore(spaceId: string, id: string, step: string | undefined, now: string[]): string[] {
  const { opened } = eventDraftOf(spaceId, id)
  if (opened && opened.step === step) return opened.refused
  keepEventDraft(spaceId, id, { opened: { step, refused: now } })
  return now
}

/** Forgets what was typed for it, and why its last save failed. */
export function dropDraft(spaceId: string, id: string) {
  eventDrafts.delete(key(spaceId, id))
  drafts.delete(key(spaceId, id))
  failures.delete(key(spaceId, id))
}

/** Forgets everything that was typed: the owner signed out. */
export function dropDrafts() {
  eventDrafts.clear()
  drafts.clear()
  failures.clear()
}

/**
 * What was sent is saved, so it is no longer a draft. What was typed after it was sent stays one: a field
 * leaves the draft only when it still has the text that was sent.
 */
function dropSent(spaceId: string, id: string, sent: ExtensionConnection) {
  const typed = drafts.get(key(spaceId, id))
  if (!typed) return
  const newer = (fields: Record<string, string>, saved: Record<string, string> = {}) =>
    Object.fromEntries(Object.entries(fields).filter(([field, text]) => saved[field] !== text))
  const credentials = newer(typed.credentials, sent.credentials)
  const settings = newer(typed.settings, sent.settings)
  if (Object.keys(credentials).length + Object.keys(settings).length)
    drafts.set(key(spaceId, id), { credentials, settings })
  else drafts.delete(key(spaceId, id))
}

// Why the last save of a draft failed. The page that started it may be gone, so the next one says it.
const failures = new Map<string, string>()

/** Why the last save of its draft failed, until the owner types, saves again or signs out. */
export const failureOf = (spaceId: string, id: string) => failures.get(key(spaceId, id))

/**
 * What a save sends: the secrets that were typed, and the settings that differ from what is saved. Nothing
 * else is sent, so everything else stays as it was. An emptied setting is sent empty, which removes it; an
 * empty secret is never sent: the field of a saved one is empty too.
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

/** Whether a save can work: every secret that is not optional is saved or typed, and a connection has something new. */
export function canSave(extension: ExtensionInfo, draft: Draft): boolean {
  const change = changeOf(extension, draft)
  const complete = extension.credentials.every((field) => field.optional || field.set || change.credentials?.[field.key])
  return complete && (extension.state !== 'connected' || Object.keys(change).length > 0)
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

/**
 * The request that still changes its connection, if any: it ends when the request ends, and never fails. A
 * page that opens meanwhile waits for it, and then reads the draft again.
 */
export const changing = (spaceId: string, id: string) => running.get(key(spaceId, id))

/** Ends when no such request runs. The list is read after it, so it never shows what a save is about to change. */
export const settled = async () => void (await Promise.all(running.values()))

type Send = (change: ExtensionConnection) => Promise<ExtensionInfo>

/** Saves the draft, when it can be saved and nothing else runs. */
export const saveDraft = (spaceId: string, extension: ExtensionInfo, draft: Draft, send: Send) =>
  canSave(extension, draft) ? sendDraft(spaceId, extension, draft, send) : undefined

/**
 * Sends the draft, also when a secret is still missing, unless something else runs. What was sent is then no
 * longer a draft; if it fails, the draft stays and the reason is kept with it.
 */
export function sendDraft(
  spaceId: string,
  extension: ExtensionInfo,
  draft: Draft,
  send: Send,
): Promise<ExtensionInfo> | undefined {
  return alone(spaceId, extension.id, async () => {
    const at = key(spaceId, extension.id)
    const change = changeOf(extension, draft)
    failures.delete(at)
    try {
      const next = await send(change)
      dropSent(spaceId, extension.id, change)
      return next
    } catch (err) {
      failures.set(at, err instanceof Error ? err.message : 'Polvo did not answer.')
      throw err
    }
  })
}
