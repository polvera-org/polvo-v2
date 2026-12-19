import { colors, type Agent, type Doc, type Item } from '../shared/model'
import type { Section } from '../domains/settings/Settings'
import type { Modal } from './SpaceDialogs'
import type { SpacePage } from './useSpaceApp'
import { createOrOpenSpace } from '../api'

export async function runSpaceAppModalSubmit({
  modal,
  hits,
  open,
  clean,
  duplicateSpace,
  createSpace,
  validPath,
  path,
  files,
  setFiles,
  agents,
  defaultModel,
  addAgent,
  select,
  choose,
  go,
  live,
  rootPath,
  createFile,
  toggle,
}: {
  modal: Modal
  hits: { kind: Item['kind']; id: string }[]
  open: (item: Item, split?: boolean, keep?: boolean, fresh?: boolean) => void
  clean: string
  duplicateSpace: boolean
  createSpace: (name: string) => void
  validPath: boolean
  path: string
  files: Doc[]
  setFiles: (f: Doc[]) => void
  agents: Agent[]
  defaultModel: { model: string }
  addAgent: (a: Agent) => void | Promise<string | void>
  select: (id: string) => void
  choose: (s: Section) => void
  go: (page: SpacePage) => void
  live?: boolean
  rootPath?: string
  createFile?: (path: string, text?: string) => Promise<unknown>
  toggle?: (m: Modal) => void
}) {
  if (modal === 'Find anything' && hits[0]) open({ kind: hits[0].kind, id: hits[0].id })
  if (modal === 'Add space' && live) {
    if (!rootPath?.trim()) return
    const detail = await createOrOpenSpace(rootPath.trim(), clean || undefined)
    toggle?.(null)
    return detail
  }
  if (!clean && !(modal === 'Add space' && live)) return
  if (modal === 'Add space' && !duplicateSpace) createSpace(clean)
  else if (modal === 'New agent') {
    const id = crypto.randomUUID().slice(0, 8)
    const created = await addAgent({
      id,
      name: clean,
      role: 'Specialist',
      color: colors[agents.length % colors.length],
      status: 'idle',
      model: defaultModel.model,
      useDefault: true,
      soul: '',
    })
    select(typeof created === 'string' && created ? created : id)
    choose('Agents')
    go('Settings')
  } else if (modal === 'New file' && validPath) {
    if (live && createFile) await createFile(path)
    else setFiles([...files, { path, text: '' }])
    open({ kind: 'file', id: path }, false, true)
  }
}
