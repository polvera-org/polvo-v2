import { describe, expect, it } from 'vitest'
import { chatsFromThreads, ownChats } from './chatsFromThreads'

describe('chatsFromThreads', () => {
  it('maps Main threads to main and keeps child plan conversations', () => {
    const chats = chatsFromThreads(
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
    expect(chats.map((chat) => chat.thread)).toEqual(['main', 'thread_scope'])
    expect(chats[1].title).toBe('scope · Define scope')
  })
  it('puts the main chat first and the others newest first', () => {
    const thread = (id: string, title: string, updated: string) => ({
      id,
      space_id: 's',
      agent_id: 'polvo',
      title,
      created_at: updated,
      updated_at: updated,
    })
    const chats = chatsFromThreads(
      's',
      [
        thread('old', 'New conversation', '2026-01-01T00:00:00Z'),
        thread('home', 'Main', '2026-01-02T00:00:00Z'),
        thread('new', 'New conversation', '2026-01-03T00:00:00Z'),
      ],
      [{ id: 'polvo' } as never],
    )
    expect(chats.map((chat) => chat.thread)).toEqual(['main', 'new', 'old'])
  })
  it('lists under an agent its own chats, not the ones a teammate started', () => {
    const thread = (id: string, agent: string, title: string, delegated: boolean) => ({
      id,
      space_id: 's',
      agent_id: agent,
      title,
      created_at: '2026-01-01T00:00:00Z',
      updated_at: '2026-01-01T00:00:00Z',
      delegated,
    })
    const chats = chatsFromThreads(
      's',
      [
        thread('home', 'ada', 'Main', false),
        thread('direct', 'ada', 'New conversation', false),
        thread('given', 'ada', 'Fix the finding', true),
        thread('other', 'vero', 'New conversation', false),
      ],
      [{ id: 'ada' } as never, { id: 'vero' } as never],
    )
    expect(ownChats(chats, 'ada').map((chat) => chat.thread)).toEqual(['main', 'direct'])
    // The chat is still known, so a link to it opens it with its title.
    expect(chats.find((chat) => chat.thread === 'given')?.title).toBe('Fix the finding')
  })
})
