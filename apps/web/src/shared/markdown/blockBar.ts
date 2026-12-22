import type { ReactNode } from 'react'
import type { Editor, NodeViewRenderer, NodeViewRendererProps } from '@tiptap/core'
import { Plugin } from '@tiptap/pm/state'
import { Decoration, DecorationSet } from '@tiptap/pm/view'
import { ReactRenderer } from '@tiptap/react'

/** `info` is what stands after the fence of a block of code. */
export type BarProps = { editor: Editor; getPos: NodeViewRendererProps['getPos']; info: string }

/**
 * Shows a block with a bar at its top right. The bar is no part of the text: it is not saved or copied, and the
 * caret cannot go into it. It stands after the text, so Escape and then Tab leads to it.
 */
export const withBar =
  (Bar: (props: BarProps) => ReactNode, draw: (block: HTMLElement) => HTMLElement): NodeViewRenderer =>
  ({ node, editor, getPos }) => {
    const dom = document.createElement('div')
    dom.className = `md-block md-${node.type.name}`
    const contentDOM = draw(dom)
    const info = ({ attrs }: typeof node) => attrs.language ?? ''
    const bar = new ReactRenderer(Bar, { editor, props: { editor, getPos, info: info(node) }, className: 'md-bar' })
    bar.element.contentEditable = 'false'
    dom.append(bar.element)
    return {
      dom,
      contentDOM,
      update: (next) => {
        if (next.type !== node.type) return false
        bar.updateProps({ info: info(next) })
        return true
      },
      stopEvent: ({ target }) => bar.element.contains(target as Node),
      ignoreMutation: ({ target }) => !contentDOM.contains(target),
      destroy: () => bar.destroy(),
    }
  }

/** Adds a new element to `parent`. */
export const add = <T extends keyof HTMLElementTagNameMap>(parent: HTMLElement, tag: T) =>
  parent.appendChild(document.createElement(tag))

/** Marks the code or the table with the caret in it, which shows its bar, and an empty line, which says what "/" does. */
export const barAtCaret = new Plugin({
  props: {
    decorations: ({ doc, selection: { $from, $to } }) => {
      for (let depth = $from.sharedDepth($to.pos); depth > 0; depth--)
        if (/^(?:codeBlock|table)$/.test($from.node(depth).type.name))
          return DecorationSet.create(doc, [
            Decoration.node($from.before(depth), $from.after(depth), { class: 'has-caret' }),
          ])
      if ($from.depth === 1 && $from.parent.type.name === 'paragraph' && !$from.parent.childCount)
        return DecorationSet.create(doc, [Decoration.node($from.before(), $from.after(), { class: 'md-empty' })])
      return null
    },
  },
})

/** A click on a button leaves the caret where it is, and the keyboard of a phone open. */
export const keepCaret = (event: { preventDefault: () => void }) => event.preventDefault()
