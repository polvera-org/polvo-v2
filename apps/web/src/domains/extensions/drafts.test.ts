import { expect, it } from 'vitest'
import type { ExtensionInfo } from '../../api'
import {
  alone,
  canSave,
  changeOf,
  changing,
  draftOf,
  dropDraft,
  dropDrafts,
  eventDraftOf,
  failureOf,
  keepDraft,
  keepEventDraft,
  refusedBefore,
  saveDraft,
  settled,
} from './drafts'

const demo = (over: Partial<ExtensionInfo> = {}): ExtensionInfo => ({
  id: 'demo',
  title: 'Demo',
  state: 'connected',
  credentials: [
    { key: 'token', label: 'Token', set: true, optional: false },
    { key: 'signing_secret', label: 'Signing secret', set: true, optional: false },
  ],
  settings: [
    { key: 'channel', label: 'Channel', value: 'C1' },
    { key: 'name', label: 'Name', value: 'Polvo' },
  ],
  actions: [],
  events: [],
  takes_webhooks: true,
  has_schedules: false,
  removable: true,
  events_stuck: false,
  ...over,
})

it('sends only the field that changed, so that a save never wipes another', () => {
  expect(changeOf(demo(), { credentials: {}, settings: { channel: ' C2 ' } })).toEqual({ settings: { channel: 'C2' } })
  expect(changeOf(demo(), { credentials: { token: 'new' }, settings: { channel: 'C1' } })).toEqual({
    credentials: { token: 'new' },
  })
})

it('removes a setting that was emptied, and never sends an empty secret', () => {
  expect(changeOf(demo(), { credentials: { token: '  ' }, settings: { name: '' } })).toEqual({ settings: { name: '' } })
})

it('leaves out what the manifest no longer has', () => {
  expect(changeOf(demo(), { credentials: { old: 'x' }, settings: { gone: 'y' } })).toEqual({})
})

it('saves when every secret is saved or typed and something is new', () => {
  const none = { credentials: {}, settings: {} }
  expect(canSave(demo(), none)).toBe(false)
  expect(canSave(demo(), { credentials: {}, settings: { channel: 'C2' } })).toBe(true)
  const fresh = demo({ state: 'not_connected', credentials: demo().credentials.map((f) => ({ ...f, set: false })) })
  expect(canSave(fresh, { credentials: { token: 'a' }, settings: {} })).toBe(false)
  expect(canSave(fresh, { credentials: { token: 'a', signing_secret: 'b' }, settings: {} })).toBe(true)
  // An extension that asks for nothing connects as it is.
  expect(canSave(demo({ state: 'not_connected', credentials: [], settings: [] }), none)).toBe(true)
  // The manifest gained a secret after the space connected.
  const missing = { key: 'signing_secret', label: 'Signing secret', set: false }
  const gained = demo({ credentials: [demo().credentials[0], { ...missing, optional: false }] })
  expect(canSave(gained, { credentials: {}, settings: { channel: 'C2' } })).toBe(false)
  // One that is optional is not waited for.
  const optional = demo({ credentials: [demo().credentials[0], { ...missing, optional: true }] })
  expect(canSave(optional, { credentials: {}, settings: { channel: 'C2' } })).toBe(true)
})

it('keeps what was typed while the page is away, and forgets a draft that changes nothing', () => {
  keepDraft('space', demo(), { credentials: {}, settings: { channel: 'C2' } })
  expect(draftOf('space', 'demo').settings).toEqual({ channel: 'C2' })
  expect(draftOf('other', 'demo').settings).toEqual({})
  keepDraft('space', demo(), { credentials: {}, settings: { channel: 'C1' } })
  expect(draftOf('space', 'demo').settings).toEqual({})
})

it('keeps only what changed, so a setting that was changed back never overwrites a newer one', () => {
  keepDraft('space', demo(), { credentials: { token: ' new ' }, settings: { name: 'Octopus', channel: 'C1' } })
  expect(draftOf('space', 'demo')).toEqual({ credentials: { token: 'new' }, settings: { name: 'Octopus' } })
  // Another browser saved the channel meanwhile: the save of this draft leaves it alone.
  const newer = demo({ settings: [{ ...demo().settings[0], value: 'C99' }, demo().settings[1]] })
  expect(changeOf(newer, draftOf('space', 'demo')).settings).toEqual({ name: 'Octopus' })
  dropDrafts()
  expect(draftOf('space', 'demo')).toEqual({ credentials: {}, settings: {} })
})

it('runs one change of a connection at a time, also when the page that started it is gone', async () => {
  const draft = { credentials: {}, settings: { channel: 'C2' } }
  keepDraft('space', demo(), draft)
  const sent: unknown[] = []
  let answer = (_: ExtensionInfo) => {}
  const send = (change: unknown) => {
    sent.push(change)
    return new Promise<ExtensionInfo>((resolve) => (answer = resolve))
  }
  const first = saveDraft('space', demo(), draft, send)
  // A second submit and a remove start nothing while the first runs; another extension is not held.
  expect(saveDraft('space', demo(), draft, send)).toBeUndefined()
  expect(alone('space', 'demo', () => Promise.resolve())).toBeUndefined()
  expect(alone('space', 'other', () => Promise.resolve())).toBeDefined()
  expect(sent).toEqual([{ settings: { channel: 'C2' } }])
  // What reads the list waits for it.
  let read = false
  const list = settled().then(() => (read = true))
  await Promise.resolve()
  expect(read).toBe(false)

  const next = demo({ settings: [{ ...demo().settings[0], value: 'C2' }, demo().settings[1]] })
  answer(next)
  expect(await first).toBe(next)
  await list
  expect(draftOf('space', 'demo').settings).toEqual({})
  // The next one starts, and one that fails keeps what was typed.
  keepDraft('space', next, { credentials: {}, settings: { channel: 'C3' } })
  const failed = saveDraft('space', next, draftOf('space', 'demo'), () => Promise.reject(new Error('no')))
  await expect(failed).rejects.toThrow('no')
  expect(draftOf('space', 'demo').settings).toEqual({ channel: 'C3' })
  expect(saveDraft('space', next, { credentials: {}, settings: {} }, send)).toBeUndefined()
  dropDrafts()
})

it('lets a page that opens during a save wait for it, and keeps what was typed after it was sent', async () => {
  const draft = { credentials: { token: 'new' }, settings: { channel: 'C2' } }
  keepDraft('space', demo(), draft)
  let answer = (_: ExtensionInfo) => {}
  const first = saveDraft('space', demo(), draft, () => new Promise<ExtensionInfo>((resolve) => (answer = resolve)))
  // The page was closed and opened again: it finds the request, and nothing runs for another extension.
  const wait = changing('space', 'demo')
  expect(wait).toBeDefined()
  expect(changing('space', 'other')).toBeUndefined()
  expect(changing('other', 'demo')).toBeUndefined()
  let ended = false
  void wait?.then(() => (ended = true))
  // Newer text reaches the draft while the first save runs.
  keepDraft('space', demo(), { credentials: { token: 'new' }, settings: { channel: 'C3', name: 'Octopus' } })
  await Promise.resolve()
  expect(ended).toBe(false)

  const saved = demo({ settings: [{ ...demo().settings[0], value: 'C2' }, demo().settings[1]] })
  answer(saved)
  await first
  await wait
  expect(ended).toBe(true)
  expect(changing('space', 'demo')).toBeUndefined()
  // The secret that was sent is gone from the draft; the newer channel and the name are still there.
  expect(draftOf('space', 'demo')).toEqual({ credentials: {}, settings: { channel: 'C3', name: 'Octopus' } })
  expect(changeOf(saved, draftOf('space', 'demo'))).toEqual({ settings: { channel: 'C3', name: 'Octopus' } })
  dropDrafts()
})

it('remembers why a save failed until the owner types, saves again or signs out', async () => {
  const draft = { credentials: {}, settings: { channel: 'C2' } }
  const fail = () => Promise.reject(new Error('Polvo cannot be reached.'))
  keepDraft('space', demo(), draft)
  expect(failureOf('space', 'demo')).toBeUndefined()
  const wait = (saveDraft('space', demo(), draft, fail)?.catch(() => {}), changing('space', 'demo'))
  // The request that a page waits for ends without failing, and the reason is there by then.
  await expect(wait).resolves.toBeUndefined()
  expect(failureOf('space', 'demo')).toBe('Polvo cannot be reached.')
  expect(failureOf('space', 'other')).toBeUndefined()
  expect(draftOf('space', 'demo')).toEqual(draft)
  // An edit forgets it.
  keepDraft('space', demo(), { credentials: {}, settings: { channel: 'C3' } })
  expect(failureOf('space', 'demo')).toBeUndefined()
  // So does the next save, as soon as it starts.
  await saveDraft('space', demo(), draftOf('space', 'demo'), fail)?.catch(() => {})
  expect(failureOf('space', 'demo')).toBe('Polvo cannot be reached.')
  let answer = (_: ExtensionInfo) => {}
  const again = saveDraft('space', demo(), draftOf('space', 'demo'), () => new Promise<ExtensionInfo>((r) => (answer = r)))
  expect(failureOf('space', 'demo')).toBeUndefined()
  answer(demo())
  await again
  // And a sign-out.
  keepDraft('space', demo(), draft)
  await saveDraft('space', demo(), draft, fail)?.catch(() => {})
  dropDrafts()
  expect(failureOf('space', 'demo')).toBeUndefined()
})

it('keeps what was begun about the events until the connection is removed or the owner signs out', () => {
  const turnOn = { event: 'demo.mention', workflow: 'answer', agent: 'polvo' }
  keepEventDraft('space', 'demo', { sender: 'U1' })
  keepEventDraft('space', 'demo', { turnOn })
  expect(eventDraftOf('space', 'demo')).toEqual({ sender: 'U1', turnOn })
  expect(eventDraftOf('other', 'demo')).toEqual({})
  dropDraft('space', 'demo')
  expect(eventDraftOf('space', 'demo')).toEqual({})
  keepEventDraft('space', 'demo', { sender: 'U1' })
  dropDrafts()
  expect(eventDraftOf('space', 'demo')).toEqual({})
})

it('remembers who was refused when a step of the setup opened, until another one opens', () => {
  const before = (step: string | undefined, ...now: string[]) => refusedBefore('space', 'demo', step, now)
  expect(before('Ask', 'U2 at 1')).toEqual(['U2 at 1'])
  // The list loads again, or the page comes back.
  expect(before('Ask', 'U2 at 1', 'U3 at 2')).toEqual(['U2 at 1'])
  expect(before('Channel', 'U3 at 2')).toEqual(['U3 at 2'])
  // A step that opens again starts anew, also when none was open in between.
  expect(before('Ask', 'U2 at 3')).toEqual(['U2 at 3'])
  before(undefined, 'U2 at 3')
  expect(before('Ask', 'U2 at 4')).toEqual(['U2 at 4'])
  dropDraft('space', 'demo')
  expect(before('Ask')).toEqual([])
  dropDrafts()
})
