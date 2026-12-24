import { beforeEach, expect, it, vi } from 'vitest'
import {
  forgetChatDrafts,
  keepChatDraft,
  keepChatDraftFiles,
  readChatDraft,
  readChatDraftFiles,
} from './chatDrafts'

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

it('a sign-out forgets the drafts of every chat, and nothing else', () => {
  localStorage.setItem('pv2.theme', '"dark"')
  keepChatDraft('t1', 'Fix the typo')
  keepChatDraftFiles('t2', ['a.txt'])
  forgetChatDrafts()
  expect(Object.keys(localStorage)).toEqual(['pv2.theme'])
})
