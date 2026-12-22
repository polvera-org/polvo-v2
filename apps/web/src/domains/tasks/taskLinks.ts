import type { Editor } from '@tiptap/react'
import type { Nodes } from 'mdast'
import type { ProjectBindingInfo } from '../../api'
import type { Doc } from '../../shared/model'
import { treeOf } from '../../shared/markdown/markdownTree'
import { uiPathToApi } from '../files/spaceFilePaths'
import { targetPath } from '../wiki/noteGraph'
import { decodeHref } from '../wiki/noteLinks'
import { commentsPath, taskFolder, taskPath } from './useTasks'

/** What agents see as the folder of the space. */
const guest = '/workspace/'
type Project = Pick<ProjectBindingInfo, 'alias' | 'path'>

/** The path in the space of what a link in the file `from` leads to, whether it is there or not. `null` when it leads out of it. */
export function linkedPath(href: string, from: string, projects: Project[]): string | null {
  const target = decodeHref(href)
  let path: string | null = null
  if (!target.startsWith('/')) path = targetPath(target, from)
  else if (target.startsWith(guest)) path = target.slice(guest.length)
  else {
    // A project has the same folder in the sandbox as on this machine.
    const project = projects.find(({ path }) => path && target.startsWith(`${path}/`))
    if (project) path = `projects/${project.alias}${target.slice(project.path!.length)}`
  }
  return path && uiPathToApi(path) ? path : null
}

/** The other way: a link that both the page and an agent can follow. */
export function linkTo(path: string, id: string, projects: Project[]): string {
  const [root, alias, ...rest] = path.split('/')
  const project = root === 'projects' && projects.find((project) => project.alias === alias)
  let target = `../../${path}`
  if (path.startsWith(taskFolder(id))) target = path.slice(taskFolder(id).length)
  else if (root === 'tasks') target = `../${path.slice('tasks/'.length)}`
  else if (project && project.path) target = [project.path, ...rest].join('/')
  // Letters of any language stay readable. The rest would end the link or mean something else in it.
  return target.replace(/[\s%#?()<>[\]\\]/g, (sign) =>
    sign < '\x80' ? `%${sign.charCodeAt(0).toString(16).toUpperCase().padStart(2, '0')}` : encodeURIComponent(sign),
  )
}

/** Adds a link at the end of a description, as an item of the list that may be there. */
export function addLink(body: string, name: string, href: string): string {
  const label = name.replace(/[\\[\]*`<&~]|(?<![\p{L}\p{N}])_|_(?![\p{L}\p{N}])/gu, '\\$&')
  const end = body.includes('\r\n') ? '\r\n' : '\n'
  const text = body.trimEnd()
  const inList = /(?:^|\n)- [^\n]*$/.test(text)
  return `${text}${text && (inList ? end : end + end)}- [${label}](${href})`
}

/**
 * Remembers where the caret is now, for a link that comes later. The result is `false` when it cannot go there,
 * as in a block of code or when the text was opened anew.
 */
export function linkInText(editor: Editor): (name: string, href: string) => boolean {
  let place = editor.state.selection.to
  editor.on('transaction', ({ transaction }) => {
    // What is typed there meanwhile comes after the link.
    place = transaction.mapping.map(place, -1)
  })
  return (name, href) => {
    if (editor.isDestroyed) return false
    const { doc, schema, tr } = editor.state
    const { parent, parentOffset } = doc.resolve(place)
    if (!parent.inlineContent || !parent.type.allowsMarkType(schema.marks.link)) return false
    const before = parent.textBetween(0, parentOffset, '', ' ')
    const after = parent.textBetween(parentOffset, parent.content.size, '', ' ')
    const words = [schema.text(name, [schema.marks.link.create({ href })])]
    if (/\S$/.test(before)) words.unshift(schema.text(' '))
    if (/^[\p{L}\p{N}]/u.test(after)) words.push(schema.text(' '))
    const end = words.reduce((at, word) => at + word.nodeSize, place)
    // What is typed next is no part of the link.
    editor.view.dispatch(tr.insert(place, words).setStoredMarks([]))
    place = end
    return true
  }
}

/** The files that a task can link to, the likeliest first. */
export function filesToLink(docs: Doc[], id: string): Doc[] {
  const own = [taskPath(id), commentsPath(id)]
  // Any other folder goes where the empty name is.
  const folders = ['wiki', 'projects', 'tasks', '', 'skills', 'agents']
  const rank = ({ path }: Doc) => {
    if (path.startsWith(taskFolder(id))) return -1
    const at = folders.indexOf(path.split('/')[0])
    return at < 0 ? folders.indexOf('') : at
  }
  return docs.filter(({ path }) => !own.includes(path)).sort((a, b) => rank(a) - rank(b))
}

export type TaskFile = { name: string } & (
  | { url: string }
  /** `inFolder` is its path in the folder of the task, if it is there. */
  | { path: string; missing: boolean; inFolder?: string }
)

/** What the description links to, in its order, then what else is in the folder of the task. */
export function filesOfTask(body: string, id: string, docs: Doc[], projects: Project[]): TaskFile[] {
  const files = new Map<string, TaskFile>()
  const folder = taskFolder(id)
  const there = new Set(docs.map(({ path }) => path))
  const addFile = (path: string) => {
    const missing = !there.has(path)
    // A link to a folder.
    if (missing && docs.some((doc) => doc.path.startsWith(`${path.replace(/\/$/, '')}/`))) return
    const inFolder = !missing && path.startsWith(folder) ? path.slice(folder.length) : undefined
    files.set(path, { name: path.split('/').at(-1)!, path, missing, inFolder })
  }
  for (const { href, text } of linksIn(treeOf(body))) {
    if (files.has(href)) continue
    if (/^https?:\/\//i.test(href)) {
      const address = href.replace(/^https?:\/\/(?:www\.)?|\/$/gi, '')
      files.set(href, { name: !text || /^(?:https?:\/\/|www\.)/i.test(text) ? address : text, url: href })
    } else if (!/^(?:#|\/\/|[a-z][a-z\d+.-]+:)/i.test(href)) {
      const path = linkedPath(href, taskPath(id), projects)
      if (path && path !== taskPath(id)) addFile(path)
    }
  }
  const own = [taskPath(id), commentsPath(id)]
  for (const { path } of docs) if (path.startsWith(folder) && !own.includes(path) && !files.has(path)) addFile(path)
  return [...files.values()]
}

function linksIn(node: Nodes): { href: string; text: string }[] {
  if (node.type === 'image') return [{ href: node.url, text: node.alt ?? '' }]
  if (node.type === 'definition') return [{ href: node.url, text: node.label ?? '' }]
  const inside = 'children' in node ? node.children.flatMap(linksIn) : []
  return node.type === 'link' ? [{ href: node.url, text: textOf(node) }, ...inside] : inside
}

const textOf = (node: Nodes): string =>
  'value' in node ? node.value : 'children' in node ? node.children.map(textOf).join('') : ''
