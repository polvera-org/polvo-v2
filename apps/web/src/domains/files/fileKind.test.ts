import { expect, it } from 'vitest'
import { hasPreview, hasVisualEditor } from './fileKind'

it('Markdown has a preview and a visual editor, and a plan only a preview', () => {
  for (const path of ['wiki/a.md', 'B.MARKDOWN']) expect([hasPreview(path), hasVisualEditor(path)]).toEqual([true, true])
  expect([hasPreview('a.plan'), hasVisualEditor('a.plan')]).toEqual([true, false])
  for (const path of ['a.txt', 'md', 'a.md.txt']) expect([hasPreview(path), hasVisualEditor(path)]).toEqual([false, false])
})
