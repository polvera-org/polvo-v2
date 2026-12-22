import { useLayoutEffect, useRef } from 'react'
import { ArrowUpIcon, FilePlusIcon, ListBulletsIcon, SquaresFourIcon, XIcon } from '@phosphor-icons/react'
import { useStored, type Doc, type Item, type Open } from '../../shared/model'
import { Sidebar } from '../../ui/Sidebar'
import { FileGrid } from './FileGrid'
import { entryName, nearestFolder, parentFolder } from './filesTreeRender'
import { FolderTree } from './FolderTree'
import { RailButton } from './sidebarShared'
import { SpaceHistoryFoot } from './SpaceHistoryFoot'

export function FilesSidebar({
  docs,
  error,
  open,
  focus,
  close,
  create,
  inert,
}: {
  docs: Doc[]
  error: string | null
  open: Open
  focus: Item | null
  close: () => void
  create: () => void
  /** Closed: it stays in the page, out of reach, so that it can slide. */
  inert: boolean
}) {
  const [stored, setFolder] = useStored('files-folder', '')
  const [view, setView] = useStored<'list' | 'grid'>('files-view', 'list')
  const grid = view === 'grid'
  const paths = docs.map((d) => d.path)
  // The stored folder stays as it is: the list is empty while it loads, and a deleted folder can come back.
  const folder = nearestFolder(paths, stored)
  const prefix = folder && folder + '/'

  // The pressed button goes away with the old folder, so focus moves to the first entry, or to the folder left.
  const scroll = useRef<HTMLDivElement>(null)
  const toFocus = useRef<string | null>(null)
  const enter = (path: string) => {
    toFocus.current = ':is(.tree-open, .file-tile)'
    setFolder(path)
  }
  const up = () => {
    toFocus.current = `:is(.tree-open, .file-tile)[title="${CSS.escape(folder)}"]`
    setFolder(parentFolder(folder))
  }
  useLayoutEffect(() => {
    if (!toFocus.current) return
    const entry = scroll.current?.querySelector<HTMLElement>(toFocus.current)
    toFocus.current = null
    entry?.focus()
    entry?.scrollIntoView({ block: 'nearest' })
  }, [folder])

  return (
    <Sidebar name="files" side="right" width={244} className="side explorer" inert={inert}>
      <header className="bar">
        <strong>Files</strong>
        <span className="spacer" />
        <RailButton title="Hide files" click={close}>
          <XIcon />
        </RailButton>
      </header>
      <div className="folder-bar">
        <div className="folder-name">
          <RailButton title="Up" disabled={!folder} click={up}>
            <ArrowUpIcon />
          </RailButton>
          <span title={folder || undefined}>{folder ? entryName(folder) : 'All files'}</span>
        </div>
        <div className="folder-tools">
          <RailButton title={grid ? 'Show as list' : 'Show as grid'} click={() => setView(grid ? 'list' : 'grid')}>
            {grid ? <ListBulletsIcon /> : <SquaresFourIcon />}
          </RailButton>
          <RailButton title="Create file" click={create}>
            <FilePlusIcon />
          </RailButton>
        </div>
      </div>
      {error && (
        <p className="pv-error" role="alert">
          Could not reload the files. {error}
        </p>
      )}
      <div
        className="side-scroll"
        ref={scroll}
        // The second click of a double click would land inside the folder that the first one opened.
        onClickCapture={(e) => e.detail > 1 && !(e.target as Element).closest('.tree-caret') && e.stopPropagation()}
      >
        {!docs.length && !error && <p className="page-note">Loading files…</p>}
        {grid ? (
          <FileGrid prefix={prefix} paths={paths} focus={focus} open={open} enter={enter} />
        ) : (
          <FolderTree prefix={prefix} docs={docs} focus={focus} open={open} enter={enter} />
        )}
      </div>
      <SpaceHistoryFoot />
    </Sidebar>
  )
}
