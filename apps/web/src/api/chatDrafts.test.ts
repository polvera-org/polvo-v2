import { beforeEach, expect, it, vi } from 'vitest'
import {
  forgetChatDrafts,
  keepChatDraft,
  keepChatDraftFiles,
  readChatDraft,
  readChatDraftFiles,
} from './chatDrafts'
import { probeBackend, signOut } from './client'

// The tests run without a browser: its storage is an object whose own keys are what it keeps.
const storage = {
  getItem(this: Record<string, string>, key: string) {
    return Object.hasOwn(this, key) ? this[key] : null
  },
  setItem(this: Record<string, string>, key: string, value: string) {
    this[key] = value
  },
  removeItem(this: Record<string, string>, key: string) {
    delete this[key]
  },
}
beforeEach(() => vi.stubGlobal('localStorage', Object.create(storage)))

it('an unsent text and the names of its uploaded files are kept by chat, in the local storage', () => {
  expect(readChatDraft('t1')).toBe('')
  expect(readChatDraftFiles('t1')).toEqual([])
  keepChatDraft('t1', 'Fix the typo')
  keepChatDraftFiles('t1', ['a.txt', 'b c.png'])
  keepChatDraft('t2', 'Other')
  expect(readChatDraft('t1')).toBe('Fix the typo')
  expect(readChatDraftFiles('t1')).toEqual(['a.txt', 'b c.png'])
  expect(readChatDraft('t2')).toBe('Other')
})

it('a sent message leaves nothing behind', () => {
  keepChatDraft('t1', 'Fix the typo')
  keepChatDraftFiles('t1', ['a.txt'])
  keepChatDraft('t1', '')
  keepChatDraftFiles('t1', [])
  expect(Object.keys(localStorage)).toEqual([])
})

it('forgets the drafts of every chat, and nothing else', () => {
  localStorage.setItem('pv2.theme', '"dark"')
  keepChatDraft('t1', 'Fix the typo')
  keepChatDraftFiles('t2', ['a.txt'])
  forgetChatDrafts()
  expect(Object.keys(localStorage)).toEqual(['pv2.theme'])
})

/** A server that knows no session: the password was changed in another browser, or the session expired. */
function signedOutServer() {
  const unauthorized = { v: 1, error: { code: 'unauthorized', message: 'Authentication required', retry: 'after_change' } }
  const json = (status: number, body: unknown) =>
    new Response(JSON.stringify(body), { status, headers: { 'content-type': 'application/json' } })
  vi.stubGlobal('fetch', async (path: string) =>
    path === '/api/v1/auth' ? json(200, { v: 1, password_set: true }) : json(401, unauthorized),
  )
}

it('a sign-out of a session that the server already ended still forgets the drafts', async () => {
  signedOutServer()
  keepChatDraft('t1', 'Fix the typo')
  keepChatDraftFiles('t1', ['a.txt'])
  await expect(signOut()).rejects.toThrow()
  // What the account page does next, whatever the sign-out answered.
  expect(await probeBackend()).toEqual({ state: 'unauthed', passwordSet: true })
  expect(Object.keys(localStorage)).toEqual([])
})
