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

const labels: Record<string, string> = {
  projects: 'Projects',
  wiki: 'Wiki',
  skills: 'Skills',
  agents: 'Agents',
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
  const names = [
    ...new Set(paths.filter((p) => p.startsWith(prefix)).map((p) => p.slice(prefix.length).split('/')[0])),
  ]
  return names.map((name) => {
    const path = prefix + name
    const folder = !paths.includes(path)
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
                : open(item, e.shiftKey, e.detail === 2)
            }
          >
            {folder ? (
              <CaretRightIcon size={12} weight="bold" className={opened ? 'turned' : ''} />
            ) : (
              <span style={{ width: 12 }} />
            )}
            <Icon size={17} weight={folder ? 'duotone' : 'regular'} className={folder ? 'folder-icon' : ''} />
            <span>{name === '.worktrees' ? 'Parallel tasks' : (depth === 0 && labels[name]) || name}</span>
          </Button>
        </div>
        {folder && opened && renderFilesTree({ prefix: path + '/', depth: depth + 1, paths, expanded, setExpanded, focus, open })}
      </div>
    )
  })
}