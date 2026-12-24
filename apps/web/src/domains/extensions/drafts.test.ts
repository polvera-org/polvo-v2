import { expect, it } from 'vitest'
import type { ExtensionInfo } from '../../api'
import { alone, canSave, changeOf, draftOf, dropDrafts, keepDraft, saveDraft, settled } from './drafts'

const demo = (over: Partial<ExtensionInfo> = {}): ExtensionInfo => ({
  id: 'demo',
  title: 'Demo',
  state: 'connected',
  credentials: [
    { key: 'token', label: 'Token', set: true },
    { key: 'signing_secret', label: 'Signing secret', set: true },
  ],
  settings: [
    { key: 'channel', label: 'Channel', value: 'C1' },
    { key: 'name', label: 'Name', value: 'Polvo' },
  ],
  actions: [],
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
  const gained = demo({ credentials: [demo().credentials[0], { key: 'signing_secret', label: 'Signing secret', set: false }] })
  expect(canSave(gained, { credentials: {}, settings: { channel: 'C2' } })).toBe(false)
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
