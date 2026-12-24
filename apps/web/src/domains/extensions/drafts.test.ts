import { expect, it } from 'vitest'
import type { ExtensionInfo } from '../../api'
import { canSave, changeOf, draftOf, keepDraft } from './drafts'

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
