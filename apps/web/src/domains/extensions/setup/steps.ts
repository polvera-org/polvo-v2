import type {
  EventRules,
  ExtensionInfo,
  ExtensionSetup,
  ExtensionSetupLink,
  ExtensionSetupPart,
  ExtensionSetupTry,
  WorkflowRun,
} from '../../../api'

// Nothing of the progress is stored: every step follows from what the space saved and what arrived.

/** `answer`: which agent answers. */
export type Stage = 'connect' | 'answer' | 'try'

export type PartState = 'done' | 'now' | 'later'

export const stagesOf = (setup: ExtensionSetup): Stage[] => [
  'connect',
  ...(setup.answer ? (['answer'] as const) : []),
  ...(setup.try.length ? (['try'] as const) : []),
]

/** The workflow that is on for an event and can start. */
export const onFor = (rules: EventRules | undefined, event: string) =>
  rules?.subscriptions.find((on) => on.event === event && on.state === 'approved')

/** The first stage that is not done. The last one stays open: it is where a connection can be tested again. */
export function stageOf(extension: ExtensionInfo, setup: ExtensionSetup, rules: EventRules | undefined): Stage {
  // A space that only posts is connected too, but nothing can arrive in it.
  if (extension.state !== 'connected' || !setup.answer || missingOf(extension, setup.connect).length) return 'connect'
  const answered = setup.answer.events.every((event) => onFor(rules, event))
  return answered && setup.try.length ? 'try' : 'answer'
}

/** Whether the space gave anything for it. An address alone is nothing that the owner did. */
export const begun = (extension: ExtensionInfo) =>
  extension.credentials.some((field) => field.set) || extension.settings.some((field) => field.value !== '')

/** The secret that requests to the webhook address are signed with: the one that a connection can lack. */
export const signingSecret = (extension: ExtensionInfo) => extension.credentials.find((field) => field.optional)

/** Whether the service can send events here. Services take only HTTPS. */
export const reachable = (extension: ExtensionInfo) => !!extension.webhook_url?.startsWith('https:')

/** Whether the setup waits for something that the service sends to the address. */
export const needsAddress = (setup: ExtensionSetup) => !!setup.answer || setup.connect.some((part) => part.address_check)

/** The parts for a space that only posts: nothing that has to do with events, and the words that fit. */
export function partsToPost(extension: ExtensionInfo, setup: ExtensionSetup): ExtensionSetupPart[] {
  const secret = signingSecret(extension)?.key
  return setup.connect
    .map((part) => ({
      ...part,
      text: part.text_without_address ?? part.text,
      fields: part.fields.filter((key) => key !== secret),
      address_check: false,
    }))
    .filter((part) => part.fields.length || part.link)
}

export function partDone(extension: ExtensionInfo, part: ExtensionSetupPart): boolean {
  return (
    part.fields.every(
      (key) =>
        extension.credentials.some((field) => field.key === key && field.set) ||
        extension.settings.some((field) => field.key === key && field.value !== ''),
    ) &&
    (!part.address_check || !!extension.webhook_checked_at)
  )
}

/** Whether there is anything in it that Polvo can see happen. */
const waits = (part: ExtensionSetupPart) => part.fields.length > 0 || part.address_check

/**
 * The first part that is not done is the one to do now. `late`: nothing comes for it, so the next one opens too.
 * A part with nothing to wait for holds nothing up, and counts as done with the ones after it.
 */
export function connectStates(extension: ExtensionInfo, parts: ExtensionSetupPart[], late = false): PartState[] {
  const done = parts.map((part) => waits(part) && partDone(extension, part))
  const states: PartState[] = []
  let open = true
  parts.forEach((part, at) => {
    if (done[at] || (!waits(part) && done.slice(at).some(Boolean))) return void states.push('done')
    states.push(open ? 'now' : 'later')
    if (waits(part) && !(late && part.address_check && !part.fields.length)) open = false
  })
  return states
}

/** What a connection still needs of these parts: every secret that they ask for. */
export const missingOf = (extension: ExtensionInfo, parts: ExtensionSetupPart[]) =>
  extension.credentials.filter((field) => !field.set && parts.some((part) => part.fields.includes(field.key)))

/** What to do next, for the row of a setup that was left in the middle. */
export function nextOf(extension: ExtensionInfo): string | undefined {
  const { setup } = extension
  if (!setup || extension.state !== 'in_setup' || !begun(extension)) return undefined
  const parts = reachable(extension) ? setup.connect : partsToPost(extension, setup)
  return parts[connectStates(extension, parts).indexOf('now')]?.title
}

const SLOT = '{{webhook_address}}'

/** The text of a link's file, with the address in its place. Without an address, the text that needs none. */
export function linkContent(link: ExtensionSetupLink, address: string | undefined): string | undefined {
  if (!link.content?.includes(SLOT)) return link.content
  return address ? link.content.replaceAll(SLOT, () => address) : link.content_without_address
}

/** Where a link goes, and the host to show with it. Nothing for an address that is not HTTPS. */
export function linkTarget(link: ExtensionSetupLink, address?: string): { href: string; host: string } | undefined {
  const url = URL.canParse(link.url) ? new URL(link.url) : undefined
  if (url?.protocol !== 'https:') return undefined
  const content = linkContent(link, address)
  if (!link.parameter || content === undefined) return { href: link.url, host: url.host }
  const joint = link.url.includes('?') ? '&' : '?'
  return { href: `${link.url}${joint}${link.parameter}=${encodeURIComponent(content)}`, host: url.host }
}

/** What a value that was put into a field is. `other`: it belongs in the field `key`. */
export type Judged =
  | { kind: 'fits' }
  | { kind: 'other'; key: string }
  | { kind: 'wrong'; starts: string }

/** Judges a value by how it starts. A field that says nothing about that takes what no other field claims. */
export function judge(extension: ExtensionInfo, key: string, typed: string): Judged {
  const value = typed.trim()
  const starts = (prefix?: string) => !!prefix && value.startsWith(prefix) && value.length > prefix.length
  const prefix = extension.credentials.find((field) => field.key === key)?.prefix
  if (starts(prefix)) return { kind: 'fits' }
  const owner = extension.credentials.find((field) => field.key !== key && starts(field.prefix))
  if (owner) return { kind: 'other', key: owner.key }
  return prefix ? { kind: 'wrong', starts: prefix } : { kind: 'fits' }
}

export type Answer = { run: WorkflowRun; agentId: string; threadId: string }

/**
 * The last run that each event started since `since`, which is when the service last proved the connection: a
 * run from before says nothing about it.
 */
export function lastAnswers(found: Answer[], since: string | undefined): Map<string, Answer> {
  const last = new Map<string, Answer>()
  if (!since) return last
  for (const answer of found) {
    const { event, created_at } = answer.run
    if (!event || Date.parse(created_at) < Date.parse(since)) continue
    const before = last.get(event)
    if (!before || Date.parse(before.run.created_at) < Date.parse(created_at)) last.set(event, answer)
  }
  return last
}

/** The first try that did not work yet is the one to do now. A new message can open one that was done. */
export function tryStates(tries: ExtensionSetupTry[], rules: EventRules | undefined, answers: Map<string, Answer>): PartState[] {
  let open = true
  return tries.map((step) => {
    const run = answers.get(step.event)?.run
    const done =
      step.until === 'answered' ? run?.state === 'done' : !!rules && (rules.open_to_everyone || rules.senders.some((s) => s.allowed))
    if (done) return 'done'
    const state = open ? 'now' : 'later'
    open = false
    return state
  })
}
