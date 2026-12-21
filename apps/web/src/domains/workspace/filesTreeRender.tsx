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

export function renderFilesTree({
  prefix,
  depth,
  paths,
  expanded,
  setExpanded,
  focus,
  open,
}: {
  prefix: string
  depth: number
  paths: string[]
  expanded: string[]
  setExpanded: (fn: (old: string[]) => string[]) => void
  focus: Item | null
  open: Open
}): ReactNode {
  return treeEntries(paths, prefix).map(({ name, folder }) => {
    const path = prefix + name
    const opened = expanded.includes(path)
    const Icon = folder
      ? opened
        ? FolderOpenIcon
        : FolderIcon
      : /\.plan$/i.test(path)
        ? GraphIcon
        : path.endsWith('.md')
          ? FileTextIcon
          : FileCodeIcon
    const item: Item = { kind: 'file', id: path }
    return (
      <div key={path}>
        <div className={'tree-row ' + (focus?.kind === 'file' && focus.id === path ? 'chosen' : '')}>
          <Button
            className="tree-open"
            style={{ paddingLeft: 6 + depth * 14 }}
            {...(folder ? {} : draggable(item))}
            title={path}
            aria-expanded={folder ? opened : undefined}
            onClick={(e) =>
              folder
                ? setExpanded((old) => (old.includes(path) ? old.filter((x) => x !== path) : [...old, path]))
                : open(item, e.shiftKey)
            }
          >
            {folder ? (
              <CaretRightIcon size={12} weight="bold" className={opened ? 'turned' : ''} />
            ) : (
              <span style={{ width: 12 }} />
            )}
            <Icon size={17} weight={folder ? 'duotone' : 'regular'} className={folder ? 'folder-icon' : ''} />
            <span>{name === '.worktrees' ? 'Parallel tasks' : (prefix === '' && labels[name]) || name}</span>
          </Button>
        </div>
        {folder && opened && renderFilesTree({ prefix: path + '/', depth: depth + 1, paths, expanded, setExpanded, focus, open })}
      </div>
    )
  })
}