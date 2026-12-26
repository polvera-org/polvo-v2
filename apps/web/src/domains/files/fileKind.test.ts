import { expect, it } from 'vitest'
import { hasPreview, hasVisualEditor } from './fileKind'

it('Markdown has a preview and a visual editor, and a plan only a preview', () => {
  for (const path of ['wiki/a.md', 'B.MARKDOWN']) expect([hasPreview(path), hasVisualEditor(path)]).toEqual([true, true])
  expect([hasPreview('a.plan'), hasVisualEditor('a.plan')]).toEqual([true, false])
  for (const path of ['a.txt', 'md', 'a.md.txt']) expect([hasPreview(path), hasVisualEditor(path)]).toEqual([false, false])
})

it('A page of HTML has a preview and no visual editor', () => {
  for (const path of ['wiki/a.html', 'B.HTM']) expect([hasPreview(path), hasVisualEditor(path)]).toEqual([true, false])
  for (const path of ['html', 'a.html.txt', 'a.xhtml']) expect(hasPreview(path)).toBe(false)
})
