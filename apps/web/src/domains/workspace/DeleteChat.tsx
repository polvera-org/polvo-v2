import { useContext, useState } from 'react'
import { DotsThreeIcon, TrashIcon } from '@phosphor-icons/react'
import { deleteThread, PolvoApiError } from '../../api'
import type { Chat } from '../../shared/model'
import { Sheet } from '../../shared/Preferences'
import { Button } from '../../ui/Button'
import { Menu } from '../../ui/Menu'
import { BackendContext } from '../backend/BackendProvider'

/** The "…" menu of a chat row in the sidebar. It deletes the chat, after asking. */
export function ChatMenu({ chat }: { chat: Chat }) {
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
      {asking && <DeleteChat chat={chat} close={() => ask(false)} />}
    </>
  )
}

function DeleteChat({ chat, close }: { chat: Chat; close: () => void }) {
  const live = useContext(BackendContext)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')

  async function remove() {
    if (!live.space) return
    setBusy(true)
    setError('')
    try {
      await deleteThread(live.space.id, chat.thread)
      await live.refresh()
      close()
    } catch (err) {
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
          <Button variant="danger" disabled={busy} onClick={() => void remove()}>
            Delete conversation
          </Button>
        </footer>
      </div>
    </Sheet>
  )
}
