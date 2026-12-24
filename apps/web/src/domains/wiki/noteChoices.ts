import { isAddress } from '../../shared/markdown/noteLink'
import type { Doc } from '../../shared/model'
import type { Choice } from '../../ui/SearchSelect'

const root = 'wiki/'
const withoutEnd = (path: string) => path.replace(/\.(?:md|markdown)$/, '')
const nameOf = (path: string) => withoutEnd(path.split('/').pop()!)

/**
 * The notes of the wiki that a link in the note `from` can lead to. The value is what stands between the
 * brackets of the link: the name alone when that leads to the note, or else its path. A note that neither leads to is left out: a link to another note would be worse.
 */
export function noteChoices(docs: Doc[], from: string): Choice<string>[] {
  const notes = docs
    .map(({ path }) => path)
    .filter((path) => path.startsWith(root) && /\.(?:md|markdown)$/.test(path))
    .map((path) => path.slice(root.length))
  const byPath = new Map(notes.map((path) => [path.toLowerCase(), path]))
  const byName = new Map<string, string[]>()
  for (const path of notes) {
    const name = nameOf(path).toLowerCase()
    byName.set(name, [...(byName.get(name) ?? []), path])
  }
  const folder = from.slice(root.length, from.lastIndexOf('/') + 1)

  /** The steps of `resolve_links` in the server. It also knows titles, which are not here. */
  const leadsTo = (inner: string) => {
    const target = inner.replace(/^(?:\.\/)+/, '').replace(/^\/+/, '').replace(/^(?:wiki\/)+/, '')
    const file = (target.endsWith('.md') ? target : `${target}.md`).toLowerCase()
    const named = byName.get(target.replace(/(?:\.md)+$/, '').toLowerCase())
    return byPath.get(folder.toLowerCase() + file) ?? byPath.get(file) ?? (named?.length === 1 ? named[0] : undefined)
  }

  return notes.flatMap((path) => {
    if (root + path === from) return []
    const inner = [nameOf(path), withoutEnd(path)].find((inner) => !isAddress(inner) && leadsTo(inner) === path)
    // These signs end a link or have a meaning in it.
    if (!inner || /[[\]|#`\n]|^\s|\s$/.test(inner)) return []
    return { value: inner, label: nameOf(path), hint: path.split('/').slice(0, -1).join('/'), keywords: withoutEnd(path) }
  })
}
