import { XIcon } from '@phosphor-icons/react'
import type { Agent, Item } from '../shared/model'
import { SpaceDialogContent } from './SpaceDialogContent'

export type Modal = 'Find anything' | 'New agent' | 'New file' | 'Add space' | 'Workspace tips' | null

type Hit = { id: string; kind: Item['kind']; label: string; agent?: Agent }

export function SpaceDialogs({
  dialog,
  modal,
  toggle,
  submit,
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
  dialog: React.RefObject<HTMLDialogElement | null>
  modal: Modal
  toggle: (m: Modal) => void
  submit: () => void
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
  return (
    <dialog
      ref={dialog}
      onCancel={() => toggle(null)}
      onClick={(e) => {
        if (e.target === dialog.current) toggle(null)
      }}
    >
      <form
        key={modal}
        onSubmit={(e) => {
          e.preventDefault()
          submit()
        }}
      >
        <header>
          <h3>{modal}</h3>
          <button type="button" aria-label="Close" onClick={() => toggle(null)}>
            <XIcon size={18} />
          </button>
        </header>
        <SpaceDialogContent
          modal={modal}
          value={value}
          type={type}
          hits={hits}
          open={open}
          duplicateSpace={duplicateSpace}
          clean={clean}
          validPath={validPath}
          path={path}
          live={live}
          rootPath={rootPath}
          setRootPath={setRootPath}
        />
      </form>
    </dialog>
  )
}