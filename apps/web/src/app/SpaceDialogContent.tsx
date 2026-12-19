import { FileTextIcon } from '@phosphor-icons/react'
import { Avatar } from '../shared/Avatar'
import type { Agent, Item } from '../shared/model'
import type { Modal } from './SpaceDialogs'
import { SpaceDialogLiveFields } from './SpaceDialogLiveFields'
import { SpaceDialogActions } from './SpaceDialogActions'

type Hit = { id: string; kind: Item['kind']; label: string; agent?: Agent }

export function SpaceDialogContent({
  modal,
  value,
  type,
  hits,
  open,
  duplicateSpace,
  clean,
  validPath,
  path,
  live,
  rootPath,
  setRootPath,
}: {
  modal: Modal
  value: string
  type: (v: string) => void
  hits: Hit[]
  open: (item: Item, split?: boolean, keep?: boolean, fresh?: boolean) => void
  duplicateSpace: boolean
  clean: string
  validPath: boolean
  path: string
  live?: boolean
  rootPath?: string
  setRootPath?: (v: string) => void
}) {
  if (modal === 'Workspace tips') {
    return (
      <div className="tips">
        <p>
          Drag a file or agent to a pane edge to split, or Shift-click it. Drag a pane by its handle to
          rearrange the layout.
        </p>
        <p>
          Split right or down from the pane header. Right-click a tab to rename or group it. Drag tabs to
          reorder them.
        </p>
        <p>Single-click to preview an agent or file. Double-click it or its italic tab to keep it open.</p>
        <p>Press ⌘ K or Ctrl K to find files and agents. Drag sidebar edges to resize.</p>
        <p>This local preview uses simulated chats and files. Changes stay in this browser.</p>
      </div>
    )
  }
  const liveSpace = modal === 'Add space' && live
  return (
    <>
      {liveSpace && <SpaceDialogLiveFields rootPath={rootPath} setRootPath={setRootPath} />}
      <input
        autoFocus={!liveSpace}
        aria-label={modal ?? ''}
        placeholder={
          modal === 'Add space'
            ? live
              ? 'Space name (optional)'
              : 'Space name'
            : modal === 'New agent'
              ? 'Agent name'
              : modal === 'New file'
                ? 'File name or path, e.g. wiki/Notes.md'
                : 'Search agents and files…'
        }
        value={value}
        onChange={(e) => type(e.target.value)}
      />
      {modal === 'Find anything' ? (
        <div className="hits">
          {hits.map((h) => (
            <button type="button" key={h.id} onClick={(e) => open({ kind: h.kind, id: h.id }, e.shiftKey)}>
              {h.agent ? <Avatar agent={h.agent} size={24} /> : <FileTextIcon size={19} />}
              {h.label}
            </button>
          ))}
          {!hits.length && <p>No results</p>}
        </div>
      ) : (
        <SpaceDialogActions
          modal={modal}
          liveSpace={!!liveSpace}
          duplicateSpace={duplicateSpace}
          clean={clean}
          validPath={validPath}
          path={path}
          rootPath={rootPath}
        />
      )}
    </>
  )
}
