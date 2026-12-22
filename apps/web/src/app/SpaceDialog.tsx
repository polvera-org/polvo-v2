import { useContext, useState } from 'react'
import { XIcon } from '@phosphor-icons/react'
import { mapUnknownError } from '../api/errors'
import { BackendContext } from '../domains/backend/BackendProvider'
import { ensureMainAgentHasModel } from '../domains/credentials/pointMainAgent'
import { SpaceForm } from '../domains/onboarding/SpaceForm'
import type { Agent, Doc, Item, Open } from '../shared/model'
import { FindAnything } from './FindAnything'
import { newFilePath } from './newFilePath'
import { Button } from '../ui/Button'
import { Dialog } from '../ui/Dialog'
import { Input } from '../ui/Input'

export type Modal = 'Find anything' | 'New agent' | 'New file' | 'Add space' | 'Workspace tips' | null

type DialogProps = {
  modal: Modal
  spaceId: string
  close: () => void
  agents: Agent[]
  docs: Doc[]
  focus: Item | null
  open: Open
  openTask: (id: string) => void
  createFile: (path: string) => Promise<unknown>
  createAgent: (name: string) => Promise<void>
}

export function SpaceDialog(props: DialogProps) {
  const { modal, close } = props
  return (
    <Dialog
      open={Boolean(modal)}
      close={close}
      className={modal === 'Find anything' ? 'finder-dialog' : undefined}
      aria-label={modal ?? undefined}
    >
      {modal === 'Add space' ? (
        <AddSpace close={close} />
      ) : modal === 'Find anything' ? (
        <FindAnything {...props} />
      ) : (
        modal && <SpaceDialogForm key={modal} {...props} />
      )}
    </Dialog>
  )
}

function AddSpace({ close }: { close: () => void }) {
  const backend = useContext(BackendContext)
  return (
    <SpaceForm
      done={async (space) => {
        await ensureMainAgentHasModel(space)
        close()
        backend.selectSpace(space.id)
        await backend.refresh()
      }}
    >
      <header>
        <h3>Add space</h3>
        <Button aria-label="Close" onClick={close}>
          <XIcon size={18} />
        </Button>
      </header>
    </SpaceForm>
  )
}

const placeholders = {
  'New agent': 'Agent name',
  'New file': 'File name or path, e.g. wiki/Notes.md',
}

function SpaceDialogForm({ modal, close, docs, focus, open, createFile, createAgent }: DialogProps) {
  const [value, setValue] = useState('')
  const [error, setError] = useState('')
  const clean = value.trim()
  const file = newFilePath(clean, focus, docs)

  async function submit() {
    if (modal === 'New agent' && clean) await createAgent(clean)
    else if (modal === 'New file' && file.valid) {
      await createFile(file.path)
      open({ kind: 'file', id: file.path })
    }
  }

  return (
    <form
      onSubmit={(e) => {
        e.preventDefault()
        setError('')
        submit().catch((cause) => setError(mapUnknownError(cause).message))
      }}
    >
      <header>
        <h3>{modal}</h3>
        <Button aria-label="Close" onClick={close}>
          <XIcon size={18} />
        </Button>
      </header>
      {(modal === 'New agent' || modal === 'New file') && (
        <Input
          autoFocus
          aria-label={modal}
          placeholder={placeholders[modal]}
          value={value}
          onChange={(e) => {
            setValue(e.target.value)
            setError('')
          }}
        />
      )}
      {error && (
        <p className="pv-error" role="alert">
          {error}
        </p>
      )}
      {modal === 'Workspace tips' && <WorkspaceTips />}
      {modal === 'New file' && (
        <>
          <p>{clean && !file.valid ? 'Choose a unique file path.' : file.path}</p>
          <Button type="submit" variant="primary" disabled={!file.valid}>
            Create
          </Button>
        </>
      )}
      {modal === 'New agent' && (
        <>
          <p>You can customize this agent right after.</p>
          <Button type="submit" variant="primary" disabled={!clean}>
            Create
          </Button>
        </>
      )}
    </form>
  )
}

function WorkspaceTips() {
  return (
    <div className="tips">
      <p>
        Drag a chat, a file or a tab onto a pane to split it. Drag a pane by its header to move it.
      </p>
      <p>
        Without dragging: Shift-click a chat or file to open it beside, or use ⋯ in the tab bar: Split right,
        Split down, Join with previous tab.
      </p>
      <p>Right-click a tab to rename or group it. Drag tabs to reorder them.</p>
      <p>Click an agent or file to open it in a tab. If it is already open, you go to its tab.</p>
      <p>Press ⌘ K or Ctrl K to find agents, tasks, files and wiki notes. Drag sidebar edges to resize.</p>
      <p>On a phone, swipe right for the menu, and in from the right edge for the files.</p>
      <p>Chats and files belong to the current Git space. Closing a pane does not stop a run.</p>
    </div>
  )
}
