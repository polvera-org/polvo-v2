import type { Item, Open } from '../../shared/model'
import { Button } from '../../ui/Button'
import { entryIcon, entryName, treeEntries } from './filesTreeRender'
import { draggable } from './sidebarShared'

/** What is directly inside a folder, as tiles. */
export function FileGrid({
  prefix,
  paths,
  focus,
  open,
  enter,
}: {
  prefix: string
  paths: string[]
  focus: Item | null
  open: Open
  enter: (path: string) => void
}) {
  return (
    <div className="file-grid">
      {treeEntries(paths, prefix).map(({ name, folder }) => {
        const path = prefix + name
        const item: Item = { kind: 'file', id: path }
        const Icon = entryIcon(path, folder)
        const label = entryName(path)
        const dot = folder ? -1 : label.lastIndexOf('.')
        return (
          <Button
            key={path}
            className={'file-tile ' + (focus?.kind === 'file' && focus.id === path ? 'chosen' : '')}
            {...(folder ? {} : draggable(item))}
            title={path}
            data-folder={folder || undefined}
            onClick={(e) => (folder ? enter(path) : open(item, e.shiftKey))}
          >
            <Icon size={30} weight={folder ? 'duotone' : 'regular'} className={folder ? 'folder-icon' : ''} />
            <span>
              {/* A name that is too wide breaks before its extension. */}
              {dot > 0 ? [label.slice(0, dot), <wbr key="dot" />, label.slice(dot)] : label}
            </span>
          </Button>
        )
      })}
    </div>
  )
}
