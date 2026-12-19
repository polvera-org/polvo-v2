import { describe, expect, it } from 'vitest'
import { liveChatsFromThreads } from './liveChatsFromThreads'

describe('liveChatsFromThreads', () => {
  it('maps Main threads to main and keeps child plan conversations', () => {
    const chats = liveChatsFromThreads(
      'space_1',
      [
        {
          id: 'thread_main',
          space_id: 'space_1',
          agent_id: 'space_1:polvo',
          title: 'Main',
          created_at: '2026-01-01T00:00:00Z',
          updated_at: '2026-01-01T00:00:00Z',
        },
        {
          id: 'thread_scope',
          space_id: 'space_1',
          agent_id: 'polvo',
          title: 'scope · Define scope',
          created_at: '2026-01-01T00:01:00Z',
          updated_at: '2026-01-01T00:02:00Z',
        },
      ],
      [{ id: 'polvo' } as never],
    )
    expect(chats.map((chat) => chat.thread)).toEqual(['thread_scope', 'main'])
    expect(chats[0].title).toBe('scope · Define scope')
  })
})
