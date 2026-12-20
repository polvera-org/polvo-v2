import { describe, expect, it } from 'vitest'
import type { Item } from '../../shared/model'
import { clamp, focused, leaf, leaves, open, remove, split, tabFor, type Layout } from './tree'

const empty: Layout = { tabs: [], active: '', folded: [] }
const chat = (thread: string): Item => ({ kind: 'chat', id: 'polvo', thread })
const file = (id: string): Item => ({ kind: 'file', id })

describe('workspace layout', () => {
  it('splits a pane into two chats of one agent and collapses the split on close', () => {
    const left = leaf(chat('thread_a'))
    const right = leaf(chat('thread_b'))
    const tab = tabFor(left)
    const both = split({ ...empty, tabs: [tab], active: tab.id }, tab, left, right, 'right')
    expect(leaves(both.tabs[0].root)).toEqual([left, right])
    expect(focused(both.tabs[0])).toBe(right)

    const one = remove(both, both.tabs[0], left)
    expect(one.tabs[0].root).toEqual(right)
    expect(remove(one, one.tabs[0], right)).toEqual(empty)
  })

  it('reuses the one preview tab until it is kept', () => {
    const first = open(empty, file('wiki/index.md'), 'open')
    expect(first.tabs).toMatchObject([{ preview: true }])

    const second = open(first, file('wiki/architecture.md'), 'open')
    expect(second.tabs).toMatchObject([{ preview: true, root: { item: file('wiki/architecture.md') } }])

    const kept = open(second, file('wiki/architecture.md'), 'keep')
    expect(kept.tabs).toMatchObject([{ preview: false }])
    expect(open(kept, file('wiki/index.md'), 'open').tabs).toMatchObject([
      { preview: false },
      { preview: true },
    ])
  })

  it('keeps a resized split inside its bounds', () => {
    expect(clamp(0.05)).toBe(0.15)
    expect(clamp(0.95)).toBe(0.85)
    expect(clamp(0.5)).toBe(0.5)
  })
})
