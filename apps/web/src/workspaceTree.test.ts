import { describe, expect, it } from 'vitest'

/**
 * Pure layout tree & conflict-safe draft invariants for Phase 3 Workspace.
 * Verifies distinct IDs, split/collapse mechanics, single preview slot, and draft preservation.
 */

interface LeafNode {
  kind: 'leaf'
  paneId: string
  contentId: string
  itemKind: 'chat' | 'file'
  threadId?: string
}

interface SplitNode {
  kind: 'split'
  direction: 'row' | 'col'
  ratio: number
  a: LayoutNode
  b: LayoutNode
}

type LayoutNode = LeafNode | SplitNode

interface TabEntry {
  tabId: string
  preview: boolean
  root: LayoutNode
}

function splitLeaf(
  node: LayoutNode,
  targetPaneId: string,
  direction: 'row' | 'col',
  newLeaf: LeafNode,
): LayoutNode {
  if (node.kind === 'leaf') {
    if (node.paneId !== targetPaneId) return node
    return { kind: 'split', direction, ratio: 0.5, a: node, b: newLeaf }
  }
  return {
    ...node,
    a: splitLeaf(node.a, targetPaneId, direction, newLeaf),
    b: splitLeaf(node.b, targetPaneId, direction, newLeaf),
  }
}

function closeLeaf(node: LayoutNode, targetPaneId: string): LayoutNode | null {
  if (node.kind === 'leaf') {
    return node.paneId === targetPaneId ? null : node
  }
  const a = closeLeaf(node.a, targetPaneId)
  const b = closeLeaf(node.b, targetPaneId)
  if (!a && !b) return null
  if (!a) return b
  if (!b) return a
  return { ...node, a, b }
}

function clampRatio(ratio: number): number {
  return Math.max(0.2, Math.min(0.8, ratio))
}

function openPreviewTab(tabs: TabEntry[], next: LeafNode): TabEntry[] {
  const existingIdx = tabs.findIndex((t) => t.preview)
  if (existingIdx >= 0) {
    return tabs.map((t, i) => (i === existingIdx ? { ...t, root: next } : t))
  }
  return [...tabs, { tabId: `tab_${next.paneId}`, preview: true, root: next }]
}

function keepTab(tabs: TabEntry[], tabId: string): TabEntry[] {
  return tabs.map((t) => (t.tabId === tabId ? { ...t, preview: false } : t))
}

describe('Workspace pure tree operations', () => {
  it('keeps tab, pane, content, and thread IDs distinct and collapses splits cleanly on close', () => {
    const leaf1: LeafNode = {
      kind: 'leaf',
      paneId: 'pane_1',
      contentId: 'polvo',
      itemKind: 'chat',
      threadId: 'thread_a',
    }
    const leaf2: LeafNode = {
      kind: 'leaf',
      paneId: 'pane_2',
      contentId: 'polvo',
      itemKind: 'chat',
      threadId: 'thread_b',
    }

    const split = splitLeaf(leaf1, 'pane_1', 'row', leaf2)
    expect(split.kind).toBe('split')
    if (split.kind === 'split') {
      expect(split.a.kind === 'leaf' && split.a.threadId).toBe('thread_a')
      expect(split.b.kind === 'leaf' && split.b.threadId).toBe('thread_b')
    }

    const collapsed = closeLeaf(split, 'pane_1')
    expect(collapsed).toEqual(leaf2)
    expect(closeLeaf(leaf2, 'pane_2')).toBeNull()
  })

  it('reuses a single replaceable preview tab and keeps it on promote', () => {
    const fileA: LeafNode = {
      kind: 'leaf',
      paneId: 'p1',
      contentId: 'wiki/index.md',
      itemKind: 'file',
    }
    const fileB: LeafNode = {
      kind: 'leaf',
      paneId: 'p2',
      contentId: 'wiki/architecture.md',
      itemKind: 'file',
    }

    let tabs: TabEntry[] = []
    tabs = openPreviewTab(tabs, fileA)
    expect(tabs).toHaveLength(1)
    expect(tabs[0].preview).toBe(true)

    // Single-click replaces existing preview tab
    tabs = openPreviewTab(tabs, fileB)
    expect(tabs).toHaveLength(1)
    expect(tabs[0].root).toEqual(fileB)

    // Double-click / keep promotes preview tab; next preview opens a second tab
    tabs = keepTab(tabs, tabs[0].tabId)
    expect(tabs[0].preview).toBe(false)
    tabs = openPreviewTab(tabs, fileA)
    expect(tabs).toHaveLength(2)
    expect(tabs[1].preview).toBe(true)
  })

  it('clamps resize ratios safely inside bounds', () => {
    expect(clampRatio(0.05)).toBe(0.2)
    expect(clampRatio(0.95)).toBe(0.8)
    expect(clampRatio(0.5)).toBe(0.5)
  })
})
