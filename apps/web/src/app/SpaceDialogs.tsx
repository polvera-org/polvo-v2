import { FileTextIcon, XIcon } from '@phosphor-icons/react'
import { Avatar } from '../shared/Avatar'
import type { Agent, Item } from '../shared/model'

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
                {modal === 'Workspace tips' ? (
                  <div className="tips">
                    <p>
                      Drag a file or agent to a pane edge to split, or Shift-click it. Drag a pane by its
                      handle to rearrange the layout.
                    </p>
                    <p>
                      Split right or down from the pane header. Right-click a tab to rename or group it. Drag
                      tabs to reorder them.
                    </p>
                    <p>
                      Single-click to preview an agent or file. Double-click it or its italic tab to keep it
                      open.
                    </p>
                    <p>Press ⌘ K or Ctrl K to find files and agents. Drag sidebar edges to resize.</p>
                    <p>This local preview uses simulated chats and files. Changes stay in this browser.</p>
                  </div>
                ) : (
                  <>
                    <input
                      autoFocus
                      aria-label={modal ?? ''}
                      placeholder={
                        modal === 'Add space'
                          ? 'Space name'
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
                          <button
                            type="button"
                            key={h.id}
                            onClick={(e) => open({ kind: h.kind, id: h.id }, e.shiftKey)}
                          >
                            {h.agent ? <Avatar agent={h.agent} size={24} /> : <FileTextIcon size={19} />}
                            {h.label}
                          </button>
                        ))}
                        {!hits.length && <p>No results</p>}
                      </div>
                    ) : (
                      <>
                        <p>
                          {modal === 'Add space'
                            ? duplicateSpace
                              ? 'A space with that name already exists.'
                              : 'Start with Polvo and a blank wiki in this browser.'
                            : modal === 'New file'
                              ? clean && !validPath
                                ? 'Choose a unique file path.'
                                : path
                              : 'You can customize this agent in Settings.'}
                        </p>
                        <button
                          className="primary"
                          disabled={
                            !clean ||
                            (modal === 'New file' && !validPath) ||
                            (modal === 'Add space' && duplicateSpace)
                          }
                        >
                          Create
                        </button>
                      </>
                    )}
                  </>
                )}
              </form>
            </dialog>
  )
}
