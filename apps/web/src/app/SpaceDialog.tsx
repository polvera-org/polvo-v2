import { useContext, useEffect, useRef, useState } from 'react'
import { FileTextIcon, XIcon } from '@phosphor-icons/react'
import { createOrOpenSpace } from '../api'
import { BackendContext } from '../domains/backend/BackendProvider'
import { Avatar } from '../shared/Avatar'
import type { Agent, Doc, Item } from '../shared/model'
import { newFilePath } from './newFilePath'
import { Button } from '../ui/Button'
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
  const dialog = useRef<HTMLDialogElement>(null)
  useEffect(() => {
    if (modal) dialog.current?.showModal()
    else dialog.current?.close()
  }, [modal])
  return (
    <dialog
      ref={dialog}
      onCancel={close}
      onClick={(e) => {
        if (e.target === dialog.current) close()
      }}
    >
      {modal && <SpaceDialogForm key={modal} {...props} />}
    </dialog>
  )
}

const placeholders = {
  'Add space': 'Space name (optional)',
  'New agent': 'Agent name',
  'New file': 'File name or path, e.g. wiki/Notes.md',
  'Find anything': 'Search agents and files…',
}

function SpaceDialogForm({ modal, close, agents, docs, focus, open, createFile, createAgent }: DialogProps) {
  const backend = useContext(BackendContext)
  const [value, setValue] = useState('')
  const [folder, setFolder] = useState('')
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
    } else if (modal === 'Add space' && folder.trim()) {
      const created = await createOrOpenSpace(folder.trim(), clean || undefined)
      close()
      backend.selectSpace(created.id)
      await backend.refresh()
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
      {modal === 'Add space' && (
        <Input
          autoFocus
          aria-label="Space folder path"
          placeholder="/Users/you/spaces/studio"
          value={folder}
          onChange={(e) => setFolder(e.target.value)}
        />
      )}
      {modal && modal !== 'Workspace tips' && (
        <Input
          autoFocus={modal !== 'Add space'}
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
      {modal === 'Add space' && (
        <>
          <p>Create a new folder or open an existing Polvo space.</p>
          <Button type="submit" variant="primary" disabled={!folder.trim()}>
            Create or open
          </Button>
        </>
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
        Drag a file or agent to a pane edge to split, or Shift-click it. Drag a pane by its handle to
        rearrange the layout.
      </p>
      <p>
        Split right or down from the pane header. Right-click a tab to rename or group it. Drag tabs to
        reorder them.
      </p>
      <p>Single-click to preview an agent or file. Double-click it or its italic tab to keep it open.</p>
      <p>Press ⌘ K or Ctrl K to find files and agents. Drag sidebar edges to resize.</p>
      <p>Chats and files belong to the current Git space. Closing a pane does not stop a run.</p>
    </div>
  )
}
