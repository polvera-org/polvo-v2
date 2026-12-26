import { describe, expect, test } from 'vitest'
import type { EventRules, ExtensionInfo, ExtensionSetup, WorkflowRun } from '../../../api'
import {
  begun,
  connectStates,
  judge,
  lastAnswers,
  linkContent,
  linkTarget,
  missingOf,
  nextOf,
  onFor,
  partsToPost,
  refusals,
  refusedFor,
  stageOf,
  stagesOf,
  tryStates,
  type Answer,
} from './steps'

const setup: ExtensionSetup = {
  connect: [
    {
      title: 'Make the app',
      text: 'Create it, then copy its secret.',
      text_without_address: 'Create it.',
      link: {
        label: 'Create the app',
        url: 'https://chat.example.com/apps?new=1',
        parameter: 'manifest',
        content: 'url: {{webhook_address}}\nagain: {{webhook_address}}\n',
        content_without_address: 'posts: true\n',
      },
      fields: ['secret'],
      address_check: false,
    },
    { title: 'Check the address', text: 'Press Verify.', fields: [], address_check: true },
    { title: 'Install the app', text: 'Copy the token.', fields: ['token'], address_check: false },
  ],
  answer: { workflow: 'answer', content: 'name: answer\n', events: ['chat.dm', 'chat.mention'] },
  try: [
    { title: 'Say hello', text: '', event: 'chat.dm', until: 'sender_allowed', copy: [] },
    { title: 'Ask', text: '', event: 'chat.dm', until: 'answered', copy: [] },
    { title: 'In a channel', text: '', event: 'chat.mention', until: 'answered', copy: [] },
  ],
}

type Has = { secret?: boolean; token?: boolean; checked?: boolean; connected?: boolean; url?: string; channel?: string }
const chat = ({ secret, token, checked, connected, channel = '', url = 'https://polvo.example.com/hook' }: Has = {}) =>
  ({
    id: 'chat',
    title: 'Chat',
    state: connected ? 'connected' : 'in_setup',
    credentials: [
      { key: 'token', label: 'Token', help: '', optional: false, set: !!token, prefix: 'xo-' },
      { key: 'secret', label: 'Secret', help: '', optional: true, set: !!secret },
    ],
    settings: [{ key: 'channel', label: 'Channel', help: '', value: channel }],
    events: [],
    webhook_url: url || undefined,
    webhook_checked_at: checked ? '2026-12-26T10:00:00.000Z' : undefined,
    setup,
  }) as unknown as ExtensionInfo

const rules = (events: string[], more: Partial<EventRules> = {}) =>
  ({
    subscriptions: events.map((event) => ({ event, workflow: 'answer', agent_id: 'main', state: 'approved' })),
    senders: [],
    open_to_everyone: false,
    ...more,
  }) as unknown as EventRules

const states = (has: Has, late = false) => connectStates(chat(has), setup.connect, late).join(' ')

describe('the current step', () => {
  test('is the first part that is not done', () => {
    expect(states({})).toBe('now later later')
    expect(states({ secret: true })).toBe('done now later')
    expect(states({ secret: true, checked: true })).toBe('done done now')
    expect(states({ secret: true, checked: true, token: true })).toBe('done done done')
  })

  test('is wherever something is missing, also behind parts that are done', () => {
    expect(states({ checked: true, token: true })).toBe('now done done')
  })

  test('opens the next part too when no check comes', () => {
    expect(states({ secret: true }, true)).toBe('done now now')
    expect(states({ secret: true, token: true }, true)).toBe('done now done')
  })

  test('shows every part that Polvo cannot see happen, together with the next one', () => {
    const parts = partsToPost(chat(), setup)
    expect(parts.map((part) => part.title)).toEqual(['Make the app', 'Install the app'])
    expect(parts[0]).toMatchObject({ text: 'Create it.', fields: [] })
    expect(connectStates(chat(), parts)).toEqual(['now', 'now'])
    expect(connectStates(chat({ token: true }), parts)).toEqual(['done', 'done'])
    expect(missingOf(chat(), parts).map((field) => field.key)).toEqual(['token'])
  })

  test('does not wait for a field that may stay empty', () => {
    const ask = (...fields: string[][]) =>
      fields.map((keys) => ({ title: keys.join(), text: '', fields: keys, address_check: false }))
    const shown = (has: Has, parts: ExtensionSetup['connect']) => connectStates(chat(has), parts).join(' ')
    // It is open together with the next one, so it can be filled in or passed.
    expect(shown({}, ask(['channel'], ['token']))).toBe('now now')
    expect(shown({ token: true }, ask(['channel'], ['token']))).toBe('done done')
    // The last one stays open: nothing says that the owner is done with it.
    expect(shown({ token: true }, ask(['token'], ['channel']))).toBe('done now')
    expect(shown({ token: true, channel: 'C1' }, ask(['token'], ['channel']))).toBe('done done')
    // One next to a secret stays in sight when the secret is there, and holds nothing up.
    expect(shown({}, ask(['token', 'channel'], ['secret']))).toBe('now later')
    expect(shown({ token: true }, ask(['token', 'channel'], ['secret']))).toBe('now now')
    expect(missingOf(chat({ token: true }), ask(['token', 'channel']))).toEqual([])
  })

  test('needs the signing secret only when the service sends something', () => {
    const parts = [{ title: 'Both', text: '', fields: ['token', 'secret'], address_check: false }]
    const silent = { ...chat({ token: true }), setup: { connect: parts, try: [] } }
    expect(missingOf(silent, parts)).toEqual([])
    expect(missingOf(chat({ token: true }), parts).map((field) => field.key)).toEqual(['secret'])
  })

  test('is a stage of its own once the space is connected', () => {
    const whole = { secret: true, token: true, checked: true }
    expect(stagesOf(setup)).toEqual(['connect', 'answer', 'try'])
    expect(stagesOf({ connect: setup.connect, try: [] })).toEqual(['connect'])
    expect(stageOf(chat(whole), setup, undefined)).toBe('connect')
    const connected = chat({ ...whole, connected: true })
    expect(stageOf(connected, setup, rules([]))).toBe('answer')
    expect(stageOf(connected, setup, rules(['chat.dm']))).toBe('answer')
    expect(stageOf(connected, setup, rules(['chat.dm', 'chat.mention']))).toBe('try')
    expect(stageOf(connected, { ...setup, try: [] }, rules(['chat.dm', 'chat.mention']))).toBe('answer')
  })

  test('looks at the workflow of the setup, not at another one for the same event', () => {
    const connected = chat({ secret: true, token: true, checked: true, connected: true })
    const other = ['chat.dm', 'chat.mention'].map((event) => ({ event, workflow: 'other', agent_id: 'ann', state: 'approved' }))
    const both = rules(['chat.dm', 'chat.mention'])
    both.subscriptions.unshift(...(other as EventRules['subscriptions']))
    expect(onFor(both, 'chat.dm', 'answer')?.agent_id).toBe('main')
    expect(stageOf(connected, setup, both)).toBe('try')
    expect(stageOf(connected, setup, rules([], { subscriptions: other as EventRules['subscriptions'] }))).toBe('answer')
  })

  test('is the first stage for a space that only posts', () => {
    expect(stageOf(chat({ token: true, connected: true }), setup, rules([]))).toBe('connect')
  })

  test('stands in the list only when the owner gave something', () => {
    expect(begun(chat())).toBe(false)
    expect(nextOf(chat())).toBeUndefined()
    expect(nextOf(chat({ secret: true }))).toBe('Check the address')
    expect(nextOf(chat({ secret: true, checked: true, token: true, connected: true }))).toBeUndefined()
  })
})

describe('the link', () => {
  const link = setup.connect[0].link!

  test('carries the file with the address in it', () => {
    const target = linkTarget(link, 'https://polvo.example.com/hook?a=1&b=$&')!
    expect(target.host).toBe('chat.example.com')
    const url = new URL(target.href)
    expect(url.searchParams.get('new')).toBe('1')
    expect(url.searchParams.get('manifest')).toBe(
      'url: https://polvo.example.com/hook?a=1&b=$&\nagain: https://polvo.example.com/hook?a=1&b=$&\n',
    )
  })

  test('carries the other file without an address', () => {
    expect(linkContent(link, undefined)).toBe('posts: true\n')
    expect(linkContent({ ...link, content: 'plain' }, undefined)).toBe('plain')
  })

  test('goes nowhere but to HTTPS', () => {
    for (const url of ['http://chat.example.com', 'javascript:alert(1)', 'chat'])
      expect(linkTarget({ label: 'x', url }, undefined)).toBeUndefined()
    expect(linkTarget({ label: 'x', url: 'https://chat.example.com/a' }, undefined)?.href).toBe(
      'https://chat.example.com/a',
    )
  })
})

describe('a pasted value', () => {
  test('fits by how it starts', () => {
    expect(judge(chat(), 'token', ' xo-123 ')).toEqual({ kind: 'fits' })
    expect(judge(chat(), 'secret', '8f0c')).toEqual({ kind: 'fits' })
  })

  test('goes to the field it belongs to', () => {
    expect(judge(chat(), 'secret', 'xo-123')).toEqual({ kind: 'other', key: 'token' })
  })

  test('is refused when no field takes it', () => {
    expect(judge(chat(), 'token', '8f0c')).toEqual({ kind: 'wrong', starts: 'xo-' })
    expect(judge(chat(), 'token', 'xo-')).toEqual({ kind: 'wrong', starts: 'xo-' })
  })
})

describe('what was tried', () => {
  const since = '2026-12-26T10:00:00.000Z'
  const run = (event: string | undefined, state: string, minute: number, name = 'answer'): Answer => ({
    run: { id: `${event}-${minute}`, name, event, state, created_at: `2026-12-26T10:0${minute}:00.000Z` } as unknown as WorkflowRun,
    agentId: 'main',
    threadId: `chat-${minute}`,
  })
  const seen = (found: Answer[], more: Partial<EventRules> = {}) =>
    tryStates(setup.try, rules(['chat.dm', 'chat.mention'], more), lastAnswers(found, since, 'answer')).join(' ')
  const me = { senders: [{ id: 'U1', allowed: true }] } as unknown as Partial<EventRules>

  test('waits for the owner to be allowed first', () => {
    expect(seen([])).toBe('now later later')
    expect(seen([], me)).toBe('done now later')
    // A direct message needs the list also then.
    expect(seen([], { open_to_everyone: true })).toBe('now later later')
  })

  const wrote = (id: string, event: string, minute: number) => ({
    id,
    allowed: false,
    refused: { event, preview: 'hi', at: `2026-12-26T10:0${minute}:00.000Z` },
  })
  const [hello, ask, channel] = setup.try
  const list = (...refused: object[]) => rules([], { senders: [{ id: 'U1', allowed: true }, ...refused] as EventRules['senders'] })
  const ids = (...args: Parameters<typeof refusedFor>) => refusedFor(...args).map(({ id }) => id)

  test('shows who was refused for the step, also when someone else is allowed', () => {
    const now = list(wrote('U2', 'chat.dm', 3), wrote('U3', 'chat.mention', 2))
    // Whoever is allowed is allowed for every event.
    expect(ids(hello, now, undefined, undefined)).toEqual(['U2', 'U3'])
    expect(ids(ask, now, undefined, [])).toEqual(['U2'])
    expect(ids(channel, now, undefined, [])).toEqual(['U3'])
    // Who was refused before the last answer is no news.
    expect(ids(ask, now, run('chat.dm', 'failed', 2), [])).toEqual(['U2'])
    expect(ids(ask, now, run('chat.dm', 'failed', 4), [])).toEqual([])
  })

  test('shows nobody who was refused before the step opened', () => {
    const then = list(wrote('U2', 'chat.dm', 3), wrote('U3', 'chat.mention', 2))
    const before = refusals(then)
    expect(ids(ask, then, undefined, before)).toEqual([])
    expect(ids(channel, then, undefined, before)).toEqual([])
    // The same person again, and someone new.
    expect(ids(ask, list(wrote('U2', 'chat.dm', 4), wrote('U4', 'chat.dm', 5)), undefined, before)).toEqual(['U2', 'U4'])
    // Not known yet: then nobody can be called new.
    expect(ids(ask, then, undefined, undefined)).toEqual([])
  })

  test('counts the last run of each event', () => {
    expect(seen([run('chat.dm', 'done', 1)], me)).toBe('done done now')
    expect(seen([run('chat.dm', 'done', 1), run('chat.dm', 'failed', 2)], me)).toBe('done now later')
    expect(seen([run('chat.dm', 'failed', 1), run('chat.dm', 'done', 2)], me)).toBe('done done now')
    expect(seen([run('chat.dm', 'done', 1), run('chat.mention', 'done', 2)], me)).toBe('done done done')
  })

  test('counts only the workflow that answers, not another one on the same event', () => {
    const other = (state: string, minute: number) => run('chat.dm', state, minute, 'other')
    const shown = (...found: Answer[]) => lastAnswers(found, since, 'answer').get('chat.dm')?.run.state
    expect(seen([other('done', 1)], me)).toBe('done now later')
    expect(shown(other('done', 1))).toBeUndefined()
    // The answer failed, and the other one finished after it.
    expect(seen([run('chat.dm', 'failed', 1), other('done', 2)], me)).toBe('done now later')
    expect(shown(run('chat.dm', 'failed', 1), other('done', 2))).toBe('failed')
    // The answer is there, and the other one failed after it.
    expect(seen([run('chat.dm', 'done', 1), other('failed', 2)], me)).toBe('done done now')
  })

  test('counts nothing from before the last check, and nothing that a chat started', () => {
    const later = '2026-12-26T10:05:00.000Z'
    expect(lastAnswers([run('chat.dm', 'done', 1)], later, 'answer').size).toBe(0)
    expect(lastAnswers([run(undefined, 'done', 6)], since, 'answer').size).toBe(0)
    expect(lastAnswers([run('chat.dm', 'done', 1)], undefined, 'answer').size).toBe(0)
  })
})
