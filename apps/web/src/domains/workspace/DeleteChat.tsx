import { useContext, useState } from 'react'
import { DotsThreeIcon, TrashIcon } from '@phosphor-icons/react'
import { deleteThread, PolvoApiError } from '../../api'
import type { Chat } from '../../shared/model'
import { Sheet } from '../../shared/Preferences'
import { Button } from '../../ui/Button'
import { Menu } from '../../ui/Menu'
import { BackendContext } from '../backend/BackendProvider'

/** The "…" menu of a chat row in the sidebar. It deletes the chat, after asking. */
export function ChatMenu({ chat, open }: { chat: Chat; open: () => void }) {
  const [asking, ask] = useState(false)
  return (
    <>
      <Menu
        className="chat-more"
        label={`Actions for ${chat.title}`}
        items={[{ name: 'Delete conversation', icon: <TrashIcon />, run: () => ask(true) }]}
      >
        <DotsThreeIcon size={16} weight="bold" />
      </Menu>
      {asking && <DeleteChat chat={chat} open={open} close={() => ask(false)} />}
    </>
  )
}

function DeleteChat({ chat, open, close }: { chat: Chat; open: () => void; close: () => void }) {
  const live = useContext(BackendContext)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  // The workflow has its Stop on its card in the chat.
  const [stopFirst, setStopFirst] = useState(false)

  async function remove() {
    if (!live.space) return
    setBusy(true)
    setError('')
    try {
      await deleteThread(live.space.id, chat.thread)
      await live.refresh()
      close()
    } catch (err) {
      setStopFirst(err instanceof PolvoApiError && err.mapped.code === 'workflow_run_active')
      setError(
        err instanceof PolvoApiError && err.mapped.code === 'run_active'
          ? 'The agent is still answering here. Stop it first.'
          : err instanceof Error
            ? err.message
            : 'Could not delete the conversation.',
      )
      setBusy(false)
    }
  }

  return (
    <Sheet title="Delete this conversation?" close={close}>
      <div className="stack">
        <p>“{chat.title}” and its messages and attached files are deleted. This cannot be undone.</p>
        {error && (
          <p className="pv-error" role="alert">
            {error}
          </p>
        )}
        <footer className="pref-actions">
          <Button variant="quiet" onClick={close}>
            Cancel
          </Button>
          {stopFirst ? (
            <Button
              variant="primary"
              onClick={() => {
                close()
                open()
              }}
            >
              Open conversation
            </Button>
          ) : (
            <Button variant="danger" disabled={busy} onClick={() => void remove()}>
              Delete conversation
            </Button>
          )}
        </footer>
      </div>
    </Sheet>
  )
}
