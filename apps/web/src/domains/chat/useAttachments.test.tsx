import { renderToStaticMarkup } from 'react-dom/server'
import { beforeEach, expect, it, vi } from 'vitest'
import { forgetChatDrafts, keepChatDraftFiles } from '../../api/chatDrafts'
import { useAttachments } from './useAttachments'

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

function Names({ threadId }: { threadId: string }) {
  return useAttachments(threadId).files.map((file) => file.name).join(',')
}
const shown = (threadId: string) => renderToStaticMarkup(<Names threadId={threadId} />)

it('the files of a chat that was on screen are gone once the session is over', () => {
  keepChatDraftFiles('t1', ['notes.txt'])
  // The page keeps them from here on, without reading the storage again.
  expect(shown('t1')).toBe('notes.txt')
  forgetChatDrafts()
  expect(shown('t1')).toBe('')
})
