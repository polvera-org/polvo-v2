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
  partsToPost,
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

type Has = { secret?: boolean; token?: boolean; checked?: boolean; connected?: boolean; url?: string }
const chat = ({ secret, token, checked, connected, url = 'https://polvo.example.com/hook' }: Has = {}) =>
  ({
    id: 'chat',
    title: 'Chat',
    state: connected ? 'connected' : 'in_setup',
    credentials: [
      { key: 'token', label: 'Token', help: '', optional: false, set: !!token, prefix: 'xo-' },
      { key: 'secret', label: 'Secret', help: '', optional: true, set: !!secret },
    ],
    settings: [{ key: 'channel', label: 'Channel', help: '', value: '' }],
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
  const run = (event: string | undefined, state: string, minute: number): Answer => ({
    run: { id: `${event}-${minute}`, event, state, created_at: `2026-12-26T10:0${minute}:00.000Z` } as unknown as WorkflowRun,
    agentId: 'main',
    threadId: `chat-${minute}`,
  })
  const seen = (found: Answer[], more: Partial<EventRules> = {}) =>
    tryStates(setup.try, rules(['chat.dm', 'chat.mention'], more), lastAnswers(found, since)).join(' ')
  const me = { senders: [{ id: 'U1', allowed: true }] } as unknown as Partial<EventRules>

  test('waits for the owner to be allowed first', () => {
    expect(seen([])).toBe('now later later')
    expect(seen([], me)).toBe('done now later')
    expect(seen([], { open_to_everyone: true })).toBe('done now later')
  })

  test('counts the last run of each event', () => {
    expect(seen([run('chat.dm', 'done', 1)], me)).toBe('done done now')
    expect(seen([run('chat.dm', 'done', 1), run('chat.dm', 'failed', 2)], me)).toBe('done now later')
    expect(seen([run('chat.dm', 'failed', 1), run('chat.dm', 'done', 2)], me)).toBe('done done now')
    expect(seen([run('chat.dm', 'done', 1), run('chat.mention', 'done', 2)], me)).toBe('done done done')
  })

  test('counts nothing from before the last check, and nothing that a chat started', () => {
    const later = '2026-12-26T10:05:00.000Z'
    expect(lastAnswers([run('chat.dm', 'done', 1)], later).size).toBe(0)
    expect(lastAnswers([run(undefined, 'done', 6)], since).size).toBe(0)
    expect(lastAnswers([run('chat.dm', 'done', 1)], undefined).size).toBe(0)
  })
})
