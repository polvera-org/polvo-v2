import { describe, expect, it } from 'vitest'
import type { Item } from '../../shared/model'
import {
  clamp,
  focused,
  freshIds,
  join,
  leaf,
  leaves,
  open,
  pick,
  remove,
  renameAgent,
  screens,
  select,
  setThread,
  split,
  tabFor,
  type Layout,
  type Leaf,
  type Tab,
  type Tree,
} from './tree'

const empty: Layout = { tabs: [], active: '', folded: [] }
const chat = (thread: string): Item => ({ kind: 'chat', id: 'polvo', thread })
const file = (id: string): Item => ({ kind: 'file', id })

describe('workspace layout', () => {
  it('keeps the panes of an agent that gets another id', () => {
    const items: Item[] = [
      { kind: 'chat', id: 'brain', thread: 'thread_a' },
      file('agents/brain/SOUL.md'),
      { kind: 'chat', id: 'brain-two', thread: 'main' },
      file('agents/brain-two/SOUL.md'),
      file('projects/agents/brain/notes.md'),
    ]
    const before = items.reduce((layout, item) => open(layout, item, 'split'), empty)
    const after = renameAgent(before, 'brain', 'nexo')
    const panes = leaves(after.tabs[0].root)
    expect(panes.map((pane) => pane.item)).toEqual([
      { kind: 'chat', id: 'nexo', thread: 'thread_a' },
      file('agents/nexo/SOUL.md'),
      ...items.slice(2),
    ])
    expect(panes.map((pane) => pane.id)).toEqual(leaves(before.tabs[0].root).map((pane) => pane.id))
    expect([after.active, after.tabs[0].focus]).toEqual([before.active, before.tabs[0].focus])
  })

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

  it('fills a new split with what the user picks, in that pane', () => {
    const left = leaf(chat('main'))
    const tab = tabFor(left)
    const both = split({ ...empty, tabs: [tab], active: tab.id }, tab, left, leaf(pick), 'right')
    const filled = open(both, chat('main'), 'open')
    expect(filled.tabs).toHaveLength(1)
    const [first, second] = leaves(filled.tabs[0].root)
    expect(first).toEqual(left)
    expect(second.item).toEqual(chat('main'))
    expect(focused(filled.tabs[0])).toBe(second)
    expect(open(both, file('wiki/index.md'), 'new').tabs).toHaveLength(2)
  })

  it('opens each item in its own tab, and goes to the tab of one that is open', () => {
    const one = open(empty, file('wiki/index.md'), 'open')
    const two = open(one, file('wiki/architecture.md'), 'open')
    expect(two.tabs.map((t) => focused(t).item.id)).toEqual(['wiki/index.md', 'wiki/architecture.md'])
    expect(two.active).toBe(two.tabs[1].id)

    const again = open(two, file('wiki/index.md'), 'open')
    expect(again.tabs).toEqual(two.tabs)
    expect(again.active).toBe(two.tabs[0].id)
  })

  /** One tab that holds these panes, split to the right one after the other. */
  const tabOf = (...panes: Leaf[]): Tab =>
    panes.slice(1).reduce((tab, pane) => {
      const last = leaves(tab.root).at(-1)!
      return split({ ...empty, tabs: [tab], active: tab.id }, tab, last, pane, 'right').tabs[0]
    }, tabFor(panes[0]))
  const [a, b, c, d, e] = ['a', 'b', 'c', 'd', 'e'].map((name) => leaf(chat(`thread_${name}`)))

  it('shows the panes of a tab two by two on a phone, in reading order', () => {
    expect(screens(tabOf(a), 2)).toEqual([[a]])
    expect(screens(tabOf(a, b), 2)).toEqual([[a, b]])
    expect(screens(tabOf(a, b, c), 2)).toEqual([[a, b], [c]])
    expect(screens(tabOf(a, b, c, d, e), 2)).toEqual([[a, b], [c, d], [e]])
    expect(screens(tabOf(a, b), 1)).toEqual([[a], [b]])
  })

  it('focuses the pane that takes the place of a closed one', () => {
    const tab = { ...tabOf(a, b, c, d), focus: d.id }
    const closed = remove({ ...empty, tabs: [tab], active: tab.id }, tab, d)
    expect(focused(closed.tabs[0])).toBe(c)
  })

  it('joins a tab with the one before it and keeps every pane and its thread', () => {
    const first = tabOf(a, b)
    const second = tabOf(c, d)
    const third = { ...tabOf(e), group: 'later' }
    const before = { tabs: [first, second, third], active: second.id, folded: ['later'] }
    const joined = join(before, second)
    expect(joined).toMatchObject({ active: first.id, folded: ['later'] })
    expect(joined.tabs).toHaveLength(2)
    expect(leaves(joined.tabs[0].root)).toEqual([a, b, c, d])
    expect(joined.tabs[0].focus).toBe(second.focus)
    expect(joined.tabs[1]).toBe(third)
    expect(leaves(setThread(joined, d.id, 'thread_new').tabs[0].root)[3].item.thread).toBe('thread_new')
  })

  it('keeps a resized split inside its bounds', () => {
    expect(clamp(0.05)).toBe(0.15)
    expect(clamp(0.95)).toBe(0.85)
    expect(clamp(0.5)).toBe(0.5)
  })
})

describe('freshIds', () => {
  const seen = { place: 'tab', ids: ['a'], fresh: [] }

  it('is empty on the first look, and when another tab opens', () => {
    expect(freshIds(null, 'tab', ['a', 'b'])).toEqual([])
    expect(freshIds(null, undefined, [])).toEqual([])
    expect(freshIds({ ...seen, fresh: ['a'] }, 'other', ['a', 'b'])).toEqual([])
  })

  it('holds what appeared in the same tab, oldest first, while it is there', () => {
    expect(freshIds(seen, 'tab', ['b', 'a'])).toEqual(['b'])
    const next = { place: 'tab', ids: ['b', 'a'], fresh: ['b'] }
    expect(freshIds(next, 'tab', ['c', 'b', 'a'])).toEqual(['b', 'c'])
    expect(freshIds(next, 'tab', ['c', 'a'])).toEqual(['c'])
  })
})

describe('opening beside what is open', () => {
  const start = () => open(empty, chat('main'), 'open')
  const beside = (s: Layout, id: string, stage?: { clientWidth: number; clientHeight: number }) =>
    open(s, file(id), 'split', stage)
  /** The tree in words: `a | b` is side by side, `a / b` is one above the other. */
  const shape = (n: Tree): string =>
    'item' in n ? n.item.id : `(${shape(n.a)} ${n.vertical ? '/' : '|'} ${shape(n.b)})`
  const shown = (s: Layout) => shape(s.tabs[0].root)
  const focusFirst = (s: Layout) => select(s, { ...s.tabs[0], focus: leaves(s.tabs[0].root)[0].id })

  it('splits the newest such pane to the right, then down, then right', () => {
    let s = beside(start(), 'a')
    expect(shown(s)).toBe('(polvo | a)')
    // A click in the chat moves the focus; the newest pane is still the one that is split.
    s = beside(focusFirst(s), 'b')
    expect(shown(s)).toBe('(polvo | (a / b))')
    s = beside(focusFirst(s), 'c')
    expect(shown(s)).toBe('(polvo | (a / (b | c)))')
    expect(focused(s.tabs[0]).item.id).toBe('c')
  })

  it('shows a file that is already in the tab instead of a second pane of it', () => {
    let s = open(empty, file('chat'), 'open')
    s = open(open(s, file('a'), 'split'), file('b'), 'split')
    const again = open(s, file('a'), 'split')
    expect(leaves(again.tabs[0].root)).toHaveLength(3)
    expect(focused(again.tabs[0]).item.id).toBe('a')
  })

  it('leaves a split made by hand as it is', () => {
    const one = beside(start(), 'a')
    const [first] = leaves(one.tabs[0].root)
    const hand = split(one, one.tabs[0], first, leaf(file('h')), 'right')
    expect(shown(hand)).toBe('((polvo | h) | a)')
    expect(shown(beside(hand, 'b'))).toBe('((polvo | h) | (a / b))')
  })

  it('starts again with right when the tab is down to one pane', () => {
    const one = beside(start(), 'a')
    const closed = remove(one, one.tabs[0], leaves(one.tabs[0].root)[1])
    expect(shown(beside(closed, 'b', { clientWidth: 700, clientHeight: 800 }))).toBe('(polvo | b)')
  })

  it('splits the focused pane along its longer side when the newest one is gone', () => {
    const two = beside(beside(start(), 'a'), 'b')
    const closed = focusFirst(remove(two, two.tabs[0], leaves(two.tabs[0].root)[2]))
    expect(shown(closed)).toBe('(polvo | a)')
    // The chat pane is half of the stage.
    expect(shown(beside(closed, 'c', { clientWidth: 1600, clientHeight: 700 }))).toBe('((polvo | c) | a)')
    expect(shown(beside(closed, 'c', { clientWidth: 800, clientHeight: 700 }))).toBe('((polvo / c) | a)')
  })

  it('splits the focused pane to the right on a phone', () => {
    const phone = (s: Layout, id: string) => open(s, file(id), 'split', null, true)
    const one = phone(start(), 'a')
    // The new pane stays next to the chat it was opened from, so the two share a screen.
    expect(shown(phone(focusFirst(one), 'b'))).toBe('((polvo | b) | a)')
  })

  /** Five automatic opens, one after another, on a stage of this size. */
  const five = (clientWidth: number, clientHeight: number) =>
    ['a', 'b', 'c', 'd', 'e'].reduce((s, id) => beside(s, id, { clientWidth, clientHeight }), start())

  // The stage of a 1300x900 window with both sidebars.
  it('shows the next item in the newest pane when a split would make a pane too small', () => {
    const s = five(784, 856)
    // The third open would make two panes 196 wide, so it takes the place of what the second shows, and so on.
    expect(s.tabs.map((t) => shape(t.root))).toEqual(['(polvo | (a / e))'])
    expect(focused(s.tabs[0]).item.id).toBe('e')
  })

  // The stage of a 1920x1080 window with both sidebars.
  it('splits while there is room', () => {
    const s = five(1404, 1036)
    expect(s.tabs.map((t) => shape(t.root))).toEqual(['(polvo | (a / (b | (c / e))))'])
  })

  const small = { clientWidth: 584, clientHeight: 656 }

  // The stage of a 1100x700 window with both sidebars.
  it('splits a tab of one pane, however small the window', () => {
    const one = beside(start(), 'a', small)
    expect(one.tabs.map((t) => shape(t.root))).toEqual(['(polvo | a)'])
    const two = beside(one, 'b', small)
    expect(two.tabs.map((t) => shape(t.root))).toEqual(['(polvo | b)'])
    // A new pane: what the one before still has to say, such as the thread of its new chat, does not reach it.
    expect(leaves(two.tabs[0].root)[1].id).not.toBe(leaves(one.tabs[0].root)[1].id)
  })

  it('gets a tab when the app opened none of the panes', () => {
    const one = start()
    const hand = split(one, one.tabs[0], leaves(one.tabs[0].root)[0], leaf(file('h')), 'right')
    expect(beside(hand, 'a', small).tabs.map((t) => shape(t.root))).toEqual(['(polvo | h)', 'a'])
  })

  it('does not take the place of the chat that asked', () => {
    const worker: Item = { kind: 'chat', id: 'worker' }
    const two = open(start(), worker, 'split', small)
    // The new pane has the focus, so a link in it asks next.
    expect(beside(two, 'a', small).tabs.map((t) => shape(t.root))).toEqual(['(polvo | worker)', 'a'])
    // Asked from the other pane, the chat makes room. Its unsent text is kept by its thread.
    const first = select(two, { ...two.tabs[0], focus: leaves(two.tabs[0].root)[0].id })
    expect(beside(first, 'a', small).tabs.map((t) => shape(t.root))).toEqual(['(polvo | a)'])
  })

  it('shows the tab that an item already got, instead of taking a pane', () => {
    const one = start()
    const other = open(one, file('b'), 'new')
    const back = beside(select(other, other.tabs[0]), 'a', small)
    const again = beside(back, 'b', small)
    expect(again.tabs.map((t) => shape(t.root))).toEqual(['(polvo | a)', 'b'])
    expect(again.active).toBe(other.tabs[1].id)
  })

  it('splits down to exactly the smallest pane, and not below it', () => {
    const open = (ids: string[], clientWidth: number, clientHeight: number) =>
      ids.reduce((s, id) => beside(s, id, { clientWidth, clientHeight }), start()).tabs.map((t) => shape(t.root))
    expect(open(['a', 'b'], 640, 480)).toEqual(['(polvo | (a / b))'])
    expect(open(['a', 'b'], 640, 479)).toEqual(['(polvo | b)'])
    expect(open(['a', 'b', 'c'], 1280, 480)).toEqual(['(polvo | (a / (b | c)))'])
    expect(open(['a', 'b', 'c'], 1279, 480)).toEqual(['(polvo | (a / c))'])
  })

  it('lets a split by hand go below the smallest pane', () => {
    const one = beside(start(), 'a', { clientWidth: 640, clientHeight: 480 })
    const hand = split(one, one.tabs[0], leaves(one.tabs[0].root)[1], leaf(file('h')), 'right')
    expect(shown(hand)).toBe('(polvo | (a | h))')
  })
})
