import type { ReactNode } from 'react'
import {
  CaretRightIcon,
  FileCodeIcon,
  FileTextIcon,
  FolderIcon,
  FolderOpenIcon,
  GraphIcon,
} from '@phosphor-icons/react'
import type { Item, Open } from '../../shared/model'
import { draggable } from './sidebarShared'
import { Button } from '../../ui/Button'

/** The root folders of a space, in plain words. */
const labels: Record<string, string> = {
  projects: 'Projects',
  wiki: 'Wiki',
  tasks: 'Tasks',
  workflows: 'Workflows',
  skills: 'Skills',
  agents: 'Agents',
}

/** What is directly inside a folder: folders first, then files, each by name. */
export function treeEntries(paths: string[], prefix: string) {
  const inside = paths.filter((p) => p.startsWith(prefix)).map((p) => p.slice(prefix.length).split('/'))
  const folders = new Map(inside.map(([name, ...rest]) => [name, rest.length > 0]))
  return [...folders]
    .map(([name, folder]) => ({ name, folder }))
    .sort(
      (a, b) =>
        Number(b.folder) - Number(a.folder) || a.name.localeCompare(b.name, undefined, { numeric: true }),
    )
}

/** The name people see: the root folders in plain words, and "Parallel tasks" for .worktrees. */
export function entryName(path: string) {
  const name = path.slice(path.lastIndexOf('/') + 1)
  return name === '.worktrees' ? 'Parallel tasks' : (name === path && labels[name]) || name
}

export function entryIcon(path: string, folder: boolean, opened = false) {
  if (folder) return opened ? FolderOpenIcon : FolderIcon
  if (/\.plan$/i.test(path)) return GraphIcon
  return path.endsWith('.md') ? FileTextIcon : FileCodeIcon
}

/** The folder around a path. '' is the top of the space. */
export const parentFolder = (path: string) => path.slice(0, Math.max(0, path.lastIndexOf('/')))

/** The folder itself while a file is inside it, else its nearest parent that has files. */
export function nearestFolder(paths: string[], folder: string) {
  while (folder && !paths.some((p) => p.startsWith(folder + '/'))) folder = parentFolder(folder)
  return folder
}

export function renderFilesTree({
  prefix,
  depth,
  paths,
  expanded,
  setExpanded,
  focus,
  open,
  enter,
}: {
  prefix: string
  depth: number
  paths: string[]
  expanded: string[]
  setExpanded: (fn: (old: string[]) => string[]) => void
  focus: Item | null
  open: Open
  /** Goes into a folder when its name is clicked. Without it, the whole row expands the folder. */
  enter?: (path: string) => void
}): ReactNode {
  return treeEntries(paths, prefix).map(({ name, folder }) => {
    const path = prefix + name
    const opened = expanded.includes(path)
    const Icon = entryIcon(path, folder, opened)
    const item: Item = { kind: 'file', id: path }
    const toggle = () =>
      setExpanded((old) => (old.includes(path) ? old.filter((x) => x !== path) : [...old, path]))
    const indent = { paddingLeft: 6 + depth * 14 }
    const caret = <CaretRightIcon size={12} weight="bold" className={opened ? 'turned' : ''} />
    const split = folder && enter
    return (
      <div key={path}>
        <div className={'tree-row ' + (focus?.kind === 'file' && focus.id === path ? 'chosen' : '')}>
          {split && (
            <Button
              className="tree-caret"
              style={indent}
              aria-expanded={opened}
              aria-label={`${opened ? 'Collapse' : 'Expand'} ${entryName(path)}`}
              onClick={toggle}
            >
              {caret}
            </Button>
          )}
          <Button
            className="tree-open"
            style={split ? undefined : indent}
            {...(folder ? {} : draggable(item))}
            title={path}
            data-folder={folder || undefined}
            aria-expanded={folder && !split ? opened : undefined}
            onClick={(e) => (split ? split(path) : folder ? toggle() : open(item, e.shiftKey))}
          >
            {!split && (folder ? caret : <span className="tree-gap" />)}
            <Icon size={17} weight={folder ? 'duotone' : 'regular'} className={folder ? 'folder-icon' : ''} />
            <span>{entryName(path)}</span>
          </Button>
        </div>
        {folder &&
          opened &&
          renderFilesTree({ prefix: path + '/', depth: depth + 1, paths, expanded, setExpanded, focus, open, enter })}
      </div>
    )
  })
}
