import type {
  EventRules,
  EventSender,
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

/** The approval of this workflow for an event, if it can start. Others can be on for the same event. */
export const onFor = (rules: EventRules | undefined, event: string, workflow: string | undefined) =>
  rules?.subscriptions.find((on) => on.event === event && on.workflow === workflow && on.state === 'approved')

/** The first stage that is not done. The last one stays open: it is where a connection can be tested again. */
export function stageOf(extension: ExtensionInfo, setup: ExtensionSetup, rules: EventRules | undefined): Stage {
  // A space that only posts is connected too, but nothing can arrive in it.
  if (extension.state !== 'connected' || !setup.answer || missingOf(extension, setup.connect).length) return 'connect'
  const { events, workflow } = setup.answer
  const answered = events.every((event) => onFor(rules, event, workflow))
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

/** Whether the space has a value for this field. */
export const given = (extension: ExtensionInfo, key: string) =>
  extension.credentials.some((field) => field.key === key && field.set) ||
  extension.settings.some((field) => field.key === key && field.value !== '')

/**
 * The secrets that these parts ask for and the setup cannot do without. A setting may always stay empty, and the
 * signing secret too when the service sends nothing.
 */
export const missingOf = (extension: ExtensionInfo, parts: ExtensionSetupPart[]) =>
  extension.credentials.filter(
    (field) =>
      !field.set &&
      (!field.optional || (!!extension.setup && needsAddress(extension.setup))) &&
      parts.some((part) => part.fields.includes(field.key)),
  )

/**
 * The first part that still waits for something is the one to do now. `late`: nothing comes for it, so the next
 * one opens too. A part that waits for nothing holds nothing up: it stays open, for what may be filled in there,
 * until that is given or something after it happened.
 */
export function connectStates(extension: ExtensionInfo, parts: ExtensionSetupPart[], late = false): PartState[] {
  const checked = (part: ExtensionSetupPart) => part.address_check && !!extension.webhook_checked_at
  const happened = parts.map((part) => checked(part) || part.fields.some((key) => given(extension, key)))
  let open = true
  return parts.map((part, at) => {
    const waits = missingOf(extension, [part]).length > 0 || (part.address_check && !checked(part))
    const whole = happened[at] && part.fields.every((key) => given(extension, key))
    if (!waits && (whole || happened.slice(at + 1).some(Boolean))) return 'done'
    const state = open ? 'now' : 'later'
    if (waits && !(late && part.address_check && !part.fields.length)) open = false
    return state
  })
}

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
 * The last run of `workflow` that each event started since `since`, which is when the service last proved the
 * connection: a run from before says nothing about it, and neither does another workflow on the same event.
 */
export function lastAnswers(found: Answer[], since: string | undefined, workflow: string | undefined): Map<string, Answer> {
  const last = new Map<string, Answer>()
  if (!since) return last
  for (const answer of found) {
    const { name, event, created_at } = answer.run
    if (name !== workflow || !event || Date.parse(created_at) < Date.parse(since)) continue
    const before = last.get(event)
    if (!before || Date.parse(before.run.created_at) < Date.parse(created_at)) last.set(event, answer)
  }
  return last
}

/**
 * Who wrote for this step and may not start work: the owner can be one of them, also when someone else is allowed.
 * Whoever is let in is so for every event. After that, only who wrote for the event of the step, since its `last` answer
 * and since it opened: a stranger who wrote earlier is not the owner writing now. `before` has the refusals from when
 * it opened; while that is not known, nobody counts.
 */
export const refusedFor = (
  step: ExtensionSetupTry,
  rules: EventRules,
  last: Answer | undefined,
  before: string[] | undefined,
): EventSender[] =>
  rules.senders.filter(
    (sender) =>
      !sender.allowed &&
      !!sender.refused &&
      (step.until === 'sender_allowed' ||
        (sender.refused.event === step.event &&
          !!before &&
          !before.includes(refusalOf(sender)) &&
          (!last || Date.parse(sender.refused.at) > Date.parse(last.run.created_at)))),
  )

/** Someone who writes again is refused again, at another time. */
const refusalOf = ({ id, refused }: EventSender) => `${id} ${refused?.at}`

/** Every refusal that is in the list now. */
export const refusals = (rules: EventRules) => rules.senders.filter(({ refused }) => refused).map(refusalOf)

/** The first try that did not work yet is the one to do now. A new message can open one that was done. */
export function tryStates(tries: ExtensionSetupTry[], rules: EventRules | undefined, answers: Map<string, Answer>): PartState[] {
  let open = true
  return tries.map((step) => {
    const run = answers.get(step.event)?.run
    // Being open to everyone lets nobody in here: an extension can keep an event for the people on the list.
    const done = step.until === 'answered' ? run?.state === 'done' : !!rules?.senders.some((s) => s.allowed)
    if (done) return 'done'
    const state = open ? 'now' : 'later'
    open = false
    return state
  })
}
