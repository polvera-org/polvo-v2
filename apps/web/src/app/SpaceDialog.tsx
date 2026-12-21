import { useContext, useState } from 'react'
import { FileTextIcon, XIcon } from '@phosphor-icons/react'
import { BackendContext } from '../domains/backend/BackendProvider'
import { ensureMainAgentHasModel } from '../domains/credentials/pointMainAgent'
import { SpaceForm } from '../domains/onboarding/SpaceForm'
import { Avatar } from '../shared/Avatar'
import type { Agent, Doc, Item } from '../shared/model'
import { newFilePath } from './newFilePath'
import { Button } from '../ui/Button'
import { Dialog } from '../ui/Dialog'
import { Input } from '../ui/Input'

export type Modal = 'Find anything' | 'New agent' | 'New file' | 'Add space' | 'Workspace tips' | null

type DialogProps = {
  modal: Modal
  close: () => void
  agents: Agent[]
  docs: Doc[]
  focus: Item | null
  open: (item: Item, split?: boolean, keep?: boolean) => void
  createFile: (path: string) => Promise<unknown>
  createAgent: (name: string) => Promise<void>
}

export function SpaceDialog(props: DialogProps) {
  const { modal, close } = props
  return (
    <Dialog open={Boolean(modal)} close={close}>
      {modal === 'Add space' ? <AddSpace close={close} /> : modal && <SpaceDialogForm key={modal} {...props} />}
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
  'Find anything': 'Search agents and files…',
}

function SpaceDialogForm({ modal, close, agents, docs, focus, open, createFile, createAgent }: DialogProps) {
  const [value, setValue] = useState('')
  const clean = value.trim()
  const file = newFilePath(clean, focus, docs)
  const hits = [
    ...agents.map((a) => ({ id: a.id, kind: 'chat' as const, label: a.name, agent: a })),
    ...docs.map((d) => ({ id: d.path, kind: 'file' as const, label: d.path, agent: undefined })),
  ].filter((x) => x.label.toLowerCase().includes(clean.toLowerCase()))

  async function submit() {
    if (modal === 'Find anything' && hits[0]) open({ kind: hits[0].kind, id: hits[0].id })
    else if (modal === 'New agent' && clean) await createAgent(clean)
    else if (modal === 'New file' && file.valid) {
      await createFile(file.path)
      open({ kind: 'file', id: file.path }, false, true)
    }
  }

  return (
    <form
      onSubmit={(e) => {
        e.preventDefault()
        void submit()
      }}
    >
      <header>
        <h3>{modal}</h3>
        <Button aria-label="Close" onClick={close}>
          <XIcon size={18} />
        </Button>
      </header>
      {modal && modal !== 'Workspace tips' && modal !== 'Add space' && (
        <Input
          autoFocus
          aria-label={modal}
          placeholder={placeholders[modal]}
          value={value}
          onChange={(e) => setValue(e.target.value)}
        />
      )}
      {modal === 'Workspace tips' && <WorkspaceTips />}
      {modal === 'Find anything' && (
        <div className="hits">
          {hits.map((h) => (
            <Button key={h.id} onClick={(e) => open({ kind: h.kind, id: h.id }, e.shiftKey)}>
              {h.agent ? <Avatar agent={h.agent} size={24} /> : <FileTextIcon size={19} />}
              {h.label}
            </Button>
          ))}
          {!hits.length && <p>No results</p>}
        </div>
      )}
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
          <p>You can customize this agent in Settings.</p>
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
      <p>Single-click to preview an agent or file. Double-click it or its italic tab to keep it open.</p>
      <p>Press ⌘ K or Ctrl K to find files and agents. Drag sidebar edges to resize.</p>
      <p>Chats and files belong to the current Git space. Closing a pane does not stop a run.</p>
    </div>
  )
}
